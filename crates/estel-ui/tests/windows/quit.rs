//! Quitting with several windows open. Every window saves first, from the
//! front to the back; the first window whose scenes cannot be saved comes
//! forward with its prompt, and the quit waits for it. Retry Save that
//! works and Close Anyway go on with the quit; Cancel stops it and nothing
//! closes. Close Anyway covers the text unsaved at that moment only: text
//! typed later is saved or asked about again. The program ends only when
//! the last window has closed, every word in its scene or in the journal.

use std::path::PathBuf;

use estel_ui::theme::ThemeName;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, TestAppContext};

use crate::support::{Restore, refuse_writes};
use crate::{Settings, Win, close, open, project_titled, session, type_text, wait, windows};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Fails {
    None,
    Front,
    Back,
    Both,
}

/// The answer every prompt of the quit gets.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Answer {
    Cancel,
    RetryWorks,
    RetryFailsThenCloseAnyway,
    CloseAnyway,
}

/// Typing done once, while the first prompt waits.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Typing {
    No,
    /// In a window Close Anyway let go of already.
    InMarked,
    /// In a window other than the asking one and not let go of.
    InAnother,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Way {
    MenuRow,
    CtrlQ,
    Palette,
}

const WORDS: [&str; 3] = ["Alder", "Birch", "Cedar"];
const LATER: &str = "Later";

pub(crate) struct Writing {
    pub(crate) dir: tempfile::TempDir,
    pub(crate) win: Win,
    refusing: Option<Restore>,
    /// The words typed in the window.
    pub(crate) words: Vec<&'static str>,
}

impl Writing {
    /// The project in `dir`, open in `win`, with `words` typed in it.
    pub(crate) fn of(dir: tempfile::TempDir, win: Win, words: Vec<&'static str>) -> Self {
        Self {
            dir,
            win,
            refusing: None,
            words,
        }
    }

    pub(crate) fn scene(&self) -> PathBuf {
        self.dir.path().join("manuscript/Chapter/a.md")
    }
}

/// `count` windows on a project each, a word typed in each, the scenes of
/// `failing` refused; window 0 is in front. None where the system cannot
/// refuse a write.
pub(crate) async fn writing(
    cx: &mut TestAppContext,
    settings: &Settings,
    count: usize,
    failing: &[usize],
) -> Option<Vec<Writing>> {
    let mut all = Vec::new();
    for (at, word) in WORDS.iter().enumerate().take(count) {
        let dir = project_titled(&format!("Story {at}"), "Base.");
        let win = open(cx, session(dir.path()), settings, ThemeName::SlateDark).await;
        type_text(cx, &win, &format!("{word} "));
        all.push(Writing {
            dir,
            win,
            refusing: None,
            words: vec![word],
        });
    }
    for at in failing {
        let scene = all[*at].scene();
        all[*at].refusing = Some(refuse_writes(&scene)?);
    }
    cx.update_window(all[0].win.handle, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    Some(all)
}

/// Asks the window `win` to quit by `way`.
pub(crate) fn quit_by(cx: &mut TestAppContext, win: &Win, way: Way) {
    match way {
        // The windows may be gone after the last step: nothing is drawn
        // after it.
        Way::MenuRow => {
            crate::support::click(cx, win, "title-estel-menu");
            last_step(cx, win, |window, cx| window.click(("menu-row", 5usize), cx));
        }
        Way::CtrlQ => last_step(cx, win, |window, cx| window.press("ctrl-q", cx)),
        Way::Palette => {
            crate::support::press(cx, win, "ctrl-shift-p");
            crate::type_text(cx, win, "Quit Estel");
            last_step(cx, win, |window, cx| window.press("enter", cx));
        }
    }
    wait(cx, 10);
}

/// The windows showing the save prompt, by their place in `all`.
fn asking(cx: &mut TestAppContext, all: &[Writing]) -> Vec<usize> {
    let open = windows(cx);
    for win in &open {
        crate::draw(cx, win);
    }
    all.iter()
        .enumerate()
        .filter(|(_, w)| open.iter().any(|o| o.handle == w.win.handle))
        .filter(|(_, w)| {
            w.win
                .view
                .read_with(cx, |main, _| main.save_prompt.is_some())
        })
        .map(|(at, _)| at)
        .collect()
}

fn click_answer(cx: &mut TestAppContext, win: &Win, id: &'static str) {
    last_step(cx, win, |window, cx| window.click(id, cx));
    wait(cx, 10);
}

fn bring_forward(cx: &mut TestAppContext, win: &Win) {
    cx.update_window(win.handle, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
}

/// A step after which the window may be gone.
fn last_step(
    cx: &mut TestAppContext,
    win: &Win,
    step: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App),
) {
    cx.update_window(win.handle, |_, window, cx| {
        window.render_frame(cx);
        step(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

/// Where the quit must ask next, as the rules say: the first window from
/// the front whose scenes fail and whose text is not let go of.
fn next_asking(failing: &[bool], let_go: &[bool]) -> Option<usize> {
    (0..failing.len()).find(|at| failing[*at] && !let_go[*at])
}

/// Every word of `w` is in its scene, or in the journal when its scene
/// could not be written; and the lock is gone.
pub(crate) fn words_kept(w: &Writing, in_scene: bool, case: &str) {
    let scene = std::fs::read_to_string(w.scene()).unwrap();
    let (again, _) = estel_workspace::WorkspaceSession::open_project(w.dir.path())
        .unwrap_or_else(|error| panic!("{case}: the project opens again: {error:?}"));
    let journal: Vec<String> = again
        .recovery()
        .iter()
        .map(|offered| offered.entry.text.clone())
        .collect();
    for word in &w.words {
        if in_scene {
            assert!(
                scene.contains(word),
                "{case}: {word} is in its scene:\n{scene}"
            );
        } else {
            assert!(
                journal.iter().any(|text| text.contains(word)),
                "{case}: {word} is in the journal: {journal:?}"
            );
        }
    }
}

#[gpui_kit::test]
async fn a_quit_saves_every_window_and_asks_where_it_cannot(cx: &mut TestAppContext) {
    for count in 1..=3 {
        for fails in [Fails::None, Fails::Front, Fails::Back, Fails::Both] {
            if count == 1 && matches!(fails, Fails::Back | Fails::Both) {
                continue;
            }
            for answer in [
                Answer::Cancel,
                Answer::RetryWorks,
                Answer::RetryFailsThenCloseAnyway,
                Answer::CloseAnyway,
            ] {
                for typing in [Typing::No, Typing::InMarked, Typing::InAnother] {
                    let case =
                        format!("{count} windows, {fails:?} fail, {answer:?}, typing {typing:?}");
                    run_one(cx, count, fails, answer, typing, &case).await;
                }
            }
        }
    }
}

async fn run_one(
    cx: &mut TestAppContext,
    count: usize,
    fails: Fails,
    answer: Answer,
    typing: Typing,
    case: &str,
) {
    let back = count - 1;
    let failing_at: Vec<usize> = match fails {
        Fails::None => vec![],
        Fails::Front => vec![0],
        Fails::Back => vec![back],
        Fails::Both => vec![0, back],
    };
    let settings = Settings::new();
    let Some(mut all) = writing(cx, &settings, count, &failing_at).await else {
        return;
    };
    let mut failing: Vec<bool> = (0..count).map(|at| failing_at.contains(&at)).collect();
    let mut let_go = vec![false; count];
    let mut typed = typing == Typing::No;
    quit_by(cx, &all[0].win, Way::MenuRow);
    let mut cancelled = false;
    for _ in 0..12 {
        let expected = next_asking(&failing, &let_go);
        let shown = asking(cx, &all);
        let Some(at) = expected else {
            assert_eq!(shown, Vec::<usize>::new(), "{case}: no prompt is left");
            break;
        };
        assert_eq!(
            shown,
            vec![at],
            "{case}: the prompt shows in window {at} only"
        );
        assert_eq!(
            cx.update(|cx| cx.active_window()),
            Some(all[at].win.handle),
            "{case}: the asking window is in front"
        );
        // Every window that can save has saved before any prompt shows.
        for (j, w) in all.iter().enumerate().filter(|(j, _)| !failing[*j]) {
            let scene = std::fs::read_to_string(w.scene()).unwrap();
            assert!(
                scene.contains(w.words[0]),
                "{case}: while window {at} asks, window {j}'s scene holds its word"
            );
        }
        if !typed {
            let other = match typing {
                Typing::InMarked => (0..count).find(|j| let_go[*j]),
                Typing::InAnother => (0..count).find(|j| *j != at && !let_go[*j]),
                Typing::No => None,
            };
            if let Some(j) = other {
                // The writer brings the window forward to type in it.
                bring_forward(cx, &all[j].win);
                type_text(cx, &all[j].win, &format!("{LATER} "));
                all[j].words.push(LATER);
                // Text typed after Close Anyway is not let go of.
                let_go[j] = false;
                typed = true;
            }
        }
        let win = all[at].win.clone();
        bring_forward(cx, &win);
        match answer {
            Answer::Cancel => {
                click_answer(cx, &win, "dialog-cancel");
                cancelled = true;
                break;
            }
            Answer::RetryWorks => {
                drop(all[at].refusing.take());
                click_answer(cx, &win, "dialog-primary");
                failing[at] = false;
            }
            Answer::RetryFailsThenCloseAnyway => {
                click_answer(cx, &win, "dialog-primary");
                assert_eq!(
                    asking(cx, &all),
                    vec![at],
                    "{case}: a failed retry keeps the prompt"
                );
                click_answer(cx, &win, "dialog-middle");
                let_go[at] = true;
            }
            Answer::CloseAnyway => {
                click_answer(cx, &win, "dialog-middle");
                let_go[at] = true;
            }
        }
    }
    if cancelled {
        assert_eq!(windows(cx).len(), count, "{case}: Cancel closes nothing");
        // Cancel let go of nothing: a new quit asks at the first failing
        // window again, then Close Anyway everywhere ends it.
        quit_by(cx, &all[0].win, Way::MenuRow);
        let first = failing.iter().position(|f| *f);
        assert_eq!(
            asking(cx, &all),
            first.into_iter().collect::<Vec<_>>(),
            "{case}: asked again"
        );
        for _ in 0..count {
            let shown = asking(cx, &all);
            let Some(at) = shown.first().copied() else {
                break;
            };
            let win = all[at].win.clone();
            click_answer(cx, &win, "dialog-middle");
        }
    }
    assert_eq!(windows(cx).len(), 0, "{case}: every window has closed");
    for (at, w) in all.iter().enumerate() {
        words_kept(w, !failing[at], &format!("{case}, window {at}"));
    }
}

/// Each way to quit runs the same quit.
#[gpui_kit::test]
async fn every_way_to_quit_runs_the_same_quit(cx: &mut TestAppContext) {
    for way in [Way::MenuRow, Way::CtrlQ, Way::Palette] {
        let case = format!("{way:?}");
        let settings = Settings::new();
        let Some(all) = writing(cx, &settings, 2, &[0]).await else {
            return;
        };
        quit_by(cx, &all[0].win, way);
        assert_eq!(asking(cx, &all), vec![0], "{case}: the front window asks");
        assert_eq!(windows(cx).len(), 2, "{case}: nothing closes while it asks");
        let win = all[0].win.clone();
        click_answer(cx, &win, "dialog-middle");
        assert_eq!(windows(cx).len(), 0, "{case}: every window has closed");
        words_kept(&all[0], false, &case);
        words_kept(&all[1], true, &case);
    }
}

/// The system's quit saves what it can and keeps the rest in the journal,
/// without asking.
#[gpui_kit::test]
async fn the_system_s_quit_keeps_every_word(cx: &mut TestAppContext) {
    let settings = Settings::new();
    let Some(all) = writing(cx, &settings, 2, &[0]).await else {
        return;
    };
    cx.quit();
    cx.run_until_parked();
    words_kept(&all[0], false, "the system's quit");
    words_kept(&all[1], true, "the system's quit");
}

/// A window closed by its own close button while the quit waits on another
/// window's prompt closes as it always does; the quit then ends.
#[gpui_kit::test]
async fn a_window_closed_while_the_quit_waits_closes_on_its_own(cx: &mut TestAppContext) {
    let settings = Settings::new();
    let Some(all) = writing(cx, &settings, 2, &[0]).await else {
        return;
    };
    quit_by(cx, &all[0].win, Way::MenuRow);
    assert_eq!(asking(cx, &all), vec![0]);
    assert!(close(cx, &all[1].win), "the other window closes");
    words_kept(&all[1], true, "the window closed while the quit waits");
    let win = all[0].win.clone();
    click_answer(cx, &win, "dialog-middle");
    assert_eq!(windows(cx).len(), 0, "every window has closed");
    words_kept(&all[0], false, "the window that asked");
}
