//! What each `Esc` in the page takes away, one thing per press, the
//! nearest first, as the writer sees it: the bubble, then the Find strip,
//! then the selection.

use gpui_kit::TestAppContext;

use super::*;

/// What the writer sees: the bubble, the strip, a selection.
type Sight = (bool, bool, bool);
/// How a row starts: the strip open, a selection, the bubble.
type Start = (bool, bool, bool);

fn sight(cx: &mut TestAppContext, win: &Win) -> Sight {
    let selected = page(cx, win).read_with(cx, |page, _| {
        page.selection()
            .is_some_and(|selection| !selection.is_empty())
    });
    (
        shows(cx, win, "format-bubble"),
        shows(cx, win, "find-strip"),
        selected,
    )
}

#[gpui_kit::test]
async fn each_esc_takes_away_the_nearest_thing_the_writer_sees_until_nothing_is_left(
    cx: &mut TestAppContext,
) {
    // (the strip open, a selection, the bubble) → what each press leaves.
    let table: [(Start, &[Sight]); 6] = [
        (
            (true, true, true),
            &[
                (false, true, true),
                (false, false, true),
                (false, false, false),
                (false, false, false),
            ],
        ),
        (
            (true, true, false),
            &[(false, false, true), (false, false, false)],
        ),
        ((true, false, false), &[(false, false, false)]),
        (
            (false, true, true),
            &[(false, false, true), (false, false, false)],
        ),
        ((false, true, false), &[(false, false, false)]),
        ((false, false, false), &[(false, false, false)]),
    ];
    let mut wrong = Vec::new();
    for ((strip, selection, bubble), expected) in table {
        let toolbar = if bubble { "bubble" } else { "bar" };
        let win = open_with(cx, MANUSCRIPT_THEN_SCENE, toolbar).await;
        focus_page(cx, &win);
        press(cx, &win, "ctrl-home");
        if strip {
            press(cx, &win, "ctrl-f");
            type_in(cx, &win, "zebra");
            settle(cx, &win);
            focus_page(cx, &win);
        }
        if selection {
            press(cx, &win, "ctrl-home shift-ctrl-right");
        }
        let start = sight(cx, &win);
        assert_eq!(start, (bubble && selection, strip, selection), "{toolbar}");
        let mut seen = Vec::new();
        for _ in expected {
            press(cx, &win, "escape");
            settle(cx, &win);
            seen.push(sight(cx, &win));
        }
        if seen != expected {
            wrong.push(format!("{start:?}: {seen:?}, not {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A marker being edited while the Find strip is open: the first `Esc` puts
/// the marker back, the next closes the strip.
#[gpui_kit::test]
async fn esc_takes_the_marker_being_edited_before_the_find_strip(cx: &mut TestAppContext) {
    let win = open(cx, MANUSCRIPT_THEN_SCENE).await;
    focus_page(cx, &win);
    press(cx, &win, "ctrl-pagedown");
    focus_page(cx, &win);
    press(cx, &win, "ctrl-f");
    type_in(cx, &win, "alpha");
    settle(cx, &win);
    focus_page(cx, &win);
    press(cx, &win, "ctrl-end left");
    let editing = |cx: &mut TestAppContext| {
        page(cx, &win).read_with(cx, |page, cx| page.editing(cx).is_some())
    };
    assert!(editing(cx), "the marker is being edited");
    let mut seen = Vec::new();
    for _ in 0..2 {
        press(cx, &win, "escape");
        settle(cx, &win);
        seen.push((editing(cx), shows(cx, &win, "find-strip")));
    }
    assert_eq!(seen, [(false, true), (false, false)]);
}

/// In Zen Mode the hidden Find strip takes no `Esc`: the first takes the
/// bubble Zen Mode gives the selection, the second the selection, the next
/// take nothing, Zen Mode stays on, and the strip shows again once Zen Mode
/// ends.
#[gpui_kit::test]
async fn in_zen_mode_esc_passes_the_hidden_find_strip_and_never_leaves(cx: &mut TestAppContext) {
    let win = open(cx, MANUSCRIPT_THEN_SCENE).await;
    focus_page(cx, &win);
    press(cx, &win, "ctrl-home ctrl-f");
    type_in(cx, &win, "zebra");
    settle(cx, &win);
    focus_page(cx, &win);
    press(cx, &win, "ctrl-home shift-ctrl-right ctrl-k z");
    settle(cx, &win);
    let mut seen = Vec::new();
    for _ in 0..5 {
        press(cx, &win, "escape");
        settle(cx, &win);
        let selected = page(cx, &win).read_with(cx, |page, _| {
            page.selection()
                .is_some_and(|selection| !selection.is_empty())
        });
        seen.push((selected, shows(cx, &win, "zen-page")));
    }
    assert_eq!(
        seen,
        [
            (true, true),
            (false, true),
            (false, true),
            (false, true),
            (false, true)
        ]
    );
    press(cx, &win, "ctrl-k z");
    settle(cx, &win);
    assert!(shows(cx, &win, "find-strip"), "the strip is back");
}
