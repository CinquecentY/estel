//! Estel started while it already runs: the start hands its folder over
//! and ends, and the running program brings the right window forward or
//! opens the folder through the one lookup. When the system refuses the
//! focus, the window asks for attention and a cue says why.

use std::path::{Path, PathBuf};
use std::time::Duration;

use estel_io::single_instance::{self, Channel, Inbox, Start};
use gpui_kit::{AnyWindowHandle, App, Context, Entity, Global, Window};

use crate::project_switch::Asker;
use crate::shown_text as shown;
use crate::{MainWindow, main_windows};

/// How long the system has to give a window the focus before the cue.
pub const CUE_AFTER: Duration = Duration::from_millis(150);

/// What a start does after asking for a running Estel.
pub(crate) enum Begun {
    /// The running program took the folder; this start ends.
    HandedOver,
    /// This start runs the program: with the channel later starts reach,
    /// or alone, for the reason given.
    Runs(Result<Inbox, String>),
}

/// Asks the Estel running for the settings folder `config` to take
/// `folder`, made absolute against this start's own working folder; or
/// makes the channel when none runs. Reads and writes nothing in any
/// project or in the settings folder. Without a settings folder there is
/// no channel.
pub(crate) fn begin(folder: Option<&Path>, config: Option<&Path>) -> Begun {
    let Some(config) = config else {
        return Begun::Runs(Err("no settings folder".into()));
    };
    let folder = folder.map(|folder| std::path::absolute(folder).unwrap_or(folder.to_path_buf()));
    match single_instance::hand_over_or_listen(&Channel::of(config), folder.as_deref()) {
        Start::HandedOver => Begun::HandedOver,
        Start::Listening(inbox) => Begun::Runs(Ok(inbox)),
        Start::Alone(why) => Begun::Runs(Err(why)),
    }
}

/// Sets up what the cue needs: only Linux shows a notification, so only
/// there the program names itself to the system.
pub(crate) fn prepare(cx: &mut App) {
    #[cfg(target_os = "linux")]
    cx.set_app_identity("estel", shown::ESTEL);
    #[cfg(not(target_os = "linux"))]
    let _ = cx;
}

/// Takes what later starts hand over, one at a time, on the window
/// thread, which never waits for the channel; or says, once, why later
/// starts run on their own.
pub(crate) fn listen(channel: Result<Inbox, String>, config: Option<&Path>, cx: &mut App) {
    let inbox = match channel {
        Ok(inbox) => inbox,
        Err(why) => {
            let line = format!("later starts run on their own: {why}");
            eprintln!("estel: {line}");
            if let Some(config) = config {
                estel_io::log::line(config, &line);
            }
            return;
        }
    };
    cx.spawn(async move |cx| {
        loop {
            let handed = inbox.next().await;
            let folder = handed.folder.clone();
            cx.update(|cx| take(folder, |taken| handed.answer(taken), cx));
        }
    })
    .detach();
}

/// The main window used last.
struct LastUsed(AnyWindowHandle);

impl Global for LastUsed {}

/// Keeps the window in `window` as the one used last whenever the system
/// makes it the active window.
pub(crate) fn track_use(window: &mut Window, cx: &mut Context<MainWindow>) {
    cx.observe_window_activation(window, |_, window, cx| {
        if window.is_window_active() {
            cx.set_global(LastUsed(window.window_handle()));
        }
    })
    .detach();
}

/// The main window used last, or the first one when that one is gone;
/// none when no main window is left.
fn last_used(cx: &App) -> Option<(AnyWindowHandle, Entity<MainWindow>)> {
    let mut windows = main_windows(cx);
    let last = cx.try_global::<LastUsed>().map(|last| last.0);
    let at = windows
        .iter()
        .position(|(handle, _)| Some(*handle) == last)
        .unwrap_or(0);
    (at < windows.len()).then(|| windows.swap_remove(at))
}

/// Takes a folder, or none, that another start handed over. `answer` is
/// told first whether the program takes it, before anything opens: not
/// when no main window is left (the program is ending). Then the last used
/// window comes forward, or the window holding the folder, or the folder
/// opens as if asked for from the last used window.
pub fn take(folder: Option<PathBuf>, answer: impl FnOnce(bool), cx: &mut App) {
    let last = last_used(cx);
    answer(last.is_some());
    let Some((last, main)) = last else {
        return;
    };
    let Some(folder) = folder else {
        bring_forward(last, Cue::SecondLaunch, cx);
        return;
    };
    let _ = last.update(cx, |_, window, cx| {
        main.update(cx, |main, cx| {
            main.open_folder_here(folder, Asker::SecondLaunch, window, cx)
        })
    });
}

/// Where the cue shows when the focus is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cue {
    /// A toast in the window that asked.
    InWindow(AnyWindowHandle),
    /// Asked by another start: the system's notification, where Estel has
    /// one (not on Windows).
    SecondLaunch,
}

impl Cue {
    /// The cue for a request from `asker` in `window`.
    pub(crate) fn of(asker: Asker, window: &Window) -> Self {
        match asker {
            Asker::Window => Self::InWindow(window.window_handle()),
            Asker::SecondLaunch => Self::SecondLaunch,
        }
    }
}

/// Brings `target` forward; when the system has not given it the focus
/// after [`CUE_AFTER`], it asks for attention and shows `cue`. Nothing
/// shows when the focus works.
pub(crate) fn bring_forward(target: AnyWindowHandle, cue: Cue, cx: &mut App) {
    let _ = target.update(cx, |_, window, _| window.activate_window());
    cx.spawn(async move |cx| {
        cx.background_executor().timer(CUE_AFTER).await;
        cx.update(|cx| {
            let refused = target
                .update(cx, |_, window, _| !window.is_window_active())
                .unwrap_or(false);
            if refused {
                show_cue(target, cue, cx);
            }
        });
    })
    .detach();
}

/// Asks for attention to `target` and shows `cue`, naming its story.
fn show_cue(target: AnyWindowHandle, cue: Cue, cx: &mut App) {
    let _ = target.update(cx, |_, window, _| window.request_attention());
    let windows = main_windows(cx);
    let main_of = |handle: AnyWindowHandle| {
        windows
            .iter()
            .find(|(window, _)| *window == handle)
            .map(|(_, main)| main.clone())
    };
    let title = main_of(target)
        .and_then(|main| main.read(cx).session.read(cx).title().map(str::to_owned))
        .unwrap_or_else(|| shown::ESTEL.to_owned());
    let text = shown::ALREADY_OPEN_ELSEWHERE.replace(shown::TITLE, &title);
    match cue {
        Cue::InWindow(asker) => {
            if let Some(main) = main_of(asker) {
                let _ = asker.update(cx, |_, window, cx| {
                    main.update(cx, |main, cx| main.toast(&text, window, cx))
                });
            }
        }
        Cue::SecondLaunch => notify(target, text, cx),
    }
}

/// The system's notification as the cue, gone once `target` has the
/// focus. Only Linux: Windows flashes the taskbar button.
#[cfg(target_os = "linux")]
fn notify(target: AnyWindowHandle, text: String, cx: &mut App) {
    const TAG: &str = "estel-already-open";
    cx.show_system_notification(gpui_kit::SystemNotification {
        tag: TAG.into(),
        title: text.into(),
        body: gpui_kit::SharedString::default(),
        actions: Vec::new(),
    });
    let main = main_windows(cx)
        .into_iter()
        .find(|(window, _)| *window == target)
        .map(|(_, main)| main);
    if let Some(main) = main {
        let _ = target.update(cx, |_, window, cx| {
            main.update(cx, |_, cx| {
                cx.observe_window_activation(window, |_, window, cx| {
                    if window.is_window_active() {
                        cx.dismiss_system_notification(TAG).detach();
                    }
                })
                .detach();
            })
        });
    }
}

#[cfg(not(target_os = "linux"))]
fn notify(_target: AnyWindowHandle, _text: String, _cx: &mut App) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cue_names_the_story_in_typographic_quotes_without_a_full_stop() {
        assert_eq!(
            shown::ALREADY_OPEN_ELSEWHERE.replace(shown::TITLE, "Iron Road"),
            "“Iron Road” is already open in another window"
        );
    }
}
