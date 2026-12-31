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

use gpui_kit::{AnyWindowHandle, App, Context, PathPromptOptions, Window, WindowBounds};

use crate::config_file::ConfigFile;
use crate::shown_text as shown;
use crate::startup::open_project_folder;
use crate::window_settings::WindowSettings;
use crate::{MainWindow, opening};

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

/// Whether `a` and `b` name the same folder, however each is spelled.
fn same_folder(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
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
                let _ = this.update(cx, |main, cx| main.open_folder_here(folder, window, cx));
            });
        })
        .detach();
    }

    /// Opens the project in `folder`. This window's own folder: nothing
    /// happens. Another window's: that window comes forward. Otherwise the
    /// project opens and is locked, here when the window shows the
    /// Launcher and in a new window when it holds a project; a folder that
    /// does not open shows its dialog over this window, which keeps what it
    /// holds.
    pub(crate) fn open_folder_here(
        &mut self,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self.session.read(cx).folder().map(Path::to_path_buf);
        if open
            .as_deref()
            .is_some_and(|open| same_folder(open, &folder))
        {
            if self.notice.is_some() {
                self.close_notice(window, cx);
            }
            return;
        }
        if let Some(holder) = window_holding(&folder, cx) {
            // This window is being dealt with; the other comes forward after.
            window.defer(cx, move |_, cx| {
                let _ = holder.update(cx, |_, window, _| window.activate_window());
            });
            return;
        }
        let session = match open_project_folder(&folder) {
            Ok(session) => session,
            Err(notice) => {
                self.show_dialog(notice, window, cx);
                return;
            }
        };
        if open.is_some() {
            let opener = Opener::of(self, window, cx);
            window.defer(cx, move |_, cx| {
                let opening = crate::open_window_from(cx, opener, session, None);
                cx.spawn(async move |cx| {
                    if let Ok((handle, _)) = opening.await {
                        let _ = handle.update(cx, |_, window, _| window.activate_window());
                    }
                })
                .detach();
            });
            return;
        }
        if self.notice.is_some() {
            self.overlays.controller.close_floating();
            self.notice = None;
        }
        self.install(session, window, cx);
        self.remember_project(cx);
    }
}
