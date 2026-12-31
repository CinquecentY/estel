//! A failed save tried again by its timer while the quit's prompt waits:
//! once the cause is gone the timed tries land, and each answer of the
//! prompt still does what it says, over two windows.

use estel_workspace::RETRY_EVERY;
use gpui_kit::TestAppContext;

use crate::quit::{Way, asking, click_answer, quit_by, words_kept, writing};
use crate::support::settle_saves;
use crate::{Settings, press, wait, windows};

#[derive(Debug, Clone, Copy)]
enum Answer {
    Retry,
    Cancel,
    CloseAnyway,
}

#[gpui_kit::test]
async fn timed_tries_under_the_quits_prompt_leave_each_answer_as_it_was(cx: &mut TestAppContext) {
    for answer in [Answer::Retry, Answer::Cancel, Answer::CloseAnyway] {
        let case = format!("{answer:?}");
        let settings = Settings::new();
        let Some(mut all) = writing(cx, &settings, 2, &[0, 1]).await else {
            return;
        };
        // Both saves fail in the background first: their timers run.
        for w in &all {
            press(cx, &w.win, "ctrl-s");
            settle_saves(cx, &w.win.view);
        }
        quit_by(cx, &all[0].win, Way::MenuRow);
        assert_eq!(asking(cx, &all), vec![0], "{case}: the front window asks");
        // The cause goes; the timed tries land while the prompt waits.
        for w in &mut all {
            drop(w.refusing.take());
        }
        wait(cx, RETRY_EVERY.as_millis() as u64);
        for w in &all {
            settle_saves(cx, &w.win.view);
        }
        assert_eq!(asking(cx, &all), vec![0], "{case}: the prompt still waits");
        assert_eq!(windows(cx).len(), 2, "{case}: nothing closed by itself");
        let win = all[0].win.clone();
        match answer {
            Answer::Retry => click_answer(cx, &win, "dialog-primary"),
            Answer::Cancel => click_answer(cx, &win, "dialog-cancel"),
            Answer::CloseAnyway => click_answer(cx, &win, "dialog-middle"),
        }
        match answer {
            Answer::Cancel => {
                assert_eq!(windows(cx).len(), 2, "{case}: Cancel keeps both");
                assert_eq!(asking(cx, &all), Vec::<usize>::new(), "{case}");
                quit_by(cx, &all[0].win, Way::MenuRow);
            }
            Answer::Retry | Answer::CloseAnyway => {}
        }
        assert_eq!(
            asking(cx, &all),
            Vec::<usize>::new(),
            "{case}: no prompt is left"
        );
        assert_eq!(windows(cx).len(), 0, "{case}: the quit went on to the end");
        for (at, w) in all.iter().enumerate() {
            words_kept(w, true, &format!("{case}, window {at}"));
        }
    }
}
