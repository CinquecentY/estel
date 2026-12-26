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

use estel_ui::prose::wrap::{in_visual_order, rows_of, text_to_shape};

use super::common::{Cases, hand_made, listed_backwards};
use super::generated::check_what_is_drawn;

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
fn check_placed(name: &str, source: &str, width: f32, glyphs: &[(usize, f32)]) {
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
                    check_what_is_drawn(&in_visual_order(&list), source, column, &rows).map(|_| ())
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
