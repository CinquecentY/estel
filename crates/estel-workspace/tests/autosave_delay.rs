//! The pause before an autosave, as the writer sets it: from one second to
//! thirty. The pause never weakens the journal, and closing and `Ctrl+S`
//! never wait for it.

mod common;

use std::time::{Duration, Instant};

use common::{chapter, project, type_at_end};
use estel_workspace::{Autosave, WorkspaceSession};
use gpui_kit::{AppContext, Entity, TestAppContext};

const SCENE: &str = "---\nid: x\n---\n\nA.\n";

struct Setup {
    dir: tempfile::TempDir,
    session: Entity<WorkspaceSession>,
    autosave: Entity<Autosave>,
    doc: estel_workspace::DocId,
}

fn setup(cx: &mut TestAppContext) -> Setup {
    let (dir, session) = project(&[("a.md", SCENE)]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    let autosave = cx.new(|cx| Autosave::new(session.clone(), |_| false, cx));
    Setup {
        dir,
        session,
        autosave,
        doc,
    }
}

impl Setup {
    fn read(&self) -> String {
        std::fs::read_to_string(chapter(self.dir.path()).join("a.md")).unwrap()
    }

    fn step(&self, cx: &mut TestAppContext, millis: u64) {
        cx.executor().advance_clock(Duration::from_millis(millis));
        cx.run_until_parked();
        self.session.read_with(cx, |s, _| s.wait_for_writes());
    }

    fn set_delay(&self, cx: &mut TestAppContext, seconds: u64) {
        self.autosave.update(cx, |autosave, cx| {
            autosave.set_delay(Duration::from_secs(seconds), cx)
        });
    }
}

#[gpui_kit::test]
async fn the_file_holds_the_text_once_the_chosen_pause_ends_at_every_limit(
    cx: &mut TestAppContext,
) {
    for seconds in [1_u64, 5, 30] {
        let s = setup(cx);
        s.set_delay(cx, seconds);
        type_at_end(&s.session, s.doc, "1", cx);
        s.step(cx, seconds * 1000 - 100);
        assert_eq!(s.read(), SCENE, "{seconds} s: not before the pause ends");
        s.step(cx, 600);
        assert_eq!(s.read(), "---\nid: x\n---\n\nA.1\n", "{seconds} s");
        s.session.update(cx, |session, _| session.release());
    }
}

#[gpui_kit::test]
async fn a_new_pause_counts_from_the_next_change_and_restarts_a_running_one(
    cx: &mut TestAppContext,
) {
    let s = setup(cx);
    s.set_delay(cx, 10);
    type_at_end(&s.session, s.doc, "1", cx);
    s.step(cx, 4000);
    // The pause in progress starts again with the new length.
    s.set_delay(cx, 3);
    assert!(s.autosave.read_with(cx, |a, _| a.is_pending()));
    s.step(cx, 2500);
    assert_eq!(s.read(), SCENE, "the restarted pause has not ended");
    s.step(cx, 700);
    assert_eq!(s.read(), "---\nid: x\n---\n\nA.1\n");
    // With nothing waiting, a new length starts nothing.
    s.set_delay(cx, 1);
    assert!(!s.autosave.read_with(cx, |a, _| a.is_pending()));
    type_at_end(&s.session, s.doc, "2", cx);
    s.step(cx, 1200);
    assert_eq!(s.read(), "---\nid: x\n---\n\nA.12\n");
    s.session.update(cx, |session, _| session.release());
}

/// Any change of a setting tells the pause again; the same length leaves a
/// running pause as it is, so the save still comes at typed + pause.
#[gpui_kit::test]
async fn the_same_pause_told_again_leaves_a_running_one_as_it_is(cx: &mut TestAppContext) {
    let s = setup(cx);
    s.set_delay(cx, 5);
    type_at_end(&s.session, s.doc, "1", cx);
    s.step(cx, 3000);
    s.set_delay(cx, 5);
    s.step(cx, 1800);
    assert_eq!(s.read(), SCENE, "not before the pause ends");
    s.step(cx, 500);
    assert_eq!(s.read(), "---\nid: x\n---\n\nA.1\n", "at typed + pause");
    s.session.update(cx, |session, _| session.release());
}

#[gpui_kit::test]
async fn a_thirty_second_pause_never_turns_crash_recovery_off(cx: &mut TestAppContext) {
    let s = setup(cx);
    s.set_delay(cx, 30);
    for n in 0..25 {
        type_at_end(&s.session, s.doc, "w", cx);
        s.step(cx, 1000);
        let off = s
            .session
            .read_with(cx, |session, _| session.recovery_off(Instant::now()));
        assert!(!off, "second {n}");
        assert!(
            s.session
                .read_with(cx, |session, _| session.journal_holds_unsaved())
        );
    }
    // Long after the last change, the journal still holds the text, and
    // nothing is off even seconds later.
    let off = s.session.read_with(cx, |session, _| {
        session.recovery_off(Instant::now() + Duration::from_secs(20))
    });
    assert!(!off);
    s.session.update(cx, |session, _| session.release());
}

#[gpui_kit::test]
async fn closing_and_saving_at_once_never_wait_for_the_pause(cx: &mut TestAppContext) {
    let s = setup(cx);
    s.set_delay(cx, 30);
    type_at_end(&s.session, s.doc, "1", cx);
    // `Ctrl+S`: written at once, the pause long from over.
    s.session
        .update(cx, |session, cx| session.save_dirty_in_background(cx));
    s.step(cx, 100);
    assert_eq!(s.read(), "---\nid: x\n---\n\nA.1\n");
    // Closing writes what changed since, without the pause.
    type_at_end(&s.session, s.doc, "2", cx);
    let failed = s.session.update(cx, |session, _| session.save_dirty());
    assert!(failed.is_empty());
    s.session.update(cx, |session, _| session.release());
    assert_eq!(s.read(), "---\nid: x\n---\n\nA.12\n");
}
