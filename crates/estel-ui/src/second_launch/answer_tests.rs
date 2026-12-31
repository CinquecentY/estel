//! What a start that hands a folder over is told, at each moment of the
//! running program, and where the folder then ends up.

use super::{Answer, answer_for};

/// Where the folder ends up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ends {
    /// In the window that was asked, or the one holding it.
    Here,
    /// In a new window of the running program.
    NewWindow,
    /// Opened by the start itself: the lock is free or the start meets the
    /// "already open" dialog; never two writers.
    ByTheStart,
    /// Nowhere: the start was told "taken" and ended, and the program
    /// ended before the folder's window opened.
    Nowhere,
}

/// Where the folder ends up for an answer: a start told "taken" ends; told
/// "not taken", or never told because the program ended first, it opens
/// the folder itself.
fn ends(answer: Answer, opening: bool, program_ends_first: bool) -> Ends {
    match answer {
        Answer::NotTaken => Ends::ByTheStart,
        Answer::Taken if opening && program_ends_first => Ends::Nowhere,
        Answer::OnceOpened if program_ends_first => Ends::ByTheStart,
        Answer::OnceOpened | Answer::Taken if opening => Ends::NewWindow,
        Answer::OnceOpened | Answer::Taken => Ends::Here,
    }
}

#[test]
fn a_start_is_told_taken_only_by_a_program_that_still_acts_on_it() {
    use Answer::{NotTaken, OnceOpened, Taken};
    // (moment, a main window is left, the folder opens in a new window,
    // the program ends before that window opens, the answer, where the
    // folder ends up)
    let table = [
        (
            "a project window at rest",
            true,
            true,
            false,
            OnceOpened,
            Ends::NewWindow,
        ),
        (
            "the Launcher at rest",
            true,
            false,
            false,
            Taken,
            Ends::Here,
        ),
        (
            "the folder already open here",
            true,
            false,
            false,
            Taken,
            Ends::Here,
        ),
        (
            "a missing or damaged folder: the notice shows",
            true,
            false,
            false,
            Taken,
            Ends::Here,
        ),
        (
            "no folder named: the last used window comes forward",
            true,
            false,
            false,
            Taken,
            Ends::Here,
        ),
        (
            "the last window's close posted, not yet handled",
            true,
            true,
            true,
            OnceOpened,
            Ends::ByTheStart,
        ),
        (
            "the last window waiting on its prompt",
            true,
            true,
            false,
            OnceOpened,
            Ends::NewWindow,
        ),
        (
            "one of two windows closing",
            true,
            true,
            false,
            OnceOpened,
            Ends::NewWindow,
        ),
        (
            "a quit waiting on a prompt",
            true,
            true,
            false,
            OnceOpened,
            Ends::NewWindow,
        ),
        (
            "a quit without a prompt, already done",
            false,
            false,
            false,
            NotTaken,
            Ends::ByTheStart,
        ),
        (
            "a quit without a prompt, asked after the hand-over",
            true,
            true,
            true,
            OnceOpened,
            Ends::ByTheStart,
        ),
        (
            "after Close Anyway closed the last window",
            false,
            false,
            false,
            NotTaken,
            Ends::ByTheStart,
        ),
        (
            "after the last window is gone",
            false,
            false,
            false,
            NotTaken,
            Ends::ByTheStart,
        ),
    ];
    let mut wrong = Vec::new();
    for (moment, left, opening, ends_first, want, place) in table {
        let got = answer_for(left, opening);
        if got != want {
            wrong.push(format!("{moment}: told {got:?}, not {want:?}"));
        }
        let landed = ends(got, opening, ends_first);
        if landed != place {
            wrong.push(format!(
                "{moment}: the folder ends up {landed:?}, not {place:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
