//! What the writer sees of Find and Raw Markdown Peek: the field, its keys
//! and count, the toggles, and Peek's strip and column.

use gpui_kit::{Focusable, TestAppContext};

use super::*;

fn field_text(cx: &mut TestAppContext, win: &Win) -> String {
    win.view.read_with(cx, |main, cx| {
        main.panes.find[0]
            .as_ref()
            .map(|strip| strip.field.read(cx).value().to_string())
            .unwrap_or_default()
    })
}

fn description(cx: &mut TestAppContext, win: &Win, id: &'static str) -> Option<String> {
    with(cx, win, |window, _| {
        window
            .try_find(id)
            .and_then(|found| found.description().map(str::to_owned))
    })
}

fn bodies(cx: &mut TestAppContext, win: &Win) -> Vec<(String, bool)> {
    win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let store = session.store();
        store
            .ids()
            .iter()
            .map(|doc| {
                let dirty = store.get(*doc).is_some_and(|open| open.is_dirty());
                (session.body_now(*doc).unwrap_or_default(), dirty)
            })
            .collect()
    })
}

fn peek(cx: &mut TestAppContext, win: &Win) {
    press(cx, win, "ctrl-shift-p");
    type_in(cx, win, "Raw Markdown Peek");
    press(cx, win, "enter");
    settle(cx, win);
}

#[gpui_kit::test]
async fn ctrl_f_puts_a_selected_word_into_the_field_and_nothing_for_two_lines(
    cx: &mut TestAppContext,
) {
    let win = open(cx, MANUSCRIPT_THEN_SCENE).await;
    focus_page(cx, &win);
    press(
        cx,
        &win,
        "ctrl-home shift-right shift-right shift-right shift-right shift-right",
    );
    press(cx, &win, "ctrl-f");
    assert_eq!(field_text(cx, &win), "Alpha");
    press(cx, &win, "escape");
    // A selection over two blocks keeps the last text.
    press(cx, &win, "ctrl-home shift-down shift-down");
    press(cx, &win, "ctrl-f");
    assert_eq!(field_text(cx, &win), "Alpha");
}

#[gpui_kit::test]
async fn enter_and_shift_enter_step_through_every_scene_s_matches_and_wrap(
    cx: &mut TestAppContext,
) {
    let win = open(cx, MANUSCRIPT_THEN_SCENE).await;
    focus_page(cx, &win);
    press(cx, &win, "ctrl-f");
    type_in(cx, &win, "alpha");
    settle(cx, &win);
    // Alpha, “alpha”, alphabet, ALPHA: four, from three scenes; the marker
    // is not searched.
    assert_eq!(count(cx, &win).as_deref(), Some("1/4"));
    let mut seen = Vec::new();
    for key in [
        "enter",
        "enter",
        "enter",
        "enter",
        "shift-enter",
        "shift-enter",
    ] {
        press(cx, &win, key);
        seen.push(count(cx, &win).unwrap_or_default());
    }
    assert_eq!(seen, ["2/4", "3/4", "4/4", "1/4", "4/4", "3/4"]);
}

#[gpui_kit::test]
async fn each_toggle_changes_the_count_as_its_rule_says(cx: &mut TestAppContext) {
    let win = open(cx, MANUSCRIPT_THEN_SCENE).await;
    focus_page(cx, &win);
    press(cx, &win, "ctrl-f");
    type_in(cx, &win, "alpha");
    settle(cx, &win);
    let total = |cx: &mut TestAppContext| {
        count(cx, &win)
            .and_then(|count| count.split('/').nth(1).map(str::to_owned))
            .unwrap_or_default()
    };
    assert_eq!(total(cx), "4");
    let table = [
        // Only the lower-case ones: “alpha” and alphabet.
        ("find-matchcase", "2"),
        // Not alphabet.
        ("find-wholeword", "3"),
        // The caret's scene, the first: Alpha and “alpha”.
        ("find-sceneonly", "2"),
    ];
    for (toggle, expected) in table {
        click(cx, &win, toggle);
        settle(cx, &win);
        assert_eq!(total(cx), expected, "{toggle} on");
        click(cx, &win, toggle);
        settle(cx, &win);
        assert_eq!(total(cx), "4", "{toggle} off");
    }
    // Regex: a pattern that only a pattern matches, and a broken one.
    with(cx, &win, |window, cx| {
        window.click("find-regex", cx);
    });
    let field = win.view.read_with(cx, |main, cx| {
        main.panes.find[0].as_ref().unwrap().field.focus_handle(cx)
    });
    with(cx, &win, |window, cx| window.focus(&field, cx));
    press(cx, &win, "ctrl-a");
    type_in(cx, &win, "al.ha");
    settle(cx, &win);
    assert_eq!(total(cx), "4");
    press(cx, &win, "ctrl-a");
    type_in(cx, &win, "(");
    settle(cx, &win);
    assert_eq!(count(cx, &win), None, "no count for a broken pattern");
    assert_eq!(
        description(cx, &win, "find-field").as_deref(),
        Some("Invalid regex")
    );
}

#[gpui_kit::test]
async fn esc_in_the_field_gives_the_caret_back_to_the_page(cx: &mut TestAppContext) {
    let win = open(cx, MANUSCRIPT_THEN_SCENE).await;
    focus_page(cx, &win);
    press(cx, &win, "ctrl-f");
    type_in(cx, &win, "beta");
    settle(cx, &win);
    press(cx, &win, "escape");
    assert!(!shows(cx, &win, "find-strip"));
    // The caret is in the prose: typing goes into the page.
    type_in(cx, &win, "Z");
    let texts = bodies(cx, &win);
    assert!(
        texts
            .iter()
            .any(|(text, dirty)| text.contains("Z saw") && *dirty),
        "{texts:?}"
    );
}

#[gpui_kit::test]
async fn peek_takes_the_bar_s_place_ignores_typing_and_gives_the_page_back_where_it_was(
    cx: &mut TestAppContext,
) {
    let win = open(cx, MANUSCRIPT_THEN_SCENE).await;
    focus_page(cx, &win);
    press(cx, &win, "pagedown");
    let place = page(cx, &win).read_with(cx, |page, cx| page.page_state(cx));
    let before = bodies(cx, &win);
    assert!(shows(cx, &win, "format-bar"));
    peek(cx, &win);
    assert!(shows(cx, &win, "peek-strip"));
    assert!(
        !shows(cx, &win, "format-bar"),
        "the strip stands where the bar does"
    );
    let label = with(cx, &win, |window, _| {
        window.find("peek-strip").label().map(str::to_owned)
    });
    assert_eq!(label.as_deref(), Some("Raw Markdown"));
    assert!(shows(cx, &win, ("peek-scene", 0usize)));
    type_in(cx, &win, "typed");
    press(
        cx,
        &win,
        "enter backspace delete ctrl-v ctrl-z ctrl-b down pagedown ctrl-end",
    );
    assert_eq!(bodies(cx, &win), before, "nothing typed reaches a scene");
    click(cx, &win, "close-peek");
    assert!(!shows(cx, &win, "peek"));
    assert!(shows(cx, &win, "format-bar"));
    let after = page(cx, &win).read_with(cx, |page, cx| page.page_state(cx));
    assert_eq!(after, place, "the page is where it was");
    // Another tab closes Peek.
    peek(cx, &win);
    press(cx, &win, "ctrl-pagedown");
    assert!(!shows(cx, &win, "peek"));
}

#[gpui_kit::test]
async fn the_editor_menu_s_one_row_opens_peek_and_takes_the_focus_to_its_column(
    cx: &mut TestAppContext,
) {
    let win = open(cx, MANUSCRIPT_THEN_SCENE).await;
    focus_page(cx, &win);
    click(cx, &win, "editor-menu");
    settle(cx, &win);
    click(cx, &win, ("menu-row", 0usize));
    settle(cx, &win);
    assert!(shows(cx, &win, "peek-strip"));
    assert!(!shows(cx, &win, "menu"), "the menu closed");
    press(cx, &win, "escape");
    assert!(!shows(cx, &win, "peek"), "Esc in the column closes Peek");
}
