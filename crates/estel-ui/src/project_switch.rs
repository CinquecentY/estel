//! Opening another project in this window: from the launcher, from the
//! system's folder dialog, or after a new project was made.
//!
//! The order, when a project is open: its changed scenes are saved first,
//! and when that fails the prompt asks; until it is answered the project
//! stays open with them and the new folder is not touched. Then the new
//! project is opened and locked; a folder that does not open shows its
//! dialog over the current project, which stays open. Only then does the
//! current project write its tabs and let go of its lock, and the new one
//! takes the window. A new project is made only after that first save
//! worked, or after the prompt was told to go on.

use std::path::PathBuf;

use gpui_kit::{Context, PathPromptOptions, Window};

use crate::save_guard::AfterSave;
use crate::shown_text as shown;
use crate::{MainWindow, open_project_folder};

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

    /// Opens the project in `folder` in this window. The folder of the
    /// project already open: nothing happens. Otherwise the current
    /// project's changes are written first; when they cannot be, the
    /// prompt asks, and the new folder is not touched before it is
    /// answered. Then the
    /// new project is opened and locked: a folder that does not open shows
    /// its dialog over the current project, which stays open. Only then
    /// does the current project write its tabs and let go of its lock.
    pub(crate) fn open_folder_here(
        &mut self,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let same = self.session.read(cx).folder().is_some_and(|open| {
            match (std::fs::canonicalize(open), std::fs::canonicalize(&folder)) {
                (Ok(a), Ok(b)) => a == b,
                _ => open == folder,
            }
        });
        if same {
            if self.notice.is_some() {
                self.close_notice(window, cx);
            }
            return;
        }
        if !self.save_or_ask(AfterSave::Open(folder.clone()), window, cx) {
            return;
        }
        self.open_folder_saved(folder, window, cx);
    }

    /// Opens the project in `folder` once the current one is saved, or
    /// the writer chose to go on without: a folder that does not open
    /// shows its dialog over the current project, which stays open. Only
    /// then does the current project write its tabs and let go of its lock.
    pub(crate) fn open_folder_saved(
        &mut self,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self.session.read(cx).folder().is_some();
        let session = match open_project_folder(&folder) {
            Ok(session) => session,
            Err(notice) => {
                self.show_dialog(notice, window, cx);
                return;
            }
        };
        if open {
            self.write_tabs(cx);
            self.session.update(cx, |session, _| session.release());
            self.end_zen();
        }
        if self.notice.is_some() {
            self.overlays.controller.close_floating();
            self.notice = None;
        }
        self.install(session, window, cx);
        self.remember_project(cx);
    }
}
