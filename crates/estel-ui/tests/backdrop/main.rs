//! The launcher's splash line and prose backdrop, and what a clean close
//! keeps of a project for the backdrop.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use estel_ui::ConfigFile;
use estel_ui::theme::ThemeName;
use estel_workspace::WorkspaceSession;
use gpui_kit::{AppContext, TestAppContext, VisualTestContext, px, size};

#[path = "../support/mod.rs"]
mod support;

mod close;
mod close_kill;
mod close_ways;
mod look;
mod pages;
mod splash_launch;
mod splash_pick;
mod splash_runs;
mod still;
mod timeline;

pub use support::{Win, draw, press, with};

/// A folder for the settings and the recent list, thrown away after the
/// test.
pub struct Settings(pub tempfile::TempDir);

impl Default for Settings {
    fn default() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
}

impl Settings {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn config_file(&self) -> PathBuf {
        self.0.path().join(estel_io::config::FILE_NAME)
    }

    pub fn list_file(&self) -> PathBuf {
        self.0.path().join(estel_io::recent::FILE_NAME)
    }
}

/// A window on `session` that keeps its settings in `settings`.
pub async fn open(
    cx: &mut TestAppContext,
    session: WorkspaceSession,
    settings: &Settings,
    theme: ThemeName,
) -> Win {
    cx.update(gpui_kit::init);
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

/// Every file under `root` but the lock and the journal, with its bytes.
pub fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, into: &mut BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if path.is_dir() {
                if name != ".story/recovery" {
                    walk(root, &path, into);
                }
            } else if name != ".story/.lock" {
                into.insert(name, std::fs::read(&path).unwrap());
            }
        }
    }
    let mut files = BTreeMap::new();
    walk(root, root, &mut files);
    files
}
