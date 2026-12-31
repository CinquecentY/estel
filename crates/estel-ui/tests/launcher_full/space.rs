//! `Space` on a focused button of a gone entry's card acts once.

use super::*;

/// Tabs from the card's first button to the stop named `name`.
fn tab_to(cx: &mut TestAppContext, win: &Win, name: &str) {
    for _ in 0..4 {
        if stop(cx, win) == name {
            return;
        }
        press(cx, win, "tab");
    }
    assert_eq!(stop(cx, win), name);
}

#[gpui_kit::test]
async fn space_on_the_cards_locate_asks_for_one_folder(cx: &mut TestAppContext) {
    let places = Places::new();
    let here = places.project("Here", "Here");
    let gone = places.parent.path().join("Gone");
    places.list(&[(&here, "Here", None), (&gone, "Gone", None)]);
    let win = launcher(cx, &places).await;
    click(cx, &win, entry(1));
    tab_to(cx, &win, "locate");
    press(cx, &win, "space");
    settle(cx, &win);
    cx.simulate_path_prompt_response(|_| None);
    settle(cx, &win);
    assert!(!cx.did_prompt_for_paths(), "a second folder prompt waits");
}

#[gpui_kit::test]
async fn space_on_the_cards_remove_takes_off_one_entry(cx: &mut TestAppContext) {
    let places = Places::new();
    let here = places.project("Here", "Here");
    let first = places.parent.path().join("Gone A");
    let second = places.parent.path().join("Gone B");
    places.list(&[
        (&here, "Here", None),
        (&first, "Gone A", None),
        (&second, "Gone B", None),
    ]);
    let win = launcher(cx, &places).await;
    click(cx, &win, entry(1));
    tab_to(cx, &win, "remove");
    press(cx, &win, "space");
    settle(cx, &win);
    assert_eq!(places.titles(), ["Here", "Gone B"]);
}
