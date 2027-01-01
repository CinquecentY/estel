//! `Enter` and `Space` on a focused control of the strip, or on Peek's
//! close, act exactly once.

use super::*;

fn value(cx: &mut TestAppContext, win: &Win, id: &'static str) -> Option<String> {
    with(cx, win, |window, _| {
        window
            .try_find(id)
            .and_then(|found| found.value().map(str::to_owned))
    })
}

/// The strip open on "alpha" (four matches, the first current), the focus
/// on the field.
async fn searched(cx: &mut TestAppContext) -> Win {
    let win = open(cx, MANUSCRIPT_THEN_SCENE).await;
    focus_page(cx, &win);
    press(cx, &win, "ctrl-f");
    type_in(cx, &win, "alpha");
    settle(cx, &win);
    win
}

#[gpui_kit::test]
async fn enter_and_space_on_a_focused_control_of_the_strip_act_once(cx: &mut TestAppContext) {
    // (the control, Tab presses from the field to it)
    let toggles = [
        ("find-matchcase", 3),
        ("find-wholeword", 4),
        ("find-regex", 5),
        ("find-sceneonly", 6),
    ];
    let mut faults = Vec::new();
    for key in ["enter", "space"] {
        for (id, tabs) in toggles {
            let win = searched(cx).await;
            press(cx, &win, &["tab"; 8][..tabs].join(" "));
            press(cx, &win, key);
            settle(cx, &win);
            let now = value(cx, &win, id);
            if now.as_deref() != Some("pressed") {
                faults.push(format!("{key} on {id}: {now:?}, not pressed"));
            }
        }
        // Next goes from the first match to the second, Previous from the
        // first to the last.
        for (id, tabs, want) in [("find-next", 2, "2/"), ("find-previous", 1, "4/")] {
            let win = searched(cx).await;
            let before = count(cx, &win);
            press(cx, &win, &["tab"; 8][..tabs].join(" "));
            press(cx, &win, key);
            settle(cx, &win);
            let now = count(cx, &win);
            if !now.as_deref().is_some_and(|now| now.starts_with(want)) {
                faults.push(format!("{key} on {id}: {before:?} to {now:?}, want {want}"));
            }
        }
        let win = searched(cx).await;
        press(cx, &win, &["tab"; 8][..7].join(" "));
        press(cx, &win, key);
        settle(cx, &win);
        if shows(cx, &win, "find-strip") {
            faults.push(format!("{key} on find-close: the strip stays"));
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[gpui_kit::test]
async fn enter_and_space_on_peeks_focused_close_close_it(cx: &mut TestAppContext) {
    for key in ["enter", "space"] {
        let win = open(cx, MANUSCRIPT_THEN_SCENE).await;
        focus_page(cx, &win);
        press(cx, &win, "ctrl-shift-p");
        type_in(cx, &win, "Raw Markdown Peek");
        press(cx, &win, "enter");
        settle(cx, &win);
        assert!(shows(cx, &win, "peek-strip"), "{key}: Peek opened");
        press(cx, &win, "tab");
        press(cx, &win, key);
        settle(cx, &win);
        assert!(!shows(cx, &win, "peek-strip"), "{key}: Peek closed");
    }
}
