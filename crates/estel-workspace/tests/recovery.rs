//! The crash journal of an open project: unsaved text in `live/`, what the
//! next open offers, and what Restore, Discard, saving and closing do to it.

mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use common::{project, settle_saves, type_at_end};
use estel_core::SceneDoc;
use estel_io::journal::{CORRUPT, LIVE, PENDING, recovery_dir};
use estel_workspace::writer::{Snapshot, Writer};
use estel_workspace::{MIRROR_EVERY, PageState, WorkspaceSession};
use gpui_kit::{AppContext, Entity, TestAppContext};

const ONE: (&str, &str) = ("a.md", "---\nid: scn_0000000a\ntitle: One\n---\n\nAlpha.\n");
const TWO: (&str, &str) = ("b.md", "---\nid: scn_0000000b\ntitle: Two\n---\n\nBravo.\n");

/// Every file under `.story/recovery`, by its path from there.
fn journal(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    let base = recovery_dir(root);
    let mut stack = vec![base.clone()];
    while let Some(folder) = stack.pop() {
        let Ok(items) = std::fs::read_dir(&folder) else {
            continue;
        };
        for item in items.flatten() {
            let path = item.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let name = path
                    .strip_prefix(&base)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                found.insert(name, std::fs::read(&path).unwrap());
            }
        }
    }
    found
}

fn in_folder(root: &Path, folder: &str) -> BTreeMap<String, Vec<u8>> {
    journal(root)
        .into_iter()
        .filter(|(name, _)| name.starts_with(&format!("{folder}/")))
        .collect()
}

/// Lets the mirror's pause end and the writer finish.
fn settle(session: &Entity<WorkspaceSession>, cx: &mut TestAppContext) {
    cx.executor().advance_clock(MIRROR_EVERY);
    cx.run_until_parked();
    session.read_with(cx, |s, _| s.wait_for_writes());
}

/// Stops the program as a crash would and opens the project again.
fn crash_and_open(
    dir: &Path,
    session: &Entity<WorkspaceSession>,
    cx: &mut TestAppContext,
) -> Entity<WorkspaceSession> {
    session.update(cx, |s, _| s.abandon());
    let (again, _) = WorkspaceSession::open_project(dir).unwrap();
    cx.new(|_| again)
}

fn offered_texts(session: &Entity<WorkspaceSession>, cx: &TestAppContext) -> Vec<String> {
    session.read_with(cx, |s, _| {
        s.recovery()
            .iter()
            .map(|offered| offered.entry.text.clone())
            .collect()
    })
}

#[gpui_kit::test]
async fn typed_text_is_in_the_journal_and_a_crash_offers_it(cx: &mut TestAppContext) {
    let (dir, session) = project(&[ONE, TWO]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    type_at_end(&session, doc, " typed", cx);
    settle(&session, cx);
    assert_eq!(in_folder(dir.path(), LIVE).len(), 1);
    let session = crash_and_open(dir.path(), &session, cx);
    let offered = offered_texts(&session, cx);
    assert_eq!(offered.len(), 1);
    assert!(offered[0].contains("Alpha. typed"), "{}", offered[0]);
    assert!(in_folder(dir.path(), LIVE).is_empty());
    assert_eq!(in_folder(dir.path(), PENDING).len(), 1);
}

#[gpui_kit::test]
async fn mirroring_is_throttled_and_rests(cx: &mut TestAppContext) {
    let (dir, session) = project(&[ONE]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    let live = || {
        in_folder(dir.path(), LIVE)
            .values()
            .next()
            .map(|bytes| String::from_utf8(bytes.clone()).unwrap())
    };
    type_at_end(&session, doc, "1", cx);
    // Typing on every 100 ms never puts the mirror off.
    for key in ["2", "3"] {
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        type_at_end(&session, doc, key, cx);
    }
    cx.executor().advance_clock(Duration::from_millis(60));
    cx.run_until_parked();
    session.read_with(cx, |s, _| s.wait_for_writes());
    let first = live().expect("out 250 ms after the first change");
    assert!(first.contains("Alpha.123"), "{first}");
    // The keys after it go out with the next round, and then all rests.
    settle(&session, cx);
    assert!(session.read_with(cx, |s, _| !s.mirror_waiting()));
    // Moving nothing arms nothing.
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert!(session.read_with(cx, |s, _| !s.mirror_waiting()));
}

#[gpui_kit::test]
async fn a_save_clears_the_live_entry_it_wrote(cx: &mut TestAppContext) {
    let (dir, session) = project(&[ONE, TWO]);
    let ids = session.store().ids().to_vec();
    let session = cx.new(|_| session);
    type_at_end(&session, ids[0], " one", cx);
    type_at_end(&session, ids[1], " two", cx);
    settle(&session, cx);
    assert_eq!(in_folder(dir.path(), LIVE).len(), 2);
    session.update(cx, |s, _| {
        assert!(s.save(ids[0]).is_ok());
        s.wait_for_writes();
    });
    let live = in_folder(dir.path(), LIVE);
    assert_eq!(live.len(), 1, "only the saved scene's entry goes");
    assert!(live.keys().next().unwrap().contains("scn_0000000b"));
}

#[gpui_kit::test]
async fn an_edit_during_a_save_keeps_the_scene_changed_and_its_live_entry(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    estel_io::project::write_plain_project(dir.path(), "Test", &[ONE]).unwrap();
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    session.slow_saves(Some(Duration::from_millis(300)));
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    type_at_end(&session, doc, " first", cx);
    session.update(cx, |s, cx| s.save_dirty_in_background(cx));
    assert!(session.read_with(cx, |s, _| s.save_state().saving_since.is_some()));
    // Typed while the save is on its way.
    type_at_end(&session, doc, " second", cx);
    settle(&session, cx);
    settle_saves(&session, cx);
    let file = std::fs::read_to_string(dir.path().join("manuscript/Chapter/a.md")).unwrap();
    assert!(
        file.contains("Alpha. first") && !file.contains("second"),
        "{file}"
    );
    session.read_with(cx, |s, _| {
        assert!(s.is_dirty(doc), "the newer text is not saved");
        assert!(s.save_state().saving_since.is_none());
        assert!(s.save_state().failed.is_empty());
    });
    let live = in_folder(dir.path(), LIVE);
    let text = String::from_utf8(live.values().next().expect("kept").clone()).unwrap();
    assert!(text.contains("first second"), "{text}");
}

#[gpui_kit::test]
async fn a_second_crash_offers_both_texts(cx: &mut TestAppContext) {
    let (dir, session) = project(&[ONE]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    type_at_end(&session, doc, " once", cx);
    settle(&session, cx);
    let session = crash_and_open(dir.path(), &session, cx);
    let first = in_folder(dir.path(), PENDING);
    assert_eq!(first.len(), 1);
    let doc = session.read_with(cx, |s, _| s.store().ids()[0]);
    type_at_end(&session, doc, " twice", cx);
    settle(&session, cx);
    // The new edits went to `live/` and left the pending entry alone.
    for (name, bytes) in &first {
        assert_eq!(in_folder(dir.path(), PENDING).get(name), Some(bytes));
    }
    let session = crash_and_open(dir.path(), &session, cx);
    let texts = offered_texts(&session, cx);
    assert_eq!(texts.len(), 2);
    assert!(texts.iter().any(|t| t.contains("Alpha. once\n")));
    assert!(texts.iter().any(|t| t.contains("Alpha. twice\n")));
    for (name, bytes) in &first {
        assert_eq!(in_folder(dir.path(), PENDING).get(name), Some(bytes));
    }
}

/// A project with one pending entry for the first scene, opened.
fn with_pending(cx: &mut TestAppContext) -> (tempfile::TempDir, Entity<WorkspaceSession>) {
    let (dir, session) = project(&[ONE, TWO]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    type_at_end(&session, doc, " recovered", cx);
    settle(&session, cx);
    let session = crash_and_open(dir.path(), &session, cx);
    (dir, session)
}

#[gpui_kit::test]
async fn work_save_close_keep_pending_and_corrupt(cx: &mut TestAppContext) {
    let (dir, session) = with_pending(cx);
    let corrupt = recovery_dir(dir.path()).join(CORRUPT);
    std::fs::create_dir_all(&corrupt).unwrap();
    std::fs::write(corrupt.join("old.json"), "cut").unwrap();
    let before = (
        in_folder(dir.path(), PENDING),
        in_folder(dir.path(), CORRUPT),
    );
    let ids = session.read_with(cx, |s, _| s.store().ids().to_vec());
    for doc in &ids {
        type_at_end(&session, *doc, " more", cx);
    }
    settle(&session, cx);
    session.update(cx, |s, _| assert!(s.save_dirty().is_empty()));
    type_at_end(&session, ids[1], " again", cx);
    settle(&session, cx);
    session.update(cx, |s, _| {
        s.save_dirty();
        s.write_workspace(
            &estel_workspace::tabs::Workspace::default(),
            |_| PageState::default(),
            &estel_workspace::shell::ShellState::default(),
        )
        .unwrap();
        s.release();
    });
    assert_eq!(in_folder(dir.path(), PENDING), before.0);
    assert_eq!(in_folder(dir.path(), CORRUPT), before.1);
    assert!(in_folder(dir.path(), LIVE).is_empty());
}

#[gpui_kit::test]
async fn a_clean_close_clears_only_what_it_saved(cx: &mut TestAppContext) {
    let (dir, session) = with_pending(cx);
    let pending = in_folder(dir.path(), PENDING);
    let ids = session.read_with(cx, |s, _| s.store().ids().to_vec());
    type_at_end(&session, ids[1], " typed", cx);
    settle(&session, cx);
    assert_eq!(in_folder(dir.path(), LIVE).len(), 1);
    // A clean close: save, session file, entries of what was saved, lock.
    session.update(cx, |s, _| {
        assert!(s.save_dirty().is_empty());
        s.release();
    });
    assert!(in_folder(dir.path(), LIVE).is_empty());
    assert_eq!(in_folder(dir.path(), PENDING), pending);
    assert!(!dir.path().join(".story/.lock").exists());
    // A close whose save failed keeps the live entry.
    let (again, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let again = cx.new(|_| again);
    type_at_end(&again, ids[1], " kept", cx);
    settle(&again, cx);
    let file = dir.path().join("manuscript/Chapter/b.md");
    read_only(&file, true);
    again.update(cx, |s, _| {
        assert_eq!(s.save_dirty().len(), 1);
        s.release();
    });
    read_only(&file, false);
    let live = in_folder(dir.path(), LIVE);
    assert_eq!(live.len(), 1, "the text that was not saved is kept");
}

#[gpui_kit::test]
async fn text_typed_just_before_the_project_is_let_go_reaches_the_journal(cx: &mut TestAppContext) {
    let (dir, session) = project(&[ONE]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    // Let go before the mirror's pause has ended: nothing is out yet.
    type_at_end(&session, doc, " late", cx);
    assert!(in_folder(dir.path(), LIVE).is_empty());
    session.update(cx, |s, _| s.release());
    let (again, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let again = cx.new(|_| again);
    let offered = offered_texts(&again, cx);
    assert_eq!(offered.len(), 1);
    assert!(offered[0].contains("Alpha. late"), "{}", offered[0]);
}

#[gpui_kit::test]
async fn restore_is_one_step_and_keeps_the_pending_entry_until_the_text_is_safe(
    cx: &mut TestAppContext,
) {
    let (dir, session) = with_pending(cx);
    let doc = session.read_with(cx, |s, _| s.store().ids()[0]);
    let text = |session: &Entity<WorkspaceSession>, cx: &TestAppContext| {
        session.read_with(cx, |s, _| s.body_now(doc).unwrap())
    };
    assert_eq!(text(&session, cx), "Alpha.\n");
    session.update(cx, |s, cx| {
        assert_eq!(s.restore(0, Instant::now(), cx).unwrap(), doc);
    });
    assert_eq!(text(&session, cx), "Alpha. recovered\n");
    assert!(in_folder(dir.path(), PENDING).is_empty());
    let live = in_folder(dir.path(), LIVE);
    assert!(
        String::from_utf8(live.values().next().unwrap().clone())
            .unwrap()
            .contains("Alpha. recovered")
    );
    assert!(session.read_with(cx, |s, _| s.recovery().is_empty()));
    // One undo takes it back.
    session.update(cx, |s, cx| {
        assert!(s.undo(&[doc], None, cx).is_some());
    });
    assert_eq!(text(&session, cx), "Alpha.\n");

    // When the journal cannot take the text, the entry stays.
    let (dir, session) = with_pending(cx);
    let live = recovery_dir(dir.path()).join(LIVE);
    let _ = std::fs::remove_dir(&live);
    std::fs::write(&live, "not a folder").unwrap();
    session.update(cx, |s, cx| {
        assert!(s.restore(0, Instant::now(), cx).is_err())
    });
    assert_eq!(in_folder(dir.path(), PENDING).len(), 1);
}

#[gpui_kit::test]
async fn discard_removes_only_that_entry_and_leaves_the_scene(cx: &mut TestAppContext) {
    let (dir, session) = with_pending(cx);
    let doc = session.read_with(cx, |s, _| s.store().ids()[0]);
    let file = std::fs::read(dir.path().join("manuscript/Chapter/a.md")).unwrap();
    session.update(cx, |s, _| s.discard(0).unwrap());
    assert!(in_folder(dir.path(), PENDING).is_empty());
    session.read_with(cx, |s, _| {
        assert!(!s.is_dirty(doc));
        assert!(s.recovery().is_empty());
    });
    assert_eq!(
        std::fs::read(dir.path().join("manuscript/Chapter/a.md")).unwrap(),
        file
    );
}

#[gpui_kit::test]
async fn an_entry_whose_scene_is_gone_is_restored_into_a_new_scene(cx: &mut TestAppContext) {
    let (dir, session) = with_pending(cx);
    session.update(cx, |s, _| s.release());
    // The scene's file is taken away by hand while Estel is closed.
    std::fs::remove_file(dir.path().join("manuscript/Chapter/a.md")).unwrap();
    let (again, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let session = cx.new(|_| again);
    let entry = session.read_with(cx, |s, _| s.recovery()[0].entry.clone());
    assert!(session.read_with(cx, |s, _| s.doc_of_entry(&entry).is_none()));
    let doc = session
        .update(cx, |s, cx| s.restore(0, Instant::now(), cx))
        .unwrap();
    session.read_with(cx, |s, _| {
        assert_eq!(s.body_now(doc).unwrap(), "Alpha. recovered\n");
        assert_eq!(s.store().get(doc).unwrap().title(), "One");
        assert!(s.recovery().is_empty());
    });
}

#[gpui_kit::test]
async fn a_failed_mirror_logs_once_and_retries(cx: &mut TestAppContext) {
    let (dir, session) = project(&[ONE]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    // The journal's folder cannot be made.
    std::fs::write(recovery_dir(dir.path()), "in the way").unwrap();
    for key in ["1", "2", "3"] {
        type_at_end(&session, doc, key, cx);
        settle(&session, cx);
    }
    assert_eq!(session.read_with(cx, |s, _| s.mirror_failures_logged()), 1);
    // Once the way is clear, the next change gets through.
    std::fs::remove_file(recovery_dir(dir.path())).unwrap();
    type_at_end(&session, doc, "4", cx);
    settle(&session, cx);
    assert_eq!(in_folder(dir.path(), LIVE).len(), 1);
    // A new failure after a success is logged again.
    let live = recovery_dir(dir.path()).join(LIVE);
    std::fs::remove_dir_all(&live).unwrap();
    std::fs::write(&live, "in the way").unwrap();
    type_at_end(&session, doc, "5", cx);
    settle(&session, cx);
    assert_eq!(session.read_with(cx, |s, _| s.mirror_failures_logged()), 2);
}

#[gpui_kit::test]
async fn recovery_folder_is_untouched_when_the_project_does_not_open(cx: &mut TestAppContext) {
    let (dir, session) = project(&[ONE]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    type_at_end(&session, doc, " held", cx);
    settle(&session, cx);
    let before = journal(dir.path());
    assert_eq!(before.len(), 1);
    // Already open: the second opener touches nothing.
    assert!(WorkspaceSession::open_project(dir.path()).is_err());
    assert_eq!(journal(dir.path()), before);
    session.update(cx, |s, _| s.abandon());
    // A damaged reading order: nothing is promoted.
    let manifest = dir.path().join(".story/manifest.yaml");
    let kept = std::fs::read(&manifest).unwrap();
    std::fs::write(&manifest, ": : not yaml [").unwrap();
    assert!(WorkspaceSession::open_project(dir.path()).is_err());
    assert_eq!(journal(dir.path()), before);
    std::fs::write(&manifest, kept).unwrap();
    // A folder that is no project (no manifest) is not read at all.
    std::fs::remove_file(&manifest).unwrap();
    assert!(WorkspaceSession::open_project(dir.path()).is_err());
    assert_eq!(journal(dir.path()), before);
}

#[gpui_kit::test]
async fn opening_and_creating_make_no_recovery_folder(_cx: &mut TestAppContext) {
    let parent = tempfile::tempdir().unwrap();
    let made = estel_io::scaffold::create_project(parent.path(), "Fresh", "Fresh").unwrap();
    let (session, _) = WorkspaceSession::open_project(&made).unwrap();
    assert!(!recovery_dir(&made).exists());
    drop(session);
    let (dir, session) = project(&[ONE]);
    assert!(!recovery_dir(dir.path()).exists());
    drop(session);
}

#[gpui_kit::test]
async fn an_entry_equal_to_its_file_is_removed_without_asking(cx: &mut TestAppContext) {
    let (dir, session) = project(&[ONE]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    type_at_end(&session, doc, " x", cx);
    settle(&session, cx);
    // The file was given the same text by hand before the crash.
    std::fs::write(
        dir.path().join("manuscript/Chapter/a.md"),
        "---\nid: scn_0000000a\ntitle: One\n---\n\nAlpha. x\n",
    )
    .unwrap();
    let session = crash_and_open(dir.path(), &session, cx);
    assert!(offered_texts(&session, cx).is_empty());
    assert!(journal(dir.path()).is_empty());
}

fn read_only(file: &Path, on: bool) {
    #[cfg(windows)]
    {
        let mut permissions = std::fs::metadata(file).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(on);
        std::fs::set_permissions(file, permissions).unwrap();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let folder = file.parent().unwrap();
        let mode = if on { 0o555 } else { 0o755 };
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode)).unwrap();
    }
}

#[gpui_kit::test]
async fn restoring_the_text_the_scene_already_holds_unsaved_keeps_it_safe(cx: &mut TestAppContext) {
    let (dir, session) = with_pending(cx);
    let doc = session.read_with(cx, |s, _| s.store().ids()[0]);
    // The same words typed again, not yet in the journal.
    type_at_end(&session, doc, " recovered", cx);
    session.update(cx, |s, cx| {
        assert_eq!(s.restore(0, Instant::now(), cx).unwrap(), doc);
        s.wait_for_writes();
    });
    let session = crash_and_open(dir.path(), &session, cx);
    let texts = offered_texts(&session, cx);
    assert!(
        texts.iter().any(|t| t.contains("Alpha. recovered\n")),
        "{texts:?}"
    );
}

#[test]
fn a_clear_never_removes_a_newer_live_entry() {
    let (dir, session) = project(&[ONE]);
    let doc = session.store().ids()[0];
    let gate = session.store().gate().clone();
    let snapshot = |revision: u64, text: &str| Snapshot {
        scene: "scn_0000000a".into(),
        path: "manuscript/Chapter/a.md".into(),
        file: dir.path().join("manuscript/Chapter/a.md"),
        revision,
        base_hash: "0".into(),
        doc: SceneDoc::parse(&format!(
            "---\nid: scn_0000000a\ntitle: One\n---\n\n{text}\n"
        ))
        .unwrap(),
        stamp: None,
    };
    // A slow save holds the queue while the jobs behind it line up.
    let writer = Writer::start(dir.path(), gate);
    writer.slow_saves(Some(Duration::from_millis(300)));
    let _answer = writer.save(doc, 1, 1, dir.path().join("other.md"), "x".into());
    writer.mirror(snapshot(1, "first"));
    writer.clear("scn_0000000a".into(), 1);
    // The waiting mirror, ahead of the clear, now writes the newer text.
    writer.mirror(snapshot(2, "second"));
    writer.wait();
    let live = recovery_dir(dir.path())
        .join(LIVE)
        .join("scn_0000000a.json");
    let text = std::fs::read_to_string(&live).expect("the newer live entry is still there");
    assert!(text.contains("second"), "{text}");
}

#[test]
fn a_clear_removes_only_the_revision_it_names_and_the_highest_written_counts() {
    let (dir, session) = project(&[ONE]);
    let gate = session.store().gate().clone();
    let snapshot = |revision: u64, text: &str| Snapshot {
        scene: "scn_0000000a".into(),
        path: "manuscript/Chapter/a.md".into(),
        file: dir.path().join("manuscript/Chapter/a.md"),
        revision,
        base_hash: "0".into(),
        doc: SceneDoc::parse(&format!(
            "---\nid: scn_0000000a\ntitle: One\n---\n\n{text}\n"
        ))
        .unwrap(),
        stamp: None,
    };
    let live = recovery_dir(dir.path())
        .join(LIVE)
        .join("scn_0000000a.json");
    let written = |writer: &Writer| writer.with_report(|r| r.written.get("scn_0000000a").copied());
    let writer = Writer::start(dir.path(), gate);
    writer.mirror(snapshot(3, "three"));
    writer.wait();
    // An older text written late does not lower what the journal holds.
    writer.mirror(snapshot(2, "two"));
    writer.wait();
    assert_eq!(written(&writer), Some(3));
    let text = std::fs::read_to_string(&live).unwrap();
    assert!(text.contains("three"), "{text}");
    // A save of an older revision leaves the entry; one of its own removes it.
    writer.clear("scn_0000000a".into(), 2);
    writer.wait();
    assert!(live.exists(), "an older save keeps the entry");
    writer.mirror(snapshot(4, "four"));
    writer.wait();
    writer.clear("scn_0000000a".into(), 3);
    writer.wait();
    assert!(
        live.exists(),
        "the entry holds a newer revision than was saved"
    );
    writer.clear("scn_0000000a".into(), 4);
    writer.wait();
    assert!(!live.exists(), "the save of its own revision removes it");
    writer.finish();
}

#[gpui_kit::test]
async fn a_restore_the_journal_cannot_take_keeps_the_entry_after_an_earlier_mirror(
    cx: &mut TestAppContext,
) {
    let (dir, session) = with_pending(cx);
    let doc = session.read_with(cx, |s, _| s.store().ids()[0]);
    // One mirror gets through, then the journal takes nothing more.
    type_at_end(&session, doc, " typed", cx);
    settle(&session, cx);
    let live = recovery_dir(dir.path())
        .join(LIVE)
        .join("scn_0000000a.json");
    assert!(live.exists());
    read_only(&live, true);
    let restored = session.update(cx, |s, cx| s.restore(0, Instant::now(), cx));
    read_only(&live, false);
    assert!(
        matches!(restored, Err(estel_workspace::RecoveryError::Kept)),
        "{restored:?}"
    );
    assert_eq!(in_folder(dir.path(), PENDING).len(), 1);
    assert_eq!(session.read_with(cx, |s, _| s.recovery().len()), 1);
}

#[gpui_kit::test]
async fn a_save_whose_writer_has_ended_fails_and_waits_for_nothing(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    estel_io::project::write_plain_project(dir.path(), "Test", &[ONE]).unwrap();
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    session.slow_saves(Some(Duration::from_millis(300)));
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    type_at_end(&session, doc, " first", cx);
    // A save on its way; the writer ends behind it; a save queued after.
    session.update(cx, |s, cx| {
        s.save_dirty_in_background(cx);
        s.halt_writer();
    });
    type_at_end(&session, doc, " second", cx);
    session.update(cx, |s, _| {
        let failed = s.save_dirty();
        assert_eq!(failed.len(), 1, "a save no one answers is a failed save");
        assert!(s.is_dirty(doc));
        assert_eq!(s.save_state().failed, [doc]);
        s.wait_for_writes();
    });
    cx.run_until_parked();
    session.update(cx, |s, _| {
        assert!(s.is_dirty(doc));
        s.release();
    });
    let file = std::fs::read_to_string(dir.path().join("manuscript/Chapter/a.md")).unwrap();
    assert!(!file.contains("second"), "{file}");
}

#[gpui_kit::test]
async fn an_entry_whose_id_is_not_found_goes_into_the_scene_at_its_path(cx: &mut TestAppContext) {
    let (dir, mut session) = project(&[ONE]);
    let doc = session.store().ids()[0];
    session.release();
    let gate = estel_io::gate::WriteGate::new(Some(dir.path()));
    let entry = estel_io::journal::Entry::new(
        "scn_0000ffff",
        "manuscript/Chapter/a.md",
        "---\nid: scn_0000ffff\ntitle: One\n---\n\nAlpha. by path\n".to_owned(),
        "0".repeat(16),
    );
    estel_io::journal::write_live(dir.path(), &gate, &entry).unwrap();
    let (again, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let session = cx.new(|_| again);
    let scenes = session.read_with(cx, |s, _| s.store().ids().len());
    let offered = session.read_with(cx, |s, _| s.recovery()[0].entry.clone());
    let found = session.read_with(cx, |s, _| s.doc_of_entry(&offered));
    assert_eq!(found, Some(doc));
    session.update(cx, |s, cx| {
        assert_eq!(s.restore(0, Instant::now(), cx).unwrap(), doc);
    });
    session.read_with(cx, |s, _| {
        assert_eq!(s.store().ids().len(), scenes, "no scene was made");
        assert_eq!(s.body_now(doc).unwrap(), "Alpha. by path\n");
    });
}
