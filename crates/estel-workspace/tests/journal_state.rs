//! When crash recovery is off: a journal that cannot be written, one that
//! has stopped, and one more than five seconds behind the text; and saves
//! sent while another save is still on its way.

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::{project, settle_saves, type_at_end};
use estel_io::journal::{LIVE, recovery_dir};
use estel_workspace::{BEHIND_LIMIT, MIRROR_EVERY, WorkspaceSession};
use gpui_kit::{AppContext, Entity, TestAppContext};

const ONE: (&str, &str) = ("a.md", "---\nid: scn_0000000a\ntitle: One\n---\n\nAlpha.\n");
const TWO: (&str, &str) = ("b.md", "---\nid: scn_0000000b\ntitle: Two\n---\n\nBravo.\n");

/// Long enough for the session to look at its journal again.
const CHECK: Duration = Duration::from_millis(500);

fn settle(session: &Entity<WorkspaceSession>, cx: &mut TestAppContext) {
    cx.executor().advance_clock(MIRROR_EVERY);
    cx.run_until_parked();
    session.read_with(cx, |s, _| s.wait_for_writes());
}

/// Lets the session look at its journal again, and the writer finish what
/// that sends.
fn check(session: &Entity<WorkspaceSession>, cx: &mut TestAppContext) {
    cx.executor().advance_clock(CHECK);
    cx.run_until_parked();
    session.read_with(cx, |s, _| s.wait_for_writes());
    cx.executor().advance_clock(CHECK);
    cx.run_until_parked();
}

fn off(session: &Entity<WorkspaceSession>, cx: &TestAppContext) -> bool {
    session.read_with(cx, |s, _| s.recovery_off(Instant::now()))
}

fn holds_unsaved(session: &Entity<WorkspaceSession>, cx: &TestAppContext) -> bool {
    session.read_with(cx, |s, _| s.journal_holds_unsaved())
}

fn live_text(root: &Path) -> Option<String> {
    let folder = recovery_dir(root).join(LIVE);
    let item = std::fs::read_dir(folder).ok()?.flatten().next()?;
    std::fs::read_to_string(item.path()).ok()
}

fn file(root: &Path, name: &str) -> String {
    std::fs::read_to_string(root.join("manuscript/Chapter").join(name)).unwrap()
}

fn slow_project(files: &[(&str, &str)], millis: u64) -> (tempfile::TempDir, WorkspaceSession) {
    let dir = tempfile::tempdir().unwrap();
    estel_io::project::write_plain_project(dir.path(), "Test", files).unwrap();
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    session.slow_saves(Some(Duration::from_millis(millis)));
    (dir, session)
}

#[gpui_kit::test]
async fn a_journal_write_that_fails_once_then_succeeds_turns_recovery_off_then_on(
    cx: &mut TestAppContext,
) {
    let (dir, session) = project(&[ONE]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    assert!(!off(&session, cx), "nothing typed, nothing off");
    // The journal's folder cannot be made.
    std::fs::write(recovery_dir(dir.path()), "in the way").unwrap();
    type_at_end(&session, doc, " lost", cx);
    settle(&session, cx);
    assert!(off(&session, cx));
    assert!(!holds_unsaved(&session, cx));
    check(&session, cx);
    assert!(off(&session, cx), "still off while the way is blocked");
    // Once the way is clear, the next try gets through without a new key.
    std::fs::remove_file(recovery_dir(dir.path())).unwrap();
    check(&session, cx);
    assert!(!off(&session, cx));
    assert!(holds_unsaved(&session, cx));
    assert!(live_text(dir.path()).unwrap().contains("Alpha. lost"));
    session.update(cx, |s, _| s.release());
}

#[gpui_kit::test]
async fn nothing_is_tried_again_once_everything_is_saved(cx: &mut TestAppContext) {
    let (dir, session) = project(&[ONE]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    std::fs::write(recovery_dir(dir.path()), "in the way").unwrap();
    type_at_end(&session, doc, " saved", cx);
    settle(&session, cx);
    assert!(off(&session, cx));
    session.update(cx, |s, _| assert!(s.save_dirty().is_empty()));
    check(&session, cx);
    // With nothing unsaved, nothing is at risk and nothing is tried.
    assert!(!off(&session, cx));
    let logged = session.read_with(cx, |s, _| s.mirror_failures_logged());
    check(&session, cx);
    assert_eq!(
        session.read_with(cx, |s, _| s.mirror_failures_logged()),
        logged
    );
    std::fs::remove_file(recovery_dir(dir.path())).unwrap();
    type_at_end(&session, doc, " again", cx);
    settle(&session, cx);
    check(&session, cx);
    assert!(!off(&session, cx));
    session.update(cx, |s, _| s.release());
}

#[gpui_kit::test]
async fn a_failing_scene_once_saved_no_longer_keeps_recovery_off(cx: &mut TestAppContext) {
    let (dir, session) = project(&[ONE, TWO]);
    let ids = session.store().ids().to_vec();
    let session = cx.new(|_| session);
    std::fs::write(recovery_dir(dir.path()), "in the way").unwrap();
    type_at_end(&session, ids[0], " one", cx);
    settle(&session, cx);
    assert!(off(&session, cx));
    session.update(cx, |s, _| assert!(s.save_dirty().is_empty()));
    assert!(
        !off(&session, cx),
        "the saved scene needs the journal no more"
    );
    std::fs::remove_file(recovery_dir(dir.path())).unwrap();
    type_at_end(&session, ids[1], " two", cx);
    settle(&session, cx);
    check(&session, cx);
    assert!(!off(&session, cx));
    assert!(holds_unsaved(&session, cx));
    session.update(cx, |s, _| s.release());
}

/// Makes the live entry of `scene` read-only, or writable again. Only on
/// Windows, where a read-only file cannot be replaced; `false` elsewhere.
fn live_read_only(root: &Path, scene: &str, on: bool) -> bool {
    #[cfg(windows)]
    {
        let file = recovery_dir(root).join(LIVE).join(format!("{scene}.json"));
        let mut permissions = std::fs::metadata(&file).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(on);
        std::fs::set_permissions(&file, permissions).unwrap();
        true
    }
    #[cfg(not(windows))]
    {
        let _ = (root, scene, on);
        false
    }
}

#[gpui_kit::test]
async fn a_scene_still_failing_keeps_recovery_off_while_another_is_written(
    cx: &mut TestAppContext,
) {
    let (dir, session) = project(&[ONE, TWO]);
    let ids = session.store().ids().to_vec();
    let session = cx.new(|_| session);
    type_at_end(&session, ids[0], " one", cx);
    type_at_end(&session, ids[1], " two", cx);
    settle(&session, cx);
    assert!(!off(&session, cx));
    if !live_read_only(dir.path(), "scn_0000000a", true) {
        return;
    }
    type_at_end(&session, ids[0], " more", cx);
    type_at_end(&session, ids[1], " more", cx);
    settle(&session, cx);
    check(&session, cx);
    assert!(
        off(&session, cx),
        "the first scene's newest text is not kept"
    );
    assert!(!holds_unsaved(&session, cx));
    // Once its entry can be written, the next try brings it in.
    live_read_only(dir.path(), "scn_0000000a", false);
    check(&session, cx);
    assert!(!off(&session, cx));
    assert!(holds_unsaved(&session, cx));
    session.update(cx, |s, _| s.release());
}

#[gpui_kit::test]
async fn a_mirror_after_the_writer_ended_is_logged_and_turns_recovery_off(cx: &mut TestAppContext) {
    let (_dir, session) = project(&[ONE]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    session.update(cx, |s, _| {
        s.halt_writer();
        s.wait_for_writes();
    });
    assert!(off(&session, cx), "the journal has stopped");
    type_at_end(&session, doc, " dropped", cx);
    settle(&session, cx);
    check(&session, cx);
    assert_eq!(session.read_with(cx, |s, _| s.mirror_failures_logged()), 1);
    assert!(off(&session, cx));
    assert!(!holds_unsaved(&session, cx));
}

#[gpui_kit::test]
async fn once_the_journal_has_stopped_nothing_wakes_to_try_it_again(cx: &mut TestAppContext) {
    let (_dir, session) = project(&[ONE]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    session.update(cx, |s, _| {
        s.halt_writer();
        s.wait_for_writes();
    });
    type_at_end(&session, doc, " lost", cx);
    settle(&session, cx);
    check(&session, cx);
    assert!(off(&session, cx), "the stopped journal stays shown as off");
    assert!(
        !session.read_with(cx, |s, _| s.journal_watched()),
        "nothing can be written, so nothing wakes to try"
    );
    type_at_end(&session, doc, " more", cx);
    assert!(!session.read_with(cx, |s, _| s.journal_watched()));
    assert!(off(&session, cx));
}

#[gpui_kit::test]
async fn a_hanging_journal_write_is_off_just_past_five_seconds_and_on_once_through(
    cx: &mut TestAppContext,
) {
    let (dir, session) = project(&[ONE]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    session.read_with(cx, |s, _| s.hold_journal(true));
    // Time before the edit, as a loaded machine puts there, changes
    // nothing: the limits count from the edit's own instant.
    std::thread::sleep(Duration::from_millis(5));
    let typed = type_at_end(&session, doc, " held", cx);
    cx.executor().advance_clock(MIRROR_EVERY);
    cx.run_until_parked();
    session.read_with(cx, |s, _| {
        assert!(!s.journal_holds_unsaved());
        assert!(
            !s.recovery_off(typed + BEHIND_LIMIT),
            "exactly five seconds"
        );
        let just_over = typed + BEHIND_LIMIT + Duration::from_millis(1);
        assert!(s.recovery_off(just_over), "just over five seconds");
    });
    session.read_with(cx, |s, _| {
        s.hold_journal(false);
        s.wait_for_writes();
    });
    check(&session, cx);
    session.read_with(cx, |s, _| {
        assert!(!s.recovery_off(Instant::now() + Duration::from_secs(3600)));
        assert!(s.journal_holds_unsaved());
    });
    assert!(live_text(dir.path()).unwrap().contains("Alpha. held"));
    session.update(cx, |s, _| s.release());
}

#[gpui_kit::test]
async fn a_journal_behind_a_hanging_save_is_off_just_past_five_seconds(cx: &mut TestAppContext) {
    let (dir, session) = project(&[ONE]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    session.read_with(cx, |s, _| s.hold_saves(true));
    // Time before the edit, as a loaded machine puts there, changes
    // nothing: the limits count from the edit's own instant.
    std::thread::sleep(Duration::from_millis(5));
    let typed = type_at_end(&session, doc, " first", cx);
    // The save hangs; the mirror of the text waits behind it.
    session.update(cx, |s, cx| s.save_dirty_in_background(cx));
    cx.executor().advance_clock(MIRROR_EVERY);
    cx.run_until_parked();
    session.read_with(cx, |s, _| {
        assert!(!s.journal_holds_unsaved());
        assert!(
            !s.recovery_off(typed + BEHIND_LIMIT),
            "exactly five seconds"
        );
        let just_over = typed + BEHIND_LIMIT + Duration::from_millis(1);
        assert!(s.recovery_off(just_over), "just over five seconds");
    });
    // Typing on while it hangs does not hide how old the oldest change is.
    type_at_end(&session, doc, " second", cx);
    cx.executor().advance_clock(MIRROR_EVERY);
    cx.run_until_parked();
    session.read_with(cx, |s, _| {
        assert!(s.recovery_off(typed + BEHIND_LIMIT + Duration::from_millis(1)));
    });
    // Once the write ends the journal catches up and recovery is on.
    session.read_with(cx, |s, _| {
        s.hold_saves(false);
        s.wait_for_writes();
    });
    check(&session, cx);
    session.read_with(cx, |s, _| {
        assert!(!s.recovery_off(Instant::now() + Duration::from_secs(3600)));
        assert!(s.journal_holds_unsaved());
        assert!(s.is_dirty(doc), "the newer text is not saved yet");
    });
    let saved = file(dir.path(), "a.md");
    assert!(saved.contains("Alpha. first") && !saved.contains("second"));
    assert!(live_text(dir.path()).unwrap().contains("first second"));
    session.update(cx, |s, _| s.release());
}

#[gpui_kit::test]
async fn the_journal_holds_unsaved_text_only_when_it_holds_every_scene(cx: &mut TestAppContext) {
    let (dir, session) = project(&[ONE, TWO]);
    let ids = session.store().ids().to_vec();
    let session = cx.new(|_| session);
    assert!(holds_unsaved(&session, cx), "nothing unsaved");
    type_at_end(&session, ids[0], " one", cx);
    assert!(!holds_unsaved(&session, cx), "not mirrored yet");
    settle(&session, cx);
    assert!(holds_unsaved(&session, cx));
    type_at_end(&session, ids[1], " two", cx);
    assert!(
        !holds_unsaved(&session, cx),
        "the second scene is not in it"
    );
    settle(&session, cx);
    assert!(holds_unsaved(&session, cx));
    // The live folder can no longer be written: newer text is not in it.
    let live = recovery_dir(dir.path()).join(LIVE);
    std::fs::remove_dir_all(&live).unwrap();
    std::fs::write(&live, "in the way").unwrap();
    type_at_end(&session, ids[1], " three", cx);
    settle(&session, cx);
    assert!(!holds_unsaved(&session, cx));
    // Saved, it needs the journal no more.
    session.update(cx, |s, _| assert!(s.save_dirty().is_empty()));
    assert!(holds_unsaved(&session, cx));
}

#[gpui_kit::test]
async fn a_journal_that_stopped_after_taking_the_text_holds_it_no_more(cx: &mut TestAppContext) {
    let (_dir, session) = project(&[ONE]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    type_at_end(&session, doc, " kept", cx);
    settle(&session, cx);
    assert!(holds_unsaved(&session, cx), "the text was written");
    session.update(cx, |s, _| {
        s.halt_writer();
        s.wait_for_writes();
    });
    // What it wrote is still on disk, but it takes no newer text now.
    assert!(!holds_unsaved(&session, cx));
}

#[gpui_kit::test]
async fn a_second_save_during_a_slow_write_of_the_same_text_is_not_sent(cx: &mut TestAppContext) {
    let (dir, session) = project(&[ONE]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    session.read_with(cx, |s, _| s.hold_saves(true));
    type_at_end(&session, doc, " once", cx);
    let before = std::fs::metadata(dir.path().join("manuscript/Chapter/a.md"))
        .unwrap()
        .modified()
        .unwrap();
    session.update(cx, |s, cx| {
        s.save_dirty_in_background(cx);
        s.save_dirty_in_background(cx);
        assert!(s.save_state().saving_since.is_some());
    });
    session.read_with(cx, |s, _| s.hold_saves(false));
    settle_saves(&session, cx);
    session.read_with(cx, |s, _| {
        assert!(!s.is_dirty(doc));
        assert!(s.save_state().saving_since.is_none());
        assert!(s.save_state().failed.is_empty());
    });
    assert!(file(dir.path(), "a.md").contains("Alpha. once"));
    assert!(
        std::fs::metadata(dir.path().join("manuscript/Chapter/a.md"))
            .unwrap()
            .modified()
            .unwrap()
            >= before
    );
    session.update(cx, |s, _| s.release());
}

#[gpui_kit::test]
async fn a_save_due_while_a_slow_save_runs_writes_the_newer_text_after_it(cx: &mut TestAppContext) {
    let (dir, session) = project(&[ONE]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    session.read_with(cx, |s, _| s.hold_saves(true));
    type_at_end(&session, doc, " older", cx);
    session.update(cx, |s, cx| s.save_dirty_in_background(cx));
    type_at_end(&session, doc, " newer", cx);
    // The pause after the newer key ends while the first save still runs.
    session.update(cx, |s, cx| s.save_dirty_in_background(cx));
    session.read_with(cx, |s, _| s.hold_saves(false));
    settle_saves(&session, cx);
    assert!(file(dir.path(), "a.md").contains("Alpha. older newer"));
    session.read_with(cx, |s, _| {
        assert!(!s.is_dirty(doc));
        assert!(s.save_state().failed.is_empty());
    });
    check(&session, cx);
    assert!(
        live_text(dir.path()).is_none(),
        "the saved text needs no entry"
    );
    session.update(cx, |s, _| s.release());
}

#[gpui_kit::test]
async fn a_close_during_a_running_save_writes_the_newest_text_last(cx: &mut TestAppContext) {
    let (dir, session) = slow_project(&[ONE], 200);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    type_at_end(&session, doc, " older", cx);
    session.update(cx, |s, cx| s.save_dirty_in_background(cx));
    type_at_end(&session, doc, " newest", cx);
    // The close saves and waits, behind the save that is on its way.
    session.update(cx, |s, _| assert!(s.save_dirty().is_empty()));
    assert!(file(dir.path(), "a.md").contains("Alpha. older newest"));
    // The late answer to the older save changes nothing.
    settle_saves(&session, cx);
    session.update(cx, |s, _| {
        assert!(!s.is_dirty(doc));
        assert!(s.save_state().failed.is_empty());
        assert!(s.save_state().saving_since.is_none());
        s.release();
    });
    assert!(file(dir.path(), "a.md").contains("Alpha. older newest"));
    let (again, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    assert!(again.recovery().is_empty(), "nothing is left to recover");
}

/// A test that fails while a journal write is held must still end: the
/// writer's stop lets go of the hold before it waits for its thread.
#[test]
fn a_failure_while_a_journal_write_is_held_still_ends() {
    use estel_workspace::writer::{Snapshot, Writer};
    let (ended, ends) = std::sync::mpsc::channel();
    // A hang fails here with a message, and the thread is left behind.
    std::thread::spawn(move || {
        let (dir, _session) = project(&[ONE]);
        let root = dir.path().to_path_buf();
        let writer = Writer::start(&root, estel_io::gate::WriteGate::new(Some(&root)));
        writer.hold_journal(true);
        writer.mirror(Snapshot {
            scene: "scn_0000000a".into(),
            path: "manuscript/Chapter/a.md".into(),
            file: root.join("manuscript/Chapter/a.md"),
            revision: 1,
            base_hash: String::new(),
            doc: estel_core::SceneDoc::parse(ONE.1).unwrap(),
            stamp: None,
        });
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let _writer = writer;
            panic!("on purpose, while the write is held");
        }));
        let _ = ended.send(failed.is_err());
    });
    let failed = ends
        .recv_timeout(std::time::Duration::from_secs(20))
        .expect("the writer's stop let go of the held write within 20 seconds");
    assert!(failed);
}
