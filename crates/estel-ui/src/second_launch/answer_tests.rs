//! What a start that hands a folder over is told, at each moment of the
//! running program.

use super::{Answer, answer_for};

#[test]
fn a_start_is_told_taken_only_by_a_program_that_still_acts_on_it() {
    use Answer::{NotTaken, OnceOpened, Taken};
    // (moment, a main window is left, the folder opens in a new window,
    // the answer)
    let table = [
        ("a project window at rest", true, true, OnceOpened),
        ("the Launcher at rest", true, false, Taken),
        ("the folder already open here", true, false, Taken),
        (
            "a missing or damaged folder: the notice shows",
            true,
            false,
            Taken,
        ),
        (
            "no folder named: the last used window comes forward",
            true,
            false,
            Taken,
        ),
        (
            "the last window's close posted, not yet handled",
            true,
            true,
            OnceOpened,
        ),
        (
            "the last window waiting on its prompt",
            true,
            true,
            OnceOpened,
        ),
        ("one of two windows closing", true, true, OnceOpened),
        ("a quit waiting on a prompt", true, true, OnceOpened),
        (
            "a quit without a prompt, already done",
            false,
            false,
            NotTaken,
        ),
        (
            "a quit without a prompt, asked after the hand-over",
            true,
            true,
            OnceOpened,
        ),
        (
            "after Close Anyway closed the last window",
            false,
            false,
            NotTaken,
        ),
        ("after the last window is gone", false, false, NotTaken),
    ];
    let wrong: Vec<String> = table
        .iter()
        .filter(|(_, left, opening, want)| answer_for(*left, *opening) != *want)
        .map(|(moment, left, opening, want)| {
            let got = answer_for(*left, *opening);
            format!("{moment}: told {got:?}, not {want:?}")
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
