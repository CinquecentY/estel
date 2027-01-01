//! The title bar's two menus, what their rows open outside the program, and
//! the bar itself in every state.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use estel_ui::ConfigFile;
use estel_ui::commands::COMMANDS;
use estel_ui::launcher::Hands;
use estel_ui::palette::Row;
use estel_ui::theme::ThemeName;
use estel_workspace::WorkspaceSession;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, TestAppContext, VisualTestContext, px, size};

#[path = "../support/mod.rs"]
mod support;

mod about_focus;
mod about_look;
mod about_surface;
mod bar;
mod give_back;
mod menus;
mod outside;
mod rings;

pub use support::{Win, click, draw, press, project, refuse_writes, shows, with};

/// A folder for the settings and the recent list, thrown away after the
/// test.
pub struct Settings(pub tempfile::TempDir);

impl Default for Settings {
    fn default() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
}

impl Settings {
    pub fn config_file(&self) -> PathBuf {
        self.0.path().join(estel_io::config::FILE_NAME)
    }

    /// Where Open Full Licence Texts writes its file.
    pub fn licence_file(&self) -> PathBuf {
        self.0.path().join("Estel licences.txt")
    }
}

thread_local! {
    /// What the test's opener was handed, in order.
    static OPENED: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

/// An opener that keeps what it is handed and starts nothing.
pub fn record_open(path: &Path) -> std::io::Result<()> {
    OPENED.with(|opened| opened.borrow_mut().push(path.to_path_buf()));
    Ok(())
}

/// An opener the system refuses: it keeps what it is handed and fails.
pub fn refuse_open(path: &Path) -> std::io::Result<()> {
    record_open(path)?;
    Err(std::io::Error::other("no program for it"))
}

fn record_path(_: &Path) -> std::io::Result<()> {
    Ok(())
}

fn record_bin(_: &Path) -> Result<(), String> {
    Ok(())
}

/// What the opener was handed since the last call.
pub fn opened() -> Vec<PathBuf> {
    OPENED.with(|opened| std::mem::take(&mut *opened.borrow_mut()))
}

/// The one log folder of this test program, under a temporary folder and
/// not made yet: the program's log folder is set once per run.
pub fn log_folder() -> &'static Path {
    static ROOT: OnceLock<tempfile::TempDir> = OnceLock::new();
    let root = ROOT.get_or_init(|| tempfile::tempdir().unwrap());
    let folder = root.path().join("logs");
    estel_io::log::set_folder(Some(folder));
    estel_io::log::folder().expect("the log folder is set")
}

/// A window on `session` that keeps its settings in `settings`, when given,
/// with `open` in place of the system's opener.
pub async fn open_with(
    cx: &mut TestAppContext,
    session: WorkspaceSession,
    settings: Option<&Settings>,
    open: fn(&Path) -> std::io::Result<()>,
) -> Win {
    cx.update(gpui_kit::init);
    cx.update(estel_ui::prepare_app);
    cx.update(|cx| {
        cx.set_global(Hands {
            bin: record_bin,
            reveal: record_path,
            open,
        })
    });
    opened();
    let theme = ThemeName::SlateDark;
    let (handle, view) = match settings {
        Some(settings) => {
            let config = ConfigFile::read(settings.config_file());
            cx.update(|cx| estel_ui::open_main_window_keeping_place(cx, theme, session, config))
                .await
        }
        None => {
            cx.update(|cx| estel_ui::open_main_window(cx, theme, session))
                .await
        }
    }
    .expect("the window opens");
    let win = Win { handle, view };
    VisualTestContext::from_window(win.handle, cx).simulate_resize(size(px(1440.0), px(900.0)));
    cx.update_window(win.handle, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    draw(cx, &win);
    win
}

/// A window on a throwaway project of one scene, with the recording opener.
pub async fn open_project(
    cx: &mut TestAppContext,
    settings: &Settings,
) -> (Win, tempfile::TempDir) {
    let dir = project(&[("a.md", "---\nid: scn_0000000a\ntitle: A\n---\n\nAlpha.\n")]);
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let win = open_with(cx, session, Some(settings), record_open).await;
    (win, dir)
}

/// Lets `millis` pass and draws.
pub fn wait(cx: &mut TestAppContext, win: &Win, millis: u64) {
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(millis));
    cx.run_until_parked();
    draw(cx, win);
}

/// Opens the palette and runs its row for command `id`.
pub fn run_command(cx: &mut TestAppContext, win: &Win, id: &str) {
    press(cx, win, "ctrl-shift-p");
    let row = win.view.read_with(cx, |main, _| {
        let palette = main.palette().expect("the palette is open");
        let row = palette
            .rows
            .iter()
            .position(|row| matches!(row, Row::Command { index, .. } if COMMANDS[*index].id == id));
        let row = row.unwrap_or_else(|| panic!("{id} is offered"));
        palette
            .scroll
            .scroll_to_item(row, gpui_kit::ScrollStrategy::Top);
        row
    });
    draw(cx, win);
    click(cx, win, ("palette-row", row));
    wait(cx, win, 300);
}

/// The toast's text, while one shows.
pub fn toast_text(cx: &mut TestAppContext, win: &Win) -> Option<String> {
    win.view
        .read_with(cx, |main, cx| main.overlays.toast.read(cx).state().text())
}

/// The same place on disk, however each path is written.
pub fn same_place(a: &Path, b: &Path) -> bool {
    std::fs::canonicalize(a).unwrap() == std::fs::canonicalize(b).unwrap()
}

/// A part's place in window pixels: left, top, width, height.
pub type Place = (f32, f32, f32, f32);

/// Where the element `id` was drawn, when it was.
pub fn place(cx: &mut TestAppContext, win: &Win, id: &str) -> Option<Place> {
    with(cx, win, |window, _| {
        window.try_find(id.to_owned()).map(|found| {
            let b = found.bounds();
            (
                f32::from(b.origin.x),
                f32::from(b.origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height),
            )
        })
    })
}
