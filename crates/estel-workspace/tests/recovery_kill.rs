//! The program stopped between any two writes of the journal's work: a
//! mirror, a save that clears, Restore, Discard and the close. After each
//! stop the next open offers or holds every word that was safe before, no
//! file is half written, and no pending entry is lost.
//!
//! A test's gate lets a set number of changes through and then refuses
//! everything, as a program stopped at that moment would.

mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use common::{project, settle_saves, type_at_end};
use estel_io::journal::{CORRUPT, PENDING, recovery_dir};
use estel_workspace::{MIRROR_EVERY, PageState, WorkspaceSession};
use gpui_kit::{AppContext, Entity, TestAppContext};

const FILES: [(&str, &str); 2] = [
    ("a.md", "---\nid: scn_0000000a\ntitle: One\n---\n\nAlpha.\n"),
    ("b.md", "---\nid: scn_0000000b\ntitle: Two\n---\n\nBravo.\n"),
];

/// More stops than any of the actions below has writes.
const STOPS: u32 = 14;

fn settle(session: &Entity<WorkspaceSession>, cx: &mut TestAppContext) {
    cx.executor().advance_clock(MIRROR_EVERY);
    cx.run_until_parked();
    session.read_with(cx, |s, _| s.wait_for_writes());
}

fn stop_after(session: &Entity<WorkspaceSession>, cx: &mut TestAppContext, changes: u32) {
    session.read_with(cx, |s, _| s.store().gate().stop_after(changes));
}

fn files_in(root: &Path, folder: &str) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    if let Ok(items) = std::fs::read_dir(recovery_dir(root).join(folder)) {
        for item in items.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            found.insert(name, std::fs::read(item.path()).unwrap());
        }
    }
    found
}

/// What a fresh start finds: every scene file whole, nothing damaged, and
/// the texts it holds or offers.
fn fresh_start(root: &Path, cx: &mut TestAppContext) -> Vec<String> {
    let (session, skipped) = WorkspaceSession::open_project(root).unwrap();
    assert!(skipped.is_empty(), "a scene file was left half written");
    let session = cx.new(|_| session);
    let texts = session.update(cx, |s, _| {
        assert!(
            s.take_damaged().is_empty(),
            "a journal file was left half written"
        );
        let mut texts: Vec<String> = s
            .recovery()
            .iter()
            .map(|offered| offered.entry.text.clone())
            .collect();
        for doc in s.store().ids().to_vec() {
            texts.push(s.body_now(doc).unwrap());
        }
        s.release();
        texts
    });
    assert!(files_in(root, CORRUPT).is_empty());
    texts
}

fn holds(texts: &[String], words: &str) -> bool {
    texts.iter().any(|text| text.contains(words))
}

#[gpui_kit::test]
async fn a_stop_during_a_mirror_keeps_the_text_mirrored_before(cx: &mut TestAppContext) {
    for stop in 0..STOPS {
        let (dir, session) = project(&FILES);
        let ids = session.store().ids().to_vec();
        let session = cx.new(|_| session);
        for doc in &ids {
            type_at_end(&session, *doc, " first", cx);
        }
        settle(&session, cx);
        for doc in &ids {
            type_at_end(&session, *doc, " second", cx);
        }
        stop_after(&session, cx, stop);
        settle(&session, cx);
        session.update(cx, |s, _| s.abandon());
        let texts = fresh_start(dir.path(), cx);
        for scene in ["Alpha. first", "Bravo. first"] {
            assert!(holds(&texts, scene), "{scene} after {stop}: {texts:?}");
        }
    }
}

#[gpui_kit::test]
async fn a_stop_during_a_save_that_clears_keeps_every_word(cx: &mut TestAppContext) {
    for stop in 0..STOPS {
        let (dir, session) = project(&FILES);
        let ids = session.store().ids().to_vec();
        let session = cx.new(|_| session);
        for doc in &ids {
            type_at_end(&session, *doc, " typed", cx);
        }
        settle(&session, cx);
        stop_after(&session, cx, stop);
        session.update(cx, |s, _| {
            s.save_dirty();
            s.wait_for_writes();
            s.abandon();
        });
        let texts = fresh_start(dir.path(), cx);
        for scene in ["Alpha. typed", "Bravo. typed"] {
            assert!(holds(&texts, scene), "{scene} after {stop}: {texts:?}");
        }
    }
}

#[gpui_kit::test]
async fn a_stop_between_any_two_writes_of_saves_in_the_background_keeps_the_newest_text(
    cx: &mut TestAppContext,
) {
    for stop in 0..STOPS {
        let (dir, session) = project(&FILES);
        let ids = session.store().ids().to_vec();
        let session = cx.new(|_| session);
        for doc in &ids {
            type_at_end(&session, *doc, " first", cx);
        }
        settle(&session, cx);
        stop_after(&session, cx, stop);
        // `Ctrl+S`, more typing while it runs, its mirror, then autosave.
        session.update(cx, |s, cx| s.save_dirty_in_background(cx));
        for doc in &ids {
            type_at_end(&session, *doc, " second", cx);
        }
        settle(&session, cx);
        session.update(cx, |s, cx| s.save_dirty_in_background(cx));
        settle_saves(&session, cx);
        session.update(cx, |s, _| s.abandon());
        for (name, _) in FILES {
            let file = std::fs::read_to_string(dir.path().join("manuscript/Chapter").join(name))
                .unwrap();
            let body = file.rsplit("\n\n").next().unwrap();
            assert!(
                ["Alpha.\n", "Alpha. first\n", "Alpha. first second\n"].contains(&body)
                    || ["Bravo.\n", "Bravo. first\n", "Bravo. first second\n"].contains(&body),
                "{name} after {stop}: {file:?}"
            );
        }
        let texts = fresh_start(dir.path(), cx);
        // What was in the journal before the stop is kept; with no stop
        // at all, the newest text is.
        let newest = stop == STOPS - 1;
        for scene in ["Alpha. first", "Bravo. first"] {
            assert!(holds(&texts, scene), "{scene} after {stop}: {texts:?}");
            let second = format!("{scene} second");
            assert!(!newest || holds(&texts, &second), "{second}: {texts:?}");
        }
    }
}

/// A project left with one pending entry for its first scene.
fn with_pending(cx: &mut TestAppContext) -> tempfile::TempDir {
    let (dir, session) = project(&FILES);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    type_at_end(&session, doc, " recovered", cx);
    settle(&session, cx);
    session.update(cx, |s, _| s.abandon());
    dir
}

#[gpui_kit::test]
async fn a_stop_during_restore_keeps_the_recovered_text(cx: &mut TestAppContext) {
    for stop in 0..STOPS {
        let dir = with_pending(cx);
        let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
        let session = cx.new(|_| session);
        stop_after(&session, cx, stop);
        session.update(cx, |s, cx| {
            let _ = s.restore(0, Instant::now(), cx);
            s.wait_for_writes();
            s.abandon();
        });
        let texts = fresh_start(dir.path(), cx);
        assert!(holds(&texts, "Alpha. recovered"), "after {stop}: {texts:?}");
    }
}

#[gpui_kit::test]
async fn a_stop_during_discard_leaves_the_entry_whole_or_gone(cx: &mut TestAppContext) {
    for stop in 0..3 {
        let dir = with_pending(cx);
        let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
        let before = files_in(dir.path(), PENDING);
        assert_eq!(before.len(), 1);
        let session = cx.new(|_| session);
        stop_after(&session, cx, stop);
        let removed = session.update(cx, |s, _| {
            let removed = s.discard(0).is_ok();
            s.abandon();
            removed
        });
        let after = files_in(dir.path(), PENDING);
        if removed {
            assert!(after.is_empty());
        } else {
            assert_eq!(after, before, "after {stop}");
        }
        fresh_start(dir.path(), cx);
    }
}

#[gpui_kit::test]
async fn a_stop_during_the_close_keeps_every_word_and_every_pending_entry(cx: &mut TestAppContext) {
    for stop in 0..STOPS {
        let dir = with_pending(cx);
        let pending = files_in(dir.path(), PENDING);
        let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
        let ids = session.store().ids().to_vec();
        let session = cx.new(|_| session);
        for doc in &ids {
            type_at_end(&session, *doc, " closing", cx);
        }
        settle(&session, cx);
        stop_after(&session, cx, stop);
        session.update(cx, |s, _| {
            s.save_dirty();
            let _ = s.write_workspace(
                &estel_workspace::tabs::Workspace::default(),
                |_| PageState::default(),
                &estel_workspace::shell::ShellState::default(),
            );
            s.release();
        });
        for (name, bytes) in &pending {
            assert_eq!(files_in(dir.path(), PENDING).get(name), Some(bytes));
        }
        let texts = fresh_start(dir.path(), cx);
        for scene in ["Alpha. closing", "Bravo. closing", "Alpha. recovered"] {
            assert!(holds(&texts, scene), "{scene} after {stop}: {texts:?}");
        }
    }
}
