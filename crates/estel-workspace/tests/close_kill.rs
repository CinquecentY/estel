//! A save of several scenes, and the close, write one file after another.
//! A program stopped between any two of those writes leaves every file as
//! its complete old or complete new bytes, changes no other file, and the
//! project opens again; the lock file it leaves does not block.
//!
//! Text typed into a scene whose file was not yet written when the program
//! stopped is lost: nothing keeps unsaved text until the crash journal
//! exists. The test checks exactly that and no more.

mod common;

use common::{project, tree, type_at_end};
use estel_workspace::shell::ShellState;
use estel_workspace::{PageState, WorkspaceSession};
use gpui_kit::{AppContext, TestAppContext};

const FILES: [(&str, &str); 3] = [
    ("a.md", "---\nid: a1\n---\n\nAlpha.\n"),
    ("b.md", "---\nid: b1\n---\n\nBravo.\n"),
    ("c.md", "---\nid: c1\n---\n\nCharlie.\n"),
];

#[gpui_kit::test]
async fn stopping_between_any_two_writes_of_a_close_leaves_whole_files(cx: &mut TestAppContext) {
    // The close writes three scenes and then the session file: four writes,
    // so five places to stop (before the first, between each pair, after
    // the last).
    for stop_after in 0..=4 {
        let (dir, session) = project(&FILES);
        let before = tree(dir.path());
        let ids = session.store().ids().to_vec();
        let session = cx.new(|_| session);
        for doc in &ids {
            type_at_end(&session, *doc, " typed", cx);
        }
        session.update(cx, |session, _| {
            let mut writes = 0;
            for doc in &ids {
                if writes == stop_after {
                    break;
                }
                session.save(*doc).unwrap();
                writes += 1;
            }
            if writes < stop_after {
                session
                    .write_workspace(
                        &estel_workspace::tabs::Workspace::default(),
                        |_| PageState::default(),
                        &ShellState::default(),
                    )
                    .unwrap();
            }
            // The program stops here: the lock is let go as a crash would,
            // its file stays.
            session.abandon();
        });
        drop(session);
        assert!(dir.path().join(".story/.lock").exists());

        let after = tree(dir.path());
        let mut new = 0;
        for (path, bytes) in &after {
            match before.get(path) {
                Some(old) if old == bytes => {}
                Some(old) => {
                    let old = String::from_utf8(old.clone()).unwrap();
                    let now = String::from_utf8(bytes.clone()).unwrap();
                    let first = old.trim_end().to_owned() + " typed\n";
                    assert_eq!(now, first, "{path} after {stop_after} writes");
                    new += 1;
                }
                None => {
                    assert_eq!(path, ".story/workspace.json", "after {stop_after} writes");
                    assert_eq!(stop_after, 4);
                }
            }
        }
        assert_eq!(new, stop_after.min(3), "after {stop_after} writes");
        assert!(before.keys().all(|path| after.contains_key(path)));

        // The project opens again with every scene, the lock is no obstacle.
        let (again, skipped) = WorkspaceSession::open_project(dir.path()).unwrap();
        assert!(skipped.is_empty());
        assert_eq!(again.store().ids().len(), 3);
    }
}

#[gpui_kit::test]
async fn stopping_between_the_writes_of_one_save_of_several_scenes_leaves_whole_files(
    cx: &mut TestAppContext,
) {
    for stop_after in 0..=3 {
        let (dir, session) = project(&FILES);
        let before = tree(dir.path());
        let ids = session.store().ids().to_vec();
        let session = cx.new(|_| session);
        for doc in &ids {
            type_at_end(&session, *doc, " more", cx);
        }
        session.update(cx, |session, _| {
            for doc in ids.iter().take(stop_after) {
                session.save(*doc).unwrap();
            }
            session.abandon();
        });
        drop(session);
        let after = tree(dir.path());
        assert_eq!(after.len(), before.len());
        let changed = after
            .iter()
            .filter(|(path, bytes)| before[*path] != **bytes)
            .count();
        assert_eq!(changed, stop_after);
        let (again, _) = WorkspaceSession::open_project(dir.path()).unwrap();
        assert_eq!(again.store().ids().len(), 3);
    }
}
