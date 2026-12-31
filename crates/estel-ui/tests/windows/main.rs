//! Several windows in one program: which window holds a folder, closing and
//! quitting with other windows open, the files they share, the settings and
//! theme of each, and what one window may never touch of another.

use std::path::{Path, PathBuf};

use estel_ui::ConfigFile;
use estel_ui::theme::ThemeName;
use estel_workspace::WorkspaceSession;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, TestAppContext, VisualTestContext, px, size};

#[path = "../support/mod.rs"]
mod support;

mod apart;
mod close;
mod folders;
mod kill;
mod quit;
mod retry_prompt;
mod shared_files;
mod spread;
mod story_menu;
mod theme;
mod titles;

pub use support::{Win, draw, press, with};

/// A folder for the settings and the recent list, thrown away after the
/// test.
pub struct Settings(pub tempfile::TempDir);

impl Default for Settings {
    fn default() -> Self {
        Self::new()
    }
}

impl Settings {
    pub fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    pub fn config_file(&self) -> PathBuf {
        self.0.path().join(estel_io::config::FILE_NAME)
    }

    pub fn list_file(&self) -> PathBuf {
        self.0.path().join(estel_io::recent::FILE_NAME)
    }
}

/// A project of one scene with `words` in it, titled `title`.
pub fn project_titled(title: &str, words: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let scene = format!("---\nid: s1\ntitle: One\n---\n\n{words}\n");
    estel_io::project::write_plain_project(dir.path(), title, &[("a.md", scene.as_str())]).unwrap();
    dir
}

/// The session of the project in `root`.
pub fn session(root: &Path) -> WorkspaceSession {
    WorkspaceSession::open_project(root).unwrap().0
}

/// A window on `session` that keeps its settings in `settings`; nothing
/// outside the program is touched.
pub async fn open(
    cx: &mut TestAppContext,
    session: WorkspaceSession,
    settings: &Settings,
    theme: ThemeName,
) -> Win {
    cx.update(estel_ui::prepare_app);
    let config = ConfigFile::read(settings.config_file());
    let (handle, view) = cx
        .update(|cx| estel_ui::open_main_window_keeping_place(cx, theme, session, config))
        .await
        .expect("the window opens");
    let win = Win { handle, view };
    VisualTestContext::from_window(win.handle, cx).simulate_resize(size(px(1440.0), px(900.0)));
    cx.update_window(win.handle, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    draw(cx, &win);
    win
}

/// Every main window open now.
pub fn windows(cx: &mut TestAppContext) -> Vec<Win> {
    cx.update(|cx| estel_ui::main_windows(cx))
        .into_iter()
        .map(|(handle, view)| Win { handle, view })
        .collect()
}

/// The main window open now that is not one of `known`.
pub fn new_window(cx: &mut TestAppContext, known: &[&Win]) -> Option<Win> {
    let win = windows(cx)
        .into_iter()
        .find(|win| known.iter().all(|old| old.handle != win.handle))?;
    draw(cx, &win);
    Some(win)
}

/// Whether `win` is still open.
pub fn is_open(cx: &mut TestAppContext, win: &Win) -> bool {
    cx.update(|cx| cx.windows().contains(&win.handle))
}

/// The folder the window holds, if any.
pub fn folder_of(cx: &mut TestAppContext, win: &Win) -> Option<PathBuf> {
    win.view.read_with(cx, |main, cx| {
        main.session().read(cx).folder().map(Path::to_path_buf)
    })
}

/// Types `text` into the window's page.
pub fn type_text(cx: &mut TestAppContext, win: &Win, text: &str) {
    with(cx, win, |window, cx| window.input(text, cx));
}

/// Lets time pass and the window draw.
pub fn wait(cx: &mut TestAppContext, millis: u64) {
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(millis));
    cx.run_until_parked();
}

/// Closes the window as the system's close button does: the window is asked,
/// and goes when it agrees.
pub fn close(cx: &mut TestAppContext, win: &Win) -> bool {
    let closed = VisualTestContext::from_window(win.handle, cx).simulate_close();
    if closed {
        cx.update_window(win.handle, |_, window, _| window.remove_window())
            .unwrap();
    }
    cx.run_until_parked();
    closed
}

/// Opens `folder` in `win` as a folder chosen in the system's dialog does.
pub fn choose(cx: &mut TestAppContext, win: &Win, folder: &Path) {
    let folder = folder.to_path_buf();
    with(cx, win, |window, cx| {
        win.view
            .update(cx, |main, cx| main.open_chosen(folder, window, cx));
    });
    wait(cx, 50);
}
