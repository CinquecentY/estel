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
use estel_ui::prose::wrap::{Cut, in_visual_order, rows_of, text_to_shape};
use gpui_kit::ShapedLine;

use super::common::{Cases, body_line, hand_made, listed_backwards, text_system};

/// How far a number worked out twice may differ, in pixels.
const SAME: f32 = 0.05;

/// How much less room the first row has than the others.
const INDENT: f32 = 15.0;

/// Widths of the room a row has, from narrower than a word to wider than the
/// line.
const LIMITS: [f32; 11] = [
    4.0, 8.0, 12.0, 30.0, 60.0, 90.0, 100.0, 160.0, 250.0, 400.0, 5000.0,
];

/// Whether `c` draws nothing and takes no room: a mark that sets a direction
/// or joins, a word joiner, a byte order mark.
pub fn is_silent(c: char) -> bool {
    matches!(
        c,
        '\u{61c}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'
            | '\u{2066}'..='\u{2069}'
            | '\u{feff}'
    )
}

/// A character's width on a line made by hand. Characters differ so that
/// a sum of widths does not come out right by chance.
fn advance(c: char) -> f32 {
    if is_silent(c) {
        0.0
    } else if c == ' ' {
        4.0
    } else {
        6.0 + (c as u32 % 5) as f32 * 2.0
    }
}

/// The glyphs of one line, listed the way each of the text systems lists them.
pub struct Model {
    pub text: String,
    /// The width of the character that starts at each byte; 0 inside one.
    push: Vec<f32>,
    /// The list of the screen's order and the list the other way round, as
    /// `(name, line)`.
    pub lists: Vec<(&'static str, ShapedLine)>,
}

/// A line of the stretches `(text, runs right to left)` in the order they are
/// read, in a paragraph that runs the way `paragraph_rtl` says.
///
/// In a paragraph that runs right to left the stretches lie from the right end
/// of the line to its left, the first one rightmost, and the pen moves left from
/// the width of the line; this is how the text system of Linux lays it out
/// (`cosmic-text` 0.19 `shape.rs`: the pen starts at the line width at line
/// 2774, the glyphs are laid out with `x -= x_advance` before they are placed
/// at 2913, and the visual runs are walked in reverse at 2989). The list it
/// gives is the glyphs in that walk: a stretch of right-to-left text in the
/// order it is read, a stretch of left-to-right text backwards (lines 1083 and
/// 1090 reverse the glyphs of every word and the words of a stretch that runs
/// against the paragraph). The list of the screen's order is the same glyphs
/// sorted by position, as the text system of Windows gives them.
fn model(stretches: &[(&str, bool)], paragraph_rtl: bool) -> Model {
    model_with(stretches, paragraph_rtl, &|_, c| advance(c))
}

/// [`model`] with the width of each character given by its byte and itself.
pub fn model_with(
    stretches: &[(&str, bool)],
    paragraph_rtl: bool,
    advance: &dyn Fn(usize, char) -> f32,
) -> Model {
    let text: String = stretches.iter().map(|(part, _)| *part).collect();
    // Neighbouring stretches that run the same way are one.
    let mut merged: Vec<(String, bool)> = Vec::new();
    for &(part, rtl) in stretches {
        match merged.last_mut() {
            Some((last, last_rtl)) if *last_rtl == rtl => last.push_str(part),
            _ => merged.push((part.to_owned(), rtl)),
        }
    }
    let stretches: Vec<(&str, bool)> = merged
        .iter()
        .map(|(part, rtl)| (part.as_str(), *rtl))
        .collect();
    let stretches = stretches.as_slice();
    let mut widths = vec![0.0; text.len()];
    for (at, c) in text.char_indices() {
        widths[at] = advance(at, c);
    }
    let total: f32 = widths.iter().sum();
    let mut push = vec![0.0; text.len()];
    let mut by_stretch: Vec<Vec<(usize, f32)>> = Vec::new();
    let (mut byte, mut read) = (0, 0.0);
    for (part, rtl) in stretches {
        let width: f32 = widths[byte..byte + part.len()].iter().sum();
        let edge = if paragraph_rtl {
            total - read - width
        } else {
            read
        };
        let mut pen = if *rtl { edge + width } else { edge };
        let mut glyphs: Vec<(usize, f32)> = Vec::new();
        for c in part.chars() {
            let x = if *rtl {
                pen -= widths[byte];
                pen
            } else {
                let x = pen;
                pen += widths[byte];
                x
            };
            push[byte] = widths[byte];
            glyphs.push((byte, x));
            byte += c.len_utf8();
        }
        by_stretch.push(glyphs);
        read += width;
    }
    // Where glyphs share a place (one that takes no room shares the place of
    // the glyph beside it) the one of the stretch further left comes first,
    // and within a stretch the one read later comes first where the stretch
    // runs right to left, where the pen moves left, and the one read first
    // where it runs left to right.
    let mut on_screen_list: Vec<(usize, f32, (i64, i64))> = stretches
        .iter()
        .zip(&by_stretch)
        .enumerate()
        .flat_map(|(at, ((_, rtl), glyphs))| {
            let rank = if paragraph_rtl {
                -(at as i64)
            } else {
                at as i64
            };
            glyphs.iter().map(move |&(byte, x)| {
                (
                    byte,
                    x,
                    (rank, if *rtl { -(byte as i64) } else { byte as i64 }),
                )
            })
        })
        .collect();
    on_screen_list.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.2.cmp(&b.2)));
    let on_screen_list: Vec<(usize, f32)> = on_screen_list
        .into_iter()
        .map(|(byte, x, _)| (byte, x))
        .collect();
    let reading_list: Vec<(usize, f32)> = if paragraph_rtl {
        stretches
            .iter()
            .zip(&by_stretch)
            .flat_map(|((_, rtl), glyphs)| {
                let mut glyphs = glyphs.clone();
                if !rtl {
                    glyphs.reverse();
                }
                glyphs
            })
            .collect()
    } else {
        on_screen_list.clone()
    };
    // The text system is handed the shaped text, and the glyphs index it.
    let shaped = text_to_shape(&text);
    Model {
        push,
        lists: vec![
            ("screen order", hand_made(&shaped, total, &on_screen_list)),
            ("reading order", hand_made(&shaped, total, &reading_list)),
        ],
        text,
    }
}

/// The stretches of `text` that run the same way, as `(text, runs right to
/// left)`, by a rough reading of the rules for direction: letters of Hebrew,
/// Arabic and the scripts near them run right to left, other letters and
/// digits left to right, and everything else (spaces, punctuation, the
/// characters that draw nothing) goes the way of the character before it, or
/// right to left at the start, as in a paragraph that runs right to left.
pub fn stretches_of(text: &str) -> Vec<(String, bool)> {
    let mut stretches: Vec<(String, bool)> = Vec::new();
    let mut rtl = true;
    for c in text.chars() {
        let strong = match c {
            '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefe}'
                if c.is_alphabetic() =>
            {
                Some(true)
            }
            c if c.is_alphanumeric() => Some(false),
            _ => None,
        };
        rtl = strong.unwrap_or(rtl);
        match stretches.last_mut() {
            Some((last, last_rtl)) if *last_rtl == rtl => last.push(c),
            _ => stretches.push((c.to_string(), rtl)),
        }
    }
    stretches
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
pub fn check(model: &Model, name: &str, line: &ShapedLine, struck: &[Range<usize>], limit: f32) {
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
        let on_screen: Vec<(usize, f32)> = list_of(&model.lists[0].1)
            .into_iter()
            .filter(|&(at, _)| at >= row.range.start && at < shown)
            .collect();
        let mut pen = 0.0;
        let mut want: Vec<(usize, f32)> = Vec::new();
        for &(at, _) in &on_screen {
            // What draws nothing may still take room, and moves the pen.
            if !model.text[at..].chars().next().is_some_and(is_silent) {
                want.push((at, pen));
            }
            pen += model.push[at];
        }
        want.sort_by_key(|glyph| glyph.0);
        assert!(
            (row.width - pen).abs() <= SAME,
            "the row {:?} is {} wide, its glyphs take {pen}: {what}",
            row.range,
            row.width
        );
        let drawn = drawn_glyphs(row);
        let silent_of = |at: usize| model.text[at..].chars().next().is_some_and(is_silent);
        // What draws nothing is drawn within the row, spaces that hang
        // included, or within the column: where exactly is not looked at.
        let room = limit.max(model.push[row.range.clone()].iter().sum());
        for &(at, x) in drawn.iter().filter(|&&(at, _)| silent_of(at)) {
            assert!(
                (-SAME..=room + SAME).contains(&x),
                "the glyph of the character at byte {at}, which draws nothing, is drawn at {x}, \
                 outside {room}: {what}"
            );
        }
        let got: Vec<(usize, f32)> = drawn
            .into_iter()
            .filter(|&(at, _)| at < shown && !silent_of(at))
            .collect();
        assert_eq!(
            got.iter().map(|glyph| glyph.0).collect::<Vec<_>>(),
            want.iter().map(|glyph| glyph.0).collect::<Vec<_>>(),
            "the glyphs of the row {:?}: {what}",
            row.range
        );
        // Every glyph of a row of more than one grapheme is in the column.
        let single = !grapheme_starts(&model.text)
            .iter()
            .any(|&at| at > row.range.start && at < row.range.end);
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
        // A glyph that takes no room has no middle to ask about.
        for &(at, x) in got.iter().filter(|&&(at, _)| model.push[at] > SAME) {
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

fn check_all(
    cases: &mut Cases,
    stretches: &[(&str, bool)],
    struck_by: &dyn Fn(&str) -> Vec<Vec<Range<usize>>>,
) {
    for paragraph_rtl in [false, true] {
        let model = model(stretches, paragraph_rtl);
        for struck in struck_by(&model.text) {
            for (name, line) in &model.lists {
                let name = format!("{name}, paragraph rtl {paragraph_rtl}");
                for limit in LIMITS {
                    cases.assert(String::new, || check(&model, &name, line, &struck, limit));
                }
            }
        }
    }
}

const HEBREW: &str = "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd} \u{5d6}\u{5d4} \u{5de}\u{5e9}\u{5e4}\u{5d8} ";
const MORE_HEBREW: &str = "\u{5d0}\u{5e8}\u{5d5}\u{5da} \u{5d1}\u{5e2}\u{5d1}\u{5e8}\u{5d9}\u{5ea} \u{5d1}\u{5e8}\u{5d5}\u{5e8} ";

#[test]
fn a_line_of_right_to_left_text_is_cut_and_drawn_the_same_from_either_list() {
    let mut cases = Cases::new();
    let part: String = [HEBREW, MORE_HEBREW, HEBREW, MORE_HEBREW].concat();
    check_all(&mut cases, &[(&part, true)], &|text| {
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
    cases.finish("a_line_of_right_to_left_text_is_cut_and_drawn_the_same_from_either_list");
}

#[test]
fn a_line_that_mixes_directions_is_cut_and_drawn_the_same_from_either_list() {
    let mut cases = Cases::new();
    check_all(
        &mut cases,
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
    cases.finish("a_line_that_mixes_directions_is_cut_and_drawn_the_same_from_either_list");
}

#[test]
fn a_right_to_left_paragraph_with_english_in_it_is_cut_and_drawn_the_same_from_either_list() {
    let mut cases = Cases::new();
    check_all(
        &mut cases,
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
    cases.finish(
        "a_right_to_left_paragraph_with_english_in_it_is_cut_and_drawn_the_same_from_either_list",
    );
}

#[test]
fn struck_text_inside_one_word_has_the_line_through_it_alone() {
    let mut cases = Cases::new();
    check_all(
        &mut cases,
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
    cases.finish("struck_text_inside_one_word_has_the_line_through_it_alone");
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
    let mut cases = Cases::new();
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
        cases.assert(
            || format!("paragraph rtl {paragraph_rtl}"),
            || {
                assert_eq!(list_of(&in_visual_order(screen)), list_of(screen));
                assert_eq!(list_of(&in_visual_order(reading)), list_of(screen));
                let again = in_visual_order(&in_visual_order(reading));
                assert_eq!(list_of(&again), list_of(screen), "once is enough");
                assert_eq!(in_visual_order(reading).width(), reading.width());
                assert_eq!(in_visual_order(reading).len(), reading.len());
            },
        );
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
        cases.assert(String::new, || {
            assert_eq!(list_of(&in_visual_order(&line)), list_of(&line), "{text:?}");
        });
    }
    cases.finish("lines_are_listed_from_left_to_right_whatever_list_they_come_in");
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
    let mut cases = Cases::new();
    for (name, line) in [
        ("screen order", on_screen.clone()),
        ("reading order", listed_backwards(&on_screen)),
    ] {
        for limit in LIMITS {
            cases.assert(String::new, || {
                for row in rows_of(&line, text, &[], limit, limit) {
                    for piece in &row.pieces {
                        assert!(
                            piece.shift >= -SAME,
                            "{name}, limit {limit}: the piece {:?} is drawn {} to the right of \
                             where it starts",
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
                        first_ink == f32::MAX || first_ink.abs() <= SAME,
                        "{name}, limit {limit}: the ink of the row {:?} starts at {first_ink}",
                        row.range
                    );
                }
            });
        }
    }
    cases.finish(
        "a_zero_width_glyph_drawn_beside_its_letter_moves_no_row_from_the_start_of_the_line",
    );
}

/// English with no space in it, as the generated text had it.
const LONG_WORD: &str = "qnbhvlqmpinusnsxohrnxjomviokrzxysdkwmxfmvdmgqbymfkenrtuihsolrfczecbdnialpcwztqgerymdxawanvkqljxgpbszjrvbxkckvqwbrdsdstefscbvlbihpwwwbcgbtbudfdtdsqecfvhmbghhfdzbxafmrgbmtvxdqnarwgxsnkyrjhsnfptrvecwgisxtextaccrqvyeztivgovszwysstzfrsvlfgzdzncinbeuhuwxovlalytvtunrdxzerzyqeubldepvzesmpsxddkvkfzfmobytx";

#[test]
fn english_behind_leading_controls_in_a_right_to_left_paragraph_is_drawn_in_the_column() {
    let mut cases = Cases::new();
    // The first strong character is the Arabic letter mark, so on Linux the
    // paragraph runs right to left: the two controls and the spaces after them
    // lie at the right end of the unwrapped line, the English from the left
    // end on, thousands of pixels from them.
    let lead = "\u{2060}\u{61c}\u{85}\u{85}\u{85}\u{2028}";
    check_all(
        &mut cases,
        &[(lead, true), (LONG_WORD, false), ("\t", true)],
        &|text| {
            vec![
                Vec::new(),
                vec![between(text, "qn", "xohr")],
                vec![0..text.len()],
            ]
        },
    );
    cases.finish(
        "english_behind_leading_controls_in_a_right_to_left_paragraph_is_drawn_in_the_column",
    );
}

#[test]
fn controls_and_neutral_characters_in_any_place_of_either_paragraph_are_drawn_in_the_column() {
    let mut cases = Cases::new();
    let english = "English words go on and on and on in a long line of text here ";
    let lines: Vec<Vec<(&str, bool)>> = vec![
        vec![("\u{2060}\u{61c}", true)],
        vec![("\u{61c}  \u{200f}", true)],
        vec![("   ", true)],
        vec![("\u{202b}", true), (english, false), ("\u{202c}", true)],
        vec![("  ", true), (HEBREW, true), (english, false)],
        vec![(HEBREW, true), ("\u{200f}", true), (english, false)],
        vec![
            ("English words ", false),
            ("\u{200f}\u{61c}", true),
            (MORE_HEBREW, true),
            ("\u{2069}", true),
        ],
        vec![
            ("\u{61c}", true),
            (english, false),
            ("\u{200f}\u{202c}", true),
        ],
        vec![
            ("\u{2067}", true),
            (HEBREW, true),
            ("\u{2069}", true),
            (english, false),
        ],
        vec![("\u{200e}\u{200f}", false), (english, false)],
    ];
    for stretches in &lines {
        check_all(&mut cases, stretches, &|text| {
            vec![Vec::new(), vec![text.len() / 3..text.len() * 2 / 3]]
                .into_iter()
                .map(|struck| {
                    struck
                        .into_iter()
                        .filter_map(|range| {
                            let from =
                                (range.start..=text.len()).find(|&at| text.is_char_boundary(at))?;
                            let to =
                                (range.end..=text.len()).find(|&at| text.is_char_boundary(at))?;
                            (from < to).then_some(from..to)
                        })
                        .collect()
                })
                .collect()
        });
    }
    cases.finish(
        "controls_and_neutral_characters_in_any_place_of_either_paragraph_are_drawn_in_the_column",
    );
}

#[test]
fn a_line_of_two_glyphs_is_cut_and_drawn_the_same_from_either_list() {
    let mut cases = Cases::new();
    for word in [
        "\u{5d0}\u{5d1}",
        "\u{5db}\u{5df}",
        "\u{644}\u{627}",
        "\u{645}\u{631}",
    ] {
        check_all(&mut cases, &[(word, true)], &|text| {
            vec![
                Vec::new(),
                vec![0..text.len()],
                vec![0..text.chars().next().map_or(0, char::len_utf8)],
                vec![text.chars().next().map_or(0, char::len_utf8)..text.len()],
            ]
        });
        // Two English letters in a paragraph that runs right to left, and one
        // letter before a Hebrew one.
        check_all(&mut cases, &[("ab", false)], &|text| {
            vec![Vec::new(), vec![0..text.len()]]
        });
    }
    cases.finish("a_line_of_two_glyphs_is_cut_and_drawn_the_same_from_either_list");
}

#[test]
fn a_mark_behind_a_form_feed_stands_at_the_right_end_and_is_cut_and_drawn_where_it_is() {
    // The form feed is shaped as a space, and the mark after it joins the
    // space's cluster there: the shaped text has one letter, where the
    // writer's text has two. On Linux the glyphs of the line, as they were
    // seen, are at 0, 0 and 5 of a width of 5: the space takes the room and
    // the mark has none.
    let text = "\u{200d}\u{c}\u{301}";
    let shaped = text_to_shape(text);
    let line = hand_made(&shaped, 5.0, &[(0, 0.0), (3, 0.0), (4, 5.0)]);
    assert!(is_listed_as(&line, &line), "the list runs left to right");
    let mut cases = Cases::new();
    let model = model_with(&[(text, false)], false, &|_, c| match c {
        '\u{301}' | '\u{200d}' => 0.0,
        _ => 5.0,
    });
    for (name, list) in &model.lists {
        for limit in LIMITS {
            let ranges: [Vec<Range<usize>>; 3] = [
                Vec::new(),
                std::iter::once(3..4).collect(),
                std::iter::once(0..text.len()).collect(),
            ];
            for struck in ranges {
                cases.assert(String::new, || check(&model, name, list, &struck, limit));
            }
        }
    }
    cases.finish(
        "a_mark_behind_a_form_feed_stands_at_the_right_end_and_is_cut_and_drawn_where_it_is",
    );
}

/// The glyphs of a list as `(byte, left edge)`, in its order.
fn is_listed_as(line: &ShapedLine, want: &ShapedLine) -> bool {
    list_of(&in_visual_order(line)) == list_of(want)
}

#[test]
fn a_list_is_put_left_to_right_only_where_its_first_letter_is_right_of_its_last() {
    let mut cases = Cases::new();
    let screen = |text: &str, glyphs: &[(usize, f32)]| hand_made(text, 40.0, glyphs);
    // Lines in the order of the screen, which are left as they are. A mark
    // is drawn left of the letter listed before it, and a letter mark or a
    // direction mark to either side of its neighbour; none says a direction.
    let kept = [
        (
            "a mark in the middle",
            "ab\u{301}cd",
            vec![(0, 0.0), (1, 8.0), (2, 5.0), (4, 16.0), (5, 24.0)],
        ),
        (
            "a mark after the only letter",
            "a\u{301}",
            vec![(0, 0.0), (1, -3.0)],
        ),
        (
            "a letter mark before the only letter",
            "\u{61c}a",
            vec![(0, 4.5), (2, 0.0)],
        ),
        (
            "a letter mark before the letters",
            "\u{61c}ab",
            vec![(0, 4.5), (2, 0.0), (3, 8.0)],
        ),
        (
            "a direction mark after the letters",
            "ab\u{200f}",
            vec![(0, 0.0), (1, 8.0), (2, -2.0)],
        ),
        (
            "right-to-left letters",
            "\u{5d0}\u{5d1}\u{5d2}\u{5d3}",
            vec![(6, 0.0), (4, 8.0), (2, 16.0), (0, 24.0)],
        ),
        (
            "two right-to-left letters",
            "\u{5d0}\u{5d1}",
            vec![(2, 0.0), (0, 9.0)],
        ),
        ("one letter", "a", vec![(0, 0.0)]),
        ("no letters", "", vec![]),
        ("two letters in one place", "ab", vec![(0, 3.0), (1, 3.2)]),
    ];
    for (what, text, glyphs) in &kept {
        let line = screen(text, glyphs);
        cases.assert(String::new, || {
            assert!(is_listed_as(&line, &line), "{what} is left as it is");
        });
    }
    // The same lines read the other way round, which put the first letter
    // to the right of the last, and are turned.
    let turned = [
        (
            "right-to-left letters",
            "\u{5d0}\u{5d1}\u{5d2}\u{5d3}",
            vec![(6, 0.0), (4, 8.0), (2, 16.0), (0, 24.0)],
        ),
        (
            "two right-to-left letters",
            "\u{5d0}\u{5d1}",
            vec![(2, 0.0), (0, 9.0)],
        ),
        ("two English letters", "ab", vec![(0, 0.0), (1, 8.0)]),
        (
            "letters a little over the least apart",
            "ab",
            vec![(0, 0.0), (1, 0.8)],
        ),
    ];
    for (what, text, glyphs) in &turned {
        let on_screen = screen(text, glyphs);
        let backwards = listed_backwards(&on_screen);
        cases.assert(String::new, || {
            assert!(is_listed_as(&backwards, &on_screen), "{what} is put back");
        });
    }
    // A line whose glyphs are all in one place says nothing by their
    // positions; the room goes to the last glyph of the list, so a list that
    // ends in what draws nothing after what draws is the mirrored one.
    let one_place = screen(" \u{61c}\u{2069}", &[(3, 0.0), (1, 0.0), (0, 0.0)]);
    let listed = screen(" \u{61c}\u{2069}", &[(0, 0.0), (1, 0.0), (3, 0.0)]);
    cases.assert(String::new, || {
        assert!(
            is_listed_as(&listed, &one_place),
            "everything in one place, the space listed before what draws nothing, is turned"
        );
    });
    // Listed the other way round, with what draws last, nothing is turned.
    let drawn_last = screen(" \u{61c}", &[(1, 0.0), (0, 0.0)]);
    cases.assert(String::new, || {
        assert!(
            is_listed_as(&drawn_last, &drawn_last),
            "a space listed after what draws nothing stays"
        );
    });
    // Letters less than the least apart are in one place, in either list.
    let close = screen("ab", &[(0, 0.0), (1, 0.3)]);
    cases.assert(String::new, || {
        assert!(
            is_listed_as(&listed_backwards(&close), &listed_backwards(&close)),
            "letters in one place"
        );
    });
    // A mark in the middle of a line read the other way round is turned, with
    // the mark where it lies.
    let marked = screen(
        "ab\u{301}cd",
        &[(0, 0.0), (1, 8.0), (2, 5.0), (4, 16.0), (5, 24.0)],
    );
    cases.assert(String::new, || {
        assert!(
            is_listed_as(&listed_backwards(&marked), &marked),
            "a mark does not stop a turn"
        );
    });
    cases.finish("a_list_is_put_left_to_right_only_where_its_first_letter_is_right_of_its_last");
}

#[test]
fn the_characters_a_text_system_splits_a_line_at_are_not_handed_to_the_shaper() {
    // The text system of Linux shapes each part between two characters of the
    // class paragraph separator on its own and puts the parts one after the
    // other from the left (`cosmic_text_system.rs`, `contains_paragraph_separator`).
    let mut cases = Cases::new();
    for c in [
        '\u{1c}', '\u{1d}', '\u{1e}', '\u{b}', '\u{c}', '\r', '\u{85}', '\u{2028}', '\u{2029}',
    ] {
        let source = format!("a{c}b\u{5d0}{c}\u{5d1}");
        let shaped = text_to_shape(&source);
        cases.assert(String::new, || {
            assert_eq!(
                shaped.len(),
                source.len(),
                "{c:?} keeps the length in bytes"
            );
            assert!(
                !shaped.chars().any(|shaped| matches!(
                    shaped,
                    '\n' | '\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2029}'
                )),
                "{c:?} is not handed to the shaper"
            );
            for (at, _) in source.char_indices() {
                assert_eq!(
                    source.is_char_boundary(at),
                    shaped.is_char_boundary(at),
                    "{c:?} keeps the characters where they are"
                );
            }
        });
    }
    cases.finish("the_characters_a_text_system_splits_a_line_at_are_not_handed_to_the_shaper");
}

#[test]
fn lines_holding_the_separators_are_cut_whole_from_either_list_of_real_glyphs() {
    let system = text_system();
    let lines = [
        "English words\u{1c}and more words\u{1d}and the last\u{1e}ones in a long line of text",
        "\u{5e9}\u{5dc}\u{5d5}\u{5dd}\u{1c}\u{5e2}\u{5d5}\u{5dc}\u{5dd}\u{1d}\u{5d6}\u{5d4}\u{1e}\u{5de}\u{5e9}\u{5e4}\u{5d8} \u{5e9}\u{5dc}\u{5d5}\u{5dd}",
        "\u{1c}\u{5e9}\u{5dc}\u{5d5}\u{5dd} and \u{1e}words\u{1d}",
        "\u{1c}\u{1d}\u{1e}",
    ];
    let mut cases = Cases::new();
    for source in lines {
        let shaped = body_line(&system, &text_to_shape(source));
        for (name, line) in [
            ("listed", shaped.clone()),
            ("backwards", listed_backwards(&shaped)),
        ] {
            for limit in [5.0, 40.0, 90.0, 300.0, 5000.0] {
                cases.assert(String::new, || {
                    let rows = rows_of(&line, source, &[], limit, limit);
                    let mut at = 0;
                    for row in &rows {
                        assert_eq!(row.range.start, at, "{name}, {source:?}, {limit}");
                        at = row.range.end;
                    }
                    assert_eq!(
                        at,
                        source.len(),
                        "{name}, {source:?}, {limit}: rows tile the text"
                    );
                });
            }
        }
    }
    cases.finish("lines_holding_the_separators_are_cut_whole_from_either_list_of_real_glyphs");
}
