//! Helpers shared by the tests of whole projects.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use estel_core::edit::{Point, Selection, splice};
use estel_workspace::{DocId, DocSelection, Intent, PageState, Stamp, WorkspaceSession};
use gpui_kit::{Entity, TestAppContext};

/// Every file under `root` but the lock, with its bytes.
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
                walk(root, &path, into);
            } else if name != ".story/.lock" {
                into.insert(name, std::fs::read(&path).unwrap());
            }
        }
    }
    let mut files = BTreeMap::new();
    walk(root, root, &mut files);
    files
}

pub fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The folder of the one chapter of a plain project.
pub fn chapter(root: &Path) -> PathBuf {
    root.join("manuscript").join("Chapter")
}

/// A plain project of `files` in a new temporary folder, opened.
pub fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, WorkspaceSession) {
    let dir = tempfile::tempdir().unwrap();
    estel_io::project::write_plain_project(dir.path(), "Test", files).unwrap();
    let (session, skipped) = WorkspaceSession::open_project(dir.path()).unwrap();
    assert!(skipped.is_empty());
    (dir, session)
}

/// Types `text` at the end of the first block of `doc`; the instant the
/// edit was stamped with.
pub fn type_at_end(
    session: &Entity<WorkspaceSession>,
    doc: DocId,
    text: &str,
    cx: &mut TestAppContext,
) -> Instant {
    session.update(cx, |session, cx| {
        let blocks = session.store().get(doc).unwrap().doc.blocks.clone();
        let byte = blocks[0].text().len();
        let edit = splice(
            &blocks,
            Selection::caret(Point { index: 0, byte }),
            text,
            None,
        )
        .expect("typing changes the text");
        let cursor = estel_core::edit::Cursor {
            block: blocks[0].id,
            byte,
        };
        let before = DocSelection {
            doc,
            anchor: cursor,
            head: cursor,
        };
        let stamp = Stamp {
            origin: None,
            now: Instant::now(),
        };
        let now = stamp.now;
        session
            .apply_edit(doc, edit, Intent::Atomic, before, stamp, cx)
            .expect("the edit applies");
        now
    })
}

/// Where the page of the active tab was when the project was last closed.
pub fn restored_page(session: &WorkspaceSession) -> PageState {
    let (workspace, pages) = session.restored_tabs();
    workspace
        .active_tab()
        .and_then(|tab| pages.get(&tab.id).copied())
        .unwrap_or_default()
}

/// Waits until every write asked for is made and the session has taken
/// the answers to its saves.
pub fn settle_saves(session: &Entity<WorkspaceSession>, cx: &mut TestAppContext) {
    session.read_with(cx, |s, _| s.wait_for_writes());
    cx.executor()
        .advance_clock(estel_workspace::SAVE_LOOK_EVERY);
    cx.run_until_parked();
}
