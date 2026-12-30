//! The hint that says how to leave: centred 28 px above the window's
//! bottom, whole for 3 s, then fading out over 600 ms. Entering by key
//! gives the page the focus and leaving keeps it there, with no ring.

use super::*;

fn hint(cx: &mut TestAppContext, win: &Win) -> Option<(f32, f32, String)> {
    with(cx, win, |window, _| {
        window.try_find("zen-hint").map(|found| {
            let bounds = found.bounds();
            (
                f32::from(bounds.center().x),
                f32::from(bounds.bottom()),
                found.label().unwrap_or_default().to_owned(),
            )
        })
    })
}

#[gpui_kit::test]
async fn the_hint_says_how_to_leave_and_goes_after_three_seconds(cx: &mut TestAppContext) {
    let win = open(cx, Setup::default()).await;
    focus_page(cx, &win);
    press(cx, &win, "ctrl-k z");
    wait(cx, &win, 100);
    let (middle, bottom, label) = hint(cx, &win).expect("the hint shows");
    assert!((middle - 720.0).abs() <= 0.5, "centred, not at {middle}");
    assert!(
        (bottom - (900.0 - 28.0)).abs() <= 0.5,
        "28 px above the bottom, not {bottom}"
    );
    assert_eq!(label, "Zen Mode, Control K, then Z to leave");
    let mut seen = Vec::new();
    // (ms since entering, shows)
    for (at, ms) in [(2900, 2800), (3300, 400), (3700, 400)] {
        wait(cx, &win, ms);
        seen.push((at, hint(cx, &win).is_some()));
    }
    assert_eq!(seen, [(2900, true), (3300, true), (3700, false)]);
    save(cx, &win);
}

#[gpui_kit::test]
async fn entering_and_leaving_by_key_light_no_ring_and_keep_the_focus(cx: &mut TestAppContext) {
    let win = open(cx, Setup::default()).await;
    focus_page(cx, &win);
    let ring = |cx: &mut TestAppContext| page(cx, &win).read_with(cx, |page, _| page.ring());
    for keys in ["ctrl-k z", "f11"] {
        // The focus elsewhere: entering gives it to the page.
        press(cx, &win, "f6");
        assert!(!page_focused(cx, &win), "{keys}: the focus left the page");
        press(cx, &win, keys);
        wait(cx, &win, 400);
        assert!(page_focused(cx, &win) && !ring(cx), "{keys}: entering");
        press(cx, &win, keys);
        wait(cx, &win, 400);
        assert!(page_focused(cx, &win) && !ring(cx), "{keys}: leaving");
    }
    save(cx, &win);
}
