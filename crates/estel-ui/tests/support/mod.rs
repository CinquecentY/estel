//! What more than one test file of the window needs.

#![allow(dead_code)]

use std::path::{Path, PathBuf};

use estel_ui::theme::ThemeName;
use estel_ui::{MainWindow, open_main_window};
use estel_workspace::WorkspaceSession;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, AppContext, Entity, TestAppContext, VisualTestContext, px, size};

/// Puts the permissions of a path back when dropped.
pub struct Restore(PathBuf, std::fs::Permissions);

impl Drop for Restore {
    fn drop(&mut self) {
        let _ = std::fs::set_permissions(&self.0, self.1.clone());
    }
}

/// Makes the system refuse to replace `file` until the guard drops; `None`
/// where it would not (Unix as root).
pub fn refuse_writes(file: &Path) -> Option<Restore> {
    #[cfg(windows)]
    {
        let old = std::fs::metadata(file).unwrap().permissions();
        let mut permissions = old.clone();
        permissions.set_readonly(true);
        std::fs::set_permissions(file, permissions).unwrap();
        Some(Restore(file.to_path_buf(), old))
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let folder = file.parent().unwrap();
        let old = std::fs::metadata(folder).unwrap().permissions();
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o555)).unwrap();
        let guard = Restore(folder.to_path_buf(), old);
        let probe = folder.join(".probe");
        if std::fs::write(&probe, "x").is_ok() {
            let _ = std::fs::remove_file(&probe);
            return None;
        }
        Some(guard)
    }
}

/// Waits until every write the window asked for is made and it has taken
/// the answers to its saves.
pub fn settle_saves(
    cx: &mut gpui_kit::TestAppContext,
    view: &gpui_kit::Entity<estel_ui::MainWindow>,
) {
    view.read_with(cx, |main, cx| main.session().read(cx).wait_for_writes());
    cx.executor()
        .advance_clock(estel_workspace::SAVE_LOOK_EVERY);
    cx.run_until_parked();
}

/// A main window opened in a test.
#[derive(Clone)]
pub struct Win {
    pub handle: AnyWindowHandle,
    pub view: Entity<MainWindow>,
}

pub fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    estel_io::project::write_plain_project(dir.path(), "Test", files).unwrap();
    dir
}

pub async fn open(cx: &mut TestAppContext, session: WorkspaceSession, theme: ThemeName) -> Win {
    cx.update(gpui_kit::init);
    cx.update(estel_ui::prepare_app);
    let (handle, view) = cx
        .update(|cx| open_main_window(cx, theme, session))
        .await
        .expect("the main window opens");
    let win = Win { handle, view };
    VisualTestContext::from_window(win.handle, cx).simulate_resize(size(px(1440.0), px(900.0)));
    cx.update_window(win.handle, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    draw(cx, &win);
    win
}

pub fn draw(cx: &mut TestAppContext, win: &Win) {
    cx.update_window(win.handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
}

pub fn with<R>(
    cx: &mut TestAppContext,
    win: &Win,
    body: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App) -> R,
) -> R {
    let result = cx
        .update_window(win.handle, |_, window, cx| {
            window.render_frame(cx);
            let result = body(window, cx);
            window.render_frame(cx);
            result
        })
        .unwrap();
    cx.run_until_parked();
    draw(cx, win);
    result
}

pub fn press(cx: &mut TestAppContext, win: &Win, keys: &str) {
    with(cx, win, |window, cx| {
        for key in keys.split(' ') {
            window.press(key, cx);
        }
    });
}

pub fn click(cx: &mut TestAppContext, win: &Win, id: impl Into<gpui_kit::ElementId>) {
    let id = id.into();
    with(cx, win, |window, cx| window.click(id, cx));
}

pub fn shows(cx: &mut TestAppContext, win: &Win, id: impl Into<gpui_kit::ElementId>) -> bool {
    let id = id.into();
    with(cx, win, |window, _| window.try_find(id).is_some())
}

pub fn label(
    cx: &mut TestAppContext,
    win: &Win,
    id: impl Into<gpui_kit::ElementId>,
) -> Option<String> {
    let id = id.into();
    with(cx, win, |window, _| {
        window
            .try_find(id)
            .and_then(|found| found.label().map(|l| l.to_string()))
    })
}

pub fn focused(
    cx: &mut TestAppContext,
    win: &Win,
    focus: impl Fn(&MainWindow) -> gpui_kit::FocusHandle,
) -> bool {
    with(cx, win, |window, cx| {
        focus(win.view.read(cx)).is_focused(window)
    })
}

pub fn first_text(cx: &mut TestAppContext, win: &Win) -> String {
    win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let doc = session.store().ids()[0];
        session.body_now(doc).unwrap()
    })
}

/// Close Project, as its command runs it.
pub fn close_project(cx: &mut TestAppContext, win: &Win) {
    let command = estel_ui::commands::COMMANDS
        .iter()
        .find(|command| command.id == "close-project")
        .expect("Close Project is a command");
    let estel_ui::commands::Run::Window(run) = command.run else {
        unreachable!("Close Project is a step of the window")
    };
    with(cx, win, |window, cx| {
        win.view.update(cx, |main, cx| run(main, window, cx))
    });
}
