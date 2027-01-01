//! The `+` of an empty line and its block menu: each block gives what its
//! key, its palette command and its Markdown form give.

use super::*;
use estel_core::edit::Style;
use estel_ui::{InsertSceneBreak, SetBlockStyle, ToggleBulletList, ToggleNumberedList};

/// Each row of the block menu: its name, the action its palette command
/// runs, and the Markdown a writer types for it, if there is one.
fn blocks() -> [(
    &'static str,
    Box<dyn gpui_kit::Action>,
    Option<&'static str>,
); 7] {
    [
        (
            "Heading 1",
            Box::new(SetBlockStyle(Style::Heading(1))),
            Some("# "),
        ),
        (
            "Heading 2",
            Box::new(SetBlockStyle(Style::Heading(2))),
            Some("## "),
        ),
        (
            "Heading 3",
            Box::new(SetBlockStyle(Style::Heading(3))),
            Some("### "),
        ),
        ("Quote", Box::new(SetBlockStyle(Style::Quote)), Some("> ")),
        ("Bullet List", Box::new(ToggleBulletList), Some("- ")),
        ("Numbered List", Box::new(ToggleNumberedList), Some("1. ")),
        ("Scene Break", Box::new(InsertSceneBreak), None),
    ]
}

/// A window in Bubble mode with the caret on a new empty line under the
/// first paragraph.
async fn on_empty_line(cx: &mut TestAppContext) -> Win {
    let win = open(cx, Toolbar::Bubble, ONE_PANE).await;
    let page = pages(cx, &win)[0].clone();
    focus(cx, &win, &page);
    press(cx, &win, "ctrl-home end enter");
    win
}

#[gpui_kit::test]
async fn each_block_from_the_menu_gives_what_its_command_and_markdown_give(
    cx: &mut TestAppContext,
) {
    for (index, (name, action, typed)) in blocks().into_iter().enumerate() {
        // The palette command runs the action the key runs.
        let by_command = on_empty_line(cx).await;
        with(cx, &by_command, |window, cx| {
            window.dispatch_action(action, cx)
        });
        type_in(cx, &by_command, "Word");
        let expected = markdown(cx, &by_command, "s1");
        let expected_caret = selection(cx, &by_command);

        let win = on_empty_line(cx).await;
        let before = markdown(cx, &win, "s1");
        click(cx, &win, "format-plus");
        assert_eq!(label(cx, &win, ("menu-row", index)), name);
        assert!(!page_focused(cx, &win), "the menu takes the focus");
        click(cx, &win, ("menu-row", index));
        settle(cx, &win);
        assert!(
            page_focused(cx, &win),
            "{name}: the page has the focus back"
        );
        type_in(cx, &win, "Word");
        assert_eq!(markdown(cx, &win, "s1"), expected, "{name}: the menu");
        assert_eq!(selection(cx, &win), expected_caret, "{name}: the caret");
        // Back to before the block: the word, then the block.
        press(cx, &win, "ctrl-z ctrl-z");
        assert_eq!(markdown(cx, &win, "s1"), before, "{name}: undone");

        if let Some(typed) = typed {
            let by_markdown = on_empty_line(cx).await;
            type_in(cx, &by_markdown, typed);
            type_in(cx, &by_markdown, "Word");
            assert_eq!(
                markdown(cx, &by_markdown, "s1"),
                expected,
                "{name}: the Markdown form"
            );
        }
    }
}

/// The `+` shows only on the caret's empty line of the focused page, keeps
/// its open look while its menu is open, and `Esc` closes the menu with
/// nothing changed.
#[gpui_kit::test]
async fn the_plus_opens_its_menu_and_esc_changes_nothing(cx: &mut TestAppContext) {
    let win = on_empty_line(cx).await;
    let before = (markdown(cx, &win, "s1"), selection(cx, &win));
    let (plus, column) = with(cx, &win, |window, _| {
        (
            window.find("format-plus").bounds(),
            window.find("prose-editor").bounds(),
        )
    });
    assert_eq!(f32::from(plus.size.width), 24.0);
    assert!(column.contains(&plus.origin), "inside the page");
    click(cx, &win, "format-plus");
    assert!(shows(cx, &win, ("menu-row", 0usize)), "the menu opens");
    assert!(
        shows(cx, &win, "format-plus"),
        "the + stays while it is open"
    );
    let menu = with(cx, &win, |window, _| window.find("menu").bounds());
    assert_eq!(f32::from(menu.size.width), 248.0);
    // It opens under the +, from its left edge.
    assert!(
        (f32::from(menu.left() - plus.left())).abs() < 1.0,
        "{menu:?} {plus:?}"
    );
    assert!(menu.top() >= plus.bottom());
    press(cx, &win, "escape");
    settle(cx, &win);
    assert!(!shows(cx, &win, ("menu-row", 0usize)));
    assert!(page_focused(cx, &win), "the focus is back on the page");
    assert_eq!((markdown(cx, &win, "s1"), selection(cx, &win)), before);
    // Moving off the empty line takes the + away.
    press(cx, &win, "up");
    assert!(!shows(cx, &win, "format-plus"));
}

/// The block menu under `Tab`, the palette key and the key that closes a
/// tab: nothing is chosen, the document stays, and the focus ends on the
/// page.
#[gpui_kit::test]
async fn the_block_menu_keeps_the_text_under_tab_the_palette_and_other_keys(
    cx: &mut TestAppContext,
) {
    let menu_open = |cx: &mut TestAppContext, win: &Win| {
        win.view
            .read_with(cx, |main, _| main.overlays.menu.is_some())
    };
    let win = on_empty_line(cx).await;
    let before = (markdown(cx, &win, "s1"), selection(cx, &win));
    click(cx, &win, "format-plus");
    press(cx, &win, "tab");
    assert_eq!(
        (markdown(cx, &win, "s1"), selection(cx, &win)),
        before,
        "Tab"
    );
    // The palette key acts over a menu: the menu goes, the palette opens.
    press(cx, &win, "ctrl-shift-p");
    settle(cx, &win);
    assert!(!menu_open(cx, &win), "the menu is gone");
    assert!(win.view.read_with(cx, |main, _| main.palette().is_some()));
    press(cx, &win, "escape");
    settle(cx, &win);
    assert!(page_focused(cx, &win), "the focus is back on the page");
    assert_eq!((markdown(cx, &win, "s1"), selection(cx, &win)), before);
    assert!(shows(cx, &win, "format-plus"), "the + is back at rest");
    // Under a menu the window's other keys do nothing: the tab stays.
    click(cx, &win, "format-plus");
    press(cx, &win, "ctrl-w");
    settle(cx, &win);
    assert!(menu_open(cx, &win), "the menu stays");
    assert_eq!(pages(cx, &win).len(), 1, "the tab stays");
    press(cx, &win, "escape");
    settle(cx, &win);
    assert!(page_focused(cx, &win));
    assert_eq!((markdown(cx, &win, "s1"), selection(cx, &win)), before);
}

/// The block menu open while its tab closes or while the window closes:
/// nothing in the document changes, nothing panics, and the `+` is not left
/// looking open.
#[gpui_kit::test]
async fn the_block_menu_goes_with_its_tab_and_its_window(cx: &mut TestAppContext) {
    let win = on_empty_line(cx).await;
    let before = markdown(cx, &win, "s1");
    click(cx, &win, "format-plus");
    let page = pages(cx, &win)[0].clone();
    with(cx, &win, |window, cx| {
        win.view
            .update(cx, |main, cx| main.close_tab(0, 0, window, cx))
    });
    settle(cx, &win);
    assert!(
        win.view
            .read_with(cx, |main, _| main.overlays.menu.is_none())
    );
    assert!(!shows(cx, &win, "format-plus"));
    let text = win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let doc = session.docs_of(&estel_workspace::outline::Scope::Scene("s1".into()))[0];
        session.store().get(doc).unwrap().doc.to_markdown().unwrap()
    });
    assert_eq!(text, before, "the document is as it was");
    drop(page);

    // The window closes with the menu open: it saves and goes.
    let win = on_empty_line(cx).await;
    click(cx, &win, "format-plus");
    assert!(VisualTestContext::from_window(win.handle, cx).simulate_close());
    cx.run_until_parked();
}
