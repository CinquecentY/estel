//! Where the focus and its ring are after each act on the launcher, the
//! ring read where it is drawn, in device pixels, at a scale that rounds.

use super::*;

const SCALE: f32 = 1.25;

/// An act on a launcher of three entries, the second one gone.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Act {
    TabToList,
    ArrowDown,
    DeleteKey,
    DeleteAll,
    CrossClick,
    ClickGone,
    MenuByKeyThenEscape,
    MenuByPointerThenPressOutside,
    CardByKeyThenEscape,
}

/// Where the ring stands after an act: on which element, how far out.
#[derive(Debug, PartialEq)]
enum Ring {
    None,
    /// Inside the edge of the element.
    Inside(gpui_kit::ElementId),
    /// 3 px out from the element.
    Outside(gpui_kit::ElementId),
}

fn act(cx: &mut TestAppContext, win: &Win, act: Act) {
    match act {
        Act::TabToList => press(cx, win, "tab tab tab tab tab tab"),
        Act::ArrowDown => press(cx, win, "tab tab tab tab tab tab down"),
        Act::DeleteKey => press(cx, win, "tab tab tab tab tab tab delete"),
        Act::DeleteAll => press(cx, win, "tab tab tab tab tab tab delete delete delete"),
        Act::CrossClick => {
            hover(cx, win, entry(0));
            settle(cx, win);
            click(cx, win, ("launcher-recent-remove", 0usize));
        }
        Act::ClickGone => click(cx, win, entry(1)),
        Act::MenuByKeyThenEscape => {
            press(cx, win, "tab tab tab tab tab tab shift-f10");
            assert!(menu_open(cx, win));
            press(cx, win, "escape");
        }
        Act::MenuByPointerThenPressOutside => {
            right_click(cx, win, entry(0));
            assert!(menu_open(cx, win));
            click(cx, win, "launcher-wordmark");
        }
        Act::CardByKeyThenEscape => press(cx, win, "tab tab tab tab tab tab down enter escape"),
    }
    settle(cx, win);
}

/// How far the ring's edge stands out from `of`, in device pixels, on
/// each side; `None` when no ring is drawn.
fn ring_reach(cx: &mut TestAppContext, win: &Win, of: gpui_kit::ElementId) -> Option<[f32; 4]> {
    with(cx, win, |window, _| {
        let ring = window.try_find("focus-ring-edge")?.bounds();
        let of = window.find(of).bounds();
        let device = |px: Pixels| f32::from(px) * SCALE;
        Some([
            device(of.left() - ring.left()),
            device(of.top() - ring.top()),
            device(ring.right() - of.right()),
            device(ring.bottom() - of.bottom()),
        ])
    })
}

#[gpui_kit::test]
async fn after_every_act_the_focus_and_ring_are_where_the_keys_put_them(cx: &mut TestAppContext) {
    use Act::*;
    let row = |at: usize| gpui_kit::ElementId::from(entry(at));
    let cover = |at: usize| gpui_kit::ElementId::from(("launcher-placeholder", at));
    // (view, act, the stop after, the current entry after, the ring)
    let table: Vec<(View, Act, &str, Option<usize>, Ring)> = vec![
        (View::Rows, TabToList, "list", Some(0), Ring::Inside(row(0))),
        (View::Rows, ArrowDown, "list", Some(1), Ring::Inside(row(1))),
        (View::Rows, DeleteKey, "list", Some(0), Ring::Inside(row(0))),
        (
            View::Rows,
            DeleteAll,
            "new",
            None,
            Ring::Inside("launcher-new-project".into()),
        ),
        (View::Rows, CrossClick, "list", Some(0), Ring::None),
        (View::Rows, ClickGone, "list", Some(1), Ring::None),
        (
            View::Rows,
            MenuByKeyThenEscape,
            "list",
            Some(0),
            Ring::Inside(row(0)),
        ),
        (
            View::Rows,
            MenuByPointerThenPressOutside,
            "list",
            Some(0),
            Ring::None,
        ),
        (
            View::Rows,
            CardByKeyThenEscape,
            "list",
            Some(1),
            Ring::Inside(row(1)),
        ),
        (
            View::Tiles,
            TabToList,
            "list",
            Some(0),
            Ring::Outside(cover(0)),
        ),
        (
            View::Tiles,
            ArrowDown,
            "list",
            Some(0),
            Ring::Outside(cover(0)),
        ),
        (
            View::Tiles,
            DeleteKey,
            "list",
            Some(0),
            Ring::Outside(cover(0)),
        ),
        (View::Tiles, ClickGone, "list", Some(1), Ring::None),
        (
            View::Tiles,
            MenuByKeyThenEscape,
            "list",
            Some(0),
            Ring::Outside(cover(0)),
        ),
        (
            View::Tiles,
            MenuByPointerThenPressOutside,
            "list",
            Some(0),
            Ring::None,
        ),
    ];
    let mut wrong = Vec::new();
    for (view, step, want_stop, want_current, want_ring) in table {
        let what = format!("{step:?} in {view:?}");
        let places = Places::new().showing(view);
        let a = places.project("A", "Alpha");
        let gone = places.parent.path().join("Gone");
        let c = places.project("C", "Gamma");
        places.list(&[
            (&a, "Alpha", None),
            (&gone, "Gone", None),
            (&c, "Gamma", None),
        ]);
        let win = launcher(cx, &places).await;
        VisualTestContext::from_window(win.handle, cx).simulate_scale_factor_change(SCALE);
        cx.run_until_parked();
        draw(cx, &win);
        act(cx, &win, step);
        let got_stop = stop(cx, &win);
        let got_current = current(cx, &win);
        if (got_stop, got_current) != (want_stop, want_current) {
            wrong.push(format!(
                "{what}: focus {got_stop} {got_current:?}, not {want_stop} {want_current:?}"
            ));
        }
        let shown = shows(cx, &win, "focus-ring");
        match want_ring {
            Ring::None if shown => wrong.push(format!("{what}: a ring shows")),
            Ring::None => {}
            Ring::Inside(of) | Ring::Outside(of) if !shown => {
                wrong.push(format!("{what}: no ring on {of:?}"))
            }
            ref ring @ (Ring::Inside(ref of) | Ring::Outside(ref of)) => {
                let out = if matches!(ring, Ring::Inside(_)) {
                    0.0
                } else {
                    3.0 * SCALE
                };
                let reach = ring_reach(cx, &win, of.clone()).unwrap();
                if reach.iter().any(|side| (side - out).abs() > 0.5) {
                    wrong.push(format!("{what}: ring {reach:?} device px out, not {out}"));
                }
            }
        }
        let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
