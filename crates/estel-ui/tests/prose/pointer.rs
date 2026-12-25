//! The pointer on the page: where a press lands, what two and three presses
//! select, how a drag grows the selection and what the other buttons do.

use estel_ui::prose::geometry::RowPoints;
use estel_ui::prose::place::Affinity;
use gpui_kit::test::{ClickOptions, TestWindowExt};
use gpui_kit::{
    InputEvent, Modifiers, MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent,
    MouseUpEvent, VisualTestContext, point, px,
};

use super::caret::{Ends, ends, head, key, open, scenes};
use super::common::activate;
use super::page::Page;

/// Far wider than any column, so the right edge never clamps a place.
const WIDE: f32 = 100_000.0;

/// Where in the pane the place `byte` of a block is: the middle of the
/// height of its row, and the left of its caret there.
pub fn point_of(page: &Page, scene: usize, block: usize, byte: usize) -> (f32, f32) {
    page.view.read_with(&page.cx, |window, cx| {
        let prose = window.prose().read(cx);
        let layouts = prose.cached_layouts();
        let geometry = prose
            .rows()
            .iter()
            .find(|row| {
                row.scene == scene
                    && row.block == Some(block)
                    && row.range.start <= byte
                    && byte <= row.range.end
            })
            .expect("a row of the block on screen");
        let visual = layouts
            .iter()
            .flat_map(|layout| layout.rows.iter())
            .find(|row| row.range == geometry.range && row.text.len() == geometry.range.len())
            .expect("the laid-out row");
        let x = geometry.x - visual.x + RowPoints::new(visual).caret_x(byte, WIDE);
        (x, geometry.y + geometry.height / 2.0)
    })
}

/// Where the editor starts in the window.
fn origin(page: &mut Page) -> (f32, f32) {
    page.with_window(|window, _| {
        let bounds = window.find("prose-editor").bounds();
        (f32::from(bounds.origin.x), f32::from(bounds.origin.y))
    })
}

pub fn press(page: &mut Page, at: (f32, f32), count: usize, modifiers: Modifiers) {
    press_with(page, at, count, modifiers, MouseButton::Left);
}

fn press_with(
    page: &mut Page,
    at: (f32, f32),
    count: usize,
    modifiers: Modifiers,
    button: MouseButton,
) {
    page.with_window(|window, cx| {
        window.click_with_options(
            "prose-editor",
            ClickOptions::new()
                .with_offset(point(px(at.0), px(at.1)))
                .with_count(count)
                .with_modifiers(modifiers)
                .with_button(button),
            cx,
        );
    });
}

fn shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Modifiers::default()
    }
}

fn plain() -> Modifiers {
    Modifiers::default()
}

fn text_of(page: &Page, scene: usize, block: usize) -> String {
    page.view.read_with(&page.cx, |window, cx| {
        let session = window.session().read(cx);
        let slots = window.prose().read(cx).page().slots();
        session
            .store()
            .get(slots[scene].doc)
            .expect("an open scene")
            .doc
            .blocks[block]
            .text()
            .to_owned()
    })
}

fn focused(page: &mut Page) -> bool {
    page.with_window(|window, _| window.find("prose-editor").focused() == Some(true))
}

const QUOTED: &str = "Say \"word,\" and then more words follow here.";

fn quoted() -> Vec<(String, String)> {
    vec![
        (
            "a.md".to_owned(),
            format!("{QUOTED}\n\nSecond paragraph of the scene.\n"),
        ),
        ("b.md".to_owned(), "Next scene.\n".to_owned()),
    ]
}

#[test]
fn a_press_puts_the_caret_where_it_is_and_gives_the_page_the_keyboard() {
    let mut page = open(&quoted());
    activate(&mut page);
    let byte = QUOTED.find("then").expect("a word") + 2;
    let at = point_of(&page, 0, 0, byte);
    press(&mut page, at, 1, plain());
    assert_eq!(
        ends(&page),
        Ends {
            anchor: (0, 0, byte),
            head: (0, 0, byte)
        }
    );
    assert!(focused(&mut page));
}

#[test]
fn a_press_between_two_letters_lands_on_the_nearer_side_of_them() {
    let mut page = open(&quoted());
    let byte = QUOTED.find("then").expect("a word");
    let (left, y) = point_of(&page, 0, 0, byte);
    let (right, _) = point_of(&page, 0, 0, byte + 1);
    press(&mut page, (left + (right - left) * 0.3, y), 1, plain());
    assert_eq!(head(&page).2, byte);
    press(&mut page, (left + (right - left) * 0.7, y), 1, plain());
    assert_eq!(head(&page).2, byte + 1);
}

#[test]
fn two_presses_select_the_word_and_not_its_quotes_or_comma() {
    let mut page = open(&quoted());
    let start = QUOTED.find("word").expect("a word");
    let at = point_of(&page, 0, 0, start + 2);
    press(&mut page, at, 2, plain());
    assert_eq!(
        ends(&page),
        Ends {
            anchor: (0, 0, start),
            head: (0, 0, start + 4)
        }
    );
}

#[test]
fn three_presses_select_the_whole_block() {
    let mut page = open(&quoted());
    let at = point_of(&page, 0, 0, 10);
    press(&mut page, at, 3, plain());
    assert_eq!(
        ends(&page),
        Ends {
            anchor: (0, 0, 0),
            head: (0, 0, QUOTED.len())
        }
    );
}

#[test]
fn shift_and_a_press_moves_the_end_and_keeps_the_start() {
    let mut page = open(&quoted());
    key(&mut page, "right right right");
    let at = point_of(&page, 0, 1, 12);
    press(&mut page, at, 1, shift());
    assert_eq!(
        ends(&page),
        Ends {
            anchor: (0, 0, 3),
            head: (0, 1, 12)
        }
    );
    let at = point_of(&page, 0, 0, 1);
    press(&mut page, at, 1, shift());
    assert_eq!(
        ends(&page),
        Ends {
            anchor: (0, 0, 3),
            head: (0, 0, 1)
        }
    );
}

#[test]
fn a_press_beside_a_row_lands_at_its_start_or_its_end() {
    let mut page = open(&quoted());
    let (_, y) = point_of(&page, 0, 1, 0);
    press(&mut page, (2.0, y), 1, plain());
    assert_eq!(head(&page), (0, 1, 0));
    press(&mut page, (1500.0, y), 1, plain());
    assert_eq!(head(&page), (0, 1, text_of(&page, 0, 1).len()));
}

#[test]
fn a_press_at_the_end_of_a_wrapped_row_puts_the_caret_at_the_end_of_that_row() {
    let long = "word ".repeat(60);
    let mut page = open(&[("a.md".into(), format!("{long}\n"))]);
    let rows: Vec<_> = page.view.read_with(&page.cx, |window, cx| {
        window
            .prose()
            .read(cx)
            .rows()
            .iter()
            .map(|row| (row.range.clone(), row.y + row.height / 2.0))
            .collect()
    });
    assert!(rows.len() > 2);
    press(&mut page, (1500.0, rows[0].1), 1, plain());
    assert_eq!(head(&page).2, rows[0].0.end);
    let selection = page
        .view
        .read_with(&page.cx, |window, cx| window.prose().read(cx).selection())
        .expect("a selection");
    assert_eq!(selection.head.affinity, Affinity::Upstream);
    press(&mut page, (2.0, rows[1].1), 1, plain());
    assert_eq!(head(&page).2, rows[1].0.start);
}

#[test]
fn a_press_between_two_blocks_goes_to_the_nearer_row_and_the_middle_to_the_lower() {
    let mut page = open(&quoted());
    let (x, top) = point_of(&page, 0, 0, 0);
    let (_, bottom) = point_of(&page, 0, 1, 0);
    let (upper_bottom, lower_top) = page.view.read_with(&page.cx, |window, cx| {
        let rows = window.prose().read(cx).rows();
        let a = rows.iter().find(|row| row.block == Some(0)).expect("row");
        let b = rows.iter().find(|row| row.block == Some(1)).expect("row");
        (a.y + a.height, b.y)
    });
    assert!(
        lower_top > upper_bottom,
        "there is a gap between the blocks"
    );
    let _ = (top, bottom);
    press(&mut page, (x + 1.0, upper_bottom + 1.0), 1, plain());
    assert_eq!(head(&page).1, 0);
    press(&mut page, (x + 1.0, lower_top - 1.0), 1, plain());
    assert_eq!(head(&page).1, 1);
    press(
        &mut page,
        (x + 1.0, (upper_bottom + lower_top) / 2.0 + 0.01),
        1,
        plain(),
    );
    assert_eq!(head(&page).1, 1);
}

#[test]
fn a_press_on_the_line_between_two_scenes_lands_at_the_start_of_the_scene_after_it() {
    let mut page = open(&quoted());
    let y = page.view.read_with(&page.cx, |window, cx| {
        let rows = window.prose().read(cx).rows();
        let divider = rows
            .iter()
            .find(|row| row.block.is_none())
            .expect("a divider");
        divider.y + divider.height / 2.0
    });
    press(&mut page, (400.0, y), 1, plain());
    assert_eq!(head(&page), (1, 0, 0));
}

#[test]
fn a_press_on_a_scene_break_lands_at_its_start() {
    let mut page = open(&scenes());
    let y = page.view.read_with(&page.cx, |window, cx| {
        let rows = window.prose().read(cx).rows();
        let row = rows
            .iter()
            .find(|row| row.scene == 1 && row.block == Some(1))
            .expect("the scene break");
        row.y + row.height / 2.0
    });
    press(&mut page, (700.0, y), 1, plain());
    assert_eq!(head(&page), (1, 1, 0));
}

#[test]
fn a_press_above_the_first_row_and_below_the_last_lands_on_them() {
    let mut page = open(&quoted());
    press(&mut page, (300.0, 1.0), 1, plain());
    assert_eq!(head(&page), (0, 0, 0));
    press(&mut page, (300.0, 1079.0), 1, plain());
    assert_eq!(head(&page).0, 1);
}

#[test]
fn a_drag_selects_from_the_press_to_where_the_pointer_is() {
    let mut page = open(&quoted());
    let (x0, y0) = point_of(&page, 0, 0, 4);
    let (x1, y1) = point_of(&page, 0, 1, 10);
    let (ox, oy) = origin(&mut page);
    page.with_window(|window, cx| {
        window.drag(
            point(px(ox + x0), px(oy + y0)),
            point(px(ox + x1), px(oy + y1)),
            cx,
        );
    });
    assert_eq!(
        ends(&page),
        Ends {
            anchor: (0, 0, 4),
            head: (0, 1, 10)
        }
    );
}

#[test]
fn a_drag_after_two_presses_grows_by_whole_words() {
    let mut page = open(&quoted());
    let start = QUOTED.find("then").expect("a word");
    let target = QUOTED.find("follow").expect("a word") + 2;
    let at = point_of(&page, 0, 0, start + 1);
    let to = point_of(&page, 0, 0, target);
    down(&mut page, at, 2);
    moved(&mut page, to);
    up(&mut page, to, 2);
    assert_eq!(
        ends(&page),
        Ends {
            anchor: (0, 0, start),
            head: (
                0,
                0,
                QUOTED.find("follow").expect("a word") + "follow".len()
            )
        }
    );
    // And back past the start, the first word stays selected.
    let before = point_of(&page, 0, 0, 7);
    down(&mut page, at, 2);
    moved(&mut page, before);
    up(&mut page, before, 2);
    assert_eq!(
        ends(&page),
        Ends {
            anchor: (0, 0, start + "then".len()),
            head: (0, 0, QUOTED.find("word").expect("a word"))
        }
    );
}

fn at_window(page: &mut Page, at: (f32, f32)) -> gpui_kit::Point<gpui_kit::Pixels> {
    let (ox, oy) = origin(page);
    point(px(ox + at.0), px(oy + at.1))
}

pub fn down(page: &mut Page, at: (f32, f32), count: usize) {
    let position = at_window(page, at);
    page.with_window(|window, cx| {
        window.dispatch_event(
            MouseMoveEvent {
                position,
                pressed_button: None,
                modifiers: plain(),
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            MouseDownEvent {
                button: MouseButton::Left,
                position,
                modifiers: plain(),
                click_count: count,
                first_mouse: false,
            }
            .to_platform_input(),
            cx,
        );
    });
}

pub fn moved(page: &mut Page, at: (f32, f32)) {
    let position = at_window(page, at);
    page.with_window(|window, cx| {
        window.dispatch_event(
            MouseMoveEvent {
                position,
                pressed_button: Some(MouseButton::Left),
                modifiers: plain(),
            }
            .to_platform_input(),
            cx,
        );
    });
}

pub fn up(page: &mut Page, at: (f32, f32), count: usize) {
    let position = at_window(page, at);
    page.with_window(|window, cx| {
        window.dispatch_event(
            MouseUpEvent {
                button: MouseButton::Left,
                position,
                modifiers: plain(),
                click_count: count,
            }
            .to_platform_input(),
            cx,
        );
    });
}

#[test]
fn the_middle_and_right_buttons_do_nothing_to_the_selection_or_the_focus() {
    let mut page = open(&quoted());
    key(&mut page, "right right");
    let before = ends(&page);
    let at = point_of(&page, 0, 0, 20);
    for button in [MouseButton::Middle, MouseButton::Right] {
        press_with(&mut page, at, 1, plain(), button);
        assert_eq!(ends(&page), before, "{button:?}");
    }
}

#[test]
fn the_scene_keeps_its_places_after_a_press_and_the_keys_start_from_it() {
    let mut page = open(&quoted());
    let at = point_of(&page, 0, 0, 20);
    press(&mut page, at, 1, plain());
    key(&mut page, "right");
    assert_eq!(head(&page), (0, 0, 21));
}

fn long_page() -> Vec<(String, String)> {
    let text: String = (0..80)
        .map(|n| format!("Paragraph {n} of a long scene, with a few words in it.\n\n"))
        .collect();
    vec![("a.md".to_owned(), text)]
}

fn tick(page: &mut Page, steps: usize) {
    for _ in 0..steps {
        page.cx
            .executor()
            .advance_clock(std::time::Duration::from_millis(16));
        page.cx.run_until_parked();
        page.frame();
    }
}

fn scroll_top(page: &Page) -> f64 {
    super::caret::scroll_top(page)
}

#[test]
fn a_drag_held_at_the_bottom_edge_scrolls_the_page_and_stops_when_the_button_comes_up() {
    let mut page = open(&long_page());
    activate(&mut page);
    let start = point_of(&page, 0, 0, 3);
    down(&mut page, start, 1);
    moved(&mut page, (start.0, 1200.0));
    let before = (scroll_top(&page), head(&page));
    tick(&mut page, 30);
    let later = (scroll_top(&page), head(&page));
    assert!(later.0 > before.0, "the page scrolled on its own");
    assert!(
        later.1 > before.1,
        "and the end of the selection followed it"
    );
    assert_eq!(ends(&page).anchor, (0, 0, 3), "the start stayed");
    up(&mut page, (start.0, 1200.0), 1);
    let stopped = scroll_top(&page);
    tick(&mut page, 30);
    assert_eq!(
        scroll_top(&page),
        stopped,
        "nothing scrolls after the button is up"
    );
}

#[test]
fn a_drag_inside_the_pane_does_not_scroll_it() {
    let mut page = open(&long_page());
    let start = point_of(&page, 0, 0, 3);
    down(&mut page, start, 1);
    moved(&mut page, (start.0 + 50.0, 500.0));
    let top = scroll_top(&page);
    tick(&mut page, 30);
    assert_eq!(scroll_top(&page), top);
    up(&mut page, (start.0 + 50.0, 500.0), 1);
}

#[test]
fn a_drag_held_at_the_top_edge_scrolls_up() {
    let mut page = open(&long_page());
    key(&mut page, "ctrl-end");
    let top = scroll_top(&page);
    assert!(top > 0.0);
    let at = point_of(&page, 0, head(&page).1, 3);
    down(&mut page, at, 1);
    moved(&mut page, (at.0, -100.0));
    tick(&mut page, 30);
    assert!(scroll_top(&page) < top);
    up(&mut page, (at.0, -100.0), 1);
}

/// Holds a drag at the bottom edge of a long page until it is scrolling on
/// its own.
fn scrolling_drag() -> Page {
    let mut page = open(&long_page());
    activate(&mut page);
    let start = point_of(&page, 0, 0, 3);
    down(&mut page, start, 1);
    moved(&mut page, (start.0, 1200.0));
    let before = scroll_top(&page);
    tick(&mut page, 10);
    assert!(
        scroll_top(&page) > before,
        "the drag scrolls the page on its own"
    );
    page
}

/// After `stop`, the clock runs on and the page does not move again.
fn assert_scrolling_ended(mut page: Page, stop: impl FnOnce(&mut Page)) {
    stop(&mut page);
    page.frame();
    let (top, selection) = (scroll_top(&page), ends(&page));
    tick(&mut page, 40);
    assert_eq!(scroll_top(&page), top, "the page went on scrolling");
    assert_eq!(ends(&page), selection, "the selection went on growing");
}

#[test]
fn the_pointer_leaving_the_window_ends_the_scrolling_of_a_drag() {
    assert_scrolling_ended(scrolling_drag(), |page| {
        let position = at_window(page, (500.0, 1200.0));
        page.with_window(|window, cx| {
            window.dispatch_event(
                MouseExitEvent {
                    position,
                    pressed_button: Some(MouseButton::Left),
                    modifiers: plain(),
                }
                .to_platform_input(),
                cx,
            );
        });
    });
}

#[test]
fn losing_the_focus_ends_the_scrolling_of_a_drag() {
    assert_scrolling_ended(scrolling_drag(), |page| {
        page.with_window(|window, cx| window.blur(cx));
    });
}

#[test]
fn the_window_going_inactive_ends_the_scrolling_of_a_drag() {
    assert_scrolling_ended(scrolling_drag(), |page| {
        VisualTestContext::from_window(page.handle, &page.cx).deactivate_window();
    });
}
