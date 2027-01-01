//! A folder, or none, handed over by another start of Estel: which window
//! comes forward, what opens and where, and the cue when the system
//! refuses the focus.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use estel_ui::ConfigFile;
use estel_ui::theme::ThemeName;
use estel_workspace::WorkspaceSession;
use gpui_kit::{AnyWindowHandle, AppContext, TestAppContext, VisualTestContext, px, size};

#[path = "../support/mod.rs"]
mod support;

mod cue;
mod handed;
mod last_used;
mod late;
mod process;

pub use support::{Win, draw, with};

/// A folder for the settings, thrown away after the test.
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
}

/// A project of one scene with `words` in it, titled `title`.
pub fn project_titled(title: &str, words: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let scene = format!("---\nid: s1\ntitle: One\n---\n\n{words}\n");
    estel_io::project::write_plain_project(dir.path(), title, &[("a.md", scene.as_str())]).unwrap();
    dir
}

/// A window on `session` (an empty one for the Launcher), in front.
pub async fn open(cx: &mut TestAppContext, session: WorkspaceSession, settings: &Settings) -> Win {
    cx.update(estel_ui::prepare_app);
    let config = ConfigFile::read(settings.0.path().join(estel_io::config::FILE_NAME));
    let (handle, view) = cx
        .update(|cx| {
            estel_ui::open_main_window_keeping_place(cx, ThemeName::SlateDark, session, config)
        })
        .await
        .expect("the window opens");
    let win = Win { handle, view };
    VisualTestContext::from_window(win.handle, cx).simulate_resize(size(px(1440.0), px(900.0)));
    activate(cx, &win);
    draw(cx, &win);
    win
}

/// A window on the project in `root`.
pub async fn open_project(cx: &mut TestAppContext, root: &Path, settings: &Settings) -> Win {
    let session = WorkspaceSession::open_project(root).unwrap().0;
    open(cx, session, settings).await
}

/// Makes `win` the active window, as a click on it does.
pub fn activate(cx: &mut TestAppContext, win: &Win) {
    cx.update_window(win.handle, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
}

/// The system takes the focus away from every window before the cue's
/// check: the focus asked for was refused.
pub fn refuse_focus(cx: &mut TestAppContext, handle: AnyWindowHandle) {
    VisualTestContext::from_window(handle, cx).deactivate_window();
}

/// Every main window open now.
pub fn windows(cx: &mut TestAppContext) -> Vec<Win> {
    cx.update(|cx| estel_ui::main_windows(cx))
        .into_iter()
        .map(|(handle, view)| Win { handle, view })
        .collect()
}

/// The window the system has active now.
pub fn active(cx: &mut TestAppContext) -> Option<AnyWindowHandle> {
    cx.update(|cx| cx.active_window())
}

/// The folder the window holds, if any.
pub fn folder_of(cx: &mut TestAppContext, win: &Win) -> Option<PathBuf> {
    win.view.read_with(cx, |main, cx| {
        main.session().read(cx).folder().map(Path::to_path_buf)
    })
}

/// Lets time pass and the windows draw.
pub fn wait(cx: &mut TestAppContext, millis: u64) {
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(millis));
    cx.run_until_parked();
}

/// Hands `folder` over as another start does; the answer it got.
pub fn hand_over(cx: &mut TestAppContext, folder: Option<&Path>) -> Option<bool> {
    hand_over_received(cx, folder, Instant::now())
}

/// Hands `folder` over as received by the listener at `received`.
pub fn hand_over_received(
    cx: &mut TestAppContext,
    folder: Option<&Path>,
    received: Instant,
) -> Option<bool> {
    let answer = Rc::new(Cell::new(None));
    let told = answer.clone();
    let folder = folder.map(Path::to_path_buf);
    let told = move |taken| told.set(Some(taken));
    if let Some(opening) = cx.update(|cx| estel_ui::second_launch::take(folder, received, told, cx))
    {
        opening.detach();
    }
    cx.run_until_parked();
    answer.get()
}

/// The text of the toast `win` shows, if any.
pub fn toast(cx: &mut TestAppContext, win: &Win) -> Option<String> {
    win.view
        .read_with(cx, |main, cx| main.overlays.toast.read(cx).state().text())
}
