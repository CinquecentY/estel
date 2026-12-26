//! Lines whose list puts the glyph of a character that draws nothing (a letter
//! mark, a variation selector) at a place of its own, written down as the text
//! system of Windows gave them. That place says nothing of where the text next
//! to it is, so the text keeps its width and its place.

use std::ops::Range;

use estel_ui::prose::wrap::rows_of;

use super::common::hand_made;
use super::linux_lists::check_placed;

/// A letter mark, a word, a zero-width space, a space that holds an accent, and
/// punctuation. The letter mark is listed first and lies inside the word.
const MARK_BEFORE_A_WORD: &str = "\u{61c}text \u{200b} \u{301}.,;:!?";
const MARK_BEFORE_A_WORD_WIDTH: f32 = 76.6097;
const MARK_BEFORE_A_WORD_GLYPHS: [(usize, f32); 14] = [
    (0, 4.5198),
    (2, 0.0),
    (3, 6.7155),
    (4, 15.708),
    (5, 25.5585),
    (6, 32.2741),
    (10, 36.8445),
    (10, 41.4151),
    (13, 41.4151),
    (14, 45.8535),
    (15, 51.381),
    (16, 57.0406),
    (17, 62.7),
    (18, 68.5246),
];

/// A letter mark and a variation selector before a family of emoji that is
/// drawn as one glyph, and two joined glyphs of no width at its end.
const MARK_BEFORE_A_FAMILY: &str = "\u{61c}\u{fe0f}👨\u{200d}👩\u{200d}👧";
const MARK_BEFORE_A_FAMILY_GLYPHS: [(usize, f32); 4] =
    [(0, 4.5198), (5, 0.0), (9, 6.7756), (16, 6.7756)];

/// Carriage returns (spaces) around a letter mark, and an accent, a dash.
const MARK_BETWEEN_SPACES: &str = "\u{301}\r\u{61c}\r\u{301}—";
const MARK_BETWEEN_SPACES_GLYPHS: [(usize, f32); 6] = [
    (0, 0.0),
    (2, 0.0),
    (3, 9.090275),
    (5, 4.5705),
    (6, 9.141),
    (8, 9.141),
];

/// The rows cut from the list, as their bytes and widths.
fn rows_in(
    source: &str,
    width: f32,
    glyphs: &[(usize, f32)],
    column: f32,
) -> Vec<(Range<usize>, f32)> {
    let list = hand_made(source, width, glyphs);
    rows_of(&list, source, &[], column, column)
        .into_iter()
        .map(|row| (row.range, row.width))
        .collect()
}

/// A letter that comes before a letter mark, which is listed at a place of its
/// own after the first letter of the word it stands in front of.
const LETTER_BEFORE_A_MARK: &str = "x\u{61c}ab";
const LETTER_BEFORE_A_MARK_GLYPHS: [(usize, f32); 4] = [(0, 0.0), (1, 9.0), (3, 4.5), (4, 11.0)];
/// The same line with the letter mark at the place its letter has.
const LETTER_BEFORE_A_MARK_AT_ITS_PLACE: [(usize, f32); 4] =
    [(0, 0.0), (1, 4.5), (3, 4.5), (4, 11.0)];

#[test]
#[ignore = "a known fault: the letter before such a mark is as wide as the room up to it"]
fn a_letter_mark_listed_inside_a_word_does_not_take_the_width_of_the_letter_before_it() {
    // The mark is listed at 9 though the letter after it is at 4.5; the rows
    // come out as they do with the mark at 4.5.
    for column in [6.0, 7.0, 9.5, 12.0, 6000.0] {
        assert_eq!(
            rows_in(
                LETTER_BEFORE_A_MARK,
                20.0,
                &LETTER_BEFORE_A_MARK_GLYPHS,
                column
            ),
            rows_in(
                "x\u{61c}ab",
                20.0,
                &LETTER_BEFORE_A_MARK_AT_ITS_PLACE,
                column
            ),
            "column {column}"
        );
    }
}

#[test]
fn rows_cut_from_a_line_with_a_letter_mark_inside_its_word_stay_in_the_column() {
    check_placed(
        "rows_cut_from_a_line_with_a_letter_mark_inside_its_word_stay_in_the_column",
        MARK_BEFORE_A_WORD,
        MARK_BEFORE_A_WORD_WIDTH,
        &MARK_BEFORE_A_WORD_GLYPHS,
    );
}

#[test]
fn a_family_of_emoji_after_a_letter_mark_is_a_row_of_its_own_width() {
    check_placed(
        "a_family_of_emoji_after_a_letter_mark_is_a_row_of_its_own_width",
        MARK_BEFORE_A_FAMILY,
        6.7756,
        &MARK_BEFORE_A_FAMILY_GLYPHS,
    );
    let rows = rows_in(
        MARK_BEFORE_A_FAMILY,
        6.7756,
        &MARK_BEFORE_A_FAMILY_GLYPHS,
        6000.0,
    );
    assert!(
        (rows[0].1 - 6.7756).abs() < 0.01,
        "the row is {} wide",
        rows[0].1
    );
}

#[test]
fn a_letter_mark_between_spaces_that_hold_an_accent_stays_in_the_column() {
    check_placed(
        "a_letter_mark_between_spaces_that_hold_an_accent_stays_in_the_column",
        MARK_BETWEEN_SPACES,
        28.742998,
        &MARK_BETWEEN_SPACES_GLYPHS,
    );
}
