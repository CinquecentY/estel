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
