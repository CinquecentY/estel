//! The launcher with its recent list: rows and cover tiles, the menu of an
//! entry, the card of a folder that is gone, its keys and its focus.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use estel_ui::launcher::Hands;
use estel_ui::theme::ThemeName;
use estel_ui::{ConfigFile, MainWindow, open_main_window_keeping_place};
use estel_workspace::WorkspaceSession;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Entity, Pixels, TestAppContext, VisualTestContext,
};

mod actions;
mod card;
mod covers;
mod focus;
mod in_view;
mod keys;
mod menu;
mod rows;
mod safety;
mod space;
mod tiles;

pub struct Win {
    pub handle: AnyWindowHandle,
    pub view: Entity<MainWindow>,
}

/// Rows or cover tiles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum View {
    Rows,
    Tiles,
}

pub const VIEWS: [View; 2] = [View::Rows, View::Tiles];

/// A place for settings and the list, and a place for projects, both thrown
/// away after the test.
pub struct Places {
    pub config: tempfile::TempDir,
    pub parent: tempfile::TempDir,
}

impl Default for Places {
    fn default() -> Self {
        Self {
            config: tempfile::tempdir().unwrap(),
            parent: tempfile::tempdir().unwrap(),
        }
    }
}

impl Places {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn config_file(&self) -> PathBuf {
        self.config.path().join("config.yaml")
    }

    pub fn recent_file(&self) -> PathBuf {
        self.config.path().join("recent_projects.json")
    }

    /// The launcher shows `view` when it opens.
    pub fn showing(self, view: View) -> Self {
        if view == View::Tiles {
            std::fs::write(self.config_file(), "launcher_view_mode: tiles\n").unwrap();
        }
        self
    }

    /// A project `name` titled `title` in the parent folder.
    pub fn project(&self, name: &str, title: &str) -> PathBuf {
        let folder = self.parent.path().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        estel_io::project::write_plain_project(&folder, title, &[("a.md", "Words.\n")]).unwrap();
        folder
    }

    /// Writes the list, its first entry on top: (folder, title, count).
    pub fn list(&self, entries: &[(&Path, &str, Option<u64>)]) {
        let mut list = Vec::new();
        for (at, (folder, title, words)) in entries.iter().enumerate().rev() {
            let time = format!("2026-12-{:02}T10:00:00Z", 28 - at.min(27));
            list = estel_io::recent::touched(list, folder, title, *words, time);
        }
        estel_io::recent::write(&self.recent_file(), &list).unwrap();
    }

    /// The titles of the list on disk, in order.
    pub fn titles(&self) -> Vec<String> {
        estel_io::recent::read(&self.recent_file())
            .into_iter()
            .map(|entry| entry.title)
            .collect()
    }
}

thread_local! {
    /// What the test's trash and file manager were handed.
    pub static BINNED: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
    pub static REVEALED: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

/// A trash that keeps what it is handed and moves nothing.
pub fn record_bin(file: &Path) -> Result<(), String> {
    BINNED.with(|binned| binned.borrow_mut().push(file.to_path_buf()));
    Ok(())
}

/// A file manager that keeps what it is asked to show and opens nothing.
pub fn record_reveal(folder: &Path) -> std::io::Result<()> {
    REVEALED.with(|shown| shown.borrow_mut().push(folder.to_path_buf()));
    Ok(())
}

/// What the recorders were handed since the last call.
pub fn handed() -> (Vec<PathBuf>, Vec<PathBuf>) {
    (
        BINNED.with(|binned| std::mem::take(&mut *binned.borrow_mut())),
        REVEALED.with(|shown| std::mem::take(&mut *shown.borrow_mut())),
    )
}

/// The launcher of `places`, with the recorders in place of the system's
/// trash and file manager.
pub async fn launcher(cx: &mut TestAppContext, places: &Places) -> Win {
    launcher_in(cx, places, ThemeName::SlateDark).await
}

/// [`launcher`] in `theme`.
pub async fn launcher_in(cx: &mut TestAppContext, places: &Places, theme: ThemeName) -> Win {
    cx.update(estel_ui::prepare_app);
    cx.update(|cx| {
        cx.set_global(Hands {
            bin: record_bin,
            reveal: record_reveal,
            open: record_reveal,
        })
    });
    handed();
    let config = ConfigFile::read(places.config_file());
    let (handle, view) = cx
        .update(|cx| open_main_window_keeping_place(cx, theme, WorkspaceSession::empty(), config))
        .await
        .expect("the window opens");
    VisualTestContext::from_window(handle, cx)
        .simulate_resize(gpui_kit::size(gpui_kit::px(1440.0), gpui_kit::px(900.0)));
    cx.update_window(handle, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    let win = Win { handle, view };
    draw(cx, &win);
    win
}

pub fn draw(cx: &mut TestAppContext, win: &Win) {
    let _ = cx.update_window(win.handle, |_, window, cx| window.render_frame(cx));
}

pub fn with<R>(
    cx: &mut TestAppContext,
    win: &Win,
    body: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App) -> R,
) -> R {
    let result = cx
        .update_window(win.handle, |_, window, cx| {
            window.render_frame(cx);
            body(window, cx)
        })
        .expect("the window is open");
    cx.run_until_parked();
    draw(cx, win);
    result
}

/// Lets every motion and fade run out.
pub fn settle(cx: &mut TestAppContext, win: &Win) {
    cx.executor().advance_clock(Duration::from_millis(800));
    cx.run_until_parked();
    draw(cx, win);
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

pub fn right_click(cx: &mut TestAppContext, win: &Win, id: impl Into<gpui_kit::ElementId>) {
    let id = id.into();
    with(cx, win, |window, cx| window.right_click(id, cx));
}

pub fn hover(cx: &mut TestAppContext, win: &Win, id: impl Into<gpui_kit::ElementId>) {
    let id = id.into();
    with(cx, win, |window, cx| window.hover(id, cx));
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

pub fn bounds(
    cx: &mut TestAppContext,
    win: &Win,
    id: impl Into<gpui_kit::ElementId>,
) -> Bounds<Pixels> {
    let id = id.into();
    with(cx, win, |window, _| window.find(id).bounds())
}

/// What `id` says: the words it shows, or nothing when it is not drawn.
pub fn text(cx: &mut TestAppContext, win: &Win, id: impl Into<gpui_kit::ElementId>) -> String {
    label(cx, win, id).unwrap_or_default()
}

/// What the toast says, when one is up.
pub fn toast(cx: &mut TestAppContext, win: &Win) -> Option<String> {
    win.view
        .read_with(cx, |main, cx| main.overlays.toast.read(cx).state().text())
}

pub fn entry(at: usize) -> (&'static str, usize) {
    ("launcher-recent", at)
}

/// Which keyboard stop of the launcher has the focus, by name.
pub fn stop(cx: &mut TestAppContext, win: &Win) -> &'static str {
    with(cx, win, |window, cx| {
        let focus = win.view.read(cx).launcher_focus();
        [
            ("new", &focus.new_project),
            ("open", &focus.open_folder),
            ("palette", &focus.palette),
            ("settings", &focus.settings),
            ("rows", &focus.switch[0]),
            ("tiles", &focus.switch[1]),
            ("list", &focus.list),
            ("locate", &focus.card[0]),
            ("remove", &focus.card[1]),
        ]
        .into_iter()
        .find(|(_, handle)| handle.is_focused(window))
        .map(|(name, _)| name)
        .or_else(|| {
            let bar = window.try_find("title-estel-menu".to_owned())?;
            (bar.focused() == Some(true)).then_some("estel menu")
        })
        .unwrap_or("elsewhere")
    })
}

/// The entry the list's focus is on.
pub fn current(cx: &mut TestAppContext, win: &Win) -> Option<usize> {
    win.view
        .read_with(cx, |main, _| main.launcher_recents().current)
}

/// Gives the list the focus on entry `at`, as a key would.
pub fn focus_entry(cx: &mut TestAppContext, win: &Win, at: usize) {
    let list = win
        .view
        .read_with(cx, |main, _| main.launcher_focus().list.clone());
    with(cx, win, |window, cx| window.focus(&list, cx));
    press(cx, win, "home");
    let tiles = win
        .view
        .read_with(cx, |main, _| main.launcher_recents().tiles);
    for _ in 0..at {
        press(cx, win, if tiles { "right" } else { "down" });
    }
    assert_eq!(current(cx, win), Some(at));
}

pub fn menu_open(cx: &mut TestAppContext, win: &Win) -> bool {
    win.view
        .read_with(cx, |main, _| main.overlays.menu.is_some())
}

/// The labels of the open menu's rows.
pub fn menu_rows(cx: &mut TestAppContext, win: &Win) -> Vec<String> {
    (0..12usize)
        .filter_map(|at| label(cx, win, ("menu-row", at)))
        .collect()
}

/// Chooses the row labelled `row` in the open menu.
pub fn choose(cx: &mut TestAppContext, win: &Win, row: &str) {
    let rows = menu_rows(cx, win);
    let at = (0..12usize)
        .find(|at| label(cx, win, ("menu-row", *at)).as_deref() == Some(row))
        .unwrap_or_else(|| panic!("no {row} in {rows:?}"));
    click(cx, win, ("menu-row", at));
    settle(cx, win);
}

/// Every file and folder under `root`: its path, a file's bytes, and every
/// time it was changed.
pub fn listing(root: &Path) -> BTreeMap<String, (Option<Vec<u8>>, std::time::SystemTime)> {
    fn walk(
        root: &Path,
        at: &Path,
        out: &mut BTreeMap<String, (Option<Vec<u8>>, std::time::SystemTime)>,
    ) {
        let Ok(entries) = std::fs::read_dir(at) else {
            return;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            let name = path.strip_prefix(root).unwrap().display().to_string();
            let changed = std::fs::symlink_metadata(&path)
                .unwrap()
                .modified()
                .unwrap();
            if path.is_dir() {
                out.insert(name, (None, changed));
                walk(root, &path, out);
            } else {
                out.insert(name, (std::fs::read(&path).ok(), changed));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}
