//! The block menu opened from a `+` low in the window stands above it and
//! leaves the `+` uncovered, so a second press on the `+` only closes it.

use super::*;

#[gpui_kit::test]
async fn the_block_menu_of_a_plus_near_the_bottom_stands_above_it(cx: &mut TestAppContext) {
    let win = open(cx, Toolbar::Bubble, ONE_PANE).await;
    let page = pages(cx, &win)[0].clone();
    focus(cx, &win, &page);
    // Lines down to the window's foot, then an empty one: the caret's line
    // is the last one the page shows.
    press(cx, &win, "ctrl-end");
    for _ in 0..40 {
        press(cx, &win, "enter");
        type_in(cx, &win, "Word");
    }
    press(cx, &win, "enter");
    let before = markdown(cx, &win, "s1");
    let (plus, window) = with(cx, &win, |window, _| {
        (window.find("format-plus").bounds(), window.viewport_size())
    });
    assert!(
        f32::from(plus.bottom()) > f32::from(window.height) - 200.0,
        "the + stands low: {plus:?}"
    );
    click(cx, &win, "format-plus");
    let menu = with(cx, &win, |window, _| window.find("menu").bounds());
    assert!(
        menu.bottom() <= plus.top(),
        "the menu {menu:?} stands above the + {plus:?}"
    );
    click(cx, &win, "format-plus");
    assert_eq!(
        markdown(cx, &win, "s1"),
        before,
        "the second press inserts nothing"
    );
}
