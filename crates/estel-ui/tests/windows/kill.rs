//! The program stopped at any moment of a quit with two windows open, each
//! on its own project. Each project's gate lets a set number of changes
//! through and then refuses everything, as a program stopped at that
//! moment would; every pair of stops is one run, so no moment depends on
//! timing. After each, both projects open again, no file is half written,
//! and every typed word is in its scene or in the journal.

use std::path::Path;

use estel_io::journal::{CORRUPT, recovery_dir};
use estel_io::recent;
use estel_workspace::{MIRROR_EVERY, WorkspaceSession};
use gpui_kit::{AppContext, Entity, TestAppContext};

use crate::quit::{Way, quit_by, writing};
use crate::{Settings, windows};

/// More changes than the quit of one small project makes: with this many
/// let through, the quit ends.
const STOPS: u32 = 8;

/// What a fresh start finds in `root`: every scene whole, nothing damaged,
/// and the texts it holds or offers.
fn fresh_start(root: &Path, cx: &mut TestAppContext) -> Vec<String> {
    let (session, skipped) = WorkspaceSession::open_project(root).expect("the project opens again");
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
    let corrupt = recovery_dir(root).join(CORRUPT);
    assert!(
        std::fs::read_dir(corrupt).map_or(true, |mut items| items.next().is_none()),
        "nothing was put aside as damaged"
    );
    texts
}

#[gpui_kit::test]
async fn a_quit_stopped_at_any_pair_of_moments_keeps_every_word(cx: &mut TestAppContext) {
    for first in 0..=STOPS {
        for second in 0..=STOPS {
            let case = format!("stops after {first} and {second} changes");
            let settings = Settings::new();
            let all = writing(cx, &settings, 2, &[]).await.unwrap();
            let sessions: Vec<Entity<WorkspaceSession>> = all
                .iter()
                .map(|w| w.win.view.read_with(cx, |main, _| main.session().clone()))
                .collect();
            cx.executor().advance_clock(MIRROR_EVERY);
            cx.run_until_parked();
            for (session, stop) in sessions.iter().zip([first, second]) {
                session.read_with(cx, |s, _| {
                    s.wait_for_writes();
                    s.store().gate().stop_after(stop);
                });
            }
            quit_by(cx, &all[0].win, Way::CtrlQ);
            for session in &sessions {
                session.update(cx, |s, _| {
                    s.wait_for_writes();
                    s.abandon();
                });
            }
            let ended = windows(cx).is_empty();
            for win in windows(cx) {
                cx.update_window(win.handle, |_, window, _| window.remove_window())
                    .unwrap();
            }
            cx.run_until_parked();
            for writing in &all {
                let texts = fresh_start(writing.dir.path(), cx);
                for word in &writing.words {
                    assert!(
                        texts.iter().any(|text| text.contains(word)),
                        "{case}: {word} in {texts:?}"
                    );
                }
            }
            if first == STOPS && second == STOPS {
                assert!(ended, "{case}: the quit ends");
            }
            if first == 0 && second == 0 {
                assert!(!ended, "{case}: the stop cuts the quit short");
            }
        }
    }
}

/// The same quit without a stop lets go of both locks and writes both
/// projects into the list of those opened lately.
#[gpui_kit::test]
async fn a_quit_without_a_stop_lets_go_of_both_and_lists_both(cx: &mut TestAppContext) {
    let settings = Settings::new();
    let all = writing(cx, &settings, 2, &[]).await.unwrap();
    quit_by(cx, &all[0].win, Way::CtrlQ);
    assert!(windows(cx).is_empty(), "the quit ends");
    let list = recent::read(&settings.list_file());
    for (at, writing) in all.iter().enumerate() {
        assert!(
            !writing.dir.path().join(".story/.lock").exists(),
            "the lock is let go of"
        );
        assert!(
            list.iter()
                .any(|entry| entry.title == format!("Story {at}")),
            "the project is in the list"
        );
    }
}
