//! Where the places of a row are drawn. The first half works on glyph lists
//! given as data, so it says the same on every machine; the second shapes
//! left-to-right text with the real text system and states relations that hold
//! whatever fonts are installed.

use estel_core::{Block, BlockId, BlockKind, grapheme_starts};
use estel_ui::prose::geometry::{GlyphPoints, RowPoints};
use estel_ui::prose::layout::{LayoutContext, RowKind, VisualRow, layout_block};
use estel_ui::prose::typography::{ParagraphStyle, Typography};
use estel_ui::theme::{Theme, ThemeName};

use super::common::{Lcg, arabic, facts, hebrew, text_system};

/// How far a number worked out two ways may differ, in pixels.
const SAME: f32 = 0.01;

fn near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < SAME,
        "{actual} is not {expected}"
    );
}

fn xs(points: &GlyphPoints) -> Vec<f32> {
    points.places().into_iter().map(|(_, x)| x).collect()
}

fn bytes(points: &GlyphPoints) -> Vec<usize> {
    points.places().into_iter().map(|(byte, _)| byte).collect()
}

/// "abcd" with glyphs 10 wide.
const LTR: [(usize, f32); 4] = [(0, 0.0), (1, 10.0), (2, 20.0), (3, 30.0)];

/// The same four letters of text that runs from right to left: the first byte
/// is the rightmost glyph.
const RTL: [(usize, f32); 4] = [(0, 30.0), (1, 20.0), (2, 10.0), (3, 0.0)];

#[test]
fn a_left_to_right_piece_has_a_place_before_every_letter_and_one_at_the_end() {
    let points = GlyphPoints::new(&LTR, 0.0, 40.0, "abcd");
    assert_eq!(bytes(&points), [0, 1, 2, 3, 4]);
    assert_eq!(xs(&points), [0.0, 10.0, 20.0, 30.0, 40.0]);
}

#[test]
fn the_places_do_not_depend_on_the_order_of_the_glyph_list() {
    let sorted = GlyphPoints::new(&LTR, 0.0, 40.0, "abcd");
    let mut backwards = LTR;
    backwards.reverse();
    let shuffled = [LTR[2], LTR[0], LTR[3], LTR[1]];
    assert_eq!(sorted, GlyphPoints::new(&backwards, 0.0, 40.0, "abcd"));
    assert_eq!(sorted, GlyphPoints::new(&shuffled, 0.0, 40.0, "abcd"));
    let right_to_left = GlyphPoints::new(&RTL, 0.0, 40.0, "abcd");
    let mut reversed = RTL;
    reversed.reverse();
    assert_eq!(
        right_to_left,
        GlyphPoints::new(&reversed, 0.0, 40.0, "abcd")
    );
}

#[test]
fn text_that_runs_right_to_left_has_its_places_running_leftwards() {
    let points = GlyphPoints::new(&RTL, 0.0, 40.0, "abcd");
    assert_eq!(bytes(&points), [0, 1, 2, 3, 4]);
    // The caret before the first letter is at its right edge, the one after
    // the last letter at the left edge of that letter.
    assert_eq!(xs(&points), [40.0, 30.0, 20.0, 10.0, 0.0]);
}

#[test]
fn a_piece_is_drawn_from_its_own_origin() {
    let points = GlyphPoints::new(&[(0, 25.0), (1, 35.0)], 25.0, 45.0, "ab");
    assert_eq!(xs(&points), [25.0, 35.0, 45.0]);
}

#[test]
fn every_place_lies_between_the_start_and_the_end_of_the_piece() {
    let mut random = Lcg(3);
    for _ in 0..200 {
        let letters = 1 + random.next(8);
        let text: String = (0..letters).map(|_| "x").collect();
        let widths: Vec<f32> = (0..letters).map(|_| 4.0 + random.next(9) as f32).collect();
        let total: f32 = widths.iter().sum();
        // Either all drawn left to right or all right to left.
        let left_to_right: Vec<(usize, f32)> = {
            let mut at = 0.0;
            widths
                .iter()
                .enumerate()
                .map(|(index, width)| {
                    let glyph = (index, at);
                    at += width;
                    glyph
                })
                .collect()
        };
        let right_to_left: Vec<(usize, f32)> = left_to_right
            .iter()
            .map(|&(index, x)| (index, total - x - widths[index]))
            .collect();
        for list in [left_to_right, right_to_left] {
            let points = GlyphPoints::new(&list, 0.0, total, &text);
            for (byte, x) in points.places() {
                assert!(
                    (-SAME..=total + SAME).contains(&x),
                    "{byte} at {x} of {total}: {list:?}"
                );
            }
            // A place for every byte, once.
            assert_eq!(bytes(&points), (0..=letters).collect::<Vec<_>>());
            // The caret of a byte is the place of that byte.
            for (byte, x) in points.places() {
                near(points.caret_x(byte), x);
            }
        }
    }
}

#[test]
fn one_glyph_for_two_letters_has_a_place_between_them() {
    // "fi" as one glyph 20 wide, then "x".
    let points = GlyphPoints::new(&[(0, 0.0), (2, 20.0)], 0.0, 30.0, "fix");
    assert_eq!(bytes(&points), [0, 1, 2, 3]);
    assert_eq!(xs(&points), [0.0, 10.0, 20.0, 30.0]);
    // Half the ligature is selected by the place between the letters.
    let (left, right) = points.span(0, 1).expect("the first letter");
    near(left, 0.0);
    near(right, 10.0);
    let (left, right) = points.span(1, 3).expect("the second letter and x");
    near(left, 10.0);
    near(right, 30.0);
}

#[test]
fn one_glyph_for_three_letters_spreads_three_places_evenly() {
    let points = GlyphPoints::new(&[(0, 5.0), (3, 35.0)], 5.0, 45.0, "ffix");
    assert_eq!(bytes(&points), [0, 1, 2, 3, 4]);
    let x = xs(&points);
    for (found, expected) in x.iter().zip([5.0, 15.0, 25.0, 35.0, 45.0]) {
        near(*found, expected);
    }
    assert!(x.windows(2).all(|pair| pair[1] > pair[0]));
}

#[test]
fn a_ligature_of_text_that_runs_right_to_left_is_mirrored() {
    // Two Hebrew letters in one glyph at 0..20: the first is the right half.
    let text = "\u{5d0}\u{5d1}";
    let points = GlyphPoints::new(&[(0, 0.0)], 0.0, 20.0, text);
    assert_eq!(bytes(&points), [0, 2, 4]);
    let x = xs(&points);
    for (found, expected) in x.iter().zip([20.0, 10.0, 0.0]) {
        near(*found, expected);
    }
    // The first letter is the right half of the glyph, so its span is there.
    let (left, right) = points.span(0, 2).expect("the first letter");
    near(left, 10.0);
    near(right, 20.0);
}

#[test]
fn a_mark_inside_a_letter_is_not_a_place() {
    // "e" with a combining accent, then "x". The accent has a glyph of its own
    // at the same place.
    let text = "e\u{301}x";
    let points = GlyphPoints::new(&[(0, 0.0), (1, 0.0), (3, 10.0)], 0.0, 20.0, text);
    assert_eq!(bytes(&points), [0, 3, 4]);
    assert_eq!(xs(&points), [0.0, 10.0, 20.0]);
    // A byte inside the letter is drawn where the letter starts.
    near(points.caret_x(1), 0.0);
    near(points.caret_x(2), 0.0);
}

#[test]
fn a_joined_emoji_is_one_place_to_the_next() {
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
    let text = format!("{family}x");
    let points = GlyphPoints::new(&[(0, 0.0), (family.len(), 18.0)], 0.0, 28.0, &text);
    assert_eq!(bytes(&points), [0, family.len(), family.len() + 1]);
}

#[test]
fn a_piece_with_no_text_has_one_place_at_its_origin() {
    let points = GlyphPoints::new(&[], 7.0, 7.0, "");
    assert_eq!(points.places(), [(0, 7.0)]);
    let nothing = GlyphPoints::new(&[], 0.0, 0.0, "ab");
    assert_eq!(bytes(&nothing), [0, 1, 2]);
}

#[test]
fn a_hand_made_row_gives_the_nearest_byte_and_the_lower_one_on_a_tie() {
    let points = GlyphPoints::new(&LTR, 0.0, 40.0, "abcd");
    let row = RowPoints::from_pieces(100.0, 0..4, "abcd", vec![(0..4, points)]);
    assert_eq!(row.byte_at(100.0, 500.0), 0);
    assert_eq!(row.byte_at(112.0, 500.0), 1);
    assert_eq!(
        row.byte_at(115.0, 500.0),
        1,
        "halfway goes to the lower byte"
    );
    assert_eq!(row.byte_at(116.0, 500.0), 2);
    assert_eq!(row.byte_at(9000.0, 500.0), 4);
    assert_eq!(row.byte_at(-5.0, 500.0), 0);
    for byte in 0..=4 {
        assert_eq!(row.byte_at(row.caret_x(byte, 500.0), 500.0), byte);
    }
}

#[test]
fn a_hand_made_row_keeps_its_places_inside_the_column() {
    let points = GlyphPoints::new(&LTR, 0.0, 40.0, "abcd");
    let row = RowPoints::from_pieces(10.0, 0..4, "abcd", vec![(0..4, points)]);
    // The column ends at 30: the places past it stop there.
    near(row.caret_x(4, 30.0), 30.0);
    near(row.caret_x(0, 30.0), 10.0);
    let spans = row.spans(0, 4, 30.0);
    assert_eq!(spans.len(), 1);
    near(spans[0].0, 10.0);
    near(spans[0].1, 30.0);
}

#[test]
fn trailing_spaces_of_text_that_runs_left_to_right_take_room_one_by_one() {
    // "ab" and three spaces of 4 each.
    let glyphs = [(0, 0.0), (1, 10.0), (2, 20.0), (3, 24.0), (4, 28.0)];
    let points = GlyphPoints::new(&glyphs, 0.0, 32.0, "ab   ");
    let row = RowPoints::from_pieces(0.0, 0..5, "ab   ", vec![(0..5, points)]);
    let places: Vec<f32> = (2..=5).map(|byte| row.caret_x(byte, 500.0)).collect();
    assert_eq!(places, [20.0, 24.0, 28.0, 32.0]);
    // Kept inside the column.
    near(row.caret_x(5, 26.0), 26.0);
}

#[test]
fn trailing_spaces_of_text_that_runs_right_to_left_are_a_limit_the_caret_stays_at_the_text_end() {
    // Three Hebrew letters drawn right to left at 0..30 and a space to their
    // left, hanging outside the row.
    let text = "\u{5d0}\u{5d1}\u{5d2} ";
    let glyphs = [(0, 20.0), (2, 10.0), (4, 0.0), (6, -4.0)];
    let points = GlyphPoints::new(&glyphs, 0.0, 30.0, text);
    let row = RowPoints::from_pieces(0.0, 0..7, text, vec![(0..7, points)]);
    near(row.caret_x(6, 500.0), 0.0);
    near(row.caret_x(7, 500.0), 0.0);
}

#[test]
fn two_pieces_of_a_row_give_spans_that_do_not_overlap() {
    let first = GlyphPoints::new(&[(0, 0.0), (1, 10.0)], 0.0, 20.0, "ab");
    let second = GlyphPoints::new(&[(0, 18.0), (1, 28.0)], 18.0, 38.0, "cd");
    let row = RowPoints::from_pieces(0.0, 0..4, "abcd", vec![(0..2, first), (2..4, second)]);
    let spans = row.spans(0, 4, 500.0);
    assert!(
        spans.windows(2).all(|pair| pair[0].1 <= pair[1].0),
        "{spans:?}"
    );
}

// The second half: real text.

const COLUMN: f32 = 360.0;

fn rows_of_text(text: &str, column: f32) -> Vec<VisualRow> {
    let system = text_system();
    let block = Block::new(BlockId(1), BlockKind::Paragraph, text);
    let theme = Theme::new(ThemeName::SlateDark);
    let layout = layout_block(
        &block,
        &LayoutContext {
            text: &system,
            typography: &Typography::STANDARD,
            family: estel_ui::prose::layout::PROSE_FONT,
            style: ParagraphStyle::WebSerialBlock,
            theme: &theme,
            column,
            notes: estel_ui::prose::notes::Notes::OFF,
        },
    );
    assert_eq!(layout.kind, RowKind::Paragraph);
    layout.rows
}

/// The grapheme boundaries of a row, from its first byte to its end.
fn boundaries(row: &VisualRow) -> Vec<usize> {
    let mut at = vec![row.range.start];
    at.extend(
        grapheme_starts(&row.text)
            .into_iter()
            .map(|offset| row.range.start + offset)
            .filter(|&offset| offset < row.range.end),
    );
    at.push(row.range.end);
    at
}

const PROSE: &str = "The lantern office offers coffee, fine waffles and a field of daffodils \
    near the old harbour, where nothing ever moved except the smoke and the light.";

#[test]
fn the_caret_of_left_to_right_text_grows_with_the_byte_and_stays_in_the_column() {
    for column in [140.0, 240.0, COLUMN] {
        for row in rows_of_text(PROSE, column) {
            let points = RowPoints::new(&row);
            let mut last = f32::NEG_INFINITY;
            for byte in boundaries(&row) {
                let x = points.caret_x(byte, column);
                assert!(
                    x >= row.x - SAME && x <= column + SAME,
                    "{byte} at {x} in {column}"
                );
                assert!(x >= last - SAME, "{byte} at {x} after {last}");
                last = x;
            }
        }
    }
}

#[test]
fn the_byte_of_a_caret_is_found_again_from_its_place() {
    for row in rows_of_text(PROSE, 240.0) {
        let points = RowPoints::new(&row);
        for byte in boundaries(&row) {
            let x = points.caret_x(byte, 240.0);
            let found = points.byte_at(x, 240.0);
            // A row that wraps at the column holds trailing spaces that stop
            // at the column's edge together: the lowest of them is found.
            let at = points.caret_x(found, 240.0);
            assert!((at - x).abs() < SAME, "{byte} at {x} found {found} at {at}");
            if (x - 240.0).abs() > SAME {
                assert_eq!(found, byte, "{byte} at {x}");
            }
        }
    }
}

#[test]
fn trailing_spaces_of_a_row_move_the_caret_right_with_each_space() {
    let rows = rows_of_text("word      ", 400.0);
    let row = &rows[0];
    assert_eq!(&*row.text, "word      ");
    let points = RowPoints::new(row);
    let places: Vec<f32> = (4..=10).map(|byte| points.caret_x(byte, 400.0)).collect();
    assert!(
        places.windows(2).all(|pair| pair[1] > pair[0]),
        "{places:?}"
    );
}

#[test]
fn a_caret_between_the_letters_of_a_ligature_is_between_its_neighbours() {
    // Words with the letter pairs the serif face joins; whether or not the
    // face does, the place between the letters is between the places around.
    for word in [
        "office",
        "coffee",
        "waffles",
        "fine",
        "field",
        "daffodils",
        "affirm",
    ] {
        for row in rows_of_text(word, 400.0) {
            let points = RowPoints::new(&row);
            let text = &*row.text;
            for (at, _) in text.match_indices("ff").chain(text.match_indices("fi")) {
                let (before, between, after) = (
                    points.caret_x(row.range.start + at, 400.0),
                    points.caret_x(row.range.start + at + 1, 400.0),
                    points.caret_x(row.range.start + at + 2, 400.0),
                );
                assert!(
                    before < between && between < after,
                    "{word}: {before} < {between} < {after}"
                );
                assert_eq!(
                    points.byte_at(between, 400.0),
                    row.range.start + at + 1,
                    "{word}"
                );
            }
            let triple = text.find("ffi");
            if let Some(at) = triple {
                let places: Vec<f32> = (0..=3)
                    .map(|k| points.caret_x(row.range.start + at + k, 400.0))
                    .collect();
                assert!(
                    places.windows(2).all(|pair| pair[1] > pair[0]),
                    "{places:?}"
                );
            }
        }
    }
}

#[test]
fn spans_of_the_rows_of_a_block_follow_each_other_without_overlap() {
    let rows = rows_of_text(PROSE, 240.0);
    for row in &rows {
        let points = RowPoints::new(row);
        let spans = points.spans(row.range.start, row.range.end, 240.0);
        assert!(!spans.is_empty());
        assert!(spans.windows(2).all(|pair| pair[0].1 <= pair[1].0));
        for (left, right) in spans {
            assert!(left >= row.x - SAME && right <= 240.0 + SAME && right > left);
        }
        // Half of the row is a stretch that reaches no further than the whole.
        let middle = row.range.start + (row.range.len() / 2);
        let half = points.spans(row.range.start, middle, 240.0);
        let all = points.spans(row.range.start, row.range.end, 240.0);
        if let (Some(half), Some(all)) = (half.last(), all.last()) {
            assert!(half.1 <= all.1 + SAME);
        }
    }
}

#[test]
fn an_empty_row_has_one_place_at_its_start() {
    let system = text_system();
    let block = Block::new(BlockId(1), BlockKind::Paragraph, "");
    let theme = Theme::new(ThemeName::SlateDark);
    let layout = layout_block(
        &block,
        &LayoutContext {
            text: &system,
            typography: &Typography::STANDARD,
            family: estel_ui::prose::layout::PROSE_FONT,
            style: ParagraphStyle::BookIndent,
            theme: &theme,
            column: COLUMN,
            notes: estel_ui::prose::notes::Notes::OFF,
        },
    );
    let row = &layout.rows[0];
    let points = RowPoints::new(row);
    assert_eq!(points.bytes(), [0]);
    near(points.caret_x(0, COLUMN), row.x);
    assert!(row.x > 0.0, "the first row of a book paragraph is indented");
}

#[test]
fn hebrew_arabic_and_mixed_lines_never_panic_and_stay_in_the_column() {
    let lines = [
        hebrew(6),
        arabic(6),
        format!("mixed {} and {} text {}", hebrew(2), arabic(1), hebrew(1)),
        "abc \u{5e9}\u{5dc}\u{5d5}\u{5dd} 123 \u{645}\u{631}\u{62d} def".to_owned(),
    ];
    for text in lines {
        for column in [120.0, 220.0, COLUMN] {
            for row in rows_of_text(&text, column) {
                let points = RowPoints::new(&row);
                let spans = points.spans(row.range.start, row.range.end, column);
                for byte in boundaries(&row) {
                    let x = points.caret_x(byte, column);
                    assert!(
                        x >= row.x - SAME && x <= column + SAME,
                        "{byte} at {x} of {column} {}",
                        facts(&text)
                    );
                    let found = points.byte_at(x, column);
                    assert!(row.range.contains(&found) || found == row.range.end);
                }
                for (left, right) in spans {
                    assert!(
                        left >= row.x - SAME && right <= column + SAME,
                        "{left}..{right} of {column} {}",
                        facts(&text)
                    );
                }
            }
        }
    }
}
