//! Lines placed from the glyph lists the text system of Linux gave for them.
//!
//! Each list below is what that text system returned for the text next to it
//! (byte and left edge of each glyph, in the order of the list, and the width
//! of the line), written down so that the lines are cut and placed from it on
//! every machine, whatever its own text system gives. What has to hold is what
//! the generated text checks for every line: the pieces of a row hold the
//! glyphs of its bytes once, none is drawn left of the start of its line, and
//! the glyphs of one row do not lie over one another's.

use std::ops::Range;

use estel_core::{Mark, MarkFlags};
use estel_ui::prose::wrap::{in_visual_order, rows_of, text_to_shape};

use super::common::{Cases, hand_made, listed_backwards};
use super::generated::{check_piece_strikes, check_what_is_drawn};

/// How narrow and how wide the room of a row is, in the widths the generated
/// text is laid out in.
const COLUMNS: [f32; 9] = [3.0, 9.0, 14.0, 40.0, 90.0, 180.0, 400.0, 700.0, 6000.0];

/// A joiner and an emoji that are one cluster on Linux (all their glyphs carry
/// byte 0), then Arabic, a separator and a mark.
const JOINER_EMOJI_ARABIC: &str = "\u{200d}👍🏽مرحبا بالعالم كيف حالك\u{2028}\u{301}";
const JOINER_EMOJI_ARABIC_WIDTH: f32 = 192.21399;
const JOINER_EMOJI_ARABIC_GLYPHS: [(usize, f32); 27] = [
    (0, 192.21399),
    (0, 177.958),
    (0, 163.702),
    (11, 154.86386),
    (13, 145.75986),
    (15, 135.56015),
    (17, 130.58115),
    (19, 125.5538),
    (21, 120.9833),
    (22, 116.391014),
    (24, 111.36367),
    (26, 106.33633),
    (28, 98.376366),
    (30, 93.34902),
    (32, 88.32168),
    (34, 77.34048),
    (36, 72.76997),
    (37, 64.91475),
    (39, 59.935745),
    (41, 42.855667),
    (43, 38.285168),
    (44, 28.08546),
    (46, 23.058117),
    (48, 18.030773),
    (50, 4.1250114),
    (52, 1.1444092e-5),
    (52, 1.1444092e-5),
];

/// A heading of a letter mark, punctuation and Hebrew, four next-line
/// characters (shaped as no-break spaces), an acute accent, a dash and an
/// address. The accent joins the cluster of the last space, and its glyph is
/// listed after the space's but drawn to the right of it.
const HEADING: &str = "\u{61c}.,;:!?\u{5d0}\u{5d1}\u{85}\u{85}\u{85}\u{85}\u{301}\u{2014}https://example.com/a/b/c  \u{fe0f}";
const HEADING_WIDTH: f32 = 397.8578;
const HEADING_GLYPHS: [(usize, f32); 43] = [
    (0, 397.8578),
    (2, 391.75778),
    (3, 385.0778),
    (4, 378.2778),
    (5, 371.4778),
    (6, 364.45782),
    (7, 354.23782),
    (8, 339.67728),
    (10, 327.48),
    (12, 322.30002),
    (14, 317.12003),
    (16, 311.94003),
    (18, 306.76004),
    (18, 313.04004),
    (22, 282.54004),
    (49, 272.10004),
    (48, 263.48004),
    (47, 251.02003),
    (46, 242.40004),
    (45, 231.02003),
    (44, 222.40004),
    (43, 201.98004),
    (42, 189.74004),
    (41, 179.30003),
    (40, 173.20003),
    (39, 162.14003),
    (38, 155.28003),
    (37, 142.52003),
    (36, 122.10004),
    (35, 110.72004),
    (34, 98.54004),
    (33, 87.48004),
    (32, 78.86004),
    (31, 70.240036),
    (30, 63.440037),
    (29, 52.940037),
    (28, 40.18004),
    (27, 32.02004),
    (26, 23.860039),
    (25, 10.360039),
    (50, 5.1800385),
    (51, 3.8146973e-5),
    (52, 3.8146973e-5),
];

/// A letter mark and a family of three, joined (a cluster of one glyph per
/// person and joiner, all of byte 2, where the machine has no emoji font).
const MARK_FAMILY: &str = "\u{61c}👨\u{200d}👩\u{200d}👧";
const MARK_FAMILY_WIDTH: f32 = 42.768;
const MARK_FAMILY_GLYPHS: [(usize, f32); 6] = [
    (0, 42.768),
    (2, 28.512001),
    (2, 28.512001),
    (2, 14.2560005),
    (2, 14.2560005),
    (2, 0.0),
];

/// Every check of the generated text that is about where a line's pieces are
/// drawn, for `source` listed as given, listed the other way round, with and
/// without a struck stretch, in every column.
pub(super) fn check_placed(name: &str, source: &str, width: f32, glyphs: &[(usize, f32)]) {
    let mut cases = Cases::new();
    let shaped = text_to_shape(source);
    let listed = hand_made(&shaped, width, glyphs);
    let boundary = |from: usize| (from..=source.len()).find(|&at| source.is_char_boundary(at));
    let struck: Vec<Range<usize>> =
        match (boundary(source.len() / 3), boundary(source.len() * 2 / 3)) {
            (Some(from), Some(to)) if from < to => std::iter::once(from..to).collect(),
            _ => Vec::new(),
        };
    for (which, list) in [
        ("as the text system listed it", listed.clone()),
        (
            "listed the other way round",
            listed_backwards(&in_visual_order(&listed)),
        ),
    ] {
        for struck in [&[][..], &struck] {
            for column in COLUMNS {
                let context = || format!("{name}, {which}, struck {struck:?}, column {column}");
                let rows = rows_of(&list, source, struck, column, column);
                cases.case(context, || {
                    for row in &rows {
                        if let Some(piece) = row.pieces.iter().find(|piece| piece.shift < -0.01) {
                            return Err(format!(
                                "the piece {:?} is drawn {} to the right of where it starts",
                                piece.range, -piece.shift
                            ));
                        }
                    }
                    check_what_is_drawn(&in_visual_order(&list), source, column, &rows)?;
                    let marks: Vec<Mark> = struck
                        .iter()
                        .map(|range| Mark {
                            range: range.clone(),
                            flags: MarkFlags::STRIKE,
                        })
                        .collect();
                    for row in &rows {
                        let text_end =
                            row.range.start + source[row.range.clone()].trim_end_matches(' ').len();
                        for piece in &row.pieces {
                            check_piece_strikes(piece, source, text_end, &marks)?;
                            let drawn_to = piece
                                .line
                                .runs
                                .iter()
                                .flat_map(|run| run.glyphs.iter())
                                .map(|glyph| f32::from(glyph.position.x))
                                .fold(0.0, f32::max);
                            if piece.width + 0.01 < drawn_to {
                                return Err(format!(
                                    "the piece {:?} is {} wide and has a glyph at {drawn_to}",
                                    piece.range, piece.width
                                ));
                            }
                        }
                    }
                    Ok(())
                });
            }
        }
    }
    cases.finish(name);
}

#[test]
fn a_joiner_and_an_emoji_of_one_cluster_before_arabic_do_not_lie_over_the_letters() {
    check_placed(
        "a_joiner_and_an_emoji_of_one_cluster_before_arabic_do_not_lie_over_the_letters",
        JOINER_EMOJI_ARABIC,
        JOINER_EMOJI_ARABIC_WIDTH,
        &JOINER_EMOJI_ARABIC_GLYPHS,
    );
}

#[test]
fn a_mark_listed_before_its_space_in_a_right_to_left_line_is_drawn_from_the_start_of_its_piece() {
    check_placed(
        "a_mark_listed_before_its_space_in_a_right_to_left_line_is_drawn_from_the_start_of_its_piece",
        HEADING,
        HEADING_WIDTH,
        &HEADING_GLYPHS,
    );
}

#[test]
fn a_letter_mark_before_a_family_of_one_cluster_is_drawn_from_the_start_of_its_piece() {
    check_placed(
        "a_letter_mark_before_a_family_of_one_cluster_is_drawn_from_the_start_of_its_piece",
        MARK_FAMILY,
        MARK_FAMILY_WIDTH,
        &MARK_FAMILY_GLYPHS,
    );
}

#[test]
fn a_joiner_and_an_emoji_with_a_glyph_each_before_arabic_do_not_lie_over_the_letters() {
    // With a font for the emoji the cluster has two glyphs, of 20 and 9 wide,
    // both of byte 0; the Arabic after it is as listed without such a font.
    let mut glyphs = vec![(0, 184.0), (0, 164.0)];
    glyphs.extend_from_slice(&JOINER_EMOJI_ARABIC_GLYPHS[3..]);
    check_placed(
        "a_joiner_and_an_emoji_with_a_glyph_each_before_arabic_do_not_lie_over_the_letters",
        JOINER_EMOJI_ARABIC,
        184.0,
        &glyphs,
    );
}

#[test]
fn clusters_that_start_with_a_joiner_but_draw_an_emoji_give_a_list_its_direction() {
    // The first cluster is a joiner and an emoji, the second a letter, listed
    // from the right.
    let text = "\u{200d}👍b";
    let list = hand_made(text, 28.0, &[(0, 8.0), (7, 0.0)]);
    let places: Vec<(usize, f32)> = in_visual_order(&list)
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| (glyph.index, f32::from(glyph.position.x)))
        .collect();
    assert_eq!(
        places,
        [(7, 0.0), (0, 8.0)],
        "the list runs from left to right"
    );
}

#[test]
fn a_line_through_a_family_of_emoji_reaches_the_glyphs_that_start_with_a_joiner() {
    // Three people joined, drawn right to left: the glyphs of the second and
    // the third start at a joiner, and are drawn as much as the first.
    let text = "👨\u{200d}👩\u{200d}👧";
    let list = hand_made(text, 30.0, &[(11, 0.0), (4, 10.0), (0, 20.0)]);
    let rows = rows_of(
        &list,
        text,
        &std::iter::once(0..text.len()).collect::<Vec<_>>(),
        100.0,
        100.0,
    );
    let strikes: Vec<(f32, f32)> = rows[0]
        .pieces
        .iter()
        .flat_map(|piece| {
            piece.strikes.iter().map(move |strike| {
                (
                    piece.x - piece.shift + strike.start,
                    piece.x - piece.shift + strike.end,
                )
            })
        })
        .collect();
    assert_eq!(strikes, [(0.0, 30.0)], "one line through all three");
}

/// What the check of strike lines says of every piece of the rows cut from
/// `glyphs`, with `struck` struck through in the text.
fn strikes_checked(
    source: &str,
    width: f32,
    glyphs: &[(usize, f32)],
    lines: &[Range<usize>],
    struck: Range<usize>,
    column: f32,
) -> Result<(), String> {
    let list = hand_made(source, width, glyphs);
    let marks = [Mark {
        range: struck,
        flags: MarkFlags::STRIKE,
    }];
    for row in rows_of(&list, source, lines, column, column) {
        for piece in &row.pieces {
            check_piece_strikes(piece, source, row.range.end, &marks)?;
        }
    }
    Ok(())
}

/// A letter with two accents, as the text system of Linux lists it: both
/// accents are one glyph of the byte of the letter, at the edge where the
/// letter ends, and its mark is drawn over the letter from there.
const ACCENTED: &str = "\u{2066}e\u{301}\u{301}https:/";
const ACCENTED_GLYPHS: [(usize, f32); 10] = [
    (0, 0.0),
    (3, 0.0),
    (3, 9.5205),
    (8, 8.9925),
    (9, 19.899),
    (10, 26.6145),
    (11, 33.33),
    (12, 43.725),
    (13, 52.107),
    (14, 57.7665),
];

/// A family of three, which a line through its first two people strikes
/// without the third: five glyphs of one byte, listed from the right.
const FAMILY: &str = "\u{61c}👨\u{200d}👩\u{200d}👧";
const FAMILY_GLYPHS: [(usize, f32); 6] = [
    (0, 42.768),
    (2, 28.512),
    (2, 28.512),
    (2, 14.256),
    (2, 14.256),
    (2, 0.0),
];

#[test]
fn a_line_that_starts_after_an_accent_is_not_laid_over_the_accent() {
    // The second accent is struck and the letter and the first one are not.
    // The line starts at the first letter after them, where the accent's own
    // glyph is listed, but the accent is drawn over the letter before it.
    for column in [9.0, 90.0, 6000.0] {
        let checked = strikes_checked(
            ACCENTED,
            64.878,
            &ACCENTED_GLYPHS,
            &std::iter::once(6..15).collect::<Vec<_>>(),
            6..15,
            column,
        );
        assert_eq!(checked, Ok(()), "column {column}");
    }
}

#[test]
fn a_line_through_part_of_a_family_of_emoji_is_not_asked_to_reach_the_rest() {
    // The first person and the joiner after it are struck, the rest of the
    // family is not: the line lies over two of the five glyphs.
    for column in [9.0, 90.0, 6000.0] {
        let checked = strikes_checked(
            FAMILY,
            42.768,
            &FAMILY_GLYPHS,
            &std::iter::once(0..9).collect::<Vec<_>>(),
            0..9,
            column,
        );
        assert_eq!(checked, Ok(()), "column {column}");
    }
}

#[test]
fn a_family_of_emoji_that_is_struck_whole_has_to_have_a_line_over_every_glyph() {
    // The glyphs are those of the family struck in part, but every byte is
    // struck and no line is given: the check sees what is missing.
    let checked = strikes_checked(FAMILY, 42.768, &FAMILY_GLYPHS, &[], 0..FAMILY.len(), 6000.0);
    assert!(
        checked.is_err_and(|why| why.contains("has no line over it")),
        "a struck cluster with no line"
    );
}

#[test]
fn a_line_over_a_word_that_is_not_struck_is_seen_next_to_an_accent() {
    // Nothing is struck, but a line is given over the word after the accents.
    let checked = strikes_checked(
        ACCENTED,
        64.878,
        &ACCENTED_GLYPHS,
        &std::iter::once(8..15).collect::<Vec<_>>(),
        0..0,
        6000.0,
    );
    assert!(
        checked
            .as_ref()
            .is_err_and(|why| why.contains("which is not struck")),
        "a line over a word that is not struck: {checked:?}"
    );
}

#[test]
fn a_line_through_a_cluster_that_starts_with_a_joiner_covers_what_it_draws() {
    // A joiner and an emoji are one cluster (two glyphs of byte 0), then a
    // letter. All of it is struck, in the order of the bytes: the line starts
    // at the cluster, whose first character draws nothing.
    let text = "\u{200d}👍b";
    let list = hand_made(text, 24.0, &[(0, 0.0), (0, 8.0), (7, 16.0)]);
    let rows = rows_of(
        &list,
        text,
        &std::iter::once(0..text.len()).collect::<Vec<_>>(),
        100.0,
        100.0,
    );
    let strikes: Vec<Range<f32>> = rows[0]
        .pieces
        .iter()
        .flat_map(|piece| piece.strikes.clone())
        .collect();
    assert_eq!(
        strikes,
        [0.0..24.0],
        "one line, from the cluster to the end"
    );
}

#[test]
fn a_list_of_a_joiner_and_an_emoji_before_a_letter_mark_is_listed_from_the_right() {
    // Every glyph is in one place and the line has a width. The cluster of the
    // joiner and the emoji draws, though its first character does not, and the
    // letter mark after it draws nothing: the room is left to the mark, which
    // makes the list a mirrored one.
    let text = "\u{200d}👍\u{61c}";
    let list = hand_made(text, 10.0, &[(0, 0.0), (0, 0.0), (7, 0.0)]);
    let bytes: Vec<usize> = in_visual_order(&list)
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| glyph.index)
        .collect();
    assert_eq!(bytes, [7, 0, 0], "the list is put from left to right");
}

#[test]
fn a_struck_glyph_at_the_end_of_a_piece_has_to_have_a_line() {
    let checked = strikes_checked("ab", 18.0, &[(0, 0.0), (1, 9.0)], &[], 1..2, 6000.0);
    assert!(
        checked.is_err_and(|why| why.contains("byte 1")),
        "the last glyph is struck and has no line"
    );
}

#[test]
fn a_line_over_the_glyph_at_the_end_of_a_piece_that_is_not_struck_is_seen() {
    let checked = strikes_checked(
        "ab",
        18.0,
        &[(0, 0.0), (1, 9.0)],
        &std::iter::once(0..2).collect::<Vec<_>>(),
        0..1,
        6000.0,
    );
    assert!(
        checked.is_err_and(|why| why.contains("byte 1") && why.contains("not struck")),
        "the last glyph is not struck and has a line over it"
    );
}

#[test]
fn a_mark_listed_where_a_struck_space_hangs_after_it_is_not_judged_for_a_line() {
    // The accent has no room of its own: the spaces that hang after the
    // letter are struck, and the line over them is not over the accent.
    let source = " \u{301}   ";
    let list = hand_made(
        source,
        18.0,
        &[(0, 0.0), (0, 4.5), (3, 4.5), (4, 9.0), (5, 13.5)],
    );
    let marks = [Mark {
        range: 3..6,
        flags: MarkFlags::STRIKE,
    }];
    let end = source.trim_end_matches(' ').len();
    for row in rows_of(&list, source, std::slice::from_ref(&(3..6)), 14.0, 14.0) {
        for piece in &row.pieces {
            check_piece_strikes(piece, source, end, &marks).expect("no fault in the line");
        }
    }
}

#[test]
fn a_mark_of_another_grapheme_listed_after_a_glyph_at_its_place_is_told_from_other_places() {
    use super::generated::mark_listed_after_a_glyph_at_its_place as shared;
    // A separator that draws, an e, and an accent of the e; the accent is
    // listed after the separator at the place the separator ends.
    let text = "\u{2029}e\u{301}";
    let at = |glyphs: &[(usize, f32)]| shared(&hand_made(text, 10.0, glyphs), text);
    assert!(at(&[(3, 0.0), (0, 4.0), (4, 4.0)]), "the mark comes after");
    // Listed before the glyph, the mark is not in question.
    assert!(
        !at(&[(3, 0.0), (4, 4.0), (0, 4.0)]),
        "the mark comes before"
    );
    // Two glyphs that start graphemes at one place are judged as ever.
    assert!(!at(&[(0, 4.0), (3, 4.0)]), "two graphemes");
    // The mark of the grapheme of the glyph is in no question either.
    let own = "e\u{301}";
    assert!(!shared(&hand_made(own, 10.0, &[(0, 4.0), (1, 4.0)]), own));
    // Nor is a mark at another place.
    assert!(!at(&[(3, 0.0), (0, 4.0), (4, 9.0)]), "another place");
}
