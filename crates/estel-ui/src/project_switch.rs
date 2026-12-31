//! Opening a project: from the launcher, from the system's folder dialog,
//! or after a new project was made.
//!
//! One place answers which window has a folder. The window that holds it
//! comes forward and nothing opens. A folder no window holds opens in the
//! asking window when it shows the Launcher, and in a new window when it
//! holds a project, which stays open as it was. A folder that does not
//! open, or that another program holds, shows its dialog over the asking
//! window, which keeps what it holds.

use std::path::{Path, PathBuf};

use estel_io::fs::same_folder;
use gpui_kit::{AnyWindowHandle, App, Context, PathPromptOptions, Task, Window, WindowBounds};

use crate::config_file::ConfigFile;
use crate::second_launch::{Cue, bring_forward};
use crate::shown_text as shown;
use crate::startup::open_project_folder;
use crate::window_settings::WindowSettings;
use crate::{MainWindow, opening};

/// Who asks for a folder: a window of this program, or another start
/// handing its folder over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asker {
    Window,
    SecondLaunch,
}

/// What a new window takes from the window it is opened from, or from the
/// program start.
pub(crate) struct Opener {
    pub(crate) settings: WindowSettings,
    pub(crate) config: Option<ConfigFile>,
    pub(crate) documents: Option<PathBuf>,
    pub(crate) place: Option<WindowBounds>,
}

impl Opener {
    /// What a window opened from `main` takes: the Global Defaults as it
    /// holds them, the switches still in force, its settings file and
    /// documents folder, and a place next to it.
    fn of(main: &MainWindow, window: &Window, cx: &App) -> Self {
        Self {
            settings: main.settings.seed(),
            config: main.config.clone(),
            documents: main.documents.clone(),
            place: opening::next_to(window.window_bounds().get_bounds(), cx),
        }
    }
}

/// The other window that holds the project in `folder`: the only place
/// that looks through the windows for a folder. The window being dealt
/// with now is not among them.
fn window_holding(folder: &Path, cx: &App) -> Option<AnyWindowHandle> {
    crate::main_windows(cx)
        .into_iter()
        .find_map(|(handle, main)| {
            let open = main.read(cx).session.read(cx).folder()?;
            same_folder(open, folder).then_some(handle)
        })
}

impl MainWindow {
    /// Whether the window's shortcuts for New Project and Open Project
    /// Folder may act: nothing floats and no name or label is being typed.
    pub(crate) fn may_switch(&self) -> bool {
        !self.something_floats() && self.picker.is_none() && self.new_project.is_none()
    }

    /// `Open Project Folder`: the system's folder dialog, then the chosen
    /// folder opens here.
    pub(crate) fn open_project_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt_for_folder(shown::OPEN_PROJECT, window, cx);
    }

    /// The system's folder dialog; a chosen folder opens in this window,
    /// a cancelled choice changes nothing.
    pub(crate) fn prompt_for_folder(
        &mut self,
        prompt: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // One folder dialog at a time.
        if self.overlays.choosing {
            return;
        }
        self.overlays.choosing = true;
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(prompt.into()),
        });
        let handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            let answer = chosen.await;
            let _ = this.update(cx, |main, _| main.overlays.choosing = false);
            let Ok(Ok(Some(paths))) = answer else {
                return;
            };
            let Some(folder) = paths.into_iter().next() else {
                return;
            };
            let _ = handle.update(cx, |_, window, cx| {
                let _ = this.update(cx, |main, cx| {
                    main.open_folder_here(folder, Asker::Window, window, cx)
                });
            });
        })
        .detach();
    }

    /// Opens the project in `folder`. This window's own folder: nothing
    /// happens. Another window's: that window comes forward. Otherwise the
    /// project opens and is locked, here when the window shows the
    /// Launcher and in a new window when it holds a project, or when
    /// another start asks while the Launcher is busy with a dialog; a
    /// folder that does not open shows its dialog over this window, which
    /// keeps what it holds. Asked by another start, this window comes
    /// forward too, unless another one does.
    pub(crate) fn open_folder_here(
        &mut self,
        folder: PathBuf,
        asker: Asker,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(opening) = self.open_folder(folder, asker, window, cx) {
            opening.detach();
        }
    }

    /// [`Self::open_folder_here`]; when the folder opens in a new window,
    /// the opening, which ends true once that window is open and holds the
    /// project (its lock taken), false when the window could not be made.
    pub(crate) fn open_folder(
        &mut self,
        folder: PathBuf,
        asker: Asker,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Task<bool>> {
        let cue = Cue::of(asker, window);
        let handed = asker == Asker::SecondLaunch;
        // Asked by another start, this window comes forward when it is
        // where the answer shows.
        let forward_here = |window: &mut Window| {
            if handed {
                window.activate_window();
            }
        };
        let open = self.session.read(cx).folder().map(Path::to_path_buf);
        if open
            .as_deref()
            .is_some_and(|open| same_folder(open, &folder))
        {
            if self.notice.is_some() {
                self.close_notice(window, cx);
            }
            if handed {
                // After this window's update, which must end before it can
                // be brought forward.
                let here = window.window_handle();
                cx.defer(move |cx| bring_forward(here, cue, cx));
            }
            return None;
        }
        if let Some(holder) = window_holding(&folder, cx) {
            // This window is being dealt with; the other comes forward after.
            window.defer(cx, move |_, cx| bring_forward(holder, cue, cx));
            return None;
        }
        let session = match open_project_folder(&folder) {
            Ok(session) => session,
            Err(notice) => {
                self.show_dialog(notice, window, cx);
                forward_here(window);
                return None;
            }
        };
        if open.is_some() || (handed && !self.may_switch()) {
            let opener = Opener::of(self, window, cx);
            let before = crate::second_launch::emptied(cx);
            // After this window's update, as the window opens; not when the
            // last window has gone meanwhile and the program is ending: the
            // project is let go, its lock with it, untouched.
            return Some(cx.spawn(async move |_, cx| {
                let opening = cx.update(|cx| {
                    (crate::second_launch::emptied(cx) == before)
                        .then(|| crate::open_window_from(cx, opener, session, None))
                });
                let Some(opening) = opening else {
                    return false;
                };
                match opening.await {
                    Ok((handle, _)) => {
                        let _ = handle.update(cx, |_, window, _| window.activate_window());
                        true
                    }
                    Err(error) => {
                        eprintln!("estel: the new window did not open: {error}");
                        false
                    }
                }
            }));
        }
        if self.notice.is_some() {
            self.overlays.controller.close_floating();
            self.notice = None;
        }
        self.install(session, window, cx);
        self.remember_project(cx);
        forward_here(window);
        None
    }
}
