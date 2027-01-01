//! Estel started while it already runs: the start hands its folder over
//! and ends, and the running program brings the right window forward or
//! opens the folder through the one lookup. When the system refuses the
//! focus, the window asks for attention and a cue says why.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use estel_io::single_instance::{self, Channel, Inbox, Start};
use gpui_kit::{AnyWindowHandle, App, Context, Entity, Global, Task, Window};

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
    if !cx.has_global::<Emptied>() {
        cx.set_global(Emptied(0));
        // The toolkit decides to end the program in the same step, once
        // the last window has gone.
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.global_mut::<Emptied>().0 += 1;
            }
        })
        .detach();
    }
}

/// How many times the last window has gone. The program ends then, so an
/// opening begun before the count changed must not show a window or be
/// answered "taken".
struct Emptied(u64);

impl Global for Emptied {}

/// The count of times the last window has gone, to compare with later.
pub(crate) fn emptied(cx: &App) -> u64 {
    cx.try_global::<Emptied>().map_or(0, |emptied| emptied.0)
}

/// Takes what later starts hand over, one at a time, on the window
/// thread, which never waits for the channel; or says, once, why later
/// starts run on their own. Nothing is taken before `first`, the opening
/// of the program's first window, has ended: a start that comes while the
/// program starts waits, as for a busy one, and is not told "not taken" as
/// by one that is ending. Gives back what `first` gave.
pub(crate) fn listen<T: 'static>(
    channel: Result<Inbox, String>,
    config: Option<&Path>,
    first: Task<T>,
    cx: &mut App,
) -> Task<T> {
    let inbox = match channel {
        Ok(inbox) => inbox,
        Err(why) => {
            let line = format!("later starts run on their own: {why}");
            eprintln!("estel: {line}");
            if let Some(config) = config {
                estel_io::log::line(config, &line);
            }
            return first;
        }
    };
    cx.spawn(async move |cx| {
        let opened = first.await;
        cx.spawn(async move |cx| {
            loop {
                let handed = inbox.next().await;
                let (folder, received) = (handed.folder.clone(), handed.received);
                // One at a time: the next waits until this one's window holds
                // its folder, so it finds that window.
                let opening =
                    cx.update(|cx| take(folder, received, |taken| handed.answer(taken), cx));
                if let Some(opening) = opening {
                    opening.await;
                }
            }
        })
        .detach();
        opened
    })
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

/// When a start that handed a folder over is answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    /// At once: the program is ending, the start goes on by itself.
    NotTaken,
    /// At once: what it asked for is done.
    Taken,
    /// Once the folder's new window is open and holds its project.
    OnceOpened,
}

/// A start is told "taken" only by a program that will still act on it.
/// With no main window left the program is ending. A folder that opens in
/// a new window is answered only once that window holds it: until then a
/// close of the window it was asked from can still end the program.
fn answer_for(window_left: bool, opening: bool) -> Answer {
    match (window_left, opening) {
        (false, _) => Answer::NotTaken,
        (true, false) => Answer::Taken,
        (true, true) => Answer::OnceOpened,
    }
}

/// Takes a folder, or none, that another start handed over, unless the
/// listener `received` it so long ago that the start has stopped waiting:
/// that is dropped unanswered. Otherwise the last used window comes
/// forward, or the window holding the folder, or the folder opens as if
/// asked for from the last used window; then `answer` is told whether the
/// program took it, as [`answer_for`] says. With no main window left the
/// program is ending and does not take it. A folder opening in a new
/// window gives back the opening, which answers when it ends.
#[must_use]
pub fn take(
    folder: Option<PathBuf>,
    received: Instant,
    answer: impl FnOnce(bool) + 'static,
    cx: &mut App,
) -> Option<Task<()>> {
    // Its start has stopped waiting and gone on by itself.
    if received.elapsed() >= single_instance::ANSWER_WITHIN {
        return None;
    }
    let last = last_used(cx);
    let opening = match (&last, folder) {
        (None, _) => None,
        (Some((last, _)), None) => {
            bring_forward(*last, Cue::SecondLaunch, cx);
            None
        }
        (Some((last, main)), Some(folder)) => last
            .update(cx, |_, window, cx| {
                main.update(cx, |main, cx| {
                    main.open_folder(folder, Asker::SecondLaunch, window, cx)
                })
            })
            .ok()
            .flatten(),
    };
    match answer_for(last.is_some(), opening.is_some()) {
        Answer::NotTaken => answer(false),
        Answer::Taken => answer(true),
        // Ended before it opened, the program never answers: the start
        // sees the connection close and goes on by itself.
        // Nor once the program has begun to end while it opened.
        Answer::OnceOpened => {
            let before = emptied(cx);
            return opening.map(|opening| {
                cx.spawn(async move |cx| {
                    let opened = opening.await;
                    if cx.update(|cx| emptied(cx)) == before {
                        answer(opened);
                    }
                })
            });
        }
    }
    None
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

/// What shows once a window was asked forward: whether it asks for
/// attention, and the cue that says why.
#[derive(Debug, PartialEq, Eq)]
struct Shown {
    attention: bool,
    cue: Said,
}

/// The cue after the attention request.
#[derive(Debug, PartialEq, Eq)]
enum Said {
    Nothing,
    /// A toast in the window that asked.
    Toast(String),
    /// The system's notification.
    Notification(String),
}

/// What shows for a request from `asker`, on Linux or not, when the
/// target is `active` after [`CUE_AFTER`] and holds the story `title`.
fn what_shows(asker: Asker, linux: bool, active: bool, title: Option<&str>) -> Shown {
    if active {
        return Shown {
            attention: false,
            cue: Said::Nothing,
        };
    }
    let text = shown::ALREADY_OPEN_ELSEWHERE.replace(shown::TITLE, title.unwrap_or(shown::ESTEL));
    let cue = match asker {
        Asker::Window => Said::Toast(text),
        // Windows flashes the taskbar button and has no notification as
        // the cue.
        Asker::SecondLaunch if linux => Said::Notification(text),
        Asker::SecondLaunch => Said::Nothing,
    };
    Shown {
        attention: true,
        cue,
    }
}

/// Brings `target` forward; after [`CUE_AFTER`] it shows what [`what_shows`]
/// gives for whether the system has given it the focus.
pub(crate) fn bring_forward(target: AnyWindowHandle, cue: Cue, cx: &mut App) {
    let _ = target.update(cx, |_, window, _| window.activate_window());
    cx.spawn(async move |cx| {
        cx.background_executor().timer(CUE_AFTER).await;
        cx.update(|cx| {
            let Ok(active) = target.update(cx, |_, window, _| window.is_window_active()) else {
                return;
            };
            let title = main_of(target, cx)
                .and_then(|main| main.read(cx).session.read(cx).title().map(str::to_owned));
            let asker = match cue {
                Cue::InWindow(_) => Asker::Window,
                Cue::SecondLaunch => Asker::SecondLaunch,
            };
            let shown = what_shows(asker, cfg!(target_os = "linux"), active, title.as_deref());
            if shown.attention {
                let _ = target.update(cx, |_, window, _| window.request_attention());
            }
            match (shown.cue, cue) {
                (Said::Toast(text), Cue::InWindow(asker)) => {
                    if let Some(main) = main_of(asker, cx) {
                        let _ = asker.update(cx, |_, window, cx| {
                            main.update(cx, |main, cx| main.toast(&text, window, cx))
                        });
                    }
                }
                (Said::Notification(text), _) => notify(target, text, cx),
                _ => {}
            }
        });
    })
    .detach();
}

/// The main window in `handle`, if it is one.
fn main_of(handle: AnyWindowHandle, cx: &App) -> Option<Entity<MainWindow>> {
    main_windows(cx)
        .into_iter()
        .find(|(window, _)| *window == handle)
        .map(|(_, main)| main)
}

/// The system's notification as the cue, gone once `target` has the
/// focus.
fn notify(target: AnyWindowHandle, text: String, cx: &mut App) {
    const TAG: &str = "estel-already-open";
    cx.show_system_notification(gpui_kit::SystemNotification {
        tag: TAG.into(),
        title: text.into(),
        body: gpui_kit::SharedString::default(),
        actions: Vec::new(),
    });
    if let Some(main) = main_of(target, cx) {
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

#[cfg(test)]
mod answer_tests;

#[cfg(test)]
mod starting_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_focus_always_asks_for_attention_and_says_why_where_the_system_can() {
        let iron = "“Iron” is already open in another window";
        let estel = "“Estel” is already open in another window";
        let calm = || Shown {
            attention: false,
            cue: Said::Nothing,
        };
        let asks = |cue| Shown {
            attention: true,
            cue,
        };
        let rows = [
            // (asker, Linux, active after the wait, story, what shows)
            (Asker::Window, false, true, Some("Iron"), calm()),
            (Asker::Window, true, true, Some("Iron"), calm()),
            (Asker::SecondLaunch, false, true, Some("Iron"), calm()),
            (Asker::SecondLaunch, true, true, None, calm()),
            (
                Asker::Window,
                false,
                false,
                Some("Iron"),
                asks(Said::Toast(iron.into())),
            ),
            (
                Asker::Window,
                true,
                false,
                Some("Iron"),
                asks(Said::Toast(iron.into())),
            ),
            (
                Asker::Window,
                false,
                false,
                None,
                asks(Said::Toast(estel.into())),
            ),
            (
                Asker::SecondLaunch,
                false,
                false,
                Some("Iron"),
                asks(Said::Nothing),
            ),
            (Asker::SecondLaunch, false, false, None, asks(Said::Nothing)),
            (
                Asker::SecondLaunch,
                true,
                false,
                Some("Iron"),
                asks(Said::Notification(iron.into())),
            ),
            (
                Asker::SecondLaunch,
                true,
                false,
                None,
                asks(Said::Notification(estel.into())),
            ),
        ];
        for (asker, linux, active, title, expected) in rows {
            let case = format!("{asker:?}, Linux {linux}, active {active}, {title:?}");
            assert_eq!(what_shows(asker, linux, active, title), expected, "{case}");
        }
    }

    #[test]
    fn the_cue_names_the_story_in_typographic_quotes_without_a_full_stop() {
        assert_eq!(
            shown::ALREADY_OPEN_ELSEWHERE.replace(shown::TITLE, "Iron Road"),
            "“Iron Road” is already open in another window"
        );
    }
}
