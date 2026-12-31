//! A save that failed is tried again by itself every few seconds until it
//! lands: only the scenes that failed, never two saves of one scene at once,
//! and a failure that goes on is one failure.

mod common;

use std::path::Path;

use common::{chapter, project, settle_saves, type_at_end};
use estel_workspace::{RETRY_EVERY, WorkspaceSession};
use gpui_kit::{AppContext, Entity, TestAppContext};

const ONE: (&str, &str) = ("a.md", "---\nid: scn_0000000a\ntitle: One\n---\n\nAlpha.\n");
const TWO: (&str, &str) = ("b.md", "---\nid: scn_0000000b\ntitle: Two\n---\n\nBravo.\n");

/// Makes `file` refuse to be replaced, or lets it be replaced again: the
/// file itself read-only on Windows, its folder elsewhere.
fn refuse(file: &Path, on: bool) {
    #[cfg(windows)]
    {
        let mut permissions = std::fs::metadata(file).unwrap().permissions();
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

fn text(root: &Path, name: &str) -> String {
    std::fs::read_to_string(chapter(root).join(name)).unwrap()
}

fn failed(session: &Entity<WorkspaceSession>, cx: &TestAppContext) -> usize {
    session.read_with(cx, |s, _| s.save_state().failed.len())
}

fn failures(session: &Entity<WorkspaceSession>, cx: &TestAppContext) -> u64 {
    session.read_with(cx, |s, _| s.save_state().failures)
}

fn wait(session: &Entity<WorkspaceSession>, cx: &mut TestAppContext, by: std::time::Duration) {
    cx.executor().advance_clock(by);
    cx.run_until_parked();
    settle_saves(session, cx);
}

#[gpui_kit::test]
async fn a_failed_save_lands_by_itself_once_the_file_can_be_written(cx: &mut TestAppContext) {
    let (dir, session) = project(&[ONE]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    let file = chapter(dir.path()).join("a.md");
    refuse(&file, true);
    type_at_end(&session, doc, " one", cx);
    session.update(cx, |s, cx| s.save_dirty_in_background(cx));
    settle_saves(&session, cx);
    assert_eq!(failed(&session, cx), 1);
    assert_eq!(failures(&session, cx), 1);
    // Still refused: the timed tries fail as one failure.
    wait(&session, cx, RETRY_EVERY);
    wait(&session, cx, RETRY_EVERY);
    assert_eq!(failed(&session, cx), 1);
    assert_eq!(
        failures(&session, cx),
        1,
        "one failure, however often tried"
    );
    refuse(&file, false);
    // Not before the interval.
    wait(&session, cx, RETRY_EVERY / 2);
    assert_eq!(failed(&session, cx), 1, "no try before the interval");
    wait(&session, cx, RETRY_EVERY / 2);
    assert_eq!(failed(&session, cx), 0, "the timed try landed");
    assert!(text(dir.path(), "a.md").contains("Alpha. one"));
    assert!(!session.read_with(cx, |s, _| s.is_dirty(doc)));
    // A failure after that is a new one.
    refuse(&file, true);
    type_at_end(&session, doc, " two", cx);
    session.update(cx, |s, cx| s.save_dirty_in_background(cx));
    settle_saves(&session, cx);
    assert_eq!(failures(&session, cx), 2);
    refuse(&file, false);
    session.update(cx, |s, _| s.release());
}

#[gpui_kit::test]
async fn a_timed_try_saves_no_scene_whose_save_did_not_fail(cx: &mut TestAppContext) {
    let (dir, session) = project(&[ONE, TWO]);
    let ids = session.store().ids().to_vec();
    let session = cx.new(|_| session);
    let file = chapter(dir.path()).join("a.md");
    refuse(&file, true);
    type_at_end(&session, ids[0], " one", cx);
    session.update(cx, |s, cx| s.save_dirty_in_background(cx));
    settle_saves(&session, cx);
    refuse(&file, false);
    // The second scene changes after: its own pause decides its save.
    type_at_end(&session, ids[1], " two", cx);
    wait(&session, cx, RETRY_EVERY);
    assert!(text(dir.path(), "a.md").contains("Alpha. one"));
    assert_eq!(text(dir.path(), "b.md"), TWO.1, "the other scene waits");
    assert!(session.read_with(cx, |s, _| s.is_dirty(ids[1])));
    session.update(cx, |s, _| s.release());
}

#[gpui_kit::test]
async fn no_timed_try_runs_once_the_project_is_let_go(cx: &mut TestAppContext) {
    let (dir, session) = project(&[ONE]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    let file = chapter(dir.path()).join("a.md");
    refuse(&file, true);
    type_at_end(&session, doc, " one", cx);
    session.update(cx, |s, cx| s.save_dirty_in_background(cx));
    settle_saves(&session, cx);
    session.update(cx, |s, _| s.release());
    refuse(&file, false);
    wait(&session, cx, RETRY_EVERY * 2);
    assert_eq!(
        text(dir.path(), "a.md"),
        ONE.1,
        "nothing written after the close"
    );
}

/// Refuses the file, changes the scene and saves it: one failed save.
fn fail_once(
    session: &Entity<WorkspaceSession>,
    file: &Path,
    words: &str,
    cx: &mut TestAppContext,
) {
    let doc = session.read_with(cx, |s, _| s.store().ids()[0]);
    refuse(file, true);
    type_at_end(session, doc, words, cx);
    session.update(cx, |s, cx| s.save_dirty_in_background(cx));
    settle_saves(session, cx);
}

#[gpui_kit::test]
async fn the_timer_ends_once_nothing_waits_and_starts_again_with_the_next_failure(
    cx: &mut TestAppContext,
) {
    let (dir, session) = project(&[ONE]);
    let session = cx.new(|_| session);
    let file = chapter(dir.path()).join("a.md");
    fail_once(&session, &file, " one", cx);
    refuse(&file, false);
    wait(&session, cx, RETRY_EVERY);
    assert_eq!(failed(&session, cx), 0, "the first timed try landed");
    // The next beat finds nothing waiting and ends the timer.
    wait(&session, cx, RETRY_EVERY + RETRY_EVERY / 2);
    fail_once(&session, &file, " two", cx);
    refuse(&file, false);
    // An old timer would try on its own beat, half an interval from now.
    wait(&session, cx, RETRY_EVERY * 3 / 5);
    assert_eq!(failed(&session, cx), 1, "no try on the old beat");
    wait(&session, cx, RETRY_EVERY * 2 / 5);
    assert_eq!(failed(&session, cx), 0, "a new timer tried it");
    assert!(text(dir.path(), "a.md").contains("Alpha. one two"));
    session.update(cx, |s, _| s.release());
}

#[gpui_kit::test]
async fn two_failures_while_the_timer_runs_get_one_try_each_interval(cx: &mut TestAppContext) {
    let (dir, session) = project(&[ONE]);
    let session = cx.new(|_| session);
    let file = chapter(dir.path()).join("a.md");
    fail_once(&session, &file, " one", cx);
    wait(&session, cx, RETRY_EVERY / 2);
    // Fails again half an interval later: a second timer would beat there.
    fail_once(&session, &file, " two", cx);
    wait(&session, cx, RETRY_EVERY * 3 / 5);
    refuse(&file, false);
    wait(&session, cx, RETRY_EVERY * 3 / 5);
    assert_eq!(
        failed(&session, cx),
        1,
        "no second beat between the first's"
    );
    wait(&session, cx, RETRY_EVERY * 3 / 10);
    assert_eq!(failed(&session, cx), 0, "the one timer's beat landed it");
    session.update(cx, |s, _| s.release());
}
