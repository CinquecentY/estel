//! Marker pins open: the shape of an open pin at every display scale, then the
//! page's lift, notes, motion and key.

use estel_ui::prose::pins::{Pane, Side, open_hit_area, open_pin_shape, pin_shape};

const SCALES: [f32; 5] = [1.0, 1.25, 1.5, 1.75, 2.0];
const LINE: f32 = 28.875;
const SIZE: f32 = 16.5;
const CORNER: f32 = 33.39;

fn shape(scale: f32, bar: f32, stepped: bool, side: Side) -> estel_ui::prose::pins::OpenShape {
    open_pin_shape(100.0, 200.0, LINE, SIZE, scale, side, CORNER, bar, stepped)
}

#[test]
fn an_overshoot_is_the_same_whole_number_of_device_pixels_at_every_scale() {
    for (scale, expected) in SCALES.into_iter().zip([4.0, 5.0, 6.0, 7.0, 8.0]) {
        let rest = shape(scale, CORNER, true, Side::Right);
        let peak = shape(scale, CORNER + 4.0, true, Side::Right);
        assert_eq!(
            rest.shape.bar[2] - peak.shape.bar[2],
            expected,
            "scale {scale}"
        );
        assert_eq!(peak.shape.bar[2].fract(), 0.0);
    }
}

#[test]
fn the_head_and_the_hairline_share_one_centre_at_every_scale() {
    for scale in SCALES {
        let open = shape(scale, CORNER, true, Side::Right);
        let centre = open.hairline_top + open.hairline_height / 2.0;
        assert!(
            (centre - open.shape.head.1).abs() < 1e-4,
            "scale {scale}: {centre} against {}",
            open.shape.head.1
        );
        // A hair's width in device pixels, the page's thin-line rule.
        let device = open.hairline_height * scale;
        assert_eq!(device, (1.5 * scale).floor().max(1.0), "scale {scale}");
        assert_eq!(device.fract(), 0.0);
    }
    let thick: Vec<f32> = SCALES
        .into_iter()
        .map(|scale| shape(scale, CORNER, true, Side::Right).hairline_height * scale)
        .collect();
    assert_eq!(thick, [1.0, 1.0, 2.0, 2.0, 3.0]);
}

#[test]
fn the_foot_and_the_nib_stay_where_a_closed_pin_has_them() {
    for scale in SCALES {
        for side in [Side::Right, Side::Left] {
            let closed = pin_shape(100.0, 200.0, LINE, SIZE, scale, side);
            let open = shape(scale, CORNER, true, side);
            assert_eq!(open.shape.bar[3], closed.bar[3]);
            assert_eq!(open.shape.bar[0], closed.bar[0]);
            assert_eq!(&open.shape.outline[2..], &closed.outline[2..]);
            // The bar runs from the foot up to the height asked for.
            let up = (open.shape.bar[3] - open.shape.bar[2]) / scale;
            assert!((up - CORNER).abs() <= 0.5 / scale + 1e-4, "{scale}: {up}");
        }
    }
}

#[test]
fn an_open_pin_at_rest_height_is_the_closed_pin() {
    for scale in SCALES {
        let closed = pin_shape(100.0, 200.0, LINE, SIZE, scale, Side::Right);
        let low = shape(scale, 14.0, false, Side::Right);
        assert_eq!(low.shape.bar, closed.bar, "scale {scale}");
        assert_eq!(low.shape.head, closed.head);
        assert_eq!(low.shape.outline, closed.outline);
    }
}

#[test]
fn the_head_steps_one_pixel_lower_once_it_is_open() {
    for scale in SCALES {
        let before = shape(scale, CORNER, false, Side::Right);
        let after = shape(scale, CORNER, true, Side::Right);
        let step = (after.shape.head.1 - before.shape.head.1) * scale;
        assert!(
            (step - scale.round()).abs() <= 0.51,
            "scale {scale}: {step}"
        );
    }
}

#[test]
fn the_left_pin_is_the_mirror_of_the_right_at_the_corner() {
    for scale in SCALES {
        let right = shape(scale, CORNER, true, Side::Right);
        let left = shape(scale, CORNER, true, Side::Left);
        assert_eq!(right.shape.bar, left.shape.bar);
        assert_eq!(right.shape.head, left.shape.head);
        assert_eq!(right.hairline_top, left.hairline_top);
    }
}

#[test]
fn the_hit_area_of_an_open_pin_is_twelve_wide_from_the_foot_to_the_top_of_the_head() {
    for scale in SCALES {
        let pane = Pane {
            origin: (10.0, 20.0),
            scale,
        };
        let (left, top, right, bottom) = open_hit_area(100.0, 200.0, LINE, SIZE, CORNER, pane);
        assert!((right - left - 12.0).abs() < 1e-3);
        let rest = open_pin_shape(
            10.0 + 100.0,
            20.0 + 200.0,
            LINE,
            SIZE,
            scale,
            Side::Right,
            CORNER,
            CORNER,
            true,
        );
        assert!((bottom - (rest.shape.bar_logical[3] - 20.0)).abs() < 1e-3);
        assert!((top - (rest.shape.head.1 - 3.0 - 20.0)).abs() < 1e-3);
        // Taller than the collapsed pin's 20 px at the corner.
        assert!(bottom - top > 20.0);
    }
}

// The key and the flag --------------------------------------------------------

use std::time::Duration;

use estel_ui::prose::frame::{PaintItem, PinGeometry, PinState};
use estel_ui::prose::layout::VisualRow;

use super::caret::{key, open};
use super::common::activate;
use super::edit::blocks;
use super::page::Page;

fn with_text(text: &str) -> Page {
    let mut page = open(&[("a.md".into(), text.to_owned())]);
    activate(&mut page);
    page
}

fn expanded(page: &Page) -> bool {
    page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).markers_expanded()
    })
}

fn history(page: &Page) -> usize {
    page.view.read_with(&page.cx, |window, cx| {
        window.session().read(cx).history().transactions().len()
    })
}

fn pins(page: &Page) -> Vec<PinGeometry> {
    page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).pin_geometry().to_vec()
    })
}

fn items(page: &Page) -> Vec<PaintItem> {
    page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).paint_items().to_vec()
    })
}

fn rows(page: &Page) -> Vec<VisualRow> {
    page.view.read_with(&page.cx, |window, cx| {
        window
            .prose()
            .read(cx)
            .cached_layouts()
            .iter()
            .flat_map(|layout| layout.rows.iter().cloned())
            .collect()
    })
}

fn reduce_motion(page: &mut Page, on: bool) {
    page.cx.update(|cx| cx.set_reduce_motion(on));
}

/// Moves the clock on by `millis` and draws a frame.
fn wait(page: &mut Page, millis: u64) {
    // What was asked for before is waiting on the clock first.
    page.cx.run_until_parked();
    page.cx
        .executor()
        .advance_clock(Duration::from_millis(millis));
    page.cx.run_until_parked();
    page.frame();
}

#[test]
fn ctrl_k_then_m_opens_every_pin_and_again_puts_them_away() {
    let mut page = with_text("one [TODO: first] two [RETCON: second]\n");
    assert!(!expanded(&page));
    key(&mut page, "ctrl-k m");
    assert!(expanded(&page));
    key(&mut page, "ctrl-k m");
    assert!(!expanded(&page));
}

#[test]
fn the_key_changes_nothing_the_writer_wrote_and_types_nothing() {
    let mut page = with_text("one [TODO: first] two\n");
    let before = (blocks(&page, 0), history(&page));
    key(&mut page, "ctrl-k m");
    assert_eq!((blocks(&page, 0), history(&page)), before);
}

#[test]
fn a_broken_chord_a_lone_ctrl_k_and_the_near_misses_do_not_toggle() {
    for keys in [
        "ctrl-k a",
        "ctrl-k shift-m",
        "ctrl-k ctrl-m",
        "ctrl-k",
        "m",
        "ctrl-m",
    ] {
        let mut page = with_text("one [TODO: first] two\n");
        key(&mut page, keys);
        assert!(!expanded(&page), "{keys}");
    }
}

#[test]
fn a_stroke_after_ctrl_k_that_is_not_m_ends_the_chord() {
    let mut page = with_text("one [TODO: first] two\n");
    key(&mut page, "ctrl-k x");
    assert!(!expanded(&page));
    // The chord is over: a bare m now is not it.
    key(&mut page, "m");
    assert!(!expanded(&page));
}

// The lift ----------------------------------------------------------------------

const LINE_HEIGHT: f32 = 28.875;

/// Opens the pins with no motion, so the next frame is the final state.
fn open_now(page: &mut Page) {
    reduce_motion(page, true);
    key(page, "ctrl-k m");
    page.frame();
}

fn laid(page: &Page) -> Vec<std::rc::Rc<estel_ui::prose::layout::BlockLayout>> {
    page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).cached_layouts()
    })
}

fn made(page: &Page) -> usize {
    page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).layouts_made()
    })
}

#[test]
fn a_row_with_a_pin_gets_fourteen_pixels_of_room_above_its_text() {
    let mut page = with_text("one [TODO: first] two\n\nplain\n");
    let before: Vec<f32> = rows(&page).iter().map(|row| row.y).collect();
    assert!(rows(&page).iter().all(|row| row.lift == 0.0));
    open_now(&mut page);
    let lifted: Vec<(f32, f32)> = laid(&page)
        .iter()
        .flat_map(|layout| layout.rows.iter().map(|row| (row.lift, row.y)))
        .collect();
    assert_eq!(lifted.len(), 2);
    let pin_row = lifted
        .iter()
        .find(|(lift, _)| *lift > 0.0)
        .expect("a lifted row");
    assert_eq!(pin_row.0, 14.0);
    // The text line stands below its room.
    assert_eq!(pin_row.1, 14.0);
    let _ = before;
    // The plain row has none.
    assert!(lifted.iter().any(|(lift, y)| *lift == 0.0 && *y == 0.0));
}

#[test]
fn the_page_is_taller_by_the_lift_and_the_row_after_follows_it() {
    let mut page = with_text("one [TODO: first] two\n\nplain\n");
    let tops = |page: &Page| -> Vec<f32> { page.rows().iter().map(|(_, y, _, _)| *y).collect() };
    let before = tops(&page);
    open_now(&mut page);
    let after = tops(&page);
    assert_eq!(after.len(), 2);
    // The text line of the first row is 14 lower, the row after it too.
    assert!(
        (after[0] - before[0] - 14.0).abs() < 0.01,
        "{before:?} {after:?}"
    );
    assert!((after[1] - before[1] - 14.0).abs() < 0.01);
    key(&mut page, "ctrl-k m");
    page.frame();
    assert_eq!(tops(&page), before, "the state off gives the rows back");
}

#[test]
fn a_block_without_a_pin_keeps_its_layout_through_the_toggle() {
    let mut page = with_text("one [TODO: first] two\n\nplain\n\nmore plain\n");
    let before = made(&page);
    open_now(&mut page);
    // One block holds a pin, so one layout is made.
    assert_eq!(made(&page) - before, 1);
    let mid = made(&page);
    key(&mut page, "ctrl-k m");
    page.frame();
    // Back to the state off: the pin block's first layout is still kept.
    assert!(made(&page) - mid <= 1);
}

#[test]
fn a_long_note_is_wrapped_to_at_most_three_lines_and_lifts_by_twelve_for_each() {
    let words = "alpha bravo charlie delta echo foxtrot golf hotel india juliet ".repeat(30);
    let mut page = with_text(&format!("x [TODO: {words}] y\n"));
    open_now(&mut page);
    let row = rows(&page).into_iter().next().expect("a row");
    assert_eq!(row.lift, 38.0, "three lines: 14 + 12 + 12");
    let pin = &row.pins[0];
    let lines = pin
        .note
        .as_ref()
        .and_then(|note| note.lines.as_ref())
        .expect("lines");
    assert_eq!(lines.lines.len(), 3);
    assert!(lines.truncated);
    assert!(lines.lines[2].text.ends_with('\u{2026}'));
}

#[test]
fn a_short_note_is_one_line_and_the_name_alone_when_there_are_no_words() {
    let mut page =
        with_text("a [TODO] bbbb cccc dddd eeee [RETCON:   ] ffff gggg hhhh iiii [todo: x]\n");
    open_now(&mut page);
    let row = rows(&page).into_iter().next().expect("a row");
    let texts: Vec<String> = row
        .pins
        .iter()
        .map(|pin| {
            pin.note
                .as_ref()
                .and_then(|note| note.lines.as_ref())
                .map(|lines| lines.lines[0].text.to_string())
                .expect("a note")
        })
        .collect();
    assert_eq!(texts, ["TODO", "RETCON", "TODO: x"]);
    assert_eq!(row.lift, 14.0);
}

#[test]
fn a_pin_on_the_state_off_page_faces_the_side_its_note_takes() {
    // A pin near the right edge of the column: its note goes to the left.
    let filler = "word ".repeat(18);
    let mut page = with_text(&format!(
        "{filler}[TODO: a long enough note to need the left]\n"
    ));
    let off = rows(&page);
    let sides: Vec<_> = off
        .iter()
        .flat_map(|row| row.pins.iter().map(|p| p.side))
        .collect();
    assert_eq!(sides.len(), 1);
    open_now(&mut page);
    let on = rows(&page);
    let sides_on: Vec<_> = on
        .iter()
        .flat_map(|row| row.pins.iter().map(|p| p.side))
        .collect();
    assert_eq!(sides, sides_on, "the side does not depend on the state");
}

#[test]
fn nothing_is_painted_behind_a_note_and_a_pin_is_one_open_pin_item() {
    let mut page = with_text("one [TODO: first] two\n");
    assert!(
        items(&page)
            .iter()
            .all(|item| !matches!(item, PaintItem::OpenPin { .. }))
    );
    open_now(&mut page);
    let open: Vec<_> = items(&page)
        .into_iter()
        .filter(|item| matches!(item, PaintItem::OpenPin { .. }))
        .collect();
    assert_eq!(open.len(), 1);
    let PaintItem::OpenPin {
        corner,
        bar_height,
        head_at_corner,
        note,
        ..
    } = &open[0]
    else {
        unreachable!()
    };
    assert_eq!(corner, bar_height, "at rest the bar is at the corner");
    assert!(*head_at_corner);
    let note = note.as_ref().expect("a note");
    assert_eq!(note.reveal, 1.0);
    assert_eq!(pins(&page)[0].state, PinState::Open);
    assert!(
        items(&page)
            .iter()
            .all(|item| !matches!(item, PaintItem::Tint { .. }))
    );
}

// The motion --------------------------------------------------------------------

fn corner() -> f32 {
    estel_ui::prose::pins::corner_height(LINE_HEIGHT, 16.5, 14.0)
}

fn bar(page: &Page) -> f32 {
    pins(page)[0].bar_height
}

fn reveal(page: &Page) -> f32 {
    pins(page)[0].reveal
}

fn lift(page: &Page) -> f32 {
    rows(page).iter().map(|row| row.lift).fold(0.0, f32::max)
}

fn animating(page: &Page) -> bool {
    page.view
        .read_with(&page.cx, |window, cx| window.prose().read(cx).animating())
}

fn near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.06,
        "{actual} is not {expected}"
    );
}

#[test]
fn opening_lifts_the_row_at_the_press_and_moves_the_bar_and_note_by_the_clock() {
    let mut page = with_text("one [TODO: first] two\n");
    key(&mut page, "ctrl-k m");
    assert_eq!(lift(&page), 14.0, "the room is there at the press");
    assert!(animating(&page));
    near(bar(&page), 14.0);
    assert_eq!(reveal(&page), 0.0);
    wait(&mut page, 60);
    assert!(bar(&page) > 14.0);
    assert_eq!(reveal(&page), 0.0, "the note starts to unroll at 60 ms");
    wait(&mut page, 90);
    near(bar(&page), corner() + 4.0);
    assert!(reveal(&page) > 0.0 && reveal(&page) < 1.0);
    wait(&mut page, 150);
    assert!(bar(&page) < corner() + 4.0 && bar(&page) > corner());
    assert!(reveal(&page) > 0.9);
    wait(&mut page, 60);
    near(bar(&page), corner());
    assert_eq!(reveal(&page), 1.0);
    wait(&mut page, 20);
    assert!(
        !animating(&page),
        "nothing asks for frames once it is at rest"
    );
}

#[test]
fn closing_rolls_the_note_back_then_drops_the_row_then_dips_the_bar() {
    let mut page = with_text("one [TODO: first] two\n");
    open_now(&mut page);
    reduce_motion(&mut page, false);
    key(&mut page, "ctrl-k m");
    assert_eq!(lift(&page), 14.0, "the row does not drop at the press");
    near(bar(&page), corner());
    assert_eq!(reveal(&page), 1.0);
    wait(&mut page, 50);
    assert_eq!(lift(&page), 14.0);
    assert!(reveal(&page) < 1.0 && reveal(&page) > 0.0);
    near(bar(&page), corner());
    wait(&mut page, 49);
    assert_eq!(lift(&page), 14.0, "still lifted 1 ms before the drop");
    wait(&mut page, 1);
    assert_eq!(
        lift(&page),
        0.0,
        "dropped in one step when the note is back"
    );
    assert_eq!(reveal(&page), 0.0);
    near(bar(&page), corner());
    wait(&mut page, 140);
    near(bar(&page), 10.0);
    wait(&mut page, 169);
    near(bar(&page), 14.0);
    assert!(animating(&page));
    wait(&mut page, 1);
    assert!(
        pins(&page)[0].state == PinState::Collapsed,
        "closed again at 410 ms"
    );
    assert!(!animating(&page));
}

#[test]
fn with_reduced_motion_the_final_state_is_in_the_next_frame_and_no_frame_is_asked_for() {
    for opening in [true, false] {
        let mut page = with_text("one [TODO: first] two\n");
        if !opening {
            open_now(&mut page);
        }
        reduce_motion(&mut page, true);
        key(&mut page, "ctrl-k m");
        if opening {
            assert_eq!(lift(&page), 14.0);
            assert_eq!(reveal(&page), 1.0);
            near(bar(&page), corner());
        } else {
            assert_eq!(lift(&page), 0.0, "the row drops at the press");
            assert_eq!(pins(&page)[0].state, PinState::Collapsed);
        }
        assert!(!animating(&page));
        assert_eq!(
            page.view
                .read_with(&page.cx, |window, cx| window.prose().read(cx).pin_motions()),
            0
        );
    }
}

#[test]
fn a_press_while_closing_opens_the_note_again_from_the_reveal_it_has() {
    let mut page = with_text("one [TODO: first] two\n");
    open_now(&mut page);
    reduce_motion(&mut page, false);
    key(&mut page, "ctrl-k m");
    wait(&mut page, 50);
    let before = reveal(&page);
    assert!(before > 0.0 && before < 1.0);
    key(&mut page, "ctrl-k m");
    assert_eq!(lift(&page), 14.0, "the row never dropped");
    assert!((reveal(&page) - before).abs() < 0.01);
    near(bar(&page), corner());
    wait(&mut page, 300);
    assert_eq!(reveal(&page), 1.0);
    near(bar(&page), corner());
}

#[test]
fn a_press_while_opening_goes_on_to_the_corner_then_drops_and_dips() {
    let mut page = with_text("one [TODO: first] two\n");
    key(&mut page, "ctrl-k m");
    wait(&mut page, 150);
    near(bar(&page), corner() + 4.0);
    key(&mut page, "ctrl-k m");
    wait(&mut page, 100);
    assert_eq!(lift(&page), 0.0);
    near(bar(&page), corner());
    wait(&mut page, 309);
    near(bar(&page), 14.0);
    wait(&mut page, 1);
    assert_eq!(pins(&page)[0].state, PinState::Collapsed);
}

#[test]
fn the_text_stays_where_it_was_when_the_page_lifts_and_drops() {
    let long = "A paragraph of plain words. ".repeat(120);
    let text = format!("{long}\n\none [TODO: first] two\n\n{long}\n");
    let mut page = with_text(&text);
    // Put the caret in the pin paragraph, scrolled so it is on screen.
    key(&mut page, "ctrl-down");
    let top = |page: &Page| {
        page.rows()
            .iter()
            .find(|r| r.3.contains("one"))
            .map(|r| r.1)
    };
    let before = top(&page).expect("the row is on screen");
    open_now(&mut page);
    let during = top(&page).expect("the row is still on screen");
    assert!((during - before).abs() < 0.5, "{before} -> {during}");
    key(&mut page, "ctrl-k m");
    page.frame();
    let after = top(&page).expect("the row is on screen");
    assert!((after - before).abs() < 0.5, "{before} -> {after}");
}

// Rows that are lifted and what takes the pointer -------------------------------

use estel_ui::prose::pins::hit_area;

use super::caret::head;
use super::pointer::press;

fn at_scale(page: &mut Page, scale: f32) {
    use gpui_kit::VisualTestContext;
    VisualTestContext::from_window(page.handle, &page.cx).simulate_scale_factor_change(scale);
    page.frame();
}

fn editing(page: &Page) -> bool {
    page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).editing(cx).is_some()
    })
}

#[test]
fn the_selection_fill_and_the_caret_stand_on_the_text_line_and_never_in_the_lifted_room() {
    let mut page = with_text("one [TODO: first] two\n");
    open_now(&mut page);
    key(&mut page, "ctrl-a");
    page.frame();
    let geometry = page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).rows().to_vec()
    });
    let row = &geometry[0];
    let fills: Vec<(f32, f32)> = items(&page)
        .iter()
        .filter_map(|item| match item {
            PaintItem::Fill { top, bottom, .. } => Some((*top, *bottom)),
            _ => None,
        })
        .collect();
    assert!(!fills.is_empty());
    for (top, bottom) in fills {
        assert!((top - row.y).abs() < 0.01, "{top} against {}", row.y);
        assert!((bottom - (row.y + row.height)).abs() < 0.01);
    }
}

#[test]
fn a_press_in_the_lifted_room_places_the_caret_on_that_row_by_the_x_of_the_press() {
    let mut page = with_text("one [TODO: first] two\n\nother row here\n");
    open_now(&mut page);
    // Away from the pin and its note: the room above the word "two".
    let (x, y) = super::pointer::point_of(&page, 0, 0, 19);
    let lift_y = y - LINE_HEIGHT / 2.0 - 7.0;
    press(&mut page, (x, lift_y), 1, gpui_kit::Modifiers::default());
    let by_the_room = head(&page);
    press(&mut page, (x, y), 1, gpui_kit::Modifiers::default());
    assert_eq!(by_the_room, head(&page));
    assert_eq!(by_the_room.1, 0, "the first block, not the one above");
    assert!(!editing(&page));
}

#[test]
fn an_open_pin_takes_the_pointer_on_its_whole_drawn_bar_and_head_and_the_note_none() {
    let mut page = with_text("one [TODO: first] two\n");
    at_scale(&mut page, 1.0);
    let g = pins(&page)[0].clone();
    let pin_at = |page: &Page, x: f32, y: f32| {
        page.view
            .read_with(&page.cx, |window, cx| window.prose().read(cx).pin_at(x, y))
    };
    let closed = hit_area(g.x, g.y, g.height, 16.5, Pane::default());
    let centre = (closed.0 + closed.2) / 2.0;
    let high = closed.3 - corner() + 4.0;
    assert!(pin_at(&page, centre, closed.3 - 10.0).is_some());
    assert!(
        pin_at(&page, centre, high).is_none(),
        "the closed pin is 20 px tall"
    );
    open_now(&mut page);
    // The row is lifted: the text line, and the foot, are 14 px lower.
    let g = pins(&page)[0].clone();
    let foot = hit_area(g.x, g.y, g.height, 16.5, Pane::default()).3;
    let high = foot - corner() + 4.0;
    assert!(
        pin_at(&page, centre, high).is_some(),
        "the open pin is the whole bar"
    );
    assert!(
        pin_at(&page, centre, foot - corner() - 8.0).is_none(),
        "above the head there is nothing"
    );
    assert!(
        pin_at(&page, centre + 40.0, high).is_none(),
        "the note takes none"
    );
    // A press on the bar opens the marker for editing.
    press(&mut page, (centre, high), 1, gpui_kit::Modifiers::default());
    assert!(editing(&page));
}

fn hover(page: &mut Page, at: (f32, f32)) {
    use gpui_kit::InputEvent;
    use gpui_kit::test::TestWindowExt;
    let (ox, oy) = page.with_window(|window, _| {
        let bounds = window.find("prose-editor").bounds();
        (f32::from(bounds.origin.x), f32::from(bounds.origin.y))
    });
    let position = gpui_kit::point(gpui_kit::px(ox + at.0), gpui_kit::px(oy + at.1));
    page.with_window(|window, cx| {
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

fn open_pin_colors(page: &Page) -> (gpui_kit::Hsla, gpui_kit::Hsla) {
    items(page)
        .into_iter()
        .find_map(|item| match item {
            PaintItem::OpenPin { color, line, .. } => Some((color, line)),
            _ => None,
        })
        .expect("an open pin")
}

#[test]
fn hover_brightens_the_bar_and_head_of_an_open_pin_and_not_its_note() {
    let mut page = with_text("one [TODO: first] two\n");
    at_scale(&mut page, 1.0);
    let g = pins(&page)[0].clone();
    let centre = {
        let area = hit_area(g.x, g.y, g.height, 16.5, Pane::default());
        (area.0 + area.2) / 2.0
    };
    open_now(&mut page);
    let g = pins(&page)[0].clone();
    let foot = hit_area(g.x, g.y, g.height, 16.5, Pane::default()).3;
    let on_the_bar = (centre, foot - corner() + 6.0);
    let (bar, line) = open_pin_colors(&page);
    assert_eq!(bar, line, "at rest they are the marker's colour");
    hover(&mut page, on_the_bar);
    let (bar, line) = open_pin_colors(&page);
    assert_ne!(bar, line);
    assert!(bar.l >= line.l, "brighter");
    assert_eq!(pins(&page)[0].state, PinState::Hover);
    hover(&mut page, (centre + 200.0, on_the_bar.1));
    let (bar, line) = open_pin_colors(&page);
    assert_eq!(bar, line);
}

#[test]
fn a_pointer_that_does_not_move_is_over_the_bar_that_rose_under_it() {
    let mut page = with_text("one [TODO: first] two\n");
    at_scale(&mut page, 1.0);
    let g = pins(&page)[0].clone();
    let area = hit_area(g.x, g.y, g.height, 16.5, Pane::default());
    let centre = (area.0 + area.2) / 2.0;
    // Just over the top of the closed pin's area, which the open bar covers
    // once the row lifts 14 px and the foot of the bar moves down by as much.
    let above_the_closed_pin = (centre, area.3 - 20.5);
    hover(&mut page, above_the_closed_pin);
    assert_eq!(pins(&page)[0].state, PinState::Collapsed);
    open_now(&mut page);
    assert_eq!(pins(&page)[0].state, PinState::Hover);
}

// What it costs ---------------------------------------------------------------------

fn shaped(page: &Page) -> usize {
    page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).notes_shaped()
    })
}

fn nudge(page: &mut Page, by: f32) {
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{ScrollDelta, point, px};
    page.with_window(|window, cx| {
        window.scroll(
            "prose-editor",
            ScrollDelta::Pixels(point(px(0.0), px(by))),
            cx,
        );
    });
}

fn many_pins(count: usize) -> String {
    (0..count)
        .map(|n| format!("line {n} with [TODO: note number {n}] in it\n\n"))
        .collect()
}

#[test]
fn a_page_with_the_state_off_shapes_each_note_once_and_scrolling_shapes_none() {
    let mut page = with_text("a [TODO: same] b\n\nc [TODO: same] d\n\ne [RETCON: other] f\n");
    // Two distinct note texts, each shaped once.
    assert_eq!(shaped(&page), 2);
    for _ in 0..4 {
        nudge(&mut page, -3.0);
    }
    assert_eq!(shaped(&page), 2);
}

#[test]
fn two_hundred_open_pins_scrolled_a_little_shape_no_note_again() {
    let mut page = with_text(&many_pins(200));
    open_now(&mut page);
    let first = shaped(&page);
    assert!(first > 0);
    for step in [-4.0, -6.0, 5.0, -9.0, 3.0] {
        nudge(&mut page, step);
        assert_eq!(shaped(&page), first, "after a step of {step}");
    }
    // And the notes on screen are laid out: a lift on every visible pin row.
    assert!(rows(&page).iter().filter(|row| row.lift > 0.0).count() > 3);
}
