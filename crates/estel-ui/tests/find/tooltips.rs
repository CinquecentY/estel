//! Where the tooltips of the strip, the tab strip and the title bar stand:
//! clear of the outer edge of the bar their button sits in by the one
//! tooltip room, in device pixels, at a scale where bars round.

use estel_ui::kit::tooltip::CLEAR;
use gpui_kit::{Bounds, Pixels, TestAppContext, VisualTestContext};

use super::*;

/// A scale at which each bar's height rounds to device pixels.
const SCALE: f32 = 1.25;

fn bounds_of(
    cx: &mut TestAppContext,
    win: &Win,
    id: impl Into<gpui_kit::ElementId>,
) -> Bounds<Pixels> {
    let id = id.into();
    with(cx, win, |window, _| window.find(id).bounds())
}

/// The tooltip after the pointer rests on `button`.
fn tooltip_of(cx: &mut TestAppContext, win: &Win, button: &'static str) -> Bounds<Pixels> {
    with(cx, win, |window, cx| window.hover("pane", cx));
    settle(cx, win);
    with(cx, win, |window, cx| window.hover(button, cx));
    cx.executor().advance_clock(Duration::from_millis(800));
    cx.run_until_parked();
    draw(cx, win);
    bounds_of(cx, win, "tooltip")
}

#[gpui_kit::test]
async fn each_tooltip_stands_clear_of_its_bar_by_the_one_room_in_device_pixels(
    cx: &mut TestAppContext,
) {
    let win = open(cx, MANUSCRIPT_THEN_SCENE).await;
    VisualTestContext::from_window(win.handle, cx).simulate_scale_factor_change(SCALE);
    cx.run_until_parked();
    draw(cx, &win);
    focus_page(cx, &win);
    press(cx, &win, "ctrl-f");
    type_in(cx, &win, "alpha");
    settle(cx, &win);
    let want = CLEAR * SCALE;
    let mut wrong = Vec::new();
    // (button, its bar, whether the tooltip stands above the bar)
    let table: [(&'static str, &'static str, bool); 10] = [
        ("find-previous", "find-strip", true),
        ("find-next", "find-strip", true),
        ("find-matchcase", "find-strip", true),
        ("find-wholeword", "find-strip", true),
        ("find-regex", "find-strip", true),
        ("find-close", "find-strip", true),
        ("editor-menu", "tab-strip", false),
        ("split-pane", "tab-strip", false),
        ("title-bar-left-dock", "title-bar", false),
        ("title-bar-quick-open", "title-bar", false),
    ];
    for (button, bar, above) in table {
        let tip = tooltip_of(cx, &win, button);
        let bar = bounds_of(cx, &win, bar);
        let gap = if above {
            bar.top() - tip.bottom()
        } else {
            tip.top() - bar.bottom()
        };
        let device = f32::from(gap) * SCALE;
        // The toolkit puts a tooltip on a whole logical pixel, so one above
        // its bar may stand up to one logical pixel further off; never
        // nearer than the room.
        if device < want - 0.5 || device > want + SCALE {
            wrong.push(format!(
                "{button}: {device} device px from its bar, not {want}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
