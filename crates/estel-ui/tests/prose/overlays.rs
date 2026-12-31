//! What floats over the page: a pin's right-click menu with its three
//! actions, and the toast after a paste that holds scene-break lines.
//! Nothing here reaches the clipboard of the machine.

use std::rc::Rc;

use estel_core::BlockKind;
use estel_io::clipboard::{ClipboardRead, MemoryClipboard};
use estel_ui::ClipboardGlobal;
use estel_ui::kit::menu::MenuEntry;
use estel_ui::prose::pin_menu::PinTarget;
use estel_ui::theme::ThemeName;
use gpui_kit::base::ToastTransitionStatus;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    InputEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, point, px,
};

use super::caret::{ends, key, open};
use super::common::activate;
use super::page::Page;

fn with_text(text: &str) -> Page {
    let mut page = open(&[("a.md".into(), text.to_owned())]);
    activate(&mut page);
    page
}

/// A point on the first pin of the page, in the page's own coordinates.
fn pin_point(page: &Page) -> (f32, f32) {
    page.view.read_with(&page.cx, |window, cx| {
        let prose = window.prose().read(cx);
        let layouts = prose.cached_layouts();
        let geometry = prose.rows().first().expect("a row");
        let visual = layouts
            .iter()
            .flat_map(|layout| layout.rows.iter())
            .find(|row| !row.pins.is_empty())
            .expect("a row with a pin");
        let pin = &visual.pins[0];
        (
            geometry.x - visual.x + pin.x + 5.0,
            geometry.y + geometry.height / 2.0,
        )
    })
}

fn in_window(page: &mut Page, at: (f32, f32)) -> gpui_kit::Point<gpui_kit::Pixels> {
    let (ox, oy) = page.with_window(|window, _| {
        let bounds = window.find("prose-editor").bounds();
        (f32::from(bounds.origin.x), f32::from(bounds.origin.y))
    });
    point(px(ox + at.0), px(oy + at.1))
}

fn press(page: &mut Page, at: (f32, f32), button: MouseButton) {
    let position = in_window(page, at);
    page.with_window(|window, cx| {
        window.dispatch_event(
            MouseMoveEvent {
                position,
                pressed_button: None,
                modifiers: Modifiers::default(),
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            MouseDownEvent {
                button,
                position,
                modifiers: Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            MouseUpEvent {
                button,
                position,
                modifiers: Modifiers::default(),
                click_count: 1,
            }
            .to_platform_input(),
            cx,
        );
    });
    page.cx.run_until_parked();
    page.frame();
}

fn right_click_pin(page: &mut Page) {
    let at = pin_point(page);
    press(page, at, MouseButton::Right);
}

fn menu_labels(page: &Page) -> Option<Vec<String>> {
    page.view.read_with(&page.cx, |window, cx| {
        let menu = window.overlays.menu.as_ref()?;
        Some(
            menu.view
                .read(cx)
                .entries()
                .iter()
                .map(|entry| match entry {
                    MenuEntry::Item(item) => item.label.to_string(),
                    MenuEntry::Separator | MenuEntry::Heading(_) => "—".to_owned(),
                })
                .collect(),
        )
    })
}

fn menu_open(page: &Page) -> bool {
    menu_labels(page).is_some()
}

fn highlighted(page: &Page) -> Option<usize> {
    page.view.read_with(&page.cx, |window, cx| {
        window.overlays.menu.as_ref()?.view.read(cx).highlighted()
    })
}

fn click_row(page: &mut Page, index: usize) {
    page.with_window(|window, cx| window.click(("menu-row", index), cx));
    page.cx.run_until_parked();
    page.frame();
}

fn text(page: &Page) -> String {
    page.view.read_with(&page.cx, |window, cx| {
        let session = window.session().read(cx);
        let id = session.store().ids()[0];
        let open = session.store().get(id).expect("a scene");
        open.doc.to_markdown().expect("written")
    })
}

fn steps(page: &Page) -> usize {
    page.view.read_with(&page.cx, |window, cx| {
        window.session().read(cx).history().transactions().len()
    })
}

fn editing(page: &Page) -> Option<std::ops::Range<usize>> {
    page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).editing(cx).map(|(_, range)| range)
    })
}

const SCENE: &str = "Some words [TODO: check the seal] here.\n";

#[test]
fn a_right_click_on_a_pin_opens_its_menu_and_changes_nothing_else() {
    let mut page = with_text(SCENE);
    let before = ends(&page);
    right_click_pin(&mut page);
    assert_eq!(
        menu_labels(&page).as_deref(),
        Some(
            &[
                "Edit Note".to_owned(),
                "Keep as Text".to_owned(),
                "—".to_owned(),
                "Delete Marker".to_owned()
            ][..]
        )
    );
    assert_eq!(ends(&page), before, "the caret stays");
    assert_eq!(editing(&page), None);
    assert_eq!(text(&page), SCENE);
    // Opened by the pointer, nothing is highlighted until the pointer or a
    // key picks a row.
    assert_eq!(highlighted(&page), None);
    // The menu has the keyboard focus.
    key(&mut page, "down");
    assert_eq!(highlighted(&page), Some(0));
}

#[test]
fn a_right_click_anywhere_but_a_pin_does_nothing() {
    let mut page = with_text(SCENE);
    key(&mut page, "shift-right shift-right");
    let before = ends(&page);
    press(&mut page, (30.0, 10.0), MouseButton::Right);
    assert!(!menu_open(&page));
    assert_eq!(ends(&page), before, "the selection stays as it was");
}

#[test]
fn keep_as_text_writes_the_escape_as_one_step_that_undo_takes_back() {
    let mut page = with_text(SCENE);
    right_click_pin(&mut page);
    let steps_before = steps(&page);
    click_row(&mut page, 1);
    assert!(!menu_open(&page));
    assert_eq!(text(&page), "Some words \\[TODO: check the seal] here.\n");
    assert_eq!(steps(&page), steps_before + 1);
    page.save();
    let saved = page.saved("a.md").expect("saved");
    assert!(saved.ends_with("Some words \\[TODO: check the seal] here.\n"));
    key(&mut page, "ctrl-z");
    assert!(text(&page).ends_with(SCENE));
}

#[test]
fn delete_marker_removes_exactly_the_marker_as_one_step() {
    let mut page = with_text(SCENE);
    right_click_pin(&mut page);
    click_row(&mut page, 3);
    assert_eq!(text(&page), "Some words  here.\n");
    key(&mut page, "ctrl-z");
    assert_eq!(text(&page), SCENE);
}

#[test]
fn edit_note_opens_the_marker_with_the_caret_before_its_closing_bracket() {
    let mut page = with_text(SCENE);
    right_click_pin(&mut page);
    let steps_before = steps(&page);
    click_row(&mut page, 0);
    let range = editing(&page).expect("the marker is being edited");
    assert_eq!(ends(&page).head, (0, 0, range.end - 1));
    assert_eq!(steps(&page), steps_before, "opening a marker is no step");
    assert_eq!(text(&page), SCENE);
}

#[test]
fn the_keyboard_opens_the_menu_of_the_pin_after_the_caret_and_chooses_a_row() {
    let mut page = with_text("[TODO] first words.\n");
    key(&mut page, "shift-f10");
    assert!(menu_open(&page));
    assert_eq!(
        highlighted(&page),
        Some(0),
        "opened by a key, the first row is lit"
    );
    key(&mut page, "down enter");
    assert!(!menu_open(&page));
    assert_eq!(text(&page), "\\[TODO] first words.\n");
    // The context-menu key does the same.
    key(&mut page, "ctrl-z");
    key(&mut page, "menu");
    assert!(menu_open(&page));
    key(&mut page, "end enter");
    // The space after the marker stays; a paragraph's leading blank is not
    // written to the file, as for any paragraph.
    assert_eq!(block_texts(&page), [" first words."]);
}

fn block_texts(page: &Page) -> Vec<String> {
    page.view.read_with(&page.cx, |window, cx| {
        let session = window.session().read(cx);
        let id = session.store().ids()[0];
        session
            .store()
            .get(id)
            .expect("a scene")
            .doc
            .blocks
            .iter()
            .map(|block| block.text().to_owned())
            .collect()
    })
}

#[test]
fn the_keyboard_opens_nothing_away_from_a_pin() {
    let mut page = with_text("Plain words, no marker here.\n");
    key(&mut page, "right right shift-f10");
    assert!(!menu_open(&page));
}

#[test]
fn the_keyboard_opens_the_menu_of_the_marker_being_edited() {
    let mut page = with_text("ab [TODO: x] cd\n");
    key(&mut page, "right right right right");
    assert!(editing(&page).is_some());
    key(&mut page, "shift-f10");
    assert!(menu_open(&page));
    key(&mut page, "end enter");
    assert_eq!(text(&page), "ab  cd\n");
    assert_eq!(editing(&page), None);
}

#[test]
fn escape_closes_the_menu_and_only_the_next_escape_collapses_the_selection() {
    let mut page = with_text(SCENE);
    key(&mut page, "shift-right shift-right");
    let selected = ends(&page);
    assert_ne!(selected.anchor, selected.head);
    right_click_pin(&mut page);
    assert!(menu_open(&page));
    key(&mut page, "escape");
    assert!(!menu_open(&page));
    assert_eq!(
        ends(&page),
        selected,
        "the selection survives the Esc that closed the menu"
    );
    key(&mut page, "escape");
    let collapsed = ends(&page);
    assert_eq!(collapsed.anchor, collapsed.head);
    assert_eq!(collapsed.head, selected.head);
}

#[test]
fn a_press_outside_the_menu_closes_it_and_does_not_reach_the_page() {
    let mut page = with_text(SCENE);
    let before = ends(&page);
    right_click_pin(&mut page);
    press(&mut page, (40.0, 12.0), MouseButton::Left);
    assert!(!menu_open(&page));
    assert_eq!(
        ends(&page),
        before,
        "the press that closed the menu moved no caret"
    );
}

#[test]
fn a_left_press_outside_the_menu_keeps_a_selection_as_it_was() {
    let mut page = with_text(SCENE);
    key(&mut page, "shift-right shift-right shift-right");
    let selected = ends(&page);
    assert_ne!(selected.anchor, selected.head);
    right_click_pin(&mut page);
    assert!(menu_open(&page));
    press(&mut page, (60.0, 12.0), MouseButton::Left);
    assert!(!menu_open(&page));
    assert_eq!(ends(&page), selected);
}

#[test]
fn a_theme_change_or_a_resize_closes_the_menu() {
    let mut page = with_text(SCENE);
    right_click_pin(&mut page);
    page.with_window(|window, cx| {
        window.dispatch_action(Box::new(estel_ui::SetTheme(ThemeName::WarmLight)), cx)
    });
    page.cx.run_until_parked();
    assert!(!menu_open(&page));
    right_click_pin(&mut page);
    assert!(menu_open(&page));
    page.resize(900.0, 700.0);
    page.cx.run_until_parked();
    assert!(!menu_open(&page));
}

#[test]
fn a_second_menu_takes_the_place_of_the_first() {
    let mut page = with_text("One [TODO] two [RETCON] three.\n");
    right_click_pin(&mut page);
    let first = page.view.read_with(&page.cx, |window, _| {
        window.overlays.controller.transient().map(|(_, id)| id)
    });
    key(&mut page, "escape");
    right_click_pin(&mut page);
    let second = page.view.read_with(&page.cx, |window, _| {
        window.overlays.controller.transient().map(|(_, id)| id)
    });
    assert!(first.is_some() && second.is_some() && first != second);
}

#[test]
fn an_action_for_a_marker_that_changed_since_the_menu_opened_does_nothing() {
    let page = with_text(SCENE);
    let stale = page.view.read_with(&page.cx, |window, cx| {
        let session = window.session().read(cx);
        let doc = session.store().ids()[0];
        let block = session.store().get(doc).expect("a scene").doc.blocks[0].id;
        PinTarget {
            doc,
            block,
            start: 11,
            source: "[TODO: something else]".to_owned(),
        }
    });
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    let done = page
        .cx
        .update(|cx| prose.update(cx, |page, cx| page.delete_marker(&stale, cx)));
    assert!(!done);
    assert_eq!(text(&page), SCENE);
}

#[test]
fn the_menu_stays_inside_the_window_near_its_bottom_right_corner() {
    let mut page = with_text(SCENE);
    right_click_pin(&mut page);
    let (menu, viewport) =
        page.with_window(|window, _| (window.find("menu").bounds(), window.viewport_size()));
    assert_eq!(f32::from(menu.size.width), 200.0);
    assert_eq!(f32::from(menu.size.height), 3.0 * 28.0 + 9.0 + 10.0);
    assert!(menu.origin.x >= px(8.0) && menu.origin.y >= px(8.0));
    assert!(menu.origin.x + menu.size.width <= viewport.width - px(8.0) + px(0.5));
    assert!(menu.origin.y + menu.size.height <= viewport.height - px(8.0) + px(0.5));
}

// The paste toast.

fn with_clipboard(page: &mut Page, text: &str) {
    let clipboard = Rc::new(MemoryClipboard::new());
    clipboard.set_read(ClipboardRead {
        text: Some(text.to_owned()),
        html: None,
    });
    page.cx
        .update(|cx| cx.set_global(ClipboardGlobal(clipboard)));
}

fn toast(page: &Page) -> Option<(String, ToastTransitionStatus)> {
    page.view.read_with(&page.cx, |window, cx| {
        let slot = window.overlays.toast.read(cx);
        Some((slot.state().text()?, slot.state().status()?))
    })
}

fn kinds(page: &Page) -> Vec<BlockKind> {
    page.view.read_with(&page.cx, |window, cx| {
        let session = window.session().read(cx);
        let id = session.store().ids()[0];
        session
            .store()
            .get(id)
            .expect("a scene")
            .doc
            .blocks
            .iter()
            .map(|block| block.kind())
            .collect()
    })
}

const PASTED: &str = "One two \"three\".\n***\nFour -- five.\n* * *\nSix.\n***\nSeven.";

fn pasted_page() -> Page {
    let mut page = with_text("Start.\n");
    key(&mut page, "end enter");
    with_clipboard(&mut page, PASTED);
    key(&mut page, "ctrl-v");
    page
}

#[test]
fn a_paste_with_break_lines_offers_them_as_scene_breaks_with_the_real_counts() {
    let page = pasted_page();
    let (line, status) = toast(&page).expect("a toast");
    assert_eq!(line, "Pasted 7 words · Make 3 Scene Breaks · Undo");
    assert_eq!(status, ToastTransitionStatus::Starting);
    // Quotes and dashes were tidied.
    let written = text(&page);
    assert!(written.contains("“three”") && written.contains("Four — five."));
    assert!(!kinds(&page).contains(&BlockKind::SceneDivider));
}

#[test]
fn make_scene_breaks_turns_exactly_the_pasted_lines_into_breaks_as_one_step() {
    let mut page = pasted_page();
    let steps_before = steps(&page);
    page.with_window(|window, cx| window.click(("toast-link", 0usize), cx));
    page.cx.run_until_parked();
    let breaks = kinds(&page)
        .iter()
        .filter(|kind| **kind == BlockKind::SceneDivider)
        .count();
    assert_eq!(breaks, 3);
    assert_eq!(steps(&page), steps_before + 1);
    assert_eq!(
        toast(&page).map(|(_, status)| status),
        Some(ToastTransitionStatus::Ending)
    );
    key(&mut page, "ctrl-z");
    assert!(!kinds(&page).contains(&BlockKind::SceneDivider));
    assert_eq!(
        block_texts(&page)
            .iter()
            .filter(|text| text.as_str() == "***")
            .count(),
        2
    );
}

#[test]
fn the_toasts_undo_takes_the_paste_back() {
    let mut page = pasted_page();
    page.with_window(|window, cx| window.click(("toast-link", 1usize), cx));
    page.cx.run_until_parked();
    assert_eq!(text(&page), "Start.\n");
}

#[test]
fn f6_reaches_the_toast_and_its_links_work_by_keyboard() {
    let mut page = pasted_page();
    key(&mut page, "f6");
    let focused = page.view.read_with(&page.cx, |window, cx| {
        window.overlays.toast.read(cx).first_link()
    });
    let on_toast = page.with_window(|window, _| {
        focused
            .as_ref()
            .is_some_and(|focus| focus.is_focused(window))
    });
    assert!(on_toast, "F6 from the page goes to the toast");
    key(&mut page, "tab enter");
    assert_eq!(text(&page), "Start.\n", "the second link is Undo");
}

#[test]
fn escape_in_the_toast_gives_the_focus_back_to_the_page() {
    let mut page = pasted_page();
    key(&mut page, "f6 escape");
    let on_page = page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).focus_handle().clone()
    });
    assert!(page.with_window(|window, _| on_page.is_focused(window)));
    assert!(toast(&page).is_some(), "the toast stays");
}

#[test]
fn the_paste_toast_goes_at_the_next_change_of_a_scene() {
    let mut page = pasted_page();
    page.with_window(|window, cx| window.input("x", cx));
    page.cx.run_until_parked();
    assert_eq!(
        toast(&page).map(|(_, status)| status),
        Some(ToastTransitionStatus::Ending)
    );
}

#[test]
fn plain_paste_and_a_paste_without_break_lines_show_no_toast() {
    let mut page = with_text("Start.\n");
    key(&mut page, "end enter");
    with_clipboard(&mut page, PASTED);
    key(&mut page, "ctrl-shift-v");
    assert!(toast(&page).is_none());
    assert!(block_texts(&page).iter().any(|text| text == "***"));
    assert!(!kinds(&page).contains(&BlockKind::SceneDivider));
    with_clipboard(&mut page, "Just words.\nAnd more.");
    key(&mut page, "ctrl-v");
    assert!(toast(&page).is_none());
}

#[test]
fn a_new_toast_takes_the_place_of_the_one_showing() {
    let mut page = pasted_page();
    with_clipboard(&mut page, "A.\n***\nB.");
    key(&mut page, "ctrl-v");
    let (line, status) = toast(&page).expect("a toast");
    assert_eq!(line, "Pasted 2 words · Make 1 Scene Break · Undo");
    assert_eq!(status, ToastTransitionStatus::Starting);
}

#[test]
fn the_toast_is_32_px_high_at_the_bottom_right_above_the_status_bar() {
    let mut page = pasted_page();
    let (toast, viewport) = page.with_window(|window, _| {
        (
            window.find(("toast", 1u64)).bounds(),
            window.viewport_size(),
        )
    });
    let corner = page.view.read_with(&page.cx, |window, cx| {
        window.overlays.toast.read(cx).corner()
    });
    // At rest its corner is 20 px from the right edge and 12 px above the
    // 24 px status bar.
    assert_eq!(
        corner,
        (
            f32::from(viewport.width) - 20.0,
            f32::from(viewport.height) - 24.0 - 12.0
        )
    );
    assert_eq!(f32::from(toast.size.height), 32.0);
    assert!((f32::from(toast.origin.x + toast.size.width) - corner.0).abs() < 0.5);
    // While it rises it is up to 8 px below its place, never above it.
    let bottom = f32::from(toast.origin.y + toast.size.height);
    assert!(
        bottom >= corner.1 - 0.5 && bottom <= corner.1 + 8.5,
        "{bottom}"
    );
}

// A paste whose place is out of view.

/// The first scene, short, and two long ones after it, so that the place of
/// a paste in the first can be scrolled out of view.
fn tall_files() -> Vec<(String, String)> {
    let mut files = vec![("a.md".to_owned(), "Start.\n".to_owned())];
    for scene in 1..3 {
        let text: String = (0..40)
            .map(|n| format!("Scene {scene} paragraph {n} has words enough for a few rows.\n\n"))
            .collect();
        files.push((format!("s{scene}.md"), text));
    }
    files
}

fn scroll_away(page: &mut Page) {
    page.with_window(|window, cx| {
        window.scroll(
            "prose-editor",
            gpui_kit::ScrollDelta::Pixels(point(px(0.0), px(-9000.0))),
            cx,
        );
    });
    page.frame();
    assert!(super::caret::scroll_top(page) > 2000.0, "the page scrolled");
}

fn pasted_long_page() -> Page {
    let mut page = open(&tall_files());
    activate(&mut page);
    key(&mut page, "end");
    with_clipboard(&mut page, PASTED);
    key(&mut page, "ctrl-v");
    assert!(toast(&page).is_some());
    page
}

#[test]
fn the_toasts_undo_takes_the_paste_back_even_with_its_place_out_of_view() {
    let mut page = pasted_long_page();
    let before = "Start.\n".to_owned();
    scroll_away(&mut page);
    page.with_window(|window, cx| window.click(("toast-link", 1usize), cx));
    page.cx.run_until_parked();
    assert_eq!(text(&page), before);
    assert!(
        super::caret::scroll_top(&page) < 2000.0,
        "the place of the paste is shown"
    );
}

#[test]
fn make_scene_breaks_works_with_the_pasted_lines_out_of_view() {
    let mut page = pasted_long_page();
    scroll_away(&mut page);
    page.with_window(|window, cx| window.click(("toast-link", 0usize), cx));
    page.cx.run_until_parked();
    let breaks = kinds(&page)
        .iter()
        .filter(|kind| **kind == BlockKind::SceneDivider)
        .count();
    assert_eq!(breaks, 3);
}

#[test]
fn after_a_link_followed_by_keyboard_the_focus_is_back_on_the_page_at_its_caret() {
    let mut page = pasted_page();
    key(&mut page, "f6 enter");
    page.with_window(|window, cx| window.input("Z", cx));
    page.cx.run_until_parked();
    assert!(
        block_texts(&page)
            .iter()
            .any(|text| text.ends_with("Seven.Z")),
        "{:?}",
        block_texts(&page)
    );
}

#[test]
fn a_fading_toast_takes_no_press() {
    let mut page = pasted_page();
    page.with_window(|window, cx| window.input("Q", cx));
    page.cx.run_until_parked();
    assert_eq!(
        toast(&page).map(|(_, status)| status),
        Some(ToastTransitionStatus::Ending)
    );
    let typed = text(&page);
    page.with_window(|window, cx| window.click(("toast-link", 1usize), cx));
    page.cx.run_until_parked();
    assert_eq!(text(&page), typed, "a late Undo undid nothing");
}

fn menu_target_id(page: &Page) -> Option<u64> {
    page.view.read_with(&page.cx, |window, _| {
        window.overlays.controller.transient().map(|(_, id)| id)
    })
}

/// A point on the pin `nth` of the page.
fn nth_pin_point(page: &Page, nth: usize) -> (f32, f32) {
    page.view.read_with(&page.cx, |window, cx| {
        let prose = window.prose().read(cx);
        let layouts = prose.cached_layouts();
        let geometry = prose.rows().first().expect("a row");
        let visual = layouts
            .iter()
            .flat_map(|layout| layout.rows.iter())
            .find(|row| row.pins.len() > nth)
            .expect("a row with the pins");
        let pin = &visual.pins[nth];
        (
            geometry.x - visual.x + pin.x + 5.0,
            geometry.y + geometry.height / 2.0,
        )
    })
}

#[test]
fn a_right_click_on_another_pin_only_closes_the_menu_and_the_next_opens_its_own() {
    let mut page = with_text("One [TODO] two [RETCON] three.\n");
    // The second pin first: its menu hangs to the right of it, clear of the
    // first pin.
    let first = nth_pin_point(&page, 1);
    press(&mut page, first, MouseButton::Right);
    let first_menu = menu_target_id(&page).expect("a menu");
    let second = nth_pin_point(&page, 0);
    // While a menu is open a press outside it only closes it.
    press(&mut page, second, MouseButton::Right);
    assert!(!menu_open(&page), "the press only closed the menu");
    press(&mut page, second, MouseButton::Right);
    let second_menu = menu_target_id(&page).expect("the other pin's menu");
    assert_ne!(first_menu, second_menu);
    assert!(menu_open(&page));
    // Its Delete Marker deletes the marker clicked last.
    key(&mut page, "end enter");
    assert_eq!(text(&page), "One  two [RETCON] three.\n");
}

#[test]
fn a_right_click_on_plain_text_with_a_menu_open_only_closes_the_menu() {
    let mut page = with_text(SCENE);
    let before = ends(&page);
    right_click_pin(&mut page);
    press(&mut page, (30.0, 10.0), MouseButton::Right);
    assert!(!menu_open(&page));
    assert_eq!(ends(&page), before);
}

#[test]
fn each_escape_takes_one_step_in_the_window_order() {
    let mut page = with_text("ab [TODO: x] cd ef\n");
    key(&mut page, "ctrl-end");
    with_clipboard(&mut page, "G.\n***\nH.");
    key(&mut page, "ctrl-v");
    key(&mut page, "shift-left shift-left");
    let selected = ends(&page);
    assert_ne!(selected.anchor, selected.head);
    // A focused toast gives the focus back; the selection stays.
    key(&mut page, "f6 escape");
    let on_page = page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).focus_handle().clone()
    });
    assert!(page.with_window(|window, _| on_page.is_focused(window)));
    assert_eq!(ends(&page), selected);
    // An open menu closes and leaves the selection.
    right_click_pin(&mut page);
    assert!(menu_open(&page));
    key(&mut page, "escape");
    assert!(!menu_open(&page));
    assert_eq!(ends(&page), selected);
    // Then the selection collapses to its head.
    key(&mut page, "escape");
    let collapsed = ends(&page);
    assert_eq!(collapsed.anchor, collapsed.head);
    // A menu opened by key on a marker being edited takes the first Esc;
    // the marker collapses on the next.
    key(&mut page, "ctrl-home right right right right");
    assert!(editing(&page).is_some());
    key(&mut page, "shift-f10");
    assert!(menu_open(&page));
    key(&mut page, "escape");
    assert!(!menu_open(&page));
    assert!(editing(&page).is_some());
    key(&mut page, "escape");
    assert_eq!(editing(&page), None);
}

fn page_focused(page: &mut Page) -> bool {
    let focus = page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).focus_handle().clone()
    });
    page.with_window(|window, _| focus.is_focused(window))
}

#[test]
fn a_link_of_a_later_toast_never_sends_the_focus_where_an_earlier_toast_came_from() {
    let mut page = pasted_page();
    // The toast is reached from the rail, then left by a press on the page.
    key(&mut page, "f6 f6 shift-f6");
    let rail = page
        .view
        .read_with(&page.cx, |window, _| window.rail_focus().clone());
    let on_toast = page.view.read_with(&page.cx, |window, cx| {
        window.overlays.toast.read(cx).first_link()
    });
    assert!(page.with_window(|window, _| on_toast.is_some_and(|f| f.is_focused(window))));
    let (x, y) = page.with_window(|window, _| {
        let bounds = window.find("prose-editor").bounds();
        (
            f32::from(bounds.size.width) / 2.0,
            30.0_f32.min(f32::from(bounds.size.height)),
        )
    });
    press(&mut page, (x, y), MouseButton::Left);
    assert!(page_focused(&mut page));
    // A new toast, and its link followed by the pointer.
    key(&mut page, "ctrl-end");
    key(&mut page, "ctrl-v");
    assert!(toast(&page).is_some());
    page.with_window(|window, cx| window.click(("toast-link", 1usize), cx));
    page.cx.run_until_parked();
    assert!(!page.with_window(|window, _| rail.is_focused(window)));
    assert!(page_focused(&mut page));
}

#[test]
fn a_press_on_the_toasts_text_does_not_reach_the_page_under_it() {
    let mut page = pasted_page();
    key(&mut page, "ctrl-home ctrl-home");
    let before = ends(&page);
    let (text_at, origin) = page.with_window(|window, _| {
        let toast = window.find(("toast", 1u64)).bounds();
        let page = window.find("prose-editor").bounds();
        (
            (
                f32::from(toast.origin.x) + 14.0,
                f32::from(toast.origin.y + toast.size.height / 2.0),
            ),
            (f32::from(page.origin.x), f32::from(page.origin.y)),
        )
    });
    press(
        &mut page,
        (text_at.0 - origin.0, text_at.1 - origin.1),
        MouseButton::Left,
    );
    assert_eq!(ends(&page), before);
    let (_, status) = toast(&page).expect("the toast stays");
    assert_ne!(status, ToastTransitionStatus::Ending);
}
