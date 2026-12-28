//! Collapsed markers in a shaped line: the room they take, in either
//! direction.

use estel_ui::prose::pins::{FOOTPRINT, blanked, make_room};
use gpui_kit::ShapedLine;

use super::common::{body_line, text_system};

fn xs(line: &ShapedLine) -> Vec<(usize, f32)> {
    let mut glyphs: Vec<(usize, f32)> = line
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| (glyph.index, f32::from(glyph.position.x)))
        .collect();
    glyphs.sort_by_key(|&(index, _)| index);
    glyphs
}

fn near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.02,
        "{actual} is not {expected}"
    );
}

fn at(glyphs: &[(usize, f32)], index: usize) -> f32 {
    glyphs
        .iter()
        .find(|&&(i, _)| i == index)
        .unwrap_or_else(|| panic!("a glyph for byte {index}"))
        .1
}

#[test]
fn a_marker_in_left_to_right_text_takes_the_footprint_and_moves_what_follows() {
    let system = text_system();
    let source = "Alpha [TODO: a note] beta";
    let marker = 6..20;
    let spaced = body_line(&system, &blanked(source, std::slice::from_ref(&marker)));
    let before = xs(&spaced);
    let patched = make_room(&spaced, std::slice::from_ref(&marker));
    let after = xs(&patched);
    let room = at(&before, 20) - at(&before, 6);
    // Everything before the marker is where it was.
    for index in 0..6 {
        near(at(&after, index), at(&before, index));
    }
    // The marker's glyphs share the left edge of its room.
    for index in 6..20 {
        near(at(&after, index), at(&before, 6));
    }
    // What follows moves by the difference, and so does the line.
    let delta = FOOTPRINT - room;
    near(at(&after, 20), at(&before, 20) + delta);
    near(at(&after, 24), at(&before, 24) + delta);
    near(
        f32::from(patched.width()),
        f32::from(spaced.width()) + delta,
    );
    near(at(&after, 20) - at(&after, 6), FOOTPRINT);
    // The text and the length are the line's own.
    assert_eq!(patched.text, spaced.text);
    assert_eq!(patched.len(), spaced.len());
}

#[test]
fn a_marker_at_the_start_and_at_the_end_of_a_line_takes_the_footprint_too() {
    let system = text_system();
    for (source, marker) in [("[TODO] words", 0..6), ("words [TODO]", 6..12)] {
        let spaced = body_line(&system, &blanked(source, std::slice::from_ref(&marker)));
        let before = xs(&spaced);
        let patched = make_room(&spaced, std::slice::from_ref(&marker));
        let after = xs(&patched);
        let room = if marker.end == source.len() {
            f32::from(spaced.width()) - at(&before, marker.start)
        } else {
            at(&before, marker.end) - at(&before, marker.start)
        };
        near(
            f32::from(patched.width()),
            f32::from(spaced.width()) + FOOTPRINT - room,
        );
        if marker.end < source.len() {
            near(at(&after, marker.end) - at(&after, marker.start), FOOTPRINT);
        }
    }
}

#[test]
fn two_markers_in_one_line_each_take_the_footprint() {
    let system = text_system();
    let source = "a [TODO] b [Retcon: x] c";
    let markers = vec![2..8, 11..22];
    let spaced = body_line(&system, &blanked(source, &markers));
    let patched = make_room(&spaced, &markers);
    let after = xs(&patched);
    near(at(&after, 8) - at(&after, 2), FOOTPRINT);
    near(at(&after, 22) - at(&after, 11), FOOTPRINT);
}

#[test]
fn a_marker_in_right_to_left_text_takes_the_footprint_by_where_the_glyphs_are() {
    let system = text_system();
    let source = "\u{5e9}\u{5dc}\u{5d5}\u{5dd} [TODO] \u{5e2}\u{5d5}\u{5dc}\u{5dd}";
    let start = source.find('[').unwrap();
    let marker = start..start + 6;
    let spaced = body_line(&system, &blanked(source, std::slice::from_ref(&marker)));
    let patched = make_room(&spaced, std::slice::from_ref(&marker));
    let (before, after) = (xs(&spaced), xs(&patched));
    // The marker's glyphs share one place, and the distance between the glyph
    // of the letter on either side of it grew or shrank to the footprint.
    let marker_x = at(&after, start);
    for index in start..start + 6 {
        near(at(&after, index), marker_x);
    }
    let next = marker.end + 1;
    let (left, right) = (at(&after, start - 1), at(&after, next));
    // In right-to-left text the letter before the marker is on its right.
    let (low, high) = (left.min(right), left.max(right));
    assert!(
        high - low > FOOTPRINT,
        "the letters stand apart: {low} {high}"
    );
    // Nothing overlaps: the line is as wide as the glyphs say.
    let delta = f32::from(patched.width()) - f32::from(spaced.width());
    near(delta, FOOTPRINT - natural_room(&before, &spaced, &marker));
    // Whatever stood to the right of the marker's room moved by the same
    // difference, and what stood to its left did not.
    let room_ends = before
        .iter()
        .map(|&(_, x)| x)
        .filter(|&x| x > marker_x_before(&before, &marker) + 0.01 + room_of(&before, &marker))
        .fold(f32::MAX, f32::min);
    for (&(index, was), &(_, now)) in before.iter().zip(&after) {
        if marker.contains(&index) {
            continue;
        }
        if was >= room_ends - 0.01 {
            near(now, was + delta);
        } else {
            near(now, was);
        }
    }
}

/// The width the marker's spaces took in the line as it was shaped.
fn natural_room(
    before: &[(usize, f32)],
    line: &ShapedLine,
    marker: &std::ops::Range<usize>,
) -> f32 {
    let xs: Vec<f32> = before.iter().map(|&(_, x)| x).collect();
    let low = xs_of(before, marker).into_iter().fold(f32::MAX, f32::min);
    let high = xs_of(before, marker).into_iter().fold(f32::MIN, f32::max);
    let to = xs
        .iter()
        .copied()
        .filter(|&x| x > high + 0.01)
        .fold(f32::from(line.width()), f32::min);
    to - low
}

fn xs_of(glyphs: &[(usize, f32)], marker: &std::ops::Range<usize>) -> Vec<f32> {
    glyphs
        .iter()
        .filter(|(index, _)| marker.contains(index))
        .map(|&(_, x)| x)
        .collect()
}

fn marker_x_before(before: &[(usize, f32)], marker: &std::ops::Range<usize>) -> f32 {
    xs_of(before, marker).into_iter().fold(f32::MAX, f32::min)
}

/// How far apart the marker's own glyphs stand.
fn room_of(before: &[(usize, f32)], marker: &std::ops::Range<usize>) -> f32 {
    let xs = xs_of(before, marker);
    xs.iter().copied().fold(f32::MIN, f32::max) - xs.iter().copied().fold(f32::MAX, f32::min)
}

// The page: keys, the pointer, states and where pins are drawn ---------------

use estel_ui::prose::frame::PaintItem;
use estel_ui::prose::geometry::RowPoints;
use estel_ui::prose::layout::VisualRow;
use estel_ui::prose::pins::{
    BAR_HEIGHT, BAR_WIDTH, HEAD_DIAMETER, Side, bar_device_pixels, pin_shape,
};

use super::caret::{head, key, open};
use super::common::activate;
use super::edit::{blocks, type_text};
use super::page::Page;
use super::pointer::{down, point_of, up};

const WIDE: f32 = 100_000.0;

fn with_text(text: &str) -> Page {
    let mut page = open(&[("a.md".into(), text.to_owned())]);
    activate(&mut page);
    page
}

/// What the page is editing: the marker's bytes, when one is open.
fn editing(page: &Page) -> Option<std::ops::Range<usize>> {
    page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).editing(cx).map(|(_, range)| range)
    })
}

fn history(page: &Page) -> usize {
    page.view.read_with(&page.cx, |window, cx| {
        window.session().read(cx).history().transactions().len()
    })
}

fn rows_laid(page: &Page) -> Vec<std::rc::Rc<estel_ui::prose::layout::BlockLayout>> {
    page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).cached_layouts()
    })
}

fn visual_rows(page: &Page) -> Vec<VisualRow> {
    rows_laid(page)
        .iter()
        .flat_map(|layout| layout.rows.iter().cloned())
        .collect()
}

fn pins_of(page: &Page) -> Vec<(std::ops::Range<usize>, bool)> {
    visual_rows(page)
        .iter()
        .flat_map(|row| {
            row.pins
                .iter()
                .map(|pin| (pin.range.clone(), pin.collapsed))
        })
        .collect()
}

fn pin_items(page: &Page) -> Vec<(f32, Hsla)> {
    page.view.read_with(&page.cx, |window, cx| {
        window
            .prose()
            .read(cx)
            .paint_items()
            .iter()
            .filter_map(|item| match item {
                PaintItem::Pin { left, color, .. } => Some((*left, *color)),
                _ => None,
            })
            .collect()
    })
}

use gpui_kit::Hsla;

#[test]
fn a_collapsed_marker_is_one_pin_ten_pixels_wide_and_its_bytes_are_never_cut() {
    let page = with_text("Alpha [TODO: a long note] beta [Retcon] gamma.\n");
    let rows = visual_rows(&page);
    assert_eq!(rows.len(), 1);
    let points = RowPoints::new(&rows[0]);
    for (range, collapsed) in pins_of(&page) {
        assert!(collapsed);
        let wide = points.caret_x(range.end, WIDE) - points.caret_x(range.start, WIDE);
        near(wide, FOOTPRINT);
        // No place of the row lies inside the marker.
        assert!(
            points
                .bytes()
                .iter()
                .all(|&byte| byte <= range.start || byte >= range.end),
            "a caret stop inside {range:?}"
        );
    }
    assert_eq!(pin_items(&page).len(), 2);
}

#[test]
fn a_pin_changes_no_row_pitch_row_position_or_block_height() {
    let plain = with_text("Alpha beta gamma.\n\nSecond paragraph here.\n\nThird.\n");
    let pinned = with_text("Alpha [TODO] gamma.\n\nSecond [Retcon: x] here.\n\nThird.\n");
    let ys = |page: &Page| -> Vec<(f32, f32)> {
        page.view.read_with(&page.cx, |window, cx| {
            window
                .prose()
                .read(cx)
                .rows()
                .iter()
                .map(|row| (row.y, row.height))
                .collect()
        })
    };
    assert_eq!(ys(&plain), ys(&pinned));
}

#[test]
fn a_pin_that_would_cross_the_end_of_a_row_moves_down_whole() {
    let mut page = with_text("Alpha beta gamma [Retcon: an unusually long note] delta epsilon.\n");
    for width in (260..700).step_by(7) {
        page.resize(width as f32 + 60.0, 600.0);
        for row in visual_rows(&page) {
            for pin in &row.pins {
                assert!(
                    row.range.start <= pin.range.start && pin.range.end <= row.range.end,
                    "{:?} is cut by the row {:?} at {width}",
                    pin.range,
                    row.range
                );
            }
        }
    }
}

#[test]
fn right_before_a_pin_opens_it_after_its_bracket_and_left_after_it_opens_it_before_the_bracket() {
    let mut page = with_text("a [TODO] b\n");
    key(&mut page, "right right");
    assert_eq!(head(&page), (0, 0, 2));
    assert_eq!(
        editing(&page),
        None,
        "a caret before the pin does not open it"
    );
    key(&mut page, "right");
    assert_eq!(head(&page), (0, 0, 3), "after the bracket");
    assert_eq!(editing(&page), Some(2..8));
    key(&mut page, "escape");
    assert_eq!(head(&page), (0, 0, 8));
    assert_eq!(editing(&page), None);
    key(&mut page, "left");
    assert_eq!(head(&page), (0, 0, 7), "before the closing bracket");
    assert_eq!(editing(&page), Some(2..8));
    assert_eq!(history(&page), 0, "opening and closing write nothing");
}

#[test]
fn the_keys_that_are_not_the_plain_arrows_go_past_a_pin_and_never_open_it() {
    for keys in [
        "end",
        "home",
        "ctrl-right",
        "ctrl-left",
        "ctrl-end",
        "ctrl-home",
        "down",
        "up",
    ] {
        let mut page = with_text("a [TODO] b [Retcon: c] d\n");
        key(&mut page, "right right");
        key(&mut page, keys);
        key(&mut page, keys);
        assert_eq!(editing(&page), None, "{keys}");
        let (_, _, byte) = head(&page);
        for (range, _) in pins_of(&page) {
            assert!(
                byte <= range.start || byte >= range.end,
                "{keys} stopped in {range:?} at {byte}"
            );
        }
    }
}

#[test]
fn a_word_step_over_a_pin_lands_on_its_edge() {
    let mut page = with_text("one [TODO] two\n");
    key(&mut page, "ctrl-right ctrl-right");
    let (_, _, byte) = head(&page);
    assert!(byte <= 4 || byte >= 10, "{byte}");
    key(&mut page, "end ctrl-left ctrl-left");
    let (_, _, byte) = head(&page);
    assert!(byte <= 4 || byte >= 10, "{byte}");
    assert_eq!(editing(&page), None);
}

#[test]
fn a_selection_grown_with_shift_crosses_a_pin_as_a_whole() {
    let mut page = with_text("a [TODO] b\n");
    key(&mut page, "right right shift-right");
    assert_eq!(editing(&page), None);
    assert_eq!(head(&page), (0, 0, 8));
    key(&mut page, "shift-left");
    assert_eq!(head(&page), (0, 0, 2));
}

#[test]
fn backspace_and_delete_next_to_a_pin_open_it_and_delete_nothing() {
    let mut page = with_text("a [TODO] b\n");
    key(&mut page, "end left left");
    assert_eq!(head(&page), (0, 0, 8));
    assert_eq!(editing(&page), None);
    key(&mut page, "backspace");
    assert_eq!(blocks(&page, 0), ["p:a [TODO] b"]);
    assert_eq!(editing(&page), Some(2..8));
    assert_eq!(head(&page), (0, 0, 7));
    assert_eq!(history(&page), 0);
    key(&mut page, "escape");
    key(&mut page, "left");
    key(&mut page, "escape");
    // The caret is after the pin: Backspace again, with the word key too.
    key(&mut page, "ctrl-backspace");
    assert_eq!(blocks(&page, 0), ["p:a [TODO] b"]);
    assert_eq!(editing(&page), Some(2..8));
    key(&mut page, "escape home right right");
    assert_eq!(head(&page), (0, 0, 2));
    key(&mut page, "delete");
    assert_eq!(blocks(&page, 0), ["p:a [TODO] b"]);
    assert_eq!(editing(&page), Some(2..8));
    assert_eq!(head(&page), (0, 0, 3));
    key(&mut page, "escape home right right ctrl-delete");
    assert_eq!(blocks(&page, 0), ["p:a [TODO] b"]);
    assert_eq!(editing(&page), Some(2..8));
    assert_eq!(history(&page), 0);
}

#[test]
fn a_word_delete_stops_at_a_pin_and_never_removes_one() {
    let mut page = with_text("[TODO] word\n");
    key(&mut page, "end ctrl-backspace");
    assert_eq!(blocks(&page, 0), ["p:[TODO] "]);
    key(&mut page, "ctrl-backspace");
    assert_eq!(blocks(&page, 0), ["p:[TODO]"]);
    assert_eq!(editing(&page), None);
    let mut page = with_text("word [TODO]\n");
    key(&mut page, "home ctrl-delete");
    assert_eq!(blocks(&page, 0), ["p: [TODO]"]);
    key(&mut page, "ctrl-delete");
    assert_eq!(blocks(&page, 0), ["p:[TODO]"]);
    assert_eq!(editing(&page), None);
}

#[test]
fn a_selection_over_a_pin_is_deleted_with_it() {
    let mut page = with_text("a [TODO] b\n");
    key(&mut page, "right right shift-right backspace");
    assert_eq!(blocks(&page, 0), ["p:a  b"]);
}

#[test]
fn typing_the_closing_bracket_opens_the_marker_and_space_closes_it_after_its_own_step() {
    let mut page = with_text("");
    type_text(&mut page, "x [TODO :");
    assert_eq!(editing(&page), None);
    type_text(&mut page, "]");
    assert_eq!(blocks(&page, 0), ["p:x [TODO :]"]);
    assert_eq!(editing(&page), Some(2..10), "the closing bracket opens it");
    let before = history(&page);
    type_text(&mut page, " ");
    assert_eq!(editing(&page), None);
    assert_eq!(
        blocks(&page, 0),
        ["p:x [TODO] "],
        "normalised, then the space"
    );
    assert_eq!(history(&page), before + 2, "a step for each");
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0), ["p:x [TODO]"]);
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0), ["p:x [TODO :]"]);
    assert_eq!(editing(&page), None, "undo clears the open marker");
}

#[test]
fn enter_after_the_closing_bracket_closes_the_marker_and_then_splits() {
    let mut page = with_text("");
    type_text(&mut page, "[TODO: note]");
    assert_eq!(editing(&page), Some(0..12));
    key(&mut page, "enter");
    assert_eq!(blocks(&page, 0), ["p:[TODO: note]", "p:"]);
    assert_eq!(editing(&page), None);
}

#[test]
fn escape_closes_an_open_marker_with_the_caret_after_it_and_does_nothing_otherwise() {
    let mut page = with_text("a [Todo: x] b\n");
    key(&mut page, "escape");
    assert_eq!(head(&page), (0, 0, 0));
    assert_eq!(history(&page), 0);
    key(&mut page, "right right right");
    assert_eq!(editing(&page), Some(2..11));
    key(&mut page, "escape");
    assert_eq!(editing(&page), None);
    assert_eq!(head(&page), (0, 0, 11));
    assert_eq!(history(&page), 0, "a marker with a note needs no step");
}

#[test]
fn a_marker_with_an_empty_note_loses_its_colon_in_a_step_of_its_own_when_it_closes() {
    let mut page = with_text("a [Todo : ] b\n");
    key(&mut page, "right right right");
    assert_eq!(editing(&page), Some(2..11));
    key(&mut page, "escape");
    assert_eq!(blocks(&page, 0), ["p:a [Todo] b"]);
    assert_eq!(head(&page), (0, 0, 8));
    assert_eq!(history(&page), 1);
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0), ["p:a [Todo : ] b"]);
    assert_eq!(editing(&page), None);
}

#[test]
fn the_caret_leaving_an_open_marker_closes_it_and_carries_the_caret_through_the_step() {
    let mut page = with_text("a [TODO:] b\n");
    key(&mut page, "right right right");
    assert_eq!(editing(&page), Some(2..9));
    key(&mut page, "end");
    assert_eq!(editing(&page), None);
    assert_eq!(blocks(&page, 0), ["p:a [TODO] b"]);
    assert_eq!(head(&page), (0, 0, 12 - 2));
    let mut page = with_text("a [TODO: note] b\n");
    key(&mut page, "right right right home");
    assert_eq!(editing(&page), None);
    assert_eq!(history(&page), 0);
}

#[test]
fn an_arrow_that_comes_to_rest_on_an_edge_closes_the_marker_and_one_that_stays_inside_does_not() {
    let mut page = with_text("a [TODO: note] b\n");
    key(&mut page, "right right right");
    assert_eq!(head(&page), (0, 0, 3));
    key(&mut page, "right");
    assert_eq!(editing(&page), Some(2..14), "inside stays open");
    key(&mut page, "left left");
    assert_eq!(head(&page), (0, 0, 2));
    assert_eq!(
        editing(&page),
        None,
        "the place before the bracket is outside"
    );
    // From the pin, one arrow opens it again.
    key(&mut page, "right");
    assert_eq!(editing(&page), Some(2..14));
    assert_eq!(head(&page), (0, 0, 3));
    key(&mut page, "left");
    assert_eq!(editing(&page), None);
    assert_eq!(head(&page), (0, 0, 2));
    key(&mut page, "left");
    assert_eq!(head(&page), (0, 0, 1));
    assert_eq!(editing(&page), None);
}

#[test]
fn a_selection_grown_out_of_an_open_marker_closes_it_and_its_inner_end_moves_to_the_edge() {
    let mut page = with_text("a [TODO: note] b\n");
    key(&mut page, "right right right right");
    key(&mut page, "shift-home");
    assert_eq!(editing(&page), None);
    let ends = super::caret::ends(&page);
    assert_eq!(ends.head, (0, 0, 0));
    assert_eq!(
        ends.anchor,
        (0, 0, 2),
        "the end left inside went to the edge"
    );
    let mut page = with_text("a [TODO: note] b\n");
    key(&mut page, "right right right right");
    key(&mut page, "shift-end");
    let ends = super::caret::ends(&page);
    assert_eq!(ends.anchor, (0, 0, 14));
    assert_eq!(ends.head, (0, 0, 16));
}

#[test]
fn undo_and_redo_clear_the_open_marker_without_a_step_of_their_own() {
    let mut page = with_text("a b\n");
    type_text(&mut page, "[TODO:]");
    assert_eq!(editing(&page), Some(0..7));
    let steps = history(&page);
    key(&mut page, "ctrl-z");
    assert_eq!(editing(&page), None);
    assert_eq!(
        history(&page),
        steps,
        "undo moves in the history and adds nothing"
    );
    key(&mut page, "ctrl-y");
    assert_eq!(editing(&page), None);
    assert_eq!(blocks(&page, 0), ["p:[TODO:]a b"]);
}

#[test]
fn format_keys_do_nothing_in_an_open_marker() {
    let mut page = with_text("a [TODO: note] b\n");
    key(&mut page, &"right ".repeat(9));
    key(&mut page, "ctrl-b");
    type_text(&mut page, "x");
    assert_eq!(blocks(&page, 0), ["p:a [TODO: xnote] b"]);
    key(&mut page, "ctrl-s");
    let saved = std::fs::read_to_string(page.folder.path().join("a.md")).expect("the file");
    assert_eq!(saved, "a [TODO: xnote] b\n");
}

#[test]
fn a_click_on_a_pin_opens_it_with_the_caret_before_the_closing_bracket() {
    let mut page = with_text("a [TODO] b\n");
    let (x, y) = pin_point(&page);
    down(&mut page, (x, y), 1);
    up(&mut page, (x, y), 1);
    assert_eq!(editing(&page), Some(2..8));
    assert_eq!(head(&page), (0, 0, 7));
    assert_eq!(history(&page), 0);
    // A click elsewhere closes it.
    let away = point_of(&page, 0, 0, 0);
    down(&mut page, away, 1);
    up(&mut page, away, 1);
    assert_eq!(editing(&page), None);
}

/// The middle of the first pin's bar, in the pane.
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

#[test]
fn a_pin_is_drawn_brighter_under_the_pointer_and_as_it_was_after() {
    let mut page = with_text("a [TODO] b\n");
    let (x, y) = pin_point(&page);
    let plain = pin_items(&page)[0].1;
    hover(&mut page, (x, y));
    let over = pin_items(&page)[0].1;
    assert_ne!(plain, over);
    assert!(over.l >= plain.l, "brighter");
    hover(&mut page, (x + 300.0, y));
    assert_eq!(pin_items(&page)[0].1, plain);
}

fn hover(page: &mut Page, at: (f32, f32)) {
    use gpui_kit::test::TestWindowExt;
    let (ox, oy) = page.with_window(|window, _| {
        let bounds = window.find("prose-editor").bounds();
        (f32::from(bounds.origin.x), f32::from(bounds.origin.y))
    });
    let position = gpui_kit::point(gpui_kit::px(ox + at.0), gpui_kit::px(oy + at.1));
    page.with_window(|window, cx| {
        use gpui_kit::InputEvent;
        window.dispatch_event(
            gpui_kit::MouseMoveEvent {
                position,
                pressed_button: None,
                modifiers: gpui_kit::Modifiers::default(),
            }
            .to_platform_input(),
            cx,
        );
    });
    page.frame();
}

#[test]
fn an_open_marker_shows_its_source_on_a_tint_and_no_pin() {
    let mut page = with_text("a [TODO: note] b\n");
    assert_eq!(pin_items(&page).len(), 1);
    key(&mut page, "right right right");
    page.frame();
    assert!(pin_items(&page).is_empty(), "no pin while it is open");
    let rows = page.rows_text();
    assert!(rows.contains("[TODO: note]"), "{rows}");
    assert_eq!(pins_of(&page), [(2..14, false)]);
    let tints = page.view.read_with(&page.cx, |window, cx| {
        window
            .prose()
            .read(cx)
            .paint_items()
            .iter()
            .filter(|item| matches!(item, PaintItem::Tint { .. }))
            .count()
    });
    assert_eq!(tints, 1, "the tint behind the source");
    key(&mut page, "escape");
    page.frame();
    assert_eq!(pin_items(&page).len(), 1);
}

#[test]
fn the_pin_is_the_shape_of_the_design_at_every_scale() {
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        let mut widths = Vec::new();
        for left in [0.0_f32, 13.37, 101.3, 640.9] {
            let shape = pin_shape(left, 100.0, 28.875, 16.5, scale, Side::Right);
            let [x0, x1, y0, y1] = shape.bar;
            for edge in [x0, x1, y0, y1] {
                assert_eq!(edge, edge.round(), "{edge} is on a device pixel at {scale}");
            }
            widths.push(x1 - x0);
            near(y1 - y0, (BAR_HEIGHT * scale).round());
            // The head is a round dot centred on the top of the bar.
            let (cx, cy, radius) = shape.head;
            near(radius * 2.0, HEAD_DIAMETER);
            near(cx * scale, (x0 + x1) / 2.0);
            near(cy * scale, y0);
            // The head, the nib and the bar move together: every outline point
            // lies in the bar's own device-pixel frame.
            for (px_x, px_y) in &shape.outline {
                assert!(px_x * scale >= x0 - 0.5 - 0.0001 * scale);
                assert!(px_y * scale >= y0 - 0.0001 * scale);
            }
        }
        assert!(
            widths.windows(2).all(|pair| pair[0] == pair[1]),
            "one bar width at {scale}: {widths:?}"
        );
        assert_eq!(widths[0], bar_device_pixels(scale));
        assert_eq!(widths[0], (BAR_WIDTH * scale).floor().max(1.0));
    }
}

#[test]
fn the_left_pin_is_the_right_one_mirrored() {
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        let right = pin_shape(10.0, 50.0, 28.875, 16.5, scale, Side::Right);
        let left = pin_shape(10.0, 50.0, 28.875, 16.5, scale, Side::Left);
        assert_eq!(right.bar, left.bar);
        assert_eq!(right.head, left.head);
        let centre = (right.bar[0] + right.bar[1]) / 2.0 / scale;
        let mut mirrored: Vec<(f32, f32)> = right
            .outline
            .iter()
            .map(|&(x, y)| (2.0 * centre - x, y))
            .collect();
        let mut own = left.outline.clone();
        let key = |a: &(f32, f32), b: &(f32, f32)| a.partial_cmp(b).expect("numbers");
        mirrored.sort_by(key);
        own.sort_by(key);
        for (a, b) in mirrored.iter().zip(&own) {
            near(a.0, b.0);
            near(a.1, b.1);
        }
    }
}

#[test]
fn the_hit_area_of_a_pin_is_twelve_pixels_wide_and_twenty_tall() {
    let (left, top, right, bottom) = estel_ui::prose::pins::hit_area(
        100.0,
        0.0,
        28.875,
        16.5,
        estel_ui::prose::pins::Pane::default(),
    );
    near(right - left, 12.0);
    near(bottom - top, 20.0);
}

fn typed(page: &mut Page, text: &str) {
    use gpui_kit::ElementInputHandler;
    use gpui_kit::test::{TestInput, TestWindowExt};
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    page.with_window(|window, cx| {
        let bounds = window.find("prose-editor").bounds();
        let mut input = TestInput::new(ElementInputHandler::new(bounds, prose), window);
        for c in text.chars() {
            input.commit_text(&c.to_string(), cx);
        }
    });
    page.cx.run_until_parked();
    page.frame();
}

#[test]
fn characters_typed_one_by_one_open_the_marker_at_its_closing_bracket_and_close_it_after_it() {
    let mut page = with_text("");
    typed(&mut page, "[TODO: a note]");
    assert_eq!(editing(&page), Some(0..14));
    assert!(pin_items(&page).is_empty());
    typed(&mut page, " ");
    assert_eq!(editing(&page), None);
    assert_eq!(pin_items(&page).len(), 1);
    assert_eq!(blocks(&page, 0), ["p:[TODO: a note] "]);
    typed(&mut page, "and [QUERY]");
    assert_eq!(editing(&page), None, "an unregistered name is prose");
    assert_eq!(pin_items(&page).len(), 1);
}

#[test]
fn a_backslash_typed_before_a_marker_keeps_it_plain_text_with_no_pin() {
    let mut page = with_text("");
    typed(&mut page, "\\[TODO]");
    assert_eq!(editing(&page), None);
    assert!(pin_items(&page).is_empty());
    assert_eq!(pins_of(&page), [] as [(std::ops::Range<usize>, bool); 0]);
}

fn pin_geometry(page: &Page) -> Vec<estel_ui::prose::frame::PinGeometry> {
    page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).pin_geometry().to_vec()
    })
}

fn row_geometry(page: &Page) -> Vec<(f32, f32, f32, f32)> {
    page.view.read_with(&page.cx, |window, cx| {
        window
            .prose()
            .read(cx)
            .rows()
            .iter()
            .map(|row| (row.x, row.y, row.width, row.height))
            .collect()
    })
}

#[test]
fn the_frame_says_where_each_marker_is_and_what_it_shows() {
    use estel_ui::prose::frame::PinState;
    let mut page = with_text("a [TODO] b [Retcon: note] c\n");
    let pins = pin_geometry(&page);
    assert_eq!(pins.len(), 2);
    assert!(pins.iter().all(|pin| pin.state == PinState::Collapsed));
    assert!(pins.iter().all(|pin| (pin.width - FOOTPRINT).abs() < 0.01));
    assert_eq!((pins[0].kind, pins[1].kind), (0, 1));
    let (x, y) = pin_point(&page);
    hover(&mut page, (x, y));
    let over = pin_geometry(&page);
    assert_eq!(over[0].state, PinState::Hover);
    assert_eq!(over[1].state, PinState::Collapsed);
    key(&mut page, "right right right");
    let open = pin_geometry(&page);
    assert_eq!(open.len(), 2);
    assert_eq!(open[0].state, PinState::Editing);
    assert!(open[0].width > FOOTPRINT, "the source is wider than a pin");
}

#[test]
fn hovering_moves_no_pixel_of_the_prose_and_none_of_the_pin() {
    let mut page = with_text("a [TODO] b [Retcon: note] c\n\nsecond paragraph\n");
    let rows = row_geometry(&page);
    let before = pin_geometry(&page);
    let (x, y) = pin_point(&page);
    hover(&mut page, (x, y));
    assert_eq!(row_geometry(&page), rows);
    let during = pin_geometry(&page);
    for (a, b) in before.iter().zip(&during) {
        assert_eq!((a.x, a.y, a.width, a.height), (b.x, b.y, b.width, b.height));
    }
}

#[test]
fn a_pin_in_a_selection_is_filled_over_its_whole_room_and_drawn_over_the_fill() {
    let mut page = with_text("a [TODO] b\n");
    key(&mut page, "ctrl-a");
    page.frame();
    let items = page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).paint_items().to_vec()
    });
    let fills: Vec<(f32, f32)> = items
        .iter()
        .filter_map(|item| match item {
            PaintItem::Fill { left, right, .. } => Some((*left, *right)),
            _ => None,
        })
        .collect();
    let pin = pin_geometry(&page)[0].clone();
    assert!(
        fills
            .iter()
            .any(|&(left, right)| left <= pin.x + 0.01 && right >= pin.x + pin.width - 0.01),
        "one fill covers {pin:?}: {fills:?}"
    );
    let fill_at = items
        .iter()
        .position(|item| matches!(item, PaintItem::Fill { .. }))
        .expect("a fill");
    let pin_at = items
        .iter()
        .position(|item| matches!(item, PaintItem::Pin { .. }))
        .expect("a pin");
    assert!(fill_at < pin_at, "the pin is painted after the fill");
}

fn laid(
    system: &gpui_kit::WindowTextSystem,
    markdown: &str,
    editing: Option<usize>,
) -> estel_ui::prose::layout::BlockLayout {
    use estel_ui::prose::layout::{LayoutContext, layout_block_with};
    use estel_ui::prose::typography::{ParagraphStyle, Typography};
    use estel_ui::theme::{Theme, ThemeName};
    let blocks = super::common::blocks_of(markdown);
    let theme = Theme::new(ThemeName::SlateDark);
    layout_block_with(
        &blocks[0],
        &LayoutContext {
            text: system,
            typography: &Typography::STANDARD,
            style: ParagraphStyle::WebSerialBlock,
            theme: &theme,
            column: 700.0,
            notes: estel_ui::prose::notes::Notes::OFF,
        },
        editing,
    )
}

fn font_at(row: &VisualRow, byte: usize) -> gpui_kit::FontId {
    row.pieces[0]
        .line
        .runs
        .iter()
        .find(|run| run.glyphs.iter().any(|glyph| glyph.index == byte))
        .unwrap_or_else(|| panic!("a glyph for byte {byte}"))
        .font_id
}

#[test]
fn the_source_of_an_open_marker_is_monospace_and_the_text_around_it_is_not() {
    let system = text_system();
    let mono = system.resolve_font(&super::common::font_of("JetBrains Mono", 400.0, false));
    let body = system.resolve_font(&super::common::font_of("Merriweather", 400.0, false));
    let open = laid(&system, "Alpha [TODO: note] beta\n", Some(6));
    let row = &open.rows[0];
    assert_eq!(font_at(row, 8), mono);
    assert_eq!(font_at(row, 0), body);
    assert_eq!(font_at(row, 19), body);
    assert!(!row.pins[0].collapsed);
    let shut = laid(&system, "Alpha [TODO: note] beta\n", None);
    assert!(shut.rows[0].pins[0].collapsed);
    assert_eq!(shut.rows.len(), open.rows.len());
    near(shut.rows[0].height, open.rows[0].height);
}

#[test]
fn a_pin_is_in_headings_quotes_and_items_and_not_in_source_text_or_an_escaped_marker() {
    let system = text_system();
    for markdown in [
        "# a [TODO] b\n",
        "> a [TODO] b\n",
        "- a [TODO] b\n",
        "a [TODO] b\n",
    ] {
        let layout = laid(&system, markdown, None);
        assert_eq!(layout.rows[0].pins.len(), 1, "{markdown:?}");
    }
    for markdown in [
        "```\na [TODO] b\n```\n",
        "a \\[TODO] b\n",
        "a [QUERY] [REDACTED] [b] c\n",
    ] {
        let layout = laid(&system, markdown, None);
        assert!(
            layout.rows.iter().all(|row| row.pins.is_empty()),
            "{markdown:?}"
        );
    }
}

#[test]
fn a_pin_in_right_to_left_text_takes_its_room_and_the_caret_never_stops_inside_it() {
    let system = text_system();
    let text = "\u{5e9}\u{5dc}\u{5d5}\u{5dd} [TODO] \u{5e2}\u{5d5}\u{5dc}\u{5dd}\n";
    let layout = laid(&system, text, None);
    let row = &layout.rows[0];
    assert_eq!(row.pins.len(), 1);
    let range = row.pins[0].range.clone();
    let points = RowPoints::new(row);
    near(
        (points.caret_x(range.end, WIDE) - points.caret_x(range.start, WIDE)).abs(),
        FOOTPRINT,
    );
    assert!(
        points
            .bytes()
            .iter()
            .all(|&byte| byte <= range.start || byte >= range.end)
    );
}

fn replace_in_range(page: &mut Page, range: std::ops::Range<usize>, text: &str) {
    use gpui_kit::EntityInputHandler;
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    page.with_window(|window, cx| {
        prose.update(cx, |prose, cx| {
            prose.replace_text_in_range(Some(range), text, window, cx);
        });
    });
    page.cx.run_until_parked();
    page.frame();
}

#[test]
fn the_caret_resting_before_the_opening_bracket_closes_the_marker_and_normalises_it() {
    // A typed marker with an empty note, left backwards to its start.
    let mut page = with_text("");
    type_text(&mut page, "[TODO:]");
    assert_eq!(editing(&page), Some(0..7));
    key(&mut page, &"left ".repeat(6));
    assert_eq!(
        editing(&page),
        Some(0..7),
        "after the bracket is still inside"
    );
    assert_eq!(head(&page), (0, 0, 1));
    let steps = history(&page);
    key(&mut page, "left");
    assert_eq!(editing(&page), None);
    assert_eq!(blocks(&page, 0), ["p:[TODO]"]);
    assert_eq!(head(&page), (0, 0, 0));
    assert_eq!(
        history(&page),
        steps + 1,
        "the colon goes in a step of its own"
    );
    type_text(&mut page, "x");
    assert_eq!(blocks(&page, 0), ["p:x[TODO]"]);
    assert_eq!(pins_of(&page), [(1..7, true)]);
    key(&mut page, "ctrl-s");
    let saved = std::fs::read_to_string(page.folder.path().join("a.md")).expect("the file");
    assert_eq!(saved, "x[TODO]\n");

    // The same in the middle of a line, then a key that deletes backwards.
    let mut page = with_text("ab [TODO:] c\n");
    key(&mut page, "right right right right");
    assert_eq!(editing(&page), Some(3..10));
    key(&mut page, "left");
    assert_eq!(editing(&page), None);
    assert_eq!(blocks(&page, 0), ["p:ab [TODO] c"]);
    assert_eq!(head(&page), (0, 0, 3));
    key(&mut page, "backspace");
    assert_eq!(blocks(&page, 0), ["p:ab[TODO] c"]);
    key(&mut page, "ctrl-s");
    let saved = std::fs::read_to_string(page.folder.path().join("a.md")).expect("the file");
    assert_eq!(saved, "ab[TODO] c\n");
}

#[test]
fn a_marker_with_a_note_closes_at_the_start_edge_with_no_step() {
    let mut page = with_text("ab [TODO: n] c\n");
    key(&mut page, "right right right right");
    assert_eq!(editing(&page), Some(3..12));
    key(&mut page, "left");
    assert_eq!(editing(&page), None);
    assert_eq!(head(&page), (0, 0, 3));
    assert_eq!(history(&page), 0);
    key(&mut page, "backspace");
    assert_eq!(blocks(&page, 0), ["p:ab[TODO: n] c"]);
}

#[test]
fn a_caret_that_moves_past_the_place_after_the_closing_bracket_closes_the_marker() {
    for (text, note) in [("a [TODO: n] b\n", true), ("a [TODO:] b\n", false)] {
        // Right from before the closing bracket.
        let mut page = with_text(text);
        key(&mut page, "right right right");
        let opened = editing(&page).expect("open");
        let end = opened.end;
        let to_go = end - 1 - head(&page).2;
        key(&mut page, &"right ".repeat(to_go));
        assert_eq!(head(&page).2, end - 1);
        assert_eq!(
            editing(&page),
            Some(opened.clone()),
            "before the bracket is inside"
        );
        let steps = history(&page);
        key(&mut page, "right");
        assert_eq!(
            editing(&page),
            Some(opened.clone()),
            "right after the bracket is still in it"
        );
        assert_eq!(head(&page).2, end, "{text:?}");
        key(&mut page, "right");
        assert_eq!(editing(&page), None, "{text:?}");
        assert_eq!(head(&page).2, if note { end + 1 } else { end }, "{text:?}");
        assert_eq!(history(&page), steps + usize::from(!note), "{text:?}");
        // From a pin, Left from after opens it again in one step.
        key(&mut page, "left left");
        assert!(editing(&page).is_some(), "{text:?}");
    }
    // End, with the marker last in its line: the caret is right after the
    // bracket, and the marker stays open.
    for text in ["a [TODO: n]\n", "a [TODO:]\n"] {
        let mut page = with_text(text);
        key(&mut page, "right right right");
        let opened = editing(&page).expect("open");
        key(&mut page, "end");
        assert_eq!(editing(&page), Some(opened.clone()), "{text:?}");
        assert_eq!(head(&page).2, opened.end, "{text:?}");
        assert_eq!(blocks(&page, 0), [format!("p:{}", text.trim_end())]);
    }
}

#[test]
fn whatever_key_moves_the_caret_an_open_marker_has_it_inside_or_right_after_it() {
    for text in [
        "a [TODO: n] b\n",
        "a [TODO:] b\n",
        "[Retcon: a few words here]\n",
    ] {
        for keys in [
            "ctrl-right",
            "ctrl-left",
            "right",
            "left",
            "end",
            "home",
            "down",
            "up",
        ] {
            let mut page = with_text(text);
            key(&mut page, "right right right");
            for _ in 0..30 {
                key(&mut page, keys);
                if let Some(range) = editing(&page) {
                    let at = head(&page).2;
                    assert!(
                        range.start < at && at <= range.end,
                        "{text:?} {keys}: caret {at} in {range:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_state_of_a_just_typed_closing_bracket_stays_open_until_a_key_or_a_move_ends_it() {
    for note in ["[TODO: n]", "[TODO:]"] {
        let normalised = if note == "[TODO:]" { "[TODO]" } else { note };
        // Space and Enter leave it first.
        let mut page = with_text("");
        type_text(&mut page, note);
        assert_eq!(editing(&page), Some(0..note.len()), "{note}");
        type_text(&mut page, " ");
        assert_eq!(editing(&page), None);
        assert_eq!(blocks(&page, 0), [format!("p:{normalised} ")]);
        // Esc.
        let mut page = with_text("");
        type_text(&mut page, note);
        key(&mut page, "escape");
        assert_eq!(editing(&page), None);
        assert_eq!(blocks(&page, 0), [format!("p:{normalised}")]);
        assert_eq!(head(&page), (0, 0, normalised.len()));
        // A move away: Home.
        let mut page = with_text("");
        type_text(&mut page, note);
        assert!(editing(&page).is_some(), "{note}");
        key(&mut page, "home");
        assert!(editing(&page).is_none(), "{note}: home closes the marker");
        assert_eq!(blocks(&page, 0), [format!("p:{normalised}")], "{note}");
        // A key that leaves the caret right after the bracket keeps it open.
        for stays in ["end", "right", "ctrl-right"] {
            let mut page = with_text("");
            type_text(&mut page, note);
            key(&mut page, stays);
            assert_eq!(editing(&page), Some(0..note.len()), "{note} {stays}");
            assert_eq!(blocks(&page, 0), [format!("p:{note}")], "{note} {stays}");
        }
        // Left stays inside it.
        let mut page = with_text("");
        type_text(&mut page, note);
        key(&mut page, "left");
        assert_eq!(editing(&page), Some(0..note.len()));
    }
}

#[test]
fn an_edit_that_moves_an_open_marker_leaves_it_edited_or_closes_it_normalised() {
    // An edit before it, by a replacement with a range: the marker is left,
    // so it goes back to a pin by the ordinary path.
    let mut page = with_text("ab [TODO:] c\n");
    key(&mut page, "right right right right");
    assert_eq!(editing(&page), Some(3..10));
    let steps = history(&page);
    replace_in_range(&mut page, 0..2, "xyz");
    assert_eq!(editing(&page), None);
    assert_eq!(blocks(&page, 0), ["p:xyz [TODO] c"], "normalised");
    assert_eq!(history(&page), steps + 2, "the edit, then the colon");
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0), ["p:xyz [TODO:] c"]);
    assert_eq!(editing(&page), None);
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0), ["p:ab [TODO:] c"]);
    key(&mut page, "ctrl-y ctrl-y");
    assert_eq!(blocks(&page, 0), ["p:xyz [TODO] c"]);
    assert_eq!(editing(&page), None);

    // A marker with a note: closed, no step for it.
    let mut page = with_text("ab [TODO: n] c\n");
    key(&mut page, "right right right right");
    let steps = history(&page);
    replace_in_range(&mut page, 0..2, "xyz");
    assert_eq!(editing(&page), None);
    assert_eq!(blocks(&page, 0), ["p:xyz [TODO: n] c"]);
    assert_eq!(history(&page), steps + 1);

    // A join: the block before it goes, the marker lands in the block before.
    let mut page = with_text("a\n\nb [TODO:] c\n");
    key(&mut page, "down right right right");
    assert!(editing(&page).is_some(), "{:?}", blocks(&page, 0));
    replace_in_range(&mut page, 0..2, "z");
    assert_eq!(editing(&page), None);
    assert_eq!(blocks(&page, 0), ["p:zb [TODO] c"]);
}

#[test]
fn a_marker_typed_with_a_format_armed_is_saved_whole_and_the_format_stays_armed() {
    for (armed, delimiter) in [("ctrl-b", "**"), ("ctrl-i", "*"), ("ctrl-shift-x", "~~")] {
        for one_by_one in [true, false] {
            let mut page = with_text("ab\n");
            key(&mut page, "right");
            key(&mut page, armed);
            if one_by_one {
                typed(&mut page, "[TODO]");
            } else {
                type_text(&mut page, "[TODO]");
            }
            assert_eq!(blocks(&page, 0), ["p:a[TODO]b"], "{armed} {one_by_one}");
            assert_eq!(editing(&page), Some(1..7), "open at the closing bracket");
            typed(&mut page, "c");
            assert_eq!(blocks(&page, 0), ["p:a[TODO]cb"]);
            key(&mut page, "ctrl-s");
            let saved = std::fs::read_to_string(page.folder.path().join("a.md")).expect("the file");
            assert_eq!(
                saved,
                format!("a[TODO]{delimiter}c{delimiter}b\n"),
                "{armed}, one by one {one_by_one}"
            );
        }
    }
}

fn pin_at(page: &Page, at: (f32, f32)) -> Option<estel_ui::prose::pins::Hovered> {
    page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).pin_at(at.0, at.1)
    })
}

#[test]
fn both_edges_of_the_hit_area_of_a_pin_hit_and_a_hair_beyond_them_misses() {
    let mut page = with_text("a [TODO] b\n");
    // The area is 6 pixels to each side of the drawn bar's centre and 20 up
    // from the drawn foot of the bar.
    at_scale(&mut page, 1.0);
    let (middle, foot) = drawn_pin(&mut page, 1.0);
    let y = foot - 7.0;
    assert!(pin_at(&page, (middle, y)).is_some());
    assert!(pin_at(&page, (middle - 6.0, y)).is_some(), "the left edge");
    assert!(pin_at(&page, (middle + 6.0, y)).is_some(), "the right edge");
    assert!(pin_at(&page, (middle - 6.01, y)).is_none());
    assert!(pin_at(&page, (middle + 6.01, y)).is_none());
    // The same going up and down the area: 20 pixels, the edges in it.
    let (top, bottom) = (foot - 20.0, foot);
    assert!(pin_at(&page, (middle, top)).is_some(), "the top edge");
    assert!(pin_at(&page, (middle, bottom)).is_some(), "the bottom edge");
    assert!(pin_at(&page, (middle, top - 0.01)).is_none());
    assert!(pin_at(&page, (middle, bottom + 0.01)).is_none());
}

#[test]
fn the_hit_area_is_six_pixels_each_side_of_the_bar_as_drawn_on_every_device_pixel() {
    use estel_ui::prose::pins::{Pane, Side, area_holds, hit_area, pin_shape};
    for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0] {
        for origin in [(0.0, 0.0), (250.3, 10.7), (312.5, 0.0)] {
            // Several fractional places of the pin in its line.
            for step in 0..24 {
                let left = 100.0 + step as f32 * 0.137;
                let top = 40.0 + step as f32 * 0.29;
                let pane = Pane { origin, scale };
                let shape = pin_shape(
                    origin.0 + left,
                    origin.1 + top,
                    28.875,
                    16.5,
                    scale,
                    Side::Right,
                );
                let centre = shape.head.0 - origin.0;
                let foot = shape.bar_logical[3] - origin.1;
                let area = hit_area(left, top, 28.875, 16.5, pane);
                near(area.0, centre - 6.0);
                near(area.2, centre + 6.0);
                near(area.3, foot);
                near(area.3 - area.1, 20.0);
                let y = foot - 7.0;
                // Every device pixel of the window within 6 px of the drawn
                // centre is on the pin; the first one beyond is not.
                let device_centre = shape.head.0 * scale;
                for offset in -40..=40 {
                    let device = (device_centre + offset as f32).round();
                    let x = device / scale - origin.0;
                    let away = (device / scale - shape.head.0).abs();
                    let inside = away <= 6.0 + 1e-3;
                    assert_eq!(
                        area_holds(area, x, y),
                        inside,
                        "scale {scale}, origin {origin:?}, left {left}: {away} from the centre"
                    );
                }
            }
        }
    }
}

/// The pin as it is drawn at the scale the page is at: the centre of its bar
/// and its foot in the pane, from the shape the painter draws. The pane's
/// own place in the window is taken off.
fn drawn_pin(page: &mut Page, scale: f32) -> (f32, f32) {
    use estel_ui::prose::pins::pin_shape;
    use gpui_kit::test::TestWindowExt;
    let (ox, oy) = page.with_window(|window, _| {
        let bounds = window.find("prose-editor").bounds();
        (f32::from(bounds.origin.x), f32::from(bounds.origin.y))
    });
    page.view.read_with(&page.cx, |window, cx| {
        let item = window
            .prose()
            .read(cx)
            .paint_items()
            .iter()
            .find_map(|item| match item {
                PaintItem::Pin {
                    left,
                    top,
                    height,
                    size,
                    side,
                    ..
                } => Some((*left, *top, *height, *size, *side)),
                _ => None,
            })
            .expect("a pin");
        let (left, top, height, size, side) = item;
        let shape = pin_shape(ox + left, oy + top, height, size, scale, side);
        (shape.head.0 - ox, shape.bar_logical[3] - oy)
    })
}

fn at_scale(page: &mut Page, scale: f32) {
    use gpui_kit::VisualTestContext;
    VisualTestContext::from_window(page.handle, &page.cx).simulate_scale_factor_change(scale);
    page.frame();
}

/// Whether a click at `x` opens the pin, at `scale`, on the middle of the
/// bar's height.
fn click_opens(scale: f32, x_from_centre: impl Fn(f32) -> f32) -> bool {
    let mut page = with_text("Alpha beta gamma delta [TODO] omega\n");
    at_scale(&mut page, scale);
    let (centre, foot) = drawn_pin(&mut page, scale);
    let at = (x_from_centre(centre), foot - 7.0);
    down(&mut page, at, 1);
    up(&mut page, at, 1);
    editing(&page).is_some()
}

#[test]
fn a_click_six_pixels_from_the_bar_as_drawn_opens_the_pin_at_every_scale() {
    for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0] {
        // A real pointer lands on a device pixel: the ones within six pixels
        // of the drawn bar's centre are on the pin, on both sides, and the
        // first one beyond is not.
        let step = 1.0 / scale;
        assert!(click_opens(scale, |c| c), "{scale}: the centre");
        assert!(click_opens(scale, |c| c - 6.0), "{scale}: left, 6.0");
        assert!(click_opens(scale, |c| c + 6.0), "{scale}: right, 6.0");
        assert!(
            !click_opens(scale, |c| c - 6.0 - step),
            "{scale}: the first device pixel beyond, left"
        );
        assert!(
            !click_opens(scale, |c| c + 6.0 + step),
            "{scale}: the first device pixel beyond, right"
        );
    }
}

#[test]
fn the_pin_is_brighter_under_the_pointer_six_pixels_from_its_drawn_centre() {
    for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0] {
        let mut page = with_text("Alpha beta gamma delta [TODO] omega\n");
        at_scale(&mut page, scale);
        let plain = pin_items(&page)[0].1;
        let (centre, foot) = drawn_pin(&mut page, scale);
        for (x, over) in [
            (centre - 6.0, true),
            (centre + 6.0, true),
            (centre - 6.0 - 1.0 / scale, false),
            (centre + 6.0 + 1.0 / scale, false),
        ] {
            hover(&mut page, (x, foot - 7.0));
            assert_eq!(
                pin_items(&page)[0].1 != plain,
                over,
                "{scale}: {}",
                x - centre
            );
        }
    }
}

/// Scrolls the page as the wheel does, without the pointer moving (the
/// harness's own wheel puts the pointer on the middle of the page first).
fn wheel(page: &mut Page, delta: f32) {
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    page.with_window(|_, cx| {
        prose.update(cx, |prose, cx| {
            prose.scroll(gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
                gpui_kit::px(0.0),
                gpui_kit::px(delta),
            )));
            cx.notify();
        });
    });
    page.frame();
}

#[test]
fn a_page_that_scrolls_under_a_still_pointer_moves_the_hover_with_it() {
    let filler = "words of the line before\n\n".repeat(6);
    let mut page = with_text(&format!("{filler}a [TODO] b\n\n{filler}{filler}{filler}"));
    // The pin is in the seventh block: the point is the first pin's, the row
    // is that block's.
    let (x, _) = pin_point(&page);
    let y = page.view.read_with(&page.cx, |window, cx| {
        let rows = window.prose().read(cx).rows().to_vec();
        let row = rows
            .iter()
            .find(|row| row.block == Some(6))
            .expect("the row of the pin");
        row.y + row.height / 2.0
    });
    let plain = pin_items(&page)[0].1;
    hover(&mut page, (x, y));
    assert_ne!(pin_items(&page)[0].1, plain, "under the pointer");
    // The page goes up and the pin with it: the pointer has not moved.
    wheel(&mut page, -100.0);
    assert_eq!(pin_items(&page)[0].1, plain, "the pin left the pointer");
    // And back: the pin comes under a pointer that did not move.
    wheel(&mut page, 100.0);
    assert_ne!(pin_items(&page)[0].1, plain, "the pin came back under it");
}

#[test]
fn a_still_pointer_is_checked_again_when_the_scale_changes_under_it() {
    // The pointer rests six pixels from the centre of the bar as it is drawn
    // at 1.0, on the side the bar moves away from at 2.0. Nothing moves the
    // pointer; the scale changes, and the pin is no longer under it.
    let mut page = with_text("Alpha beta gamma delta [TODO] omega\n");
    at_scale(&mut page, 1.0);
    let plain = pin_items(&page)[0].1;
    let (one, foot) = drawn_pin(&mut page, 1.0);
    let (two, _) = drawn_pin(&mut page, 2.0);
    assert!(
        (one - two).abs() > 0.2,
        "the bar is drawn on other pixels at the two scales: {one} and {two}"
    );
    let x = if two < one { one + 6.0 } else { one - 6.0 };
    hover(&mut page, (x, foot - 7.0));
    assert_ne!(pin_items(&page)[0].1, plain, "under the pointer at 1.0");
    at_scale(&mut page, 2.0);
    page.frame();
    assert_eq!(
        pin_items(&page)[0].1,
        plain,
        "the pin left the pointer when the scale changed"
    );
    // And back: the pin is under the pointer again at the first scale.
    at_scale(&mut page, 1.0);
    page.frame();
    assert_ne!(pin_items(&page)[0].1, plain, "under the pointer again");
}

#[test]
fn a_still_pointer_stays_on_its_spot_of_the_window_when_the_pane_moves() {
    let mut page = with_text("Alpha beta gamma delta [TODO] omega\n");
    at_scale(&mut page, 1.0);
    let plain = pin_items(&page)[0].1;
    let (middle, foot) = drawn_pin(&mut page, 1.0);
    hover(&mut page, (middle, foot - 7.0));
    assert_ne!(pin_items(&page)[0].1, plain, "under the pointer");
    // The pane is painted 40 pixels further right with the pointer where it
    // was: the pin, laid out in the pane, is no longer under it. (The next
    // paint puts the pane where it really is, and the pin is under the
    // pointer again.)
    use gpui_kit::test::TestWindowExt;
    let (ox, oy) = page.with_window(|window, _| {
        let bounds = window.find("prose-editor").bounds();
        (f32::from(bounds.origin.x), f32::from(bounds.origin.y))
    });
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    page.with_window(|_, cx| {
        prose.update(cx, |prose, cx| prose.refresh_pane((ox + 40.0, oy), 1.0, cx));
    });
    assert_eq!(pin_items(&page)[0].1, plain, "the pin moved from under it");
    page.frame();
    assert_ne!(pin_items(&page)[0].1, plain, "and is under it again");
}

#[test]
fn the_nib_is_the_outline_the_design_gives_in_numbers() {
    // The design's key, measured up from the tip: the right edge rises to 6.5,
    // goes out to 2.45 at 4.5, and the tip is at x 1; the left edge rises to 3
    // and then to the tip; the tip is 2 pixels below the bar's end. Written
    // out here, not taken from the constants of the code.
    for scale in [1.0_f32, 2.0] {
        for (side, expected) in [
            (
                Side::Right,
                // from the bar's left edge, up from the tip
                [(2.0, 6.5), (2.45, 4.5), (1.0, 0.0), (0.0, 3.0)],
            ),
            (
                Side::Left,
                [(2.0, 3.0), (1.0, 0.0), (-0.45, 4.5), (0.0, 6.5)],
            ),
        ] {
            let shape = pin_shape(40.0, 100.0, 28.875, 16.5, scale, side);
            let [x0, _, y0, y1] = shape.bar;
            let (x0, tip) = (x0 / scale, (y1 + 2.0 * scale) / scale);
            assert_eq!(shape.outline.len(), 6);
            // The top two points are the bar's own top corners.
            near(shape.outline[0].1, y0 / scale);
            near(shape.outline[1].1, y0 / scale);
            for (point, (along, up)) in shape.outline[2..].iter().zip(expected) {
                near(point.0, x0 + along);
                near(point.1, tip - up);
            }
        }
    }
}
