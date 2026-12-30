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
    page.view.read_with(&page.cx, |window, cx| {
        window
            .prose()
            .read(cx)
            .drawn_layouts()
            .iter()
            .flat_map(|layout| layout.rows.iter().map(|row| row.lift))
            .fold(0.0, f32::max)
    })
}

fn animating(page: &Page) -> bool {
    page.view
        .read_with(&page.cx, |window, cx| window.prose().read(cx).animating())
}

#[track_caller]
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
    assert_eq!(lift(&page), 0.0, "the room grows from the press");
    assert!(animating(&page));
    near(bar(&page), 14.0);
    assert_eq!(reveal(&page), 0.0);
    wait(&mut page, 60);
    assert!(lift(&page) > 0.0 && lift(&page) < 14.0);
    assert!(bar(&page) > 14.0);
    assert_eq!(reveal(&page), 0.0, "the note starts to unroll at 60 ms");
    wait(&mut page, 90);
    assert_eq!(lift(&page), 14.0, "the room is all there at 150 ms");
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
        14.0,
        "the lift starts to shrink when the note is back"
    );
    assert_eq!(reveal(&page), 0.0);
    near(bar(&page), corner());
    wait(&mut page, 50);
    let lines = lift(&page);
    assert!(lines > 0.0 && lines < 14.0, "the lines close with the dip");
    assert!(bar(&page) > 10.0 && bar(&page) < corner());
    wait(&mut page, 45);
    assert_eq!(lift(&page), 0.0, "and are gone with the dip");
    near(bar(&page), 10.0);
    wait(&mut page, 114);
    near(bar(&page), 14.0);
    assert!(animating(&page));
    wait(&mut page, 1);
    assert!(
        pins(&page)[0].state == PinState::Collapsed,
        "closed again at 310 ms"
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
fn a_press_while_opening_keeps_the_height_it_has_until_the_note_is_back_then_dips_from_it() {
    let mut page = with_text("one [TODO: first] two\n");
    key(&mut page, "ctrl-k m");
    wait(&mut page, 150);
    near(bar(&page), corner() + 4.0);
    let roll = (reveal(&page) * 100.0) as u64;
    assert!(roll > 0 && roll < 100);
    key(&mut page, "ctrl-k m");
    near(bar(&page), corner() + 4.0);
    wait(&mut page, roll);
    assert_eq!(lift(&page), 14.0, "the note is not quite back");
    near(bar(&page), corner() + 4.0);
    wait(&mut page, 1);
    assert!(lift(&page) < 14.0, "the lift shrinks");
    assert_eq!(reveal(&page), 0.0);
    assert!(bar(&page) <= corner() + 4.0, "it dips from where it was");
    wait(&mut page, 95);
    assert_eq!(lift(&page), 0.0);
    near(bar(&page), 10.0);
    wait(&mut page, 114);
    near(bar(&page), 14.0);
    wait(&mut page, 1);
    assert_eq!(pins(&page)[0].state, PinState::Collapsed);
}

#[test]
fn a_press_before_the_note_began_drops_the_row_at_the_press_and_dips_from_the_height_it_has() {
    let mut page = with_text("one [TODO: first] two\n");
    key(&mut page, "ctrl-k m");
    wait(&mut page, 30);
    assert_eq!(reveal(&page), 0.0);
    let low = bar(&page);
    assert!(low > 14.0);
    key(&mut page, "ctrl-k m");
    near(bar(&page), low);
    // The row has nothing to wait for: it shrinks from the press.
    wait(&mut page, 1);
    assert!(lift(&page) < 14.0);
    wait(&mut page, 94);
    assert_eq!(lift(&page), 0.0);
    near(bar(&page), 10.0);
    wait(&mut page, 115);
    assert_eq!(pins(&page)[0].state, PinState::Collapsed);
    assert!(!animating(&page));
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

#[test]
fn opening_closing_and_opening_again_shapes_no_note_twice() {
    let mut page = with_text(&many_pins(200));
    let closed = shaped(&page);
    assert!(closed > 0);
    open_now(&mut page);
    assert_eq!(
        shaped(&page),
        closed,
        "a note that fits on one line is the line it was measured as"
    );
    key(&mut page, "ctrl-k m");
    page.frame();
    assert!(!expanded(&page));
    assert_eq!(shaped(&page), closed, "closing shapes nothing");
    key(&mut page, "ctrl-k m");
    page.frame();
    assert!(expanded(&page));
    assert_eq!(shaped(&page), closed, "opening again shapes nothing");
}

#[test]
fn wrapped_notes_are_shaped_once_per_room_over_open_close_open() {
    let crowded = "one [TODO: words that run on for a while] two [RETCON: and more words that \
                   run on]\n\nthree [TODO: words that run on for a while] four\n";
    let mut page = with_text(crowded);
    open_now(&mut page);
    let opened = shaped(&page);
    assert!(
        lift(&page) > 14.0,
        "some note wraps on this row: {}",
        lift(&page)
    );
    for _ in 0..3 {
        key(&mut page, "ctrl-k m");
        page.frame();
        assert_eq!(shaped(&page), opened, "closing shapes nothing");
        key(&mut page, "ctrl-k m");
        page.frame();
        assert_eq!(shaped(&page), opened, "opening again shapes nothing");
    }
}

fn kept(page: &Page) -> usize {
    page.view
        .read_with(&page.cx, |window, cx| window.prose().read(cx).notes_kept())
}

/// A page whose one note is `edited` times typed into, and put back each time.
fn after_edits(edited: usize, expanded: bool) -> (Page, String) {
    let mut page = with_text("a [TODO: note] b\n\nplain\n");
    if expanded {
        open_now(&mut page);
    }
    // Into the marker, and to the end of its words.
    key(&mut page, "ctrl-home");
    for _ in 0..13 {
        key(&mut page, "right");
    }
    let mut typed = String::new();
    for n in 0..edited {
        if n > 0 {
            key(&mut page, "left");
        }
        assert!(editing(&page), "edit {n}");
        let word = format!(" w{n}");
        type_text(&mut page, &word);
        typed.push_str(&word);
        key(&mut page, "escape");
        assert!(!editing(&page));
    }
    wait(&mut page, 0);
    assert_eq!(
        blocks(&page, 0)[0],
        format!("p:a [TODO: note{typed}] b"),
        "the words were typed at their end"
    );
    (page, typed)
}

#[test]
fn forty_edits_of_a_note_leave_what_one_layout_of_it_needs() {
    for expanded in [true, false] {
        let (page, typed) = after_edits(40, expanded);
        let mut fresh = with_text(&format!("a [TODO: note{typed}] b\n\nplain\n"));
        if expanded {
            open_now(&mut fresh);
        }
        assert!(kept(&fresh) > 0);
        assert_eq!(
            kept(&page),
            kept(&fresh),
            "open: {expanded}: the old texts of the note are not kept"
        );
    }
}

#[test]
fn undoing_edits_of_a_note_keeps_only_the_note_that_is_there() {
    let (mut page, _) = after_edits(3, true);
    let one = kept(&page);
    key(&mut page, "ctrl-z ctrl-z ctrl-z");
    wait(&mut page, 0);
    assert_eq!(kept(&page), one, "the note is the old one, and only it");
}

#[test]
fn the_notes_of_a_block_that_lost_its_pin_are_let_go() {
    let mut page = with_text("a [TODO: one] b\n\nc [RETCON: two] d\n");
    open_now(&mut page);
    let both = kept(&page);
    key(&mut page, "ctrl-home shift-end backspace");
    wait(&mut page, 0);
    let mut alone = with_text("c [RETCON: two] d\n");
    open_now(&mut alone);
    assert!(kept(&alone) > 0 && kept(&alone) < both);
    assert_eq!(kept(&page), kept(&alone));
}

// Which side a note takes ----------------------------------------------------------

use estel_ui::prose::layout::{BlockLayout, LayoutContext, PinPlace, RowKind, layout_block_with};
use estel_ui::prose::notes::{HEAD_LEFT, HEAD_RIGHT, Notes};
use estel_ui::prose::pins::BAR_LEFT;
use estel_ui::prose::typography::{ParagraphStyle, Typography};
use estel_ui::theme::{Theme, ThemeName};

fn lay(markdown: &str, column: f32) -> BlockLayout {
    let system = super::common::text_system();
    let blocks = super::common::blocks_of(markdown);
    let theme = Theme::new(ThemeName::SlateDark);
    layout_block_with(
        &blocks[0],
        &LayoutContext {
            text: &system,
            typography: &Typography::STANDARD,
            family: estel_ui::prose::layout::PROSE_FONT,
            style: ParagraphStyle::WebSerialBlock,
            theme: &theme,
            column,
            notes: Notes {
                cache: None,
                lifted: true,
            },
        },
        None,
    )
}

/// Where a pin's note stands: from where its box starts to where it ends.
fn extent(pin: &PinPlace) -> (f32, f32) {
    let note = pin.note.as_ref().expect("a note");
    match pin.side {
        Side::Right => (pin.x + 4.0, pin.x + 4.0 + note.box_width),
        Side::Left => (pin.x + 6.0 - note.box_width, pin.x + 6.0),
    }
}

fn pins_of(layout: &BlockLayout) -> Vec<PinPlace> {
    layout
        .rows
        .iter()
        .flat_map(|row| row.pins.iter().cloned())
        .collect()
}

#[test]
fn a_note_that_fits_on_the_right_stands_there_on_one_line() {
    let layout = lay("one [TODO: short] two", 700.0);
    let pin = &pins_of(&layout)[0];
    assert_eq!(pin.side, Side::Right);
    assert_eq!(
        pin.note
            .as_ref()
            .unwrap()
            .lines
            .as_ref()
            .unwrap()
            .lines
            .len(),
        1
    );
}

#[test]
fn a_note_that_does_not_fit_on_the_right_but_fits_on_the_left_stands_on_the_left() {
    let text = format!(
        "{}[TODO: a note that needs more room than is left]",
        "a".repeat(58)
    );
    let layout = lay(&text, 700.0);
    let pin = &pins_of(&layout)[0];
    assert_eq!(pin.side, Side::Left);
    let (from, to) = extent(pin);
    assert!(from >= 0.0 && to <= 700.0, "{from}..{to}");
    assert_eq!(
        pin.note
            .as_ref()
            .unwrap()
            .lines
            .as_ref()
            .unwrap()
            .lines
            .len(),
        1
    );
}

#[test]
fn a_note_that_fits_on_neither_side_is_wrapped_on_the_wider_one() {
    let words = "alpha bravo charlie delta echo foxtrot golf hotel ".repeat(4);
    let text = format!("{}[TODO: {words}]", "a".repeat(30));
    let layout = lay(&text, 700.0);
    let pin = &pins_of(&layout)[0];
    // The pin is nearer the left: the right side is the wider.
    assert_eq!(pin.side, Side::Right);
    let lines = pin.note.as_ref().unwrap().lines.as_ref().unwrap();
    assert!(lines.lines.len() > 1 && lines.lines.len() <= 3);
    let (from, to) = extent(pin);
    assert!(to <= 700.0 + 0.01 && from >= 0.0);
}

#[test]
fn no_note_crosses_the_next_pin_the_edge_or_the_rule_of_a_quote_or_the_bullet_of_a_list_item() {
    let notes = [
        "[TODO: first note that is long enough to matter here]",
        "[RETCON: second]",
        "[TODO: third one with a few more words in it too]",
        "[TODO]",
    ];
    for prefix in ["", "> ", "- ", "# "] {
        for gap in [1, 3, 8, 15, 30] {
            let filler = "w".repeat(gap);
            let text = format!(
                "{prefix}start {} {filler} {} {filler} {} {filler} {} end",
                notes[0], notes[1], notes[2], notes[3]
            );
            let layout = lay(&text, 700.0);
            let text_left = layout.rows[0].x;
            for row in &layout.rows {
                for pin in &row.pins {
                    let (from, to) = extent(pin);
                    assert!(
                        from >= text_left - 0.01 && to <= 700.0 + 0.01,
                        "{prefix:?} {gap}: {from}..{to} against {text_left}..700"
                    );
                    // Exactly: a note on the right ends before the head of
                    // every pin to its right, and one on the left starts after
                    // the head of every pin to its left.
                    for other in row.pins.iter().filter(|other| other.x != pin.x) {
                        match pin.side {
                            Side::Right if other.x > pin.x => assert!(
                                to <= other.x + BAR_LEFT - HEAD_LEFT + 0.01,
                                "{prefix:?} {gap}: {to} reaches the pin at {}",
                                other.x
                            ),
                            Side::Left if other.x < pin.x => assert!(
                                from >= other.x + BAR_LEFT + HEAD_RIGHT - 0.01,
                                "{prefix:?} {gap}: {from} reaches the pin at {}",
                                other.x
                            ),
                            _ => {}
                        }
                    }
                }
            }
            assert!(matches!(
                layout.kind,
                RowKind::Paragraph | RowKind::Quote | RowKind::ListItem | RowKind::Heading(_)
            ));
        }
    }
}

#[test]
fn a_pin_with_no_room_keeps_a_hairline_and_its_row_is_still_lifted_by_fourteen() {
    // A column barely wider than the pin.
    let layout = lay("[TODO: words that cannot be placed]", 20.0);
    let pin = &pins_of(&layout)[0];
    let note = pin.note.as_ref().expect("a note");
    assert!(note.lines.is_none(), "no room for words");
    assert!(note.box_width >= 0.0 && note.box_width < 20.0);
    assert_eq!(layout.rows[0].lift, 14.0);
}

#[test]
fn the_earlier_pin_of_the_text_has_the_first_choice_of_a_gap() {
    // Two pins close together: the first note takes the room to its right,
    // the second has none on its left and goes to its own right.
    let layout = lay(
        &format!(
            "{}[TODO: first]{}[TODO: second]{}",
            "a".repeat(10),
            "b".repeat(14),
            "c".repeat(20)
        ),
        700.0,
    );
    let pins = pins_of(&layout);
    assert_eq!(pins.len(), 2);
    let first = extent(&pins[0]);
    let second = extent(&pins[1]);
    assert!(
        first.1 <= second.0 + 8.0 || second.1 <= first.0 + 8.0,
        "{first:?} {second:?}"
    );
}

// What it leaves alone ---------------------------------------------------------------

#[test]
fn a_marker_being_edited_has_no_note_no_lift_and_the_key_does_not_close_it() {
    let mut page = with_text("a [TODO: note] b\n\nsecond [RETCON: two] row\n");
    open_now(&mut page);
    assert_eq!(rows(&page).iter().filter(|row| row.lift > 0.0).count(), 2);
    key(&mut page, "right right right");
    page.frame();
    assert!(editing(&page), "the caret entered the marker");
    let lifts: Vec<f32> = laid(&page)
        .iter()
        .flat_map(|layout| layout.rows.iter().map(|row| (row.lift, row.pins.len())))
        .map(|(lift, _)| lift)
        .collect();
    assert_eq!(
        lifts.iter().filter(|lift| **lift > 0.0).count(),
        1,
        "{lifts:?}"
    );
    assert!(
        items(&page)
            .iter()
            .any(|item| matches!(item, PaintItem::Tint { .. })),
        "the source on its tint"
    );
    // The key changes the flag and leaves the marker open.
    reduce_motion(&mut page, true);
    key(&mut page, "ctrl-k m");
    assert!(!expanded(&page));
    assert!(editing(&page));
    key(&mut page, "ctrl-k m");
    assert!(expanded(&page));
    assert!(editing(&page));
}

#[test]
fn a_pin_that_comes_back_while_the_state_is_on_is_open_at_once_with_no_motion() {
    let mut page = with_text("a [TODO: note] b\n");
    open_now(&mut page);
    key(&mut page, "right right right");
    page.frame();
    assert!(editing(&page));
    // Leave the marker: it is a pin again, open, and nothing moves.
    reduce_motion(&mut page, false);
    key(&mut page, "escape");
    page.frame();
    assert!(!editing(&page));
    assert_eq!(pins(&page)[0].state, PinState::Open);
    assert_eq!(pins(&page)[0].reveal, 1.0);
    assert_eq!(
        page.view
            .read_with(&page.cx, |window, cx| window.prose().read(cx).pin_motions()),
        0
    );
    assert!(!animating(&page));
}

#[test]
fn the_flag_is_changed_by_the_key_alone() {
    let mut page = with_text("a [TODO: note] b\n");
    key(&mut page, "ctrl-k m");
    assert!(expanded(&page));
    // Typing, undo, a theme change, a resize, scrolling and a lost focus leave it.
    super::edit::type_text(&mut page, "x");
    key(&mut page, "ctrl-z");
    page.resize(900.0, 500.0);
    nudge(&mut page, -20.0);
    gpui_kit::VisualTestContext::from_window(page.handle, &page.cx).deactivate_window();
    page.frame();
    assert!(expanded(&page));
}

#[test]
fn a_resize_in_the_middle_of_a_motion_goes_on_with_it() {
    let mut page = with_text("one [TODO: first] two\n");
    key(&mut page, "ctrl-k m");
    wait(&mut page, 100);
    let at_100 = bar(&page);
    page.resize(800.0, 500.0);
    assert!(animating(&page));
    assert!(bar(&page) >= at_100 - 0.5, "the bar did not start over");
    wait(&mut page, 260);
    near(bar(&page), corner());
    assert_eq!(reveal(&page), 1.0);
}

#[test]
fn reduced_motion_is_read_at_the_press_and_a_motion_already_running_runs_out() {
    let mut page = with_text("one [TODO: first] two\n");
    key(&mut page, "ctrl-k m");
    wait(&mut page, 50);
    reduce_motion(&mut page, true);
    wait(&mut page, 400);
    near(bar(&page), corner());
    assert_eq!(reveal(&page), 1.0);
    assert!(!animating(&page));
}

// What the driver is told ---------------------------------------------------------------

#[cfg(feature = "driver")]
#[test]
fn the_driver_reads_an_open_pin_as_its_bar_and_its_note_as_a_node_as_wide_as_what_shows() {
    use gpui_kit::test::TestWindowExt;
    let mut page = with_text("one [TODO: first] two\n");
    let bounds = |page: &mut Page, id: &'static str| {
        page.with_window(|window, _| {
            let found = window.try_find((id, 0_usize)).map(|node| node.bounds());
            found.map(|b| (f32::from(b.size.width), f32::from(b.size.height)))
        })
    };
    assert!(
        bounds(&mut page, "marker-note").is_none(),
        "closed: no note node"
    );
    key(&mut page, "ctrl-k m");
    wait(&mut page, 150);
    let (pin_width, bar_now) = bounds(&mut page, "marker").expect("the pin");
    assert_eq!(pin_width, 10.0);
    // The node sits on a device pixel.
    assert!((bar_now - pins(&page)[0].bar_height).abs() < 0.5);
    let (note_width, _) = bounds(&mut page, "marker-note").expect("the note");
    assert!(note_width > 0.0, "{note_width}");
    wait(&mut page, 300);
    let (full, _) = bounds(&mut page, "marker-note").expect("the note");
    assert!(full > note_width);
    let value = page.with_window(|window, _| {
        window
            .try_find(("marker-note", 0_usize))
            .and_then(|node| node.value().map(str::to_owned))
    });
    assert_eq!(value.as_deref(), Some("TODO: first"));
}

// What it costs in a release build: `cargo test --release -p estel-ui --test prose
// -- --ignored expanded::cost`. The numbers are printed; the checks are the limits
// the page is held to.

fn long_scene() -> String {
    (0..1000)
        .map(|n| {
            if n % 2 == 0 {
                format!(
                    "Paragraph {n} with some words in the middle [TODO: note {n} about the thing] and more words to finish the line, enough of them to wrap onto a second row of text.\n\n"
                )
            } else {
                format!(
                    "Paragraph {n} with no marker at all, only words to fill the line, enough of them to wrap onto a second row of text as well.\n\n"
                )
            }
        })
        .collect()
}

fn timed(page: &mut Page, mut body: impl FnMut(&mut Page)) -> f64 {
    let start = std::time::Instant::now();
    body(page);
    start.elapsed().as_secs_f64() * 1000.0
}

/// The middle of `values`.
fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

/// What the page costs, in milliseconds, for one fresh page:
/// `(keystroke with the notes put away, keystroke with them open, press that
/// opens them and the frame it asks for, the same that puts them away, a
/// change of column width)`. A keystroke is the middle of 40 typed letters.
fn costs() -> (f64, f64, f64, f64, f64) {
    const KEYS: usize = 40;
    let mut page = with_text(&long_scene());
    let typed = |page: &mut Page| -> f64 {
        median(
            (0..KEYS)
                .map(|_| timed(page, |page| super::edit::type_text(page, "x")))
                .collect(),
        )
    };
    let off = typed(&mut page);
    reduce_motion(&mut page, true);
    let open = timed(&mut page, |page| {
        key(page, "ctrl-k m");
        page.frame();
    });
    let on = typed(&mut page);
    let close = timed(&mut page, |page| {
        key(page, "ctrl-k m");
        page.frame();
    });
    page.resize(600.0, 700.0);
    let column = timed(&mut page, |page| page.resize(500.0, 700.0));
    (off, on, open, close, column)
}

/// Compares, on the middle of five fresh pages each: a keystroke with the
/// notes open against the same keystroke with them put away (it may cost 2 ms
/// more at most), and the key that opens or closes the notes against a change
/// of the column width of the same page, which lays every block out again (it
/// may not cost more).
#[test]
#[ignore = "timing: run in a release build"]
fn cost_of_a_keystroke_and_of_the_toggle() {
    let runs: Vec<_> = (0..5).map(|_| costs()).collect();
    let pick = |of: fn(&(f64, f64, f64, f64, f64)) -> f64| median(runs.iter().map(of).collect());
    let (off, on) = (pick(|r| r.0), pick(|r| r.1));
    let (open, close, column) = (pick(|r| r.2), pick(|r| r.3), pick(|r| r.4));
    eprintln!(
        "COST keystroke off {off:.3} ms, on {on:.3} ms; toggle open {open:.3} ms, close {close:.3} ms; column change {column:.3} ms"
    );
    assert!(on - off <= 2.0, "a keystroke costs {} ms more", on - off);
    assert!(
        open <= column && close <= column,
        "the toggle costs more than a column change"
    );
}

// A motion belongs to its pin ----------------------------------------------------

use super::edit::type_text;

fn motions(page: &Page) -> usize {
    page.view
        .read_with(&page.cx, |window, cx| window.prose().read(cx).pin_motions())
}

/// Every pin on the page is open at rest, and nothing asks for another frame.
#[track_caller]
fn all_at_rest(page: &mut Page) {
    wait(page, 0);
    assert_eq!(motions(page), 0, "no motion is left");
    assert!(!animating(page), "no frame is asked for");
    let all = pins(page);
    assert!(!all.is_empty());
    for pin in all {
        assert_eq!(pin.state, PinState::Open, "{pin:?}");
        near(
            pin.bar_height,
            estel_ui::prose::pins::corner_height(LINE_HEIGHT, 16.5, pin.lift),
        );
        assert_eq!(pin.reveal, 1.0);
    }
}

#[test]
fn a_pin_opened_for_editing_in_a_motion_comes_back_at_rest_with_no_motion() {
    let mut page = with_text("a [TODO: note] b\n");
    key(&mut page, "ctrl-k m");
    wait(&mut page, 60);
    key(&mut page, "right right right");
    assert!(editing(&page));
    assert_eq!(
        motions(&page),
        0,
        "the motion ends when the pin opens for editing"
    );
    wait(&mut page, 50);
    key(&mut page, "escape");
    assert!(!editing(&page));
    // The lift is done sliding.
    wait(&mut page, 100);
    all_at_rest(&mut page);
}

#[test]
fn the_other_pins_of_a_block_keep_their_motions_while_one_is_edited() {
    let mut page = with_text("a [TODO: one] b [RETCON: two] c\n");
    key(&mut page, "ctrl-k m");
    wait(&mut page, 60);
    assert_eq!(motions(&page), 2);
    key(&mut page, "right right right");
    assert!(editing(&page));
    assert_eq!(
        motions(&page),
        1,
        "only the pin being edited lost its motion"
    );
}

#[test]
fn a_marker_typed_before_two_pins_in_a_motion_ends_the_motions_of_the_block() {
    let mut page = with_text("one [TODO: a] two [RETCON: b]\n\nother [TODO: c] block\n");
    key(&mut page, "ctrl-k m");
    wait(&mut page, 60);
    assert_eq!(motions(&page), 3);
    key(&mut page, "ctrl-home");
    type_text(&mut page, "[TODO: new]");
    // The block's pins end at once; the pin of the other block goes on.
    assert_eq!(motions(&page), 1);
    key(&mut page, "ctrl-end");
    wait(&mut page, 400);
    all_at_rest(&mut page);
    assert_eq!(pins(&page).len(), 4);
}

#[test]
fn a_pin_that_is_another_one_by_an_edit_before_the_next_frame_starts_from_rest() {
    // The key and the edit come before the frame that gives the pins their
    // motions: the poses the key kept belong to pins that are not at their
    // places any more, and the pin typed first must not play from the pose
    // of the one that stood there.
    let mut page = with_text("a [TODO: one] b [RETCON: two] c\n");
    key(&mut page, "ctrl-k m");
    wait(&mut page, 60);
    assert_eq!(motions(&page), 2);
    key(&mut page, "ctrl-home");
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    prose.update(&mut page.cx, |view, cx| {
        view.toggle_marker_notes(cx);
        view.type_text("[TODO: new]", cx);
    });
    page.cx.run_until_parked();
    page.frame();
    assert_eq!(pins(&page).len(), 3);
    for pin in pins(&page)
        .iter()
        .filter(|pin| pin.state != PinState::Editing)
    {
        assert_eq!(pin.reveal, 1.0, "every note is whole when it starts back");
    }
}

/// Edits that move blocks, each with the text they start from.
fn moving_edits() -> Vec<(&'static str, &'static str, Vec<&'static str>)> {
    vec![
        // A split above the pins.
        (
            "intro words\n\none [TODO: a] two [RETCON: b]\n",
            "right right enter",
            vec![],
        ),
        // A join above the pins.
        (
            "first\n\nsecond\n\none [TODO: a] two\n",
            "down home backspace",
            vec![],
        ),
        // A marker typed before the pins.
        (
            "one [TODO: a] two [RETCON: b]\n",
            "ctrl-home",
            vec!["[TODO: x]"],
        ),
    ]
}

#[test]
fn a_split_a_join_and_a_marker_typed_end_the_motions_and_so_does_their_undo() {
    for (text, keys, typed) in moving_edits() {
        // The edit in the middle of a motion.
        let mut page = with_text(text);
        key(&mut page, "ctrl-k m");
        wait(&mut page, 60);
        key(&mut page, keys);
        for words in &typed {
            type_text(&mut page, words);
        }
        key(&mut page, "ctrl-end");
        // The lift is done sliding.
        wait(&mut page, 100);
        assert!(!animating(&page), "{text:?}: after the edit");
        // Its undo, in the middle of a motion that started after the edit.
        let mut page = with_text(text);
        key(&mut page, keys);
        for words in &typed {
            type_text(&mut page, words);
        }
        key(&mut page, "ctrl-end");
        key(&mut page, "ctrl-k m");
        wait(&mut page, 60);
        assert!(motions(&page) > 0, "{text:?}: the motion runs");
        key(&mut page, "ctrl-z");
        assert_eq!(motions(&page), 0, "{text:?}: after the undo");
        wait(&mut page, 400);
        all_at_rest(&mut page);
        // And its redo.
        key(&mut page, "ctrl-k m");
        key(&mut page, "ctrl-k m");
        wait(&mut page, 60);
        key(&mut page, "ctrl-y");
        wait(&mut page, 400);
        all_at_rest(&mut page);
    }
}

#[test]
fn two_pins_with_different_notes_back_at_different_times_dip_on_one_clock() {
    let mut page = with_text("a [TODO: one] b [RETCON: two] c\n");
    key(&mut page, "ctrl-k m");
    wait(&mut page, 150);
    // The first pin is opened for editing and put back: it rests, open, while
    // the second is still unrolling.
    key(&mut page, "right right right escape");
    assert_eq!(motions(&page), 1);
    let (rest, moving) = (pins(&page)[0].reveal, pins(&page)[1].reveal);
    assert_eq!(rest, 1.0);
    assert!(moving > 0.0 && moving < 1.0);
    let (bars, lifted) = (
        (pins(&page)[0].bar_height, pins(&page)[1].bar_height),
        lift(&page),
    );
    key(&mut page, "ctrl-k m");
    // The second pin's note is back before the first one's; it waits.
    let roll = (moving * 100.0) as u64;
    wait(&mut page, roll + 2);
    assert_eq!(pins(&page)[1].reveal, 0.0);
    assert!(pins(&page)[0].reveal > 0.0);
    assert_eq!(lift(&page), lifted, "the row waits for the last note");
    near(pins(&page)[0].bar_height, bars.0);
    near(pins(&page)[1].bar_height, bars.1);
    wait(&mut page, 100 - roll - 2);
    assert_eq!(
        lift(&page),
        lifted,
        "the lift starts to shrink with the dip"
    );
    wait(&mut page, 95);
    assert_eq!(lift(&page), 0.0);
    for pin in pins(&page) {
        near(pin.bar_height, 10.0);
    }
    wait(&mut page, 115);
    for pin in pins(&page) {
        assert_eq!(pin.state, PinState::Collapsed);
    }
    assert!(!animating(&page));
}

// The text keeps its place whenever a row's lift changes --------------------------

fn long_page(pin_row: &str) -> String {
    let long = "A paragraph of plain words. ".repeat(120);
    format!("{long}\n\n{pin_row}\n\n{long}\n")
}

/// Where the text line that holds `word` stands, from the top of the pane.
fn text_y(page: &Page, word: &str) -> f32 {
    page.rows()
        .iter()
        .find(|row| row.3.contains(word))
        .map(|row| row.1)
        .unwrap_or_else(|| panic!("no row shows {word:?}"))
}

#[track_caller]
fn keeps(page: &Page, word: &str, before: f32, what: &str) {
    let now = text_y(page, word);
    assert!((now - before).abs() < 0.5, "{what}: {before} -> {now}");
}

fn wheel(page: &mut Page, delta: f32) {
    use gpui_kit::test::TestWindowExt;
    page.with_window(|window, cx| {
        window.scroll(
            "prose-editor",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.0), gpui_kit::px(delta))),
            cx,
        );
    });
}

/// The pin row stands in the middle of the pane, the caret on it.
fn on_the_pin_row() -> Page {
    let mut page = with_text(&long_page("one [TODO: first] two"));
    key(&mut page, "ctrl-down");
    wheel(&mut page, -400.0);
    page.frame();
    open_now(&mut page);
    let y = text_y(&page, "one");
    assert!(y > 100.0 && y < 700.0, "the row is in the middle: {y}");
    page
}

#[test]
fn entering_a_marker_by_the_arrows_and_leaving_it_keeps_the_text_where_it_was() {
    let mut page = on_the_pin_row();
    let before = text_y(&page, "one");
    key(&mut page, "right right right right right");
    assert!(editing(&page));
    keeps(&page, "one", before, "entering");
    key(&mut page, "escape");
    assert!(!editing(&page));
    keeps(&page, "one", before, "leaving by escape");
    key(&mut page, "home right right right right right");
    assert!(editing(&page));
    key(&mut page, "end");
    assert!(!editing(&page));
    keeps(&page, "one", before, "walking out");
}

#[test]
fn a_click_on_an_open_bar_does_not_move_the_text_under_the_pointer() {
    let mut page = on_the_pin_row();
    at_scale(&mut page, 1.0);
    let before = text_y(&page, "one");
    let g = pins(&page)[0].clone();
    let foot = hit_area(g.x, g.y, g.height, 16.5, Pane::default()).3;
    let area = hit_area(g.x, g.y, g.height, 16.5, Pane::default());
    let centre = (area.0 + area.2) / 2.0;
    press(
        &mut page,
        (centre, foot - corner() + 4.0),
        1,
        gpui_kit::Modifiers::default(),
    );
    assert!(editing(&page));
    keeps(&page, "one", before, "the click");
    key(&mut page, "escape");
    keeps(&page, "one", before, "leaving");
}

#[test]
fn a_note_that_grows_to_two_lines_after_an_edit_keeps_the_text_where_it_was() {
    let mut page = on_the_pin_row();
    key(&mut page, "right right right right right");
    key(
        &mut page,
        "right right right right right right right right right right right",
    );
    type_text(
        &mut page,
        &" with a good many more words than one line holds here".repeat(2),
    );
    // The caret stands on the last row of the marker's source, which holds
    // "two"; that row is the one the writer is looking at.
    let before = text_y(&page, "two");
    key(&mut page, "escape");
    assert!(!editing(&page));
    assert!(
        lift(&page) > 14.0,
        "the note is longer now: {}",
        lift(&page)
    );
    keeps(&page, "two", before, "leaving the marker");
}

#[test]
fn at_the_top_of_the_page_the_text_moves_by_what_cannot_be_held() {
    // With nothing above the row the page cannot be scrolled lower than its
    // top, so a row that loses its lift moves up by it.
    let mut page = with_text("one [TODO: first] two\n");
    open_now(&mut page);
    let lifted = text_y(&page, "one");
    key(&mut page, "right right right right right");
    assert!(editing(&page));
    let editing_y = text_y(&page, "one");
    assert!(
        (lifted - editing_y - 14.0).abs() < 0.5,
        "{lifted} -> {editing_y}"
    );
    key(&mut page, "escape");
    keeps(&page, "one", lifted, "back at the top");
}

// The chord waits a second for its second stroke ---------------------------------

fn first_block(page: &Page) -> String {
    blocks(page, 0).remove(0)
}

#[test]
fn a_lone_ctrl_k_is_forgotten_after_a_second_and_the_next_m_is_a_letter() {
    let mut page = with_text("one [TODO: first] two\n");
    key(&mut page, "ctrl-k");
    wait(&mut page, 1100);
    key(&mut page, "m");
    assert!(!expanded(&page));
    assert!(
        first_block(&page).starts_with("p:m"),
        "the letter was typed: {}",
        first_block(&page)
    );
}

#[test]
fn ctrl_k_m_within_the_second_toggles_and_types_nothing() {
    let mut page = with_text("one [TODO: first] two\n");
    key(&mut page, "ctrl-k");
    wait(&mut page, 900);
    key(&mut page, "m");
    assert!(expanded(&page));
    assert!(
        first_block(&page).starts_with("p:one"),
        "{}",
        first_block(&page)
    );
}

#[test]
fn the_wait_starts_again_with_each_ctrl_k() {
    let mut page = with_text("one [TODO: first] two\n");
    key(&mut page, "ctrl-k");
    wait(&mut page, 600);
    // A second ctrl-k is not the second stroke: the chord starts over.
    key(&mut page, "ctrl-k");
    wait(&mut page, 600);
    key(&mut page, "m");
    assert!(
        expanded(&page),
        "1200 ms after the first, 600 after the second"
    );
}

#[test]
fn the_third_line_of_a_cut_note_is_cut_between_words_at_every_width() {
    let source = "alpha bravo charlie delta echo foxtrot golf hotel india juliet ".repeat(30);
    let known: std::collections::HashSet<&str> = source.split_whitespace().collect();
    for column in (200..420).step_by(7) {
        let layout = lay(&format!("x [TODO: {source}] y"), column as f32);
        let lines = pins_of(&layout)[0]
            .note
            .as_ref()
            .and_then(|note| note.lines.clone())
            .expect("lines");
        assert_eq!(lines.lines.len(), 3, "column {column}");
        assert!(lines.truncated);
        let third = lines.lines[2].text.to_string();
        let cut = third.strip_suffix('\u{2026}').expect("ends in an ellipsis");
        assert!(
            cut.split_whitespace().all(|word| known.contains(word)),
            "column {column}: {third:?} cuts a word"
        );
    }
}

#[test]
fn a_note_of_one_very_long_word_breaks_inside_the_word_in_three_lines_ending_in_an_ellipsis() {
    let word = "x".repeat(400);
    let layout = lay(&format!("one [TODO: {word}] two"), 300.0);
    let lines = pins_of(&layout)[0]
        .note
        .as_ref()
        .and_then(|note| note.lines.clone())
        .expect("lines");
    assert_eq!(lines.lines.len(), 3);
    assert!(lines.truncated);
    let texts: Vec<String> = lines.lines.iter().map(|l| l.text.to_string()).collect();
    // The name is a word of its own; the long word is then broken inside.
    assert_eq!(texts[0], "TODO:", "{texts:?}");
    assert!(texts[1].chars().all(|c| c == 'x') && texts[1].len() < 400);
    let last = texts[2].strip_suffix('\u{2026}').expect("an ellipsis");
    assert!(
        !last.is_empty() && last.chars().all(|c| c == 'x'),
        "{texts:?}"
    );
}

#[test]
fn backspace_right_after_an_open_pin_unfolds_it_and_deletes_nothing() {
    let mut page = with_text("one [TODO: first] two\n");
    open_now(&mut page);
    let before = blocks(&page, 0);
    // The caret stands just after the pin.
    key(&mut page, "end left left left left");
    assert!(!editing(&page));
    key(&mut page, "backspace");
    assert!(editing(&page), "the marker unfolds for editing");
    assert_eq!(blocks(&page, 0), before, "nothing was deleted");
    assert_eq!(history(&page), 0);
}

#[test]
fn a_press_in_the_upper_part_of_a_lifted_room_lands_on_its_own_row_not_the_block_above() {
    let mut page = with_text("- the item above\n- one [TODO: first] two\n");
    open_now(&mut page);
    let (x, _) = super::pointer::point_of(&page, 0, 1, 2);
    let (above_bottom, text_top) = (
        page.rows()
            .iter()
            .find(|row| row.3.contains("item above"))
            .map(|row| row.1 + row.2)
            .expect("the row above"),
        text_y(&page, "one"),
    );
    let room_top = text_top - 14.0;
    assert!(
        room_top >= above_bottom && room_top + 1.0 < (above_bottom + text_top) / 2.0,
        "one pixel into the room is nearer the block above than the text line: \
         {room_top} {above_bottom} {text_top}"
    );
    // One pixel inside the top of the room: nearer to the block above than to
    // the text line, and the room is the row's.
    press(
        &mut page,
        (x, room_top + 1.0),
        1,
        gpui_kit::Modifiers::default(),
    );
    assert_eq!(head(&page).1, 1, "the pin row's block, not the one above");
}

#[test]
fn a_lifted_room_that_is_all_of_its_row_on_the_screen_is_still_drawn() {
    let mut page = on_the_pin_row();
    let height = page.with_window(|window, _| {
        use gpui_kit::test::TestWindowExt;
        f32::from(window.find("prose-editor").bounds().size.height)
    });
    // Move the page so the text line is under the bottom of the pane and the
    // 14 px of room above it are still in.
    let target = height + 5.0;
    let y = text_y(&page, "one");
    wheel(&mut page, target - y);
    page.frame();
    let rows_now = rows(&page);
    assert!(
        rows_now.iter().any(|row| row.lift > 0.0),
        "the row is laid out"
    );
    let pin = pins(&page)
        .into_iter()
        .find(|pin| pin.state == PinState::Open)
        .expect("the pin of that row is drawn");
    assert!(pin.y > height, "the text line is below the pane: {}", pin.y);
    assert!(
        items(&page)
            .iter()
            .any(|item| matches!(item, PaintItem::OpenPin { .. }))
    );
}

// At the bottom of the page --------------------------------------------------------

fn bottom_page() -> Page {
    let text: String = (0..30)
        .map(|n| format!("line {n} with [TODO: note number {n}] in it\n\n"))
        .collect();
    let mut page = with_text(&text);
    key(&mut page, "ctrl-end");
    open_now(&mut page);
    page
}

/// The rows of the page between `from` and `to` words, for the walk out of a
/// marker: where the text of one line stands now.
fn row_of(page: &Page, number: usize) -> f32 {
    text_y(page, &format!("line {number} "))
}

/// The caret's row keeps its place on this frame and on the two after it.
#[track_caller]
fn holds(page: &mut Page, number: usize, before: f32, what: &str) {
    for frame in 0..3 {
        keeps(
            page,
            &format!("line {number} "),
            before,
            &format!("{what}, frame {frame}"),
        );
        page.frame();
    }
}

const BEHIND_THE_LAST: usize = 29;

/// Where the last row that shows `word` stands.
fn last_text_y(page: &Page, word: &str) -> f32 {
    page.rows()
        .iter()
        .rev()
        .find(|row| row.3.contains(word))
        .map(|row| row.1)
        .unwrap_or_else(|| panic!("no row shows {word:?}"))
}

/// The caret goes `up` rows above the last and into its marker, by the arrows.
fn into_the_marker(page: &mut Page, up: usize) -> usize {
    let number = BEHIND_THE_LAST - up;
    for _ in 0..up {
        key(page, "up");
    }
    key(page, "home");
    let prefix = format!("line {number} with ").len();
    for _ in 0..=prefix {
        key(page, "right");
    }
    assert!(
        editing(page),
        "line {number}: the marker is open for editing"
    );
    number
}

#[test]
fn leaving_a_marker_on_the_last_row_keeps_the_row_where_it_was() {
    for up in [0, 1, 3] {
        let mut page = bottom_page();
        key(&mut page, "ctrl-end");
        for _ in 0..up {
            key(&mut page, "up");
        }
        let number = BEHIND_THE_LAST - up;
        let before = row_of(&page, number);
        let number = into_the_marker(&mut page, up);
        holds(&mut page, number, before, &format!("up {up}: entering"));
        key(&mut page, "escape");
        assert!(!editing(&page));
        holds(
            &mut page,
            number,
            before,
            &format!("up {up}: leaving by escape"),
        );
        key(&mut page, "ctrl-end");
        for _ in 0..up {
            key(&mut page, "up");
        }
        keeps(&page, &format!("line {number} "), before, "after ctrl-end");
    }
}

#[test]
fn walking_out_of_a_marker_on_the_last_row_keeps_the_row_where_it_was() {
    for up in [0, 2] {
        let mut page = bottom_page();
        let before = row_of(&page, BEHIND_THE_LAST - up);
        let number = into_the_marker(&mut page, up);
        key(&mut page, "end");
        assert!(!editing(&page));
        holds(&mut page, number, before, &format!("up {up}: walking out"));
    }
}

#[test]
fn a_click_on_an_open_bar_on_the_last_row_keeps_the_row_where_it_was() {
    let mut page = bottom_page();
    at_scale(&mut page, 1.0);
    let before = row_of(&page, BEHIND_THE_LAST);
    let g = pins(&page).last().cloned().expect("a pin");
    let area = hit_area(g.x, g.y, g.height, 16.5, Pane::default());
    let centre = (area.0 + area.2) / 2.0;
    press(
        &mut page,
        (centre, area.3 - corner() + 4.0),
        1,
        gpui_kit::Modifiers::default(),
    );
    assert!(editing(&page));
    holds(&mut page, BEHIND_THE_LAST, before, "the click");
    key(&mut page, "escape");
    holds(&mut page, BEHIND_THE_LAST, before, "leaving");
}

#[test]
fn a_note_that_grows_a_line_when_it_collapses_keeps_the_last_row_where_it_was() {
    let mut page = bottom_page();
    into_the_marker(&mut page, 0);
    key(
        &mut page,
        "right right right right right right right right right right right right",
    );
    type_text(
        &mut page,
        &" with a good many more words than one line holds here".repeat(2),
    );
    // The source of the marker wraps; the caret is on the last row of the
    // screen, and the row of the line stays where the caret was drawn.
    let before = page.rows().last().expect("rows").1;
    key(&mut page, "escape");
    assert!(!editing(&page));
    assert!(lift(&page) > 14.0);
    for frame in 0..3 {
        let now = last_text_y(&page, "in it");
        assert!(
            (now - before).abs() < 0.5,
            "the note grew, frame {frame}: {before} -> {now}"
        );
        page.frame();
    }
}

#[test]
fn the_toggle_at_the_bottom_of_the_page_keeps_the_last_row_both_ways() {
    let mut page = bottom_page();
    let before = row_of(&page, BEHIND_THE_LAST);
    key(&mut page, "ctrl-k m");
    holds(&mut page, BEHIND_THE_LAST, before, "closing");
    key(&mut page, "ctrl-k m");
    holds(&mut page, BEHIND_THE_LAST, before, "opening");
}

#[test]
fn on_a_page_shorter_than_the_pane_a_row_that_changes_its_lift_moves_by_it() {
    // Nothing can be scrolled, so the text above the row stays and the row
    // and what follows it move by the room the row lifts.
    let mut page = with_text("first line\n\nline 1 with [TODO: note] in it\n\nlast line\n");
    key(&mut page, "ctrl-end");
    open_now(&mut page);
    let (first, row, last) = (
        text_y(&page, "first line"),
        text_y(&page, "line 1 "),
        text_y(&page, "last line"),
    );
    key(&mut page, "ctrl-home down home");
    for _ in 0..=("line 1 with ".len()) {
        key(&mut page, "right");
    }
    assert!(editing(&page));
    assert!((text_y(&page, "first line") - first).abs() < 0.5);
    assert!((row - text_y(&page, "line 1 ") - 14.0).abs() < 0.5);
    assert!((last - text_y(&page, "last line") - 14.0).abs() < 0.5);
    key(&mut page, "escape");
    assert!((text_y(&page, "first line") - first).abs() < 0.5);
    keeps(&page, "line 1 ", row, "back");
    keeps(&page, "last line", last, "back");
}

// A note never reaches the head of a pin it shares a row with ------------------------

/// What one open pin of the frame paints on the row: its bar and its head,
/// each from where to where, and what is drawn of its note's box.
struct Drawn {
    top: f32,
    bar_span: (f32, f32),
    head_span: (f32, f32),
    box_span: (f32, f32),
    /// The box before its cut at the neighbouring heads.
    whole_span: (f32, f32),
    side: Side,
}

fn drawn(page: &Page, scale: f32) -> Vec<Drawn> {
    items(page)
        .iter()
        .filter_map(|item| match item {
            PaintItem::OpenPin {
                left,
                top,
                height,
                size,
                side,
                corner,
                bar_height,
                head_at_corner,
                note,
                ..
            } => {
                let shape = estel_ui::prose::pins::open_pin_shape(
                    *left,
                    *top,
                    *height,
                    *size,
                    scale,
                    *side,
                    *corner,
                    *bar_height,
                    *head_at_corner,
                );
                let note = note.as_ref()?;
                let whole = estel_ui::prose::notes::box_span(
                    *side,
                    shape.shape.bar_logical,
                    note.box_width,
                );
                let (x, _, radius) = shape.shape.head;
                Some(Drawn {
                    top: *top,
                    bar_span: (shape.shape.bar_logical[0], shape.shape.bar_logical[2]),
                    head_span: (x - radius, x + radius),
                    whole_span: whole,
                    box_span: estel_ui::prose::notes::reach(
                        *side,
                        whole,
                        note.next_left,
                        note.prev_left,
                        scale,
                    ),
                    side: *side,
                })
            }
            _ => None,
        })
        .collect()
}

/// Rows of pins that stand close together, the notes of some of them wrapped,
/// with no room, or on the left.
fn crowded_rows() -> Vec<String> {
    let long = "This note is written long enough that it cannot fit on a single line \
                of the column but is well within two lines of the room there is";
    vec![
        "Aa [TODO: first one note one two three] bb [RETCON: second one note one two three] \
         cc [TODO: third one note one two] dd."
            .to_owned(),
        "The first [TODO: first note is a fairly long note for the first pin on the row \
         here] and [RETCON: second note is also a rather long note for the second pin] then."
            .to_owned(),
        "[TODO: no room to the right at all][RETCON: and none here either]".to_owned(),
        "Plain [TODO] and [RETCON:] and [TODO:   ] forms.".to_owned(),
        format!("x [TODO: a] y [RETCON: {long}] z [TODO: {long}] end"),
        "> A quote with [RETCON: quote note here] and [TODO: another note here] pins.".to_owned(),
        "- A list [TODO: item note here that goes on] and [RETCON: b] pin inside it.".to_owned(),
        format!("{}[TODO: fits only left side] tail", "x ".repeat(43)),
        format!(
            "{}[TODO: a] {}[RETCON: aaaaaaaaaaaaaaaaaa] tail",
            "x ".repeat(14),
            "x ".repeat(28)
        ),
        format!("Before [TODO: {}] and [RETCON: v] after.", "V".repeat(135)),
    ]
}

#[test]
fn a_note_does_not_enter_the_head_or_the_bar_of_the_pin_it_shares_a_row_with_at_any_scale() {
    let text = crowded_rows().join("\n\n");
    for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0] {
        for width in [900.0_f32, 900.37, 901.11, 1536.0] {
            let mut page = with_text(&text);
            at_scale(&mut page, scale);
            page.resize(width, 3000.0);
            open_now(&mut page);
            let all = drawn(&page, scale);
            assert!(all.len() > 20, "the pins are on the page: {}", all.len());
            let at = format!("scale {scale}, width {width}");
            for a in &all {
                for b in all.iter().filter(|b| b.top == a.top) {
                    if a.head_span.0 < b.head_span.0 && a.side == Side::Right {
                        assert!(
                            a.box_span.1 <= b.head_span.0 + 0.001,
                            "{at}: {:?} against the head {:?}",
                            a.box_span,
                            b.head_span
                        );
                        assert!(a.box_span.1 <= b.bar_span.0 + 0.001, "{at}");
                    }
                    if b.head_span.0 < a.head_span.0 && a.side == Side::Left {
                        assert!(
                            a.box_span.0 >= b.head_span.1 - 0.001,
                            "{at}: {:?} against the head {:?}",
                            a.box_span,
                            b.head_span
                        );
                        assert!(a.box_span.0 >= b.bar_span.1 - 0.001, "{at}");
                    }
                }
            }
        }
    }
}

/// Rows whose second pin has its note on the left, shut in between the head of
/// the pin before it and a third pin right after it. The first pin has a note
/// too long for the gap, with room to its left, so it goes there and leaves the
/// gap to the second. The words before the first pin and between the two are
/// picked so that, at some scales, the second note's box would reach a part of
/// a device pixel into the head before it.
fn left_notes_against_a_pin_before() -> Vec<String> {
    let row = |lead: &str, gap: &str, note: &str| {
        format!(
            "{}{lead}[TODO: first note of some length here]{gap}[RETCON: {note}]y[TODO: z]",
            "x ".repeat(30)
        )
    };
    vec![
        row("", "xxxxxxxi", "aaii"),
        row("i", "xxxxxxxi", "aaii"),
        row("", "xxxxxxxxxx", "aaaaaaai"),
        row("i", "xxxxxxxii", "aaaii"),
        row("iiii", "xxxxxxxii", "aaaai"),
        row("i", "xxxxxxxxxxi", "aaaaaaaii"),
        row("iiii", "xxxxxxxxxxi", "aaaaaaaaa"),
    ]
}

#[test]
fn a_note_on_the_left_does_not_enter_the_head_of_the_pin_before_it_at_any_scale() {
    let text = left_notes_against_a_pin_before().join("\n\n");
    for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0] {
        let mut page = with_text(&text);
        at_scale(&mut page, scale);
        page.resize(900.0, 3000.0);
        open_now(&mut page);
        let all = drawn(&page, scale);
        let (mut against, mut would_enter) = (0, 0);
        for a in all.iter().filter(|a| a.side == Side::Left) {
            for b in all
                .iter()
                .filter(|b| b.top == a.top && b.head_span.0 < a.head_span.0)
            {
                against += 1;
                // A left note stops at the right edge of the head before it.
                assert!(
                    a.box_span.0 >= b.head_span.1 - 0.001,
                    "scale {scale}: {:?} against the head {:?}",
                    a.box_span,
                    b.head_span
                );
                assert!(
                    a.box_span.0 >= b.bar_span.1 - 0.001,
                    "scale {scale}: {:?} against the bar {:?}",
                    a.box_span,
                    b.bar_span
                );
                would_enter += usize::from(a.whole_span.0 < b.head_span.1 - 0.001);
            }
        }
        assert!(
            against >= 7,
            "scale {scale}: {against} left notes with a pin before"
        );
        // At these scales the head is drawn on pixels that put it past the
        // room, so the cut has something to do.
        if scale == 1.25 || scale == 1.75 {
            assert!(
                would_enter >= 2,
                "scale {scale}: {would_enter} boxes reach into a head"
            );
        }
    }
}

// The caret stays on screen with the notes open ----------------------------------

/// A page of lines with a note each, taller than the pane, with the notes open
/// and the caret at its top.
fn long_page_with_notes() -> Page {
    let text: String = (0..60)
        .map(|n| format!("line {n} with [TODO: note number {n}] in it\n\n"))
        .collect();
    let mut page = with_text(&text);
    open_now(&mut page);
    key(&mut page, "ctrl-home");
    page.frame();
    page
}

/// The caret's row is on screen, whole, on the frame after a key.
#[track_caller]
fn caret_is_shown(page: &mut Page, what: &str) {
    page.frame();
    let (y, height) = super::caret::head_row(page).unwrap_or_else(|| panic!("{what}: no row"));
    assert!(
        y >= 0.0 && y + height <= 1080.0,
        "{what}: the caret's row is at {y}, {height} high, in a pane 1080 high"
    );
}

#[test]
fn walking_down_with_the_notes_open_keeps_the_caret_on_screen() {
    let mut page = long_page_with_notes();
    for step in 0..60 {
        key(&mut page, "down");
        caret_is_shown(&mut page, &format!("down {step}"));
    }
}

#[test]
fn walking_down_from_the_end_of_a_row_with_the_notes_open_keeps_the_caret_on_screen() {
    let mut page = long_page_with_notes();
    for step in 0..60 {
        key(&mut page, "end");
        key(&mut page, "down");
        caret_is_shown(&mut page, &format!("end, down {step}"));
    }
}

#[test]
fn typing_a_new_row_at_the_bottom_with_the_notes_open_keeps_the_caret_on_screen() {
    let mut page = long_page_with_notes();
    // Down to the last row that is on screen.
    let mut steps = 0;
    while super::caret::head_row(&page).is_some_and(|(y, height)| y + height < 1000.0) {
        key(&mut page, "down");
        page.frame();
        steps += 1;
        assert!(steps < 100, "the pane has a bottom");
    }
    for n in 0..8 {
        key(&mut page, "end");
        key(&mut page, "enter");
        type_text(&mut page, &format!("new {n}"));
        caret_is_shown(&mut page, &format!("typed {n}"));
    }
}

#[test]
fn ctrl_end_with_the_notes_open_brings_the_caret_to_the_end_of_the_page() {
    let mut page = long_page_with_notes();
    key(&mut page, "ctrl-end");
    caret_is_shown(&mut page, "ctrl-end");
    key(&mut page, "ctrl-home");
    caret_is_shown(&mut page, "ctrl-home");
    // Down to the last row on the screen, then to the end.
    while super::caret::head_row(&page).is_some_and(|(y, height)| y + height < 1000.0) {
        key(&mut page, "down");
        page.frame();
    }
    key(&mut page, "ctrl-end");
    caret_is_shown(&mut page, "ctrl-end from the last row on screen");
}
