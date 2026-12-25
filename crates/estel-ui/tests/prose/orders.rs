//! The text systems do not list the glyphs of right-to-left text the same way:
//! one lists them where they are on screen, the other in the order they are
//! read, the first glyph the rightmost. Rows, pieces and the lines through
//! struck text have to come out the same from either list.
//!
//! The lines here are made by hand, glyph by glyph, so nothing depends on the
//! fonts of the machine. The list in the order of the screen is what the text
//! system of Windows gives (its source sorts the glyphs of a run by position);
//! the list in the other order is what the text system of Linux gives for a
//! paragraph that runs right to left (its source lays the glyphs out with the
//! pen moving left while it walks them in the order they are read). These
//! tests rest on that reading of the sources, not on a run on Linux.

use std::ops::Range;

use estel_core::{break_opportunities, grapheme_starts};
use estel_ui::prose::wrap::{Cut, in_visual_order, rows_of};
use gpui_kit::ShapedLine;

use super::common::{hand_made, listed_backwards};

/// How far a number worked out twice may differ, in pixels.
const SAME: f32 = 0.05;

/// How much less room the first row has than the others.
const INDENT: f32 = 15.0;

/// Widths of the room a row has, from narrower than a word to wider than the
/// line.
const LIMITS: [f32; 9] = [12.0, 30.0, 60.0, 100.0, 160.0, 250.0, 400.0, 900.0, 5000.0];

/// A character's width on a line made by hand. Characters differ so that
/// a sum of widths does not come out right by chance.
fn advance(c: char) -> f32 {
    if c == ' ' {
        4.0
    } else {
        6.0 + (c as u32 % 5) as f32 * 2.0
    }
}

/// The glyphs of one line, listed the way each of the text systems lists them.
struct Model {
    text: String,
    /// The width of the character that starts at each byte; 0 inside one.
    push: Vec<f32>,
    /// Where each character's glyph is on screen, by the byte it starts at.
    left: Vec<f32>,
    /// The list of the screen's order and the list the other way round, as
    /// `(name, line)`.
    lists: Vec<(&'static str, ShapedLine)>,
}

/// A line of the stretches `(text, runs right to left)` in the order they are
/// read, in a paragraph that runs the way `paragraph_rtl` says.
fn model(stretches: &[(&str, bool)], paragraph_rtl: bool) -> Model {
    let text: String = stretches.iter().map(|(part, _)| *part).collect();
    let total: f32 = text.chars().map(advance).sum();
    let mut push = vec![0.0; text.len()];
    let mut left = vec![0.0; text.len()];
    let mut glyphs: Vec<(usize, f32)> = Vec::new();
    let (mut byte, mut read) = (0, 0.0);
    for (part, rtl) in stretches {
        let width: f32 = part.chars().map(advance).sum();
        let edge = if paragraph_rtl {
            total - read - width
        } else {
            read
        };
        let mut pen = if *rtl { edge + width } else { edge };
        for c in part.chars() {
            let x = if *rtl {
                pen -= advance(c);
                pen
            } else {
                let x = pen;
                pen += advance(c);
                x
            };
            push[byte] = advance(c);
            left[byte] = x;
            glyphs.push((byte, x));
            byte += c.len_utf8();
        }
        read += width;
    }
    glyphs.sort_by(|a, b| a.1.total_cmp(&b.1));
    let on_screen = hand_made(&text, total, &glyphs);
    let backwards = listed_backwards(&on_screen);
    Model {
        text,
        push,
        left,
        lists: vec![("screen order", on_screen), ("reading order", backwards)],
    }
}

/// Where rows end, worked out from the width of each character alone: after
/// the last place a line may be cut at that still fits, else after the last
/// grapheme that does, and never before one grapheme.
fn expected_ends(model: &Model, first: f32, limit: f32) -> Vec<usize> {
    let text = &model.text;
    let breaks = break_opportunities(text);
    let graphemes = grapheme_starts(text);
    let width = |from: usize, to: usize| -> f32 {
        let shown = from + text[from..to].trim_end_matches(' ').len();
        model.push[from..shown].iter().sum()
    };
    let mut ends: Vec<usize> = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let room = if ends.is_empty() { first } else { limit };
        if width(start, text.len()) <= room {
            ends.push(text.len());
            break;
        }
        let fits = |at: &usize| width(start, *at) <= room;
        let end = breaks
            .iter()
            .copied()
            .filter(|&at| at > start)
            .take_while(fits)
            .last()
            .or_else(|| {
                graphemes
                    .iter()
                    .copied()
                    .filter(|&at| at > start)
                    .take_while(fits)
                    .last()
            })
            .or_else(|| graphemes.iter().copied().find(|&at| at > start))
            .unwrap_or(text.len());
        ends.push(end);
        start = end;
    }
    ends
}

/// Where the glyphs of a row's pieces are, from the row's origin, by byte of
/// the whole line.
fn drawn_glyphs(row: &Cut) -> Vec<(usize, f32)> {
    let mut drawn: Vec<(usize, f32)> = row
        .pieces
        .iter()
        .flat_map(|piece| {
            piece.line.runs.iter().flat_map(move |run| {
                run.glyphs.iter().map(move |glyph| {
                    (
                        piece.range.start + glyph.index,
                        piece.x + f32::from(glyph.position.x) - piece.shift,
                    )
                })
            })
        })
        .collect();
    drawn.sort_by_key(|glyph| glyph.0);
    drawn
}

/// Everything that is true of the rows of a line made by hand, from the list
/// of either text system.
fn check(model: &Model, name: &str, line: &ShapedLine, struck: &[Range<usize>], limit: f32) {
    let first = (limit - INDENT).max(1.0);
    let what = format!("{name}, {:?}, struck {struck:?}, limit {limit}", model.text);
    let rows = rows_of(line, &model.text, struck, first, limit);
    let ends: Vec<usize> = rows.iter().map(|row| row.range.end).collect();
    assert_eq!(ends, expected_ends(model, first, limit), "row ends: {what}");
    let mut start = 0;
    for row in &rows {
        assert_eq!(row.range.start, start, "rows follow each other: {what}");
        start = row.range.end;
        let text = &model.text[row.range.clone()];
        let shown = row.range.start + text.trim_end_matches(' ').len();
        // The glyphs of the shown text sit one after the other from the row's
        // origin, in the order they are on screen.
        let mut on_screen: Vec<(usize, f32)> = model
            .text
            .char_indices()
            .filter(|&(at, _)| at >= row.range.start && at < shown)
            .map(|(at, _)| (at, model.left[at]))
            .collect();
        on_screen.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut pen = 0.0;
        let mut want: Vec<(usize, f32)> = Vec::new();
        for &(at, _) in &on_screen {
            want.push((at, pen));
            pen += model.push[at];
        }
        want.sort_by_key(|glyph| glyph.0);
        assert!(
            (row.width - pen).abs() <= SAME,
            "the row {:?} is {} wide, its glyphs take {pen}: {what}",
            row.range,
            row.width
        );
        let got: Vec<(usize, f32)> = drawn_glyphs(row)
            .into_iter()
            .filter(|&(at, _)| at < shown)
            .collect();
        assert_eq!(
            got.iter().map(|glyph| glyph.0).collect::<Vec<_>>(),
            want.iter().map(|glyph| glyph.0).collect::<Vec<_>>(),
            "the glyphs of the row {:?}: {what}",
            row.range
        );
        // Every glyph of a row of more than one character is in the column.
        let single = row.range.len()
            == model.text[row.range.clone()]
                .chars()
                .next()
                .map_or(0, char::len_utf8);
        for &(at, x) in &got {
            assert!(
                single || (-SAME..=limit + SAME).contains(&(x + model.push[at])),
                "the glyph of byte {at} is drawn from {x} to {}, outside the column of {limit}: \
                 {what}",
                x + model.push[at]
            );
        }
        for (got, want) in got.iter().zip(&want) {
            assert!(
                (got.1 - want.1).abs() <= SAME,
                "the glyph of byte {} is drawn at {}, it belongs at {}: {what}",
                got.0,
                got.1,
                want.1
            );
        }
        // No glyph of a piece lies left of the start of its line.
        for piece in &row.pieces {
            assert!(
                piece.shift >= -SAME,
                "the piece {:?} is drawn {} to the right of where it starts: {what}",
                piece.range,
                -piece.shift
            );
        }
        // Lines run through the struck glyphs and no others.
        let strikes: Vec<Range<f32>> = row
            .pieces
            .iter()
            .flat_map(|piece| {
                piece.strikes.iter().map(move |strike| {
                    piece.x - piece.shift + strike.start..piece.x - piece.shift + strike.end
                })
            })
            .collect();
        let reach: f32 = model.push[row.range.clone()].iter().sum();
        for strike in &strikes {
            assert!(
                strike.start >= -SAME && strike.end <= reach + SAME && strike.end > strike.start,
                "a line {strike:?} lies outside the row {:?} (to {reach}): {what}",
                row.range
            );
        }
        for &(at, x) in &got {
            let middle = x + model.push[at] / 2.0;
            let covered = strikes
                .iter()
                .any(|strike| strike.start <= middle && middle <= strike.end);
            let is_struck = struck.iter().any(|range| range.contains(&at));
            assert_eq!(
                covered, is_struck,
                "the glyph of byte {at} at {x} is struck {is_struck} and has a line through it \
                 {covered}: {what}"
            );
        }
    }
    assert_eq!(start, model.text.len(), "the rows hold every byte: {what}");
}

/// The ranges of the text from the start of `from` to the end of `to`.
fn between(text: &str, from: &str, to: &str) -> Range<usize> {
    let start = text.find(from).expect("the start is in the text");
    let end = text.find(to).expect("the end is in the text") + to.len();
    start..end
}

fn check_all(stretches: &[(&str, bool)], struck_by: &dyn Fn(&str) -> Vec<Vec<Range<usize>>>) {
    for paragraph_rtl in [false, true] {
        let model = model(stretches, paragraph_rtl);
        for struck in struck_by(&model.text) {
            for (name, line) in &model.lists {
                let name = format!("{name}, paragraph rtl {paragraph_rtl}");
                for limit in LIMITS {
                    check(&model, &name, line, &struck, limit);
                }
            }
        }
    }
}

const HEBREW: &str = "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd} \u{5d6}\u{5d4} \u{5de}\u{5e9}\u{5e4}\u{5d8} ";
const MORE_HEBREW: &str = "\u{5d0}\u{5e8}\u{5d5}\u{5da} \u{5d1}\u{5e2}\u{5d1}\u{5e8}\u{5d9}\u{5ea} \u{5d1}\u{5e8}\u{5d5}\u{5e8} ";

#[test]
fn a_line_of_right_to_left_text_is_cut_and_drawn_the_same_from_either_list() {
    let part: String = [HEBREW, MORE_HEBREW, HEBREW, MORE_HEBREW].concat();
    check_all(&[(&part, true)], &|text| {
        vec![
            Vec::new(),
            vec![between(
                text,
                "\u{5e2}\u{5d5}\u{5dc}\u{5dd}",
                "\u{5d0}\u{5e8}\u{5d5}\u{5da}",
            )],
            vec![0..text.len()],
        ]
    });
}

#[test]
fn a_line_that_mixes_directions_is_cut_and_drawn_the_same_from_either_list() {
    check_all(
        &[
            ("The lantern road ", false),
            (HEBREW, true),
            ("and the quiet river ", false),
            (MORE_HEBREW, true),
            ("bridge window", false),
        ],
        &|text| {
            vec![
                Vec::new(),
                vec![between(text, "lantern", "\u{5e2}\u{5d5}\u{5dc}\u{5dd}")],
                vec![between(text, "\u{5d6}\u{5d4}", "quiet")],
                vec![between(text, "river", "bridge")],
            ]
        },
    );
}

#[test]
fn a_right_to_left_paragraph_with_english_in_it_is_cut_and_drawn_the_same_from_either_list() {
    check_all(
        &[
            (HEBREW, true),
            ("English words in the middle ", false),
            (MORE_HEBREW, true),
            (HEBREW, true),
        ],
        &|text| {
            vec![
                Vec::new(),
                vec![between(text, "\u{5e2}\u{5d5}\u{5dc}\u{5dd}", "words")],
                vec![between(text, "middle", "\u{5d1}\u{5e8}\u{5d5}\u{5e8}")],
                vec![between(text, "English", "middle")],
            ]
        },
    );
}

#[test]
fn struck_text_inside_one_word_has_the_line_through_it_alone() {
    check_all(
        &[(HEBREW, true), ("and more English words ", false)],
        &|text| {
            let at = text.find('\u{5e2}').expect("a letter");
            vec![
                vec![at + 2..at + 6],
                vec![0..2],
                vec![text.len() - 4..text.len() - 1],
            ]
        },
    );
}

/// The glyphs of a line as `(byte, left edge)` in the order of its list.
fn list_of(line: &ShapedLine) -> Vec<(usize, f32)> {
    line.runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| (glyph.index, f32::from(glyph.position.x)))
        .collect()
}

#[test]
fn lines_are_listed_from_left_to_right_whatever_list_they_come_in() {
    for paragraph_rtl in [false, true] {
        let model = model(
            &[
                ("English ", false),
                (HEBREW, true),
                ("and ", false),
                (MORE_HEBREW, true),
            ],
            paragraph_rtl,
        );
        let (_, screen) = &model.lists[0];
        let (_, reading) = &model.lists[1];
        assert_eq!(list_of(&in_visual_order(screen)), list_of(screen));
        assert_eq!(list_of(&in_visual_order(reading)), list_of(screen));
        let again = in_visual_order(&in_visual_order(reading));
        assert_eq!(list_of(&again), list_of(screen), "once is enough");
        assert_eq!(in_visual_order(reading).width(), reading.width());
        assert_eq!(in_visual_order(reading).len(), reading.len());
    }
    for text in ["", "a", "\u{5d0}"] {
        let line = hand_made(
            text,
            8.0,
            &if text.is_empty() {
                vec![]
            } else {
                vec![(0, 0.0)]
            },
        );
        assert_eq!(list_of(&in_visual_order(&line)), list_of(&line), "{text:?}");
    }
}

#[test]
fn a_zero_width_glyph_drawn_beside_its_letter_moves_no_row_from_the_start_of_the_line() {
    // The shaper lists the glyph of an Arabic letter mark ahead of the letter
    // after it and puts it 4.5 px to the right of that letter.
    let text = "\u{61c}text and more words follow here to wrap the row over several rows";
    let mut glyphs: Vec<(usize, f32)> = Vec::new();
    let mut pen = 0.0;
    for (at, c) in text.char_indices() {
        if c == '\u{61c}' {
            glyphs.push((at, 4.5));
        } else {
            glyphs.push((at, pen));
            pen += advance(c);
        }
    }
    let on_screen = hand_made(text, pen, &glyphs);
    for (name, line) in [
        ("screen order", on_screen.clone()),
        ("reading order", listed_backwards(&on_screen)),
    ] {
        for limit in LIMITS {
            for row in rows_of(&line, text, &[], limit, limit) {
                for piece in &row.pieces {
                    assert!(
                        piece.shift >= -SAME,
                        "{name}, limit {limit}: the piece {:?} is drawn {} to the right of where it \
                         starts",
                        piece.range,
                        -piece.shift
                    );
                }
                let first_ink = drawn_glyphs(&row)
                    .into_iter()
                    .filter(|&(at, _)| !text[at..].starts_with('\u{61c}'))
                    .map(|glyph| glyph.1)
                    .fold(f32::MAX, f32::min);
                assert!(
                    first_ink.abs() <= SAME,
                    "{name}, limit {limit}: the ink of the row {:?} starts at {first_ink}",
                    row.range
                );
            }
        }
    }
}
