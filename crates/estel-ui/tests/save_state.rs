//! What the window says about saving and about crash recovery: `Ctrl+S`
//! off the main thread, “Crash recovery is off”, and the sentence of the
//! prompt that asks before unsaved text is left.

mod support;

use std::path::Path;
use std::time::Duration;

use estel_io::journal::{LIVE, recovery_dir};
use estel_ui::shown_text as shown;
use estel_ui::theme::ThemeName;
use estel_workspace::{JOURNAL_CHECK_EVERY, MIRROR_EVERY, WorkspaceSession};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{TestAppContext, VisualTestContext};
use support::{
    Win, click, draw, first_text, label, open, press, project, refuse_writes, settle_saves, shows,
    with,
};

const ONE: (&str, &str) = (
    "a.md",
    "---\nid: scn_0000000a\ntitle: The Arrival\n---\n\nAlpha.\n",
);

fn scene(root: &Path) -> std::path::PathBuf {
    root.join("manuscript/Chapter/a.md")
}

fn file(root: &Path) -> String {
    std::fs::read_to_string(scene(root)).unwrap()
}

fn type_text(cx: &mut TestAppContext, win: &Win, text: &str) {
    with(cx, win, |window, cx| window.input(text, cx));
}

/// Lets the mirror's pause end and the writer finish it.
fn mirror(cx: &mut TestAppContext, win: &Win) {
    cx.executor().advance_clock(MIRROR_EVERY);
    cx.run_until_parked();
    settle_saves(cx, &win.view);
}

/// Lets the session look at its journal again, twice, with the writes it
/// sends in between.
fn look_again(cx: &mut TestAppContext, win: &Win) {
    for _ in 0..2 {
        cx.executor().advance_clock(JOURNAL_CHECK_EVERY);
        cx.run_until_parked();
        settle_saves(cx, &win.view);
    }
    draw(cx, win);
}

fn hold_saves(cx: &mut TestAppContext, win: &Win, held: bool) {
    win.view
        .read_with(cx, |main, cx| main.session().read(cx).hold_saves(held));
}

fn dirty(cx: &mut TestAppContext, win: &Win) -> bool {
    win.view
        .read_with(cx, |main, cx| main.session().read(cx).any_dirty())
}

fn slow(dir: &Path, millis: u64) -> WorkspaceSession {
    let (session, _) = WorkspaceSession::open_project(dir).unwrap();
    session.slow_saves(Some(Duration::from_millis(millis)));
    session
}

fn opened(dir: &Path) -> WorkspaceSession {
    WorkspaceSession::open_project(dir).unwrap().0
}

#[gpui_kit::test]
async fn crash_recovery_off_shows_with_its_reason_until_a_journal_write_works(
    cx: &mut TestAppContext,
) {
    let dir = project(&[ONE]);
    let win = open(cx, opened(dir.path()), ThemeName::SlateDark).await;
    assert!(!shows(cx, &win, "status-recovery-off"));
    // The journal's folder cannot be made.
    std::fs::write(recovery_dir(dir.path()), "in the way").unwrap();
    type_text(cx, &win, "Lost ");
    mirror(cx, &win);
    assert_eq!(
        label(cx, &win, "status-recovery-off").as_deref(),
        Some(
            "Crash recovery is off. Estel can’t write to this project’s recovery folder. \
             Unsaved text would be lost in a crash."
        )
    );
    with(cx, &win, |window, cx| {
        window.hover("status-recovery-off", cx)
    });
    cx.executor().advance_clock(Duration::from_millis(550));
    assert_eq!(
        label(cx, &win, "tooltip-text").as_deref(),
        Some(shown::RECOVERY_OFF_TIP)
    );
    // The way clears; the next try needs no key.
    std::fs::remove_file(recovery_dir(dir.path())).unwrap();
    look_again(cx, &win);
    assert!(!shows(cx, &win, "status-recovery-off"));
    assert!(recovery_dir(dir.path()).join(LIVE).exists());
}

#[gpui_kit::test]
async fn ctrl_s_writes_off_the_main_thread_and_typing_goes_on_during_a_slow_write(
    cx: &mut TestAppContext,
) {
    let dir = project(&[ONE]);
    let win = open(cx, opened(dir.path()), ThemeName::SlateDark).await;
    hold_saves(cx, &win, true);
    type_text(cx, &win, "One ");
    // With the write hanging, the key returns and the page takes keys.
    press(cx, &win, "ctrl-s");
    type_text(cx, &win, "Two ");
    assert_eq!(first_text(cx, &win), "One Two Alpha.\n");
    assert!(file(dir.path()).contains("\n\nAlpha.\n"), "not written yet");
    hold_saves(cx, &win, false);
    settle_saves(cx, &win.view);
    assert!(file(dir.path()).contains("\n\nOne Alpha.\n"));
    assert!(dirty(cx, &win), "what was typed after the key is not saved");
    press(cx, &win, "ctrl-s");
    settle_saves(cx, &win.view);
    assert!(file(dir.path()).contains("\n\nOne Two Alpha.\n"));
    assert!(!dirty(cx, &win));
    draw(cx, &win);
    assert!(!shows(cx, &win, "status-save-state"));
}

#[gpui_kit::test]
async fn ctrl_s_pressed_twice_during_a_slow_write_saves_once_and_settles(cx: &mut TestAppContext) {
    let dir = project(&[ONE]);
    let win = open(cx, opened(dir.path()), ThemeName::SlateDark).await;
    hold_saves(cx, &win, true);
    type_text(cx, &win, "Twice ");
    press(cx, &win, "ctrl-s");
    press(cx, &win, "ctrl-s");
    hold_saves(cx, &win, false);
    settle_saves(cx, &win.view);
    assert!(file(dir.path()).contains("\n\nTwice Alpha.\n"));
    assert!(!dirty(cx, &win));
    draw(cx, &win);
    assert!(!shows(cx, &win, "status-save-failed"));
    assert!(!shows(cx, &win, "status-saving"));
}

#[gpui_kit::test]
async fn ctrl_s_says_saving_only_once_its_write_has_run_for_a_second(cx: &mut TestAppContext) {
    let dir = project(&[ONE]);
    let win = open(cx, slow(dir.path(), 1600), ThemeName::SlateDark).await;
    type_text(cx, &win, "Slow ");
    press(cx, &win, "ctrl-s");
    assert!(!shows(cx, &win, "status-saving"), "not before a second");
    std::thread::sleep(Duration::from_millis(1100));
    assert!(shows(cx, &win, "status-saving"));
    settle_saves(cx, &win.view);
    assert!(!shows(cx, &win, "status-saving"), "gone once written");
    assert!(file(dir.path()).contains("Slow Alpha."));
}

#[gpui_kit::test]
async fn a_close_during_a_running_save_writes_the_newest_text(cx: &mut TestAppContext) {
    let dir = project(&[ONE]);
    let win = open(cx, slow(dir.path(), 300), ThemeName::SlateDark).await;
    type_text(cx, &win, "Older ");
    press(cx, &win, "ctrl-s");
    type_text(cx, &win, "Newest ");
    assert!(VisualTestContext::from_window(win.handle, cx).simulate_close());
    assert!(file(dir.path()).contains("\n\nOlder Newest Alpha.\n"));
    assert!(
        !dir.path().join(".story/.lock").exists(),
        "the project is let go"
    );
    let (again, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    assert!(again.recovery().is_empty(), "nothing is left to recover");
}

/// Opens the prompt with the first scene unsaved and unsavable; with
/// `journal` false the journal cannot take it either. Returns the guard
/// that refuses the writes, and the prompt's sentence.
async fn prompt_after(
    cx: &mut TestAppContext,
    journal: bool,
    close: bool,
) -> Option<(tempfile::TempDir, Win, support::Restore, Option<String>)> {
    let dir = project(&[ONE]);
    let other = project(&[]);
    let win = open(cx, opened(dir.path()), ThemeName::SlateDark).await;
    if !journal {
        std::fs::write(recovery_dir(dir.path()), "in the way").unwrap();
    }
    type_text(cx, &win, "Kept ");
    let refusing = refuse_writes(&scene(dir.path()))?;
    if close {
        assert!(!VisualTestContext::from_window(win.handle, cx).simulate_close());
        cx.run_until_parked();
    } else {
        let path = other.path().to_path_buf();
        with(cx, &win, |window, cx| {
            win.view
                .update(cx, |main, cx| main.open_chosen(path.clone(), window, cx));
        });
    }
    let body = label(cx, &win, "dialog-body");
    Some((dir, win, refusing, body))
}

#[gpui_kit::test]
async fn the_prompt_says_the_text_is_in_the_journal_only_when_all_of_it_is(
    cx: &mut TestAppContext,
) {
    for close in [true, false] {
        let Some((_dir, _win, _refusing, body)) = prompt_after(cx, true, close).await else {
            return;
        };
        assert_eq!(
            body.as_deref(),
            Some(shown::KEPT_IN_JOURNAL),
            "close {close}"
        );
        let Some((_dir, _win, _refusing, body)) = prompt_after(cx, false, close).await else {
            return;
        };
        assert_eq!(
            body.as_deref(),
            Some(shown::NOT_IN_JOURNAL),
            "close {close}"
        );
    }
    assert_eq!(
        shown::NOT_IN_JOURNAL,
        "Some unsaved text is not in the recovery journal. If you close now, it will be lost."
    );
}

#[gpui_kit::test]
async fn retry_save_says_the_journal_sentence_once_the_journal_takes_the_text(
    cx: &mut TestAppContext,
) {
    let Some((dir, win, _refusing, body)) = prompt_after(cx, false, true).await else {
        return;
    };
    assert_eq!(body.as_deref(), Some(shown::NOT_IN_JOURNAL));
    std::fs::remove_file(recovery_dir(dir.path())).unwrap();
    click(cx, &win, "dialog-primary");
    assert_eq!(
        label(cx, &win, "dialog-body").as_deref(),
        Some(shown::KEPT_IN_JOURNAL)
    );
    press(cx, &win, "escape");
}

/// Where the element `id` was drawn: left, top, right, bottom.
fn edges(cx: &mut TestAppContext, win: &Win, id: &'static str) -> Option<(f32, f32, f32, f32)> {
    with(cx, win, |window, _| {
        window.try_find(id).map(|found| {
            let b = found.bounds();
            let (x, y) = (f32::from(b.origin.x), f32::from(b.origin.y));
            (
                x,
                y,
                x + f32::from(b.size.width),
                y + f32::from(b.size.height),
            )
        })
    })
}

#[gpui_kit::test]
async fn each_status_tooltip_sits_on_its_own_item_with_both_shown(cx: &mut TestAppContext) {
    let dir = project(&[ONE]);
    let win = open(cx, opened(dir.path()), ThemeName::SlateDark).await;
    // A full disk: neither the journal nor the scene can be written.
    std::fs::write(recovery_dir(dir.path()), "in the way").unwrap();
    let Some(_refusing) = refuse_writes(&scene(dir.path())) else {
        return;
    };
    type_text(cx, &win, "Lost ");
    mirror(cx, &win);
    press(cx, &win, "ctrl-s");
    settle_saves(cx, &win.view);
    draw(cx, &win);
    for (id, tip) in [
        ("status-save-failed", "Couldn’t save: The Arrival"),
        ("status-recovery-off", shown::RECOVERY_OFF_TIP),
    ] {
        let item = edges(cx, &win, id).unwrap_or_else(|| panic!("{id} shows"));
        with(cx, &win, |window, cx| window.hover(id, cx));
        cx.executor().advance_clock(Duration::from_millis(550));
        draw(cx, &win);
        assert_eq!(label(cx, &win, "tooltip-text").as_deref(), Some(tip));
        let shown = edges(cx, &win, "tooltip").expect("a tooltip");
        let middle = (item.0 + item.2) / 2.0;
        assert!(
            shown.0 <= middle && middle <= shown.2,
            "{id}: the tooltip {shown:?} is not over its item {item:?}"
        );
        assert!(
            (shown.3 + 4.0 - item.1).abs() < 0.5,
            "{id}: the tooltip {shown:?} does not sit right above {item:?}"
        );
        if tip.len() < 40 {
            let centre = (shown.0 + shown.2) / 2.0;
            assert!(
                (centre - middle).abs() < 0.5,
                "{id}: {shown:?} over {item:?}"
            );
        }
        with(cx, &win, |window, cx| window.hover("status-bar", cx));
        cx.executor().advance_clock(Duration::from_millis(550));
        draw(cx, &win);
    }
}
