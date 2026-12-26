//! Wrapping over generated text. Hand-picked cases miss what a writer's file
//! can hold, so this lays out thousands of documents made from fragments that
//! are hard for shaping, breaking and bidirectional text, at widths from
//! narrower than one letter to wider than the text, and checks what has to be
//! true of every one of them. The seeds are fixed; a failure prints the seed,
//! the document and what was wrong.
//!
//! `ESTEL_WIDE_SEEDS=500-540` runs the seeds from 500 up to 540 in place of
//! the four, to look for what they do not reach; for example `cargo test
//! --release -p estel-ui --test prose generated_text_always -- --nocapture`.

use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

use estel_core::{Block, BlockId, BlockKind, Mark, MarkFlags, grapheme_starts};
use estel_ui::prose::layout::{BlockLayout, LayoutContext, layout_block};
use estel_ui::prose::typography::{ParagraphStyle, Typography};
use estel_ui::prose::wrap::{Piece, in_visual_order, rows_of, text_to_shape};
use estel_ui::theme::{Theme, ThemeName};
use gpui_kit::{ShapedLine, WindowTextSystem};

use super::common::{
    Cases, Lcg, body_line, describe, facts, listed_backwards, panic_message, text_system,
};
use super::orders::{check as check_by_hand, is_silent, model_with, stretches_of};

/// A glyph or a line shorter than this is not told from none, in logical
/// pixels.
const MEASURABLE: f32 = 0.05;

/// No glyph of the text is wider than this, in logical pixels.
const WIDEST_GLYPH: f32 = 80.0;

const SEEDS: [u64; 4] = [1, 2, 3, 4];

/// The seeds to run: the fixed ones, or those `ESTEL_WIDE_SEEDS` names as
/// `from-to`.
fn seeds() -> Vec<u64> {
    let range = std::env::var("ESTEL_WIDE_SEEDS").ok().and_then(|range| {
        let (from, to) = range.split_once('-')?;
        Some((from.parse().ok()?, to.parse().ok()?))
    });
    match range {
        Some((from, to)) => (from..to).collect(),
        None => SEEDS.to_vec(),
    }
}
const DOCUMENTS_PER_SEED: usize = 700;

const FRAGMENTS: &[&str] = &[
    "alpha",
    "beta ",
    "gamma delta epsilon ",
    " ",
    "   ",
    "\t",
    "a\tb",
    "\u{a0}",
    "x\u{a0}y",
    "\u{85}",
    "\u{85}\u{85}\u{85}\u{85}",
    "\u{2028}",
    "\u{2029}",
    "\u{85}\u{85}\u{85}\u{2028}",
    "\u{b}",
    "\u{b}\u{b}\u{b}\u{b}",
    "\u{c}",
    "\r",
    "\u{200b}",
    "\u{200d}",
    "\u{2060}",
    "\u{feff}",
    "\u{fe0f}",
    "\u{301}",
    "e\u{301}",
    " \u{200d}e",
    " \u{301}",
    " \u{fe0f}",
    "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}",
    "\u{1f1eb}\u{1f1f7}",
    "\u{1f44d}\u{1f3fd}",
    "\u{1f600}",
    "\u{65e5}\u{672c}\u{8a9e}\u{306e}\u{30c6}\u{30ad}\u{30b9}\u{30c8}",
    "\u{d55c}\u{ad6d}\u{c5b4}",
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd} \u{5d6}\u{5d4} \u{5de}\u{5e9}\u{5e4}\u{5d8} \u{5d0}\u{5e8}\u{5d5}\u{5da} \u{5d1}\u{5e2}\u{5d1}\u{5e8}\u{5d9}\u{5ea}",
    "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645} \u{643}\u{64a}\u{641} \u{62d}\u{627}\u{644}\u{643}",
    "abc \u{5e9}\u{5dc}\u{5d5}\u{5dd} def \u{645}\u{631}\u{62d}\u{628}\u{627} 123",
    "\u{5d0}\u{5d1}",
    "\u{61c}",
    "\u{200e}",
    "\u{200f}",
    "\u{202a}",
    "\u{202b}",
    "\u{202c}",
    "\u{202d}",
    "\u{202e}",
    "\u{2066}",
    "\u{2067}",
    "\u{2068}",
    "\u{2069}",
    "\u{61c}text ",
    "-",
    "well-known ",
    "\u{2014}",
    "\n",
    "\n",
    "The lamp flickered twice ",
    "before the long corridor went dark, ",
    "and nobody spoke. ",
    "https://example.com/a/b/c ",
    "i",
    "W",
    "fi fl ffi ",
    "12,345.67 ",
    ".,;:!?",
    "(brackets) [and] {braces} ",
];

/// Text in one direction only: right-to-left letters and plain spaces.
const RIGHT_TO_LEFT_FRAGMENTS: &[&str] = &[
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd} ",
    "\u{5e2}\u{5d5}\u{5dc}\u{5dd} ",
    "\u{5d6}\u{5d4} \u{5de}\u{5e9}\u{5e4}\u{5d8} \u{5d0}\u{5e8}\u{5d5}\u{5da} ",
    "\u{5d1}\u{5e2}\u{5d1}\u{5e8}\u{5d9}\u{5ea} ",
    "\u{645}\u{631}\u{62d}\u{628}\u{627} ",
    "\u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645} ",
    "\u{643}\u{64a}\u{641} \u{62d}\u{627}\u{644}\u{643} ",
    "\u{5d1}\u{5e9}\u{5e0}\u{5ea} 2024 ",
    "7 ",
    "  ",
    " ",
    "\n",
];

/// Text of both directions: English words, Hebrew and Arabic phrases, numbers,
/// brackets, spaces to start a line with and the characters that set a
/// direction by themselves.
const MIXED_FRAGMENTS: &[&str] = &[
    "The lamp flickered twice ",
    "before the long corridor went dark, ",
    "and nobody spoke. ",
    "alpha beta ",
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd} ",
    "\u{5d6}\u{5d4} \u{5de}\u{5e9}\u{5e4}\u{5d8} \u{5d0}\u{5e8}\u{5d5}\u{5da} ",
    "\u{5d1}\u{5e2}\u{5d1}\u{5e8}\u{5d9}\u{5ea} \u{5d1}\u{5e9}\u{5e0}\u{5ea} 2024 ",
    "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645} ",
    "\u{643}\u{64a}\u{641} \u{62d}\u{627}\u{644}\u{643} ",
    "2024 ",
    "12,345.67 ",
    "(\u{5d0}\u{5d1}) ",
    "\"\u{5e9}\u{5dc}\u{5d5}\u{5dd}\" ",
    "  ",
    " ",
    "\u{a0}",
    "\u{61c}",
    "\u{200e}",
    "\u{200f}",
    "\u{202b}",
    "\u{202c}",
    "\u{2067}",
    "\u{2069}",
    "\n",
];

/// The characters that set the direction of the text around them.
const BIDI_CONTROLS: [char; 12] = [
    '\u{61c}', '\u{200e}', '\u{200f}', '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}',
    '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}',
];

const COLUMNS: [f32; 9] = [3.0, 9.0, 14.0, 40.0, 90.0, 180.0, 400.0, 700.0, 6000.0];

fn kind_for(n: usize) -> BlockKind {
    match n % 8 {
        0 | 1 => BlockKind::Paragraph,
        2 => BlockKind::Heading(1 + (n / 8 % 3) as u8),
        3 => BlockKind::Blockquote,
        4 => BlockKind::ListItem {
            ordered: n % 16 < 8,
            index: 100,
            depth: (n / 8 % 3) as u8,
        },
        5 => BlockKind::RawPassthrough,
        6 => BlockKind::Paragraph,
        _ => BlockKind::Heading(3),
    }
}

fn document(random: &mut Lcg) -> String {
    let mut text = String::new();
    for _ in 0..1 + random.next(9) {
        if random.next(12) == 0 {
            let length = 30 + random.next(400);
            for _ in 0..length {
                text.push((b'a' + random.next(26) as u8) as char);
            }
        } else {
            text.push_str(FRAGMENTS[random.next(FRAGMENTS.len())]);
        }
    }
    text
}

/// A document of right-to-left text and plain spaces, with now and then a very
/// long word.
fn right_to_left_document(random: &mut Lcg) -> String {
    let letters = [
        '\u{5d0}', '\u{5d1}', '\u{5d2}', '\u{5d3}', '\u{5d4}', '\u{5d5}', '\u{5d6}', '\u{5d7}',
    ];
    let mut text = String::new();
    // Now and then a line of right-to-left text starts with spaces.
    if random.next(6) == 0 {
        text.push_str(["  ", " ", "\u{a0}", "\u{2005}"][random.next(4)]);
    }
    for _ in 0..1 + random.next(14) {
        if random.next(10) == 0 {
            for _ in 0..30 + random.next(300) {
                text.push(letters[random.next(letters.len())]);
            }
        } else {
            text.push_str(RIGHT_TO_LEFT_FRAGMENTS[random.next(RIGHT_TO_LEFT_FRAGMENTS.len())]);
        }
    }
    text
}

/// A document of text of both directions.
fn mixed_document(random: &mut Lcg) -> String {
    let mut text = String::new();
    for _ in 0..2 + random.next(16) {
        text.push_str(MIXED_FRAGMENTS[random.next(MIXED_FRAGMENTS.len())]);
    }
    text
}

/// The glyphs of a shaped line in the order they are drawn with the width
/// each one takes: from where it is drawn to where the next one is, the first
/// from 0, the last to the end of the line. The order is the shaper's when
/// that is the order of the bytes, else from left to right.
fn advances(piece: &ShapedLine) -> Vec<(usize, f32)> {
    let end = f32::from(piece.width());
    let mut glyphs: Vec<(usize, f32)> = piece
        .runs
        .iter()
        .flat_map(|run| {
            run.glyphs
                .iter()
                .map(|glyph| (glyph.index, f32::from(glyph.position.x).clamp(0.0, end)))
        })
        .collect();
    if !glyphs.is_sorted_by_key(|glyph| glyph.0) {
        glyphs.sort_by(|a, b| a.1.total_cmp(&b.1));
    }
    let mut pen = 0.0_f32;
    let mut taken = Vec::new();
    for (at, &(index, _)) in glyphs.iter().enumerate() {
        let next = glyphs.get(at + 1).map_or(end, |next| next.1.max(pen));
        taken.push((index, next - pen));
        pen = next;
    }
    taken
}

/// How much room each character of a shaped line takes, by byte, for a line
/// laid out by hand. Glyphs are taken from left to right; where several lie in
/// one place the room up to the next place goes to the first of them that
/// draws something, and a character that draws nothing takes room only when
/// it is alone. Where two that draw share a place (a letter with a mark of its
/// own) the second gets none: positions cannot say which of the two has it.
fn room_of_characters(line: &ShapedLine, shaped_text: &str) -> Vec<f32> {
    let end = f32::from(line.width());
    let mut glyphs: Vec<(usize, f32)> = line
        .runs
        .iter()
        .flat_map(|run| {
            run.glyphs
                .iter()
                .map(|glyph| (glyph.index, f32::from(glyph.position.x).clamp(0.0, end)))
        })
        .collect();
    glyphs.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut room = vec![0.0_f32; line.len() + 1];
    let mut at = 0;
    while at < glyphs.len() {
        let place = glyphs[at].1;
        let group_end = glyphs[at..]
            .iter()
            .position(|glyph| glyph.1 > place + 0.01)
            .map_or(glyphs.len(), |offset| at + offset);
        let next = glyphs.get(group_end).map_or(end, |glyph| glyph.1);
        let group = &glyphs[at..group_end];
        let draws = |index: usize| {
            shaped_text[index..]
                .chars()
                .next()
                .is_some_and(|c| !is_silent(c))
        };
        let taker = group
            .iter()
            .find(|glyph| draws(glyph.0))
            .unwrap_or(&group[0]);
        room[taker.0] += next - place;
        at = group_end;
    }
    // One glyph can stand for several graphemes (a ligature): the characters
    // of the line are laid out one glyph each, so they share its room.
    let starts = grapheme_starts(shaped_text);
    let mut indexes: Vec<usize> = glyphs.iter().map(|glyph| glyph.0).collect();
    indexes.sort_unstable();
    indexes.dedup();
    for (at, &index) in indexes.iter().enumerate() {
        let stop = indexes.get(at + 1).copied().unwrap_or(line.len());
        let drawing: Vec<usize> = std::iter::once(index)
            .chain(starts.iter().copied().filter(|&s| s > index && s < stop))
            .filter(|&s| {
                shaped_text[s..]
                    .chars()
                    .next()
                    .is_some_and(|c| !is_silent(c))
            })
            .collect();
        if drawing.len() >= 2 {
            let share = room[index] / drawing.len() as f32;
            for &s in &drawing {
                room[s] = share;
            }
        }
    }
    room
}

/// Whether `row` holds one grapheme that draws something, with any number of
/// those that draw nothing. A row cannot be narrower than its one grapheme, so
/// a column narrower than that is not held to. The graphemes are those of the
/// text as it is shaped, where a carriage return is a space that a mark after
/// it joins; a variation selector draws nothing of its own.
fn is_one_grapheme(row: &str) -> bool {
    let row = &text_to_shape(row);
    let starts: Vec<usize> = std::iter::once(0)
        .chain(grapheme_starts(row))
        .chain(std::iter::once(row.len()))
        .collect();
    starts
        .windows(2)
        .filter(|pair| {
            row[pair[0]..pair[1]]
                .chars()
                .any(|c| !is_silent(c) && !('\u{fe00}'..='\u{fe0f}').contains(&c))
        })
        .count()
        <= 1
}

/// What is drawn for a row lies in the column and is drawn once. Every glyph
/// that is not a hanging space starts between the row's origin and its limit,
/// and the pieces come one after the other without overlapping. `row_start` is
/// the byte the row starts at in the coordinates the pieces' ranges are in and
/// `shown_len` how many of the row's bytes come before its trailing spaces.
///
/// `apart` holds the bytes whose glyphs are not held to the column: those the
/// shaper puts beyond the end of the whole line and the characters that set a
/// direction, which are drawn with no ink and an offset of their own.
fn check_pieces(
    pieces: &[Piece],
    row_start: usize,
    shown_len: usize,
    limit: f32,
    apart: &[usize],
) -> Result<(), String> {
    let mut previous_end = f32::MIN;
    for piece in pieces {
        let mut right = f32::MIN;
        for glyph in piece.line.runs.iter().flat_map(|run| run.glyphs.iter()) {
            let byte = piece.range.start + glyph.index;
            if byte >= row_start + shown_len || apart.contains(&byte) {
                continue;
            }
            let x = piece.x + f32::from(glyph.position.x) - piece.shift;
            if x < -0.01 || x > limit + 0.01 {
                return Err(format!(
                    "a glyph of the piece {:?} is drawn at {x}, outside 0 to {limit}",
                    piece.range
                ));
            }
            right = right.max(x);
        }
        if piece.x < previous_end - 0.01 {
            return Err(format!(
                "the piece {:?} starts at {} where the one before it reaches {previous_end}",
                piece.range, piece.x
            ));
        }
        if right > f32::MIN {
            previous_end = piece.x.max(right);
        }
    }
    Ok(())
}

fn check(
    layout: &BlockLayout,
    text: &str,
    style: ParagraphStyle,
    kind: BlockKind,
    column: f32,
) -> Result<(), String> {
    let t = Typography::STANDARD;
    let mut at = 0;
    let mut start = 0;
    let mut lines = Vec::new();
    for line in text.split('\n') {
        lines.push(start..start + line.len());
        start += line.len() + 1;
    }
    for line in lines {
        let source = &text[line.clone()];
        let graphemes = grapheme_starts(source);
        if line.is_empty() {
            let row = layout
                .rows
                .get(at)
                .ok_or("a row is missing for an empty line")?;
            if row.range != (line.start..line.start) {
                return Err(format!("an empty line has the row {:?}", row.range));
            }
            at += 1;
            continue;
        }
        let mut position = line.start;
        while position < line.end {
            let row = layout
                .rows
                .get(at)
                .ok_or("the rows end before the line does")?;
            let first_of_block = at == 0;
            at += 1;
            if row.range.start != position || row.range.end <= position || row.range.end > line.end
            {
                return Err(format!(
                    "the rows do not tile the line: expected a row from {position}, got {:?}",
                    row.range
                ));
            }
            if row.range.end < line.end && !graphemes.contains(&(row.range.end - line.start)) {
                return Err(format!(
                    "a row is cut inside a grapheme at {}",
                    row.range.end
                ));
            }
            if let Some(piece) = row.pieces.iter().find(|piece| piece.shift < -0.01) {
                return Err(format!(
                    "the piece {:?} is drawn {} to the right of where it starts",
                    piece.range, -piece.shift
                ));
            }
            if row.pieces.iter().any(|piece| {
                piece.line.len() != piece.range.len() || piece.line.text.len() != piece.range.len()
            }) {
                return Err(format!(
                    "a row's text has another length than its range {:?}",
                    row.range
                ));
            }
            // Where the text of the row may reach: the right edge of the column.
            let limit = (column - row.x).max(0.0);
            let single = is_one_grapheme(&text[row.range.clone()]);
            if row.width > limit + 0.01 && !single {
                return Err(format!(
                    "a row of {:?} is {} wide in a limit of {limit}",
                    row.range, row.width
                ));
            }
            if row.width < 0.0 {
                return Err(format!("a row of {:?} has a negative width", row.range));
            }
            let first_limit_applies = first_of_block
                && matches!(kind, BlockKind::Paragraph)
                && style == ParagraphStyle::BookIndent;
            if first_limit_applies && (row.x - t.book_indent()).abs() > 0.01 {
                return Err("the first row of a Book Indent paragraph is not pushed in".to_owned());
            }
            if !first_limit_applies && matches!(kind, BlockKind::Paragraph) && row.x != 0.0 {
                return Err(format!("a row of a paragraph starts at {}", row.x));
            }
            position = row.range.end;
        }
    }
    if at != layout.rows.len() {
        return Err(format!("{} rows too many", layout.rows.len() - at));
    }
    Ok(())
}

/// How far each byte of a shaped line pushes the pen, worked out here from the
/// glyphs of the whole line, which keep their own order and positions whatever
/// the direction of the text.
fn pushes(line: &ShapedLine) -> Vec<f32> {
    let mut by_byte = vec![0.0_f32; line.len() + 1];
    for (index, advance) in advances(line) {
        by_byte[index] += advance;
    }
    by_byte
}

/// Whether a glyph of `list` that starts a grapheme and draws has, at its
/// place, a glyph listed after it for a mark of another grapheme. Glyphs are
/// at one place where they are 0.01 apart or less, as read from left to right
/// with those at one place in the order of the list.
pub(super) fn mark_listed_after_a_glyph_at_its_place(list: &ShapedLine, shaped_text: &str) -> bool {
    let starts = grapheme_starts(shaped_text);
    let start_of = |index: usize| starts.iter().copied().rfind(|&s| s <= index).unwrap_or(0);
    let draws = |index: usize| {
        shaped_text[index..]
            .chars()
            .next()
            .is_some_and(|c| !is_silent(c))
    };
    let mut glyphs: Vec<(usize, f32)> = list
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| (glyph.index, f32::from(glyph.position.x)))
        .collect();
    glyphs.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut at = 0;
    while at < glyphs.len() {
        let place = glyphs[at].1;
        let end = glyphs[at..]
            .iter()
            .position(|glyph| glyph.1 > place + 0.01)
            .map_or(glyphs.len(), |offset| at + offset);
        let group = &glyphs[at..end];
        for (first, &(index, _)) in group.iter().enumerate() {
            if start_of(index) != index || !draws(index) {
                continue;
            }
            if group[first + 1..]
                .iter()
                .any(|&(mark, _)| start_of(mark) != mark && start_of(mark) != index && draws(mark))
            {
                return true;
            }
        }
        at = end;
    }
    false
}

/// The rows of `line` against a line laid out by hand in a paragraph that runs
/// right to left, in both the lists the text systems give, with the width of
/// each character from `pushes` (rounded to a sixty-fourth of a pixel, so that
/// sums and differences of them are exact), unstruck and struck in the middle.
/// Each list is a case of its own.
fn check_laid_out_by_hand(
    cases: &mut Cases,
    context: &dyn Fn() -> String,
    line: &str,
    pushes: &[f32],
    limit: f32,
) {
    let stretches = stretches_of(line);
    let borrowed: Vec<(&str, bool)> = stretches
        .iter()
        .map(|(part, rtl)| (part.as_str(), *rtl))
        .collect();
    // What draws nothing takes no room on the line laid out by hand: the room
    // the real shaper gives it is not the width of anything that is drawn.
    let width = |at: usize, c: char| {
        if is_silent(c) {
            0.0
        } else {
            (pushes[at] * 64.0).round() / 64.0
        }
    };
    // A line has no one layout by hand where the positions alone do not say
    // which of two glyphs in one place the room belongs to: a letter that takes
    // no room (a mark or a selector on its own, or the letter whose room a
    // character that draws nothing took in the real list) shares its place
    // with the glyph beside it.
    let graphemes = grapheme_starts(line);
    let shaped_text = text_to_shape(line);
    let shaped_starts = grapheme_starts(&shaped_text);
    let drawing: Vec<(usize, char)> = shaped_text
        .char_indices()
        .filter(|&(at, c)| (at == 0 || shaped_starts.binary_search(&at).is_ok()) && !is_silent(c))
        .collect();
    // A line of one letter and characters that draw nothing is the same:
    // with a glyph of such a character drawn to the right of the letter and
    // listed first, the two text systems give one and the same list.
    let ambiguous = drawing.len() < 2 || drawing.iter().any(|&(at, c)| width(at, c) < 0.05);
    if ambiguous {
        return;
    }
    let laid = model_with(&borrowed, true, &width);
    // The same where a mark of another grapheme is listed after a glyph that
    // draws, at its place: the room up to the next place is the glyph's or
    // the mark's, and the positions do not say.
    if laid
        .lists
        .iter()
        .any(|(_, list)| mark_listed_after_a_glyph_at_its_place(list, &shaped_text))
    {
        return;
    }
    // Struck text starts and ends between graphemes, as the writer's marks do.
    let boundary = |from: usize| {
        graphemes
            .iter()
            .copied()
            .find(|&at| at >= from)
            .or(Some(line.len()))
    };
    let struck: Vec<Range<usize>> = match (boundary(line.len() / 3), boundary(line.len() * 2 / 3)) {
        (Some(from), Some(to)) if from < to => std::iter::once(from..to).collect(),
        _ => Vec::new(),
    };
    for struck in [&[][..], &struck] {
        for (name, list) in &laid.lists {
            cases.assert(
                || format!("{}: laid out by hand, right to left paragraph", context()),
                || check_by_hand(&laid, name, list, struck, limit),
            );
        }
    }
}

/// Whether a list of glyphs, as `(byte, left edge)`, has a direction in the
/// terms the product reads one: its first and its last letter (the start of a
/// grapheme that draws something) are in different places. The glyphs index
/// the text that was shaped, whose graphemes are not always those of the
/// writer's text (a form feed shaped as a space takes a mark behind it into
/// its cluster), so the letters are taken from `shaped_text`.
fn shows_direction(shaped_text: &str, places: &[(usize, f32)]) -> bool {
    let starts = grapheme_starts(shaped_text);
    let letters: Vec<&(usize, f32)> = places
        .iter()
        .filter(|(index, _)| {
            (*index == 0 || starts.contains(index))
                && shaped_text[*index..]
                    .chars()
                    .next()
                    .is_some_and(|c| !is_silent(c))
        })
        .collect();
    let leftmost = |index: usize| {
        letters
            .iter()
            .filter(|letter| letter.0 == index)
            .map(|letter| letter.1)
            .fold(f32::MAX, f32::min)
    };
    match (letters.first(), letters.last()) {
        (Some(first), Some(last)) => leftmost(first.0) < leftmost(last.0) - 0.5,
        _ => false,
    }
}

#[test]
fn a_list_shows_a_direction_by_the_letters_of_the_text_that_was_shaped() {
    // As the glyphs of a joiner, a form feed shaped as a space and a mark came
    // out on Linux: the mark is a letter of its own in the writer's text, but
    // not in the shaped one, where it belongs to the space.
    let places = [(0, 0.0), (3, 0.0), (4, 5.0)];
    assert!(!shows_direction(
        &text_to_shape("\u{200d}\u{c}\u{301}"),
        &places
    ));
    assert!(shows_direction("ab", &[(0, 0.0), (1, 8.0)]));
    assert!(shows_direction("ab", &[(1, 0.0), (0, 8.0)]));
    assert!(!shows_direction("a", &[(0, 0.0)]));
}

/// The rows of one line, cut from its whole shaped line, against the glyphs of
/// that line: every row is as wide as its bytes push the pen (less the spaces
/// that hang), and the rows together are as wide as the line. Whoever calls
/// this prints the places of the glyphs of the line when it fails. This holds for
/// text drawn against the order of its bytes, which a piece cut from the line
/// cannot show.
fn check_cuts(
    cases: &mut Cases,
    context: &dyn Fn() -> String,
    system: &WindowTextSystem,
    line: &str,
    limit: f32,
) -> Option<(usize, bool)> {
    let listed = body_line(system, &text_to_shape(line));
    // The text systems list right-to-left text in either direction: the rows
    // come out the same from the list the system gave and from the list read
    // the other way round, with and without a struck stretch. A line whose
    // glyphs hardly move along the list (zero-width characters only) shows no
    // direction in either list and is left out.
    let screen = in_visual_order(&listed);
    let backwards = listed_backwards(&screen);
    let glyphs_of = |line: &ShapedLine| -> Vec<(usize, f32)> {
        line.runs
            .iter()
            .flat_map(|run| run.glyphs.iter())
            .map(|glyph| (glyph.index, f32::from(glyph.position.x)))
            .collect()
    };
    let places = glyphs_of(&screen);
    let shows_direction = shows_direction(&text_to_shape(line), &places);
    if shows_direction {
        cases.case(context, || {
            if glyphs_of(&in_visual_order(&backwards)) == places {
                Ok(())
            } else {
                Err("a list of glyphs read the other way round is not put back".to_owned())
            }
        });
    }
    let boundary = |from: usize| (from..=line.len()).find(|&at| line.is_char_boundary(at));
    let struck: Vec<Range<usize>> = match (boundary(line.len() / 3), boundary(line.len() * 2 / 3)) {
        (Some(from), Some(to)) if from < to => std::iter::once(from..to).collect(),
        _ => Vec::new(),
    };
    for struck in [&[][..], &struck] {
        if !shows_direction {
            break;
        }
        let rows = rows_of(&listed, line, struck, limit, limit);
        let other = rows_of(&backwards, line, struck, limit, limit);
        cases.case(context, || {
            if describe(&rows) == describe(&other) {
                Ok(())
            } else {
                Err(format!(
                    "the rows differ when the list of glyphs is read the other way round, \
                     struck {struck:?}"
                ))
            }
        });
    }
    // The line laid out by hand as the text system of Linux lays out a
    // paragraph that runs right to left, from the widths of its characters
    // alone, whatever way the machine's own text system listed it.
    check_laid_out_by_hand(
        cases,
        context,
        line,
        &room_of_characters(&screen, &text_to_shape(line)),
        limit,
    );
    let shaped = screen;
    let pushes = pushes(&shaped);
    let rows = rows_of(&listed, line, &[], limit, limit);
    let drawn = cases.case(context, || check_what_is_drawn(&shaped, line, limit, &rows));
    cases.case(context, || {
        let mut total = 0.0;
        for row in &rows {
            let all: f32 = pushes[row.range.clone()].iter().sum();
            let hanging = row.range.len() - line[row.range.clone()].trim_end_matches(' ').len();
            let hanging: f32 = pushes[row.range.end - hanging..row.range.end].iter().sum();
            if (row.width - (all - hanging)).abs() > 0.05 {
                return Err(format!(
                    "the row {:?} is reported {} wide but its glyphs take {}",
                    row.range,
                    row.width,
                    all - hanging
                ));
            }
            total += all;
        }
        check_fill(line, limit, &pushes, &rows)?;
        // The glyphs of a long line sit at places that are rounded to a
        // fraction of a pixel that grows with the line, and sum to its width
        // within as much.
        let width = f32::from(shaped.width());
        if (total - width).abs() > 0.05_f32.max(width * 1e-5) {
            return Err(format!(
                "the rows take {total} together but the line is {} wide",
                shaped.width()
            ));
        }
        Ok(())
    });
    drawn
}

/// What is drawn for each row of one line, worked out from the glyphs of the
/// whole shaped line.
///
/// In every row the pieces hold exactly the glyphs of the row's bytes (the
/// spaces that hang aside), each once. In a line drawn in the order of its
/// bytes the glyphs of the row are where they were in the whole line, less the
/// row's start; this holds where several glyphs share one cluster too. A row
/// of such a line is one piece, apart from the characters that draw nothing at
/// its ends, which are pieces of their own. In a line that is not, every glyph
/// of every row that has more than one grapheme lies in the column, and the
/// pieces do not overlap; the exception is a row with a byte whose glyphs lie
/// apart on the line, with the glyphs of other bytes between them, which
/// cannot be cut out by bytes.
pub(super) fn check_what_is_drawn(
    whole: &ShapedLine,
    line: &str,
    limit: f32,
    rows: &[estel_ui::prose::wrap::Cut],
) -> Result<(usize, bool), String> {
    let mut apart_rows = 0;
    let drawn: Vec<(usize, f32)> = whole
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| (glyph.index, f32::from(glyph.position.x)))
        .collect();
    let in_byte_order = drawn.windows(2).all(|pair| pair[0].0 <= pair[1].0);
    let not_held: Vec<usize> = drawn
        .iter()
        .filter(|&&(_, x)| x > f32::from(whole.width()) + 0.01)
        .map(|&(index, _)| index)
        .chain(
            line.char_indices()
                .filter(|(_, c)| BIDI_CONTROLS.contains(c))
                .map(|(at, _)| at),
        )
        .collect();
    let mut left_to_right = drawn.clone();
    left_to_right.sort_by(|a, b| a.1.total_cmp(&b.1));
    for row in rows {
        let (start, end) = (row.range.start, row.range.end);
        let shown = start + line[start..end].trim_end_matches(' ').len();
        // The glyphs of the row's shown bytes, in the order they are drawn.
        let held: Vec<(usize, f32)> = drawn
            .iter()
            .copied()
            .filter(|&(index, _)| index >= start && index < shown)
            .collect();
        let mut got: Vec<usize> = row
            .pieces
            .iter()
            .flat_map(|piece| {
                piece
                    .line
                    .runs
                    .iter()
                    .flat_map(|run| run.glyphs.iter())
                    .map(|glyph| piece.range.start + glyph.index)
            })
            .filter(|&index| index < shown)
            .collect();
        let mut want: Vec<usize> = held.iter().map(|&(index, _)| index).collect();
        got.sort_unstable();
        want.sort_unstable();
        if got != want {
            return Err(format!(
                "the pieces of the row {:?} hold the glyphs of {got:?}, the row's are {want:?}",
                row.range
            ));
        }
        if in_byte_order {
            // The row's own glyphs against the whole line's.
            let all: Vec<f32> = drawn
                .iter()
                .filter(|&&(index, _)| index >= start && index < end)
                .map(|&(_, x)| x)
                .collect();
            // The first row keeps the whole line's positions; each row after
            // it starts at where its first glyph was.
            let base = if start == 0 {
                0.0
            } else {
                all.first().copied().unwrap_or(0.0)
            };
            let own: Vec<f32> = row
                .line
                .runs
                .iter()
                .flat_map(|run| run.glyphs.iter())
                .map(|glyph| f32::from(glyph.position.x))
                .collect();
            if own.len() != all.len() || row.pieces.is_empty() {
                return Err(format!("the row {:?} lost glyphs", row.range));
            }
            let single = is_one_grapheme(&line[start..end]);
            if !single {
                check_pieces(&row.pieces, start, shown - start, limit, &not_held)?;
            }
            for (own, whole) in own.iter().zip(&all) {
                if (own - (whole - base)).abs() > 0.05 {
                    return Err(format!(
                        "a glyph of the row {:?} is at {own}, the whole line has it at {whole} \
                         with the row starting at {base}",
                        row.range
                    ));
                }
            }
        } else {
            let single = is_one_grapheme(&line[start..end]);
            let apart = held.iter().any(|&(byte, _)| {
                let places: Vec<usize> = left_to_right
                    .iter()
                    .enumerate()
                    .filter(|(_, glyph)| glyph.0 == byte)
                    .map(|(place, _)| place)
                    .collect();
                places[places.len() - 1] - places[0] + 1 != places.len()
            });
            apart_rows += usize::from(apart);
            if !single && !apart {
                check_pieces(&row.pieces, start, shown - start, limit, &not_held)?;
            }
        }
    }
    Ok((apart_rows, !in_byte_order))
}

/// A row is as full as it can be: it ends at the last place the line may be
/// cut at that still fits, or, when no such place fits, at the last grapheme
/// that does. Where a candidate fits is worked out from the glyphs of the whole
/// line, not from the search that chose the rows.
fn check_fill(
    line: &str,
    limit: f32,
    pushes: &[f32],
    rows: &[estel_ui::prose::wrap::Cut],
) -> Result<(), String> {
    let breaks = estel_core::break_opportunities(line);
    let graphemes = grapheme_starts(line);
    let mut up_to = vec![0.0_f32];
    for push in &pushes[..line.len()] {
        up_to.push(up_to[up_to.len() - 1] + push);
    }
    let width = |from: usize, to: usize| -> f32 {
        let shown = from + line[from..to].trim_end_matches(' ').len();
        up_to[shown] - up_to[from]
    };
    // What clearly fits: a margin keeps float rounding out of it.
    let fits = |from: usize, to: usize| width(from, to) <= limit - 0.01;
    for row in rows {
        let (start, end) = (row.range.start, row.range.end);
        if end >= line.len() {
            continue;
        }
        let later_break = breaks.iter().any(|&at| at > end && fits(start, at));
        let later_grapheme = graphemes.iter().any(|&at| at > end && fits(start, at));
        let some_break_fits = breaks.iter().any(|&at| at > start && fits(start, at));
        if later_break {
            return Err(format!(
                "the row {:?} ends before a later place to cut that still fits",
                row.range
            ));
        }
        if !some_break_fits && later_grapheme {
            return Err(format!(
                "the row {:?} ends before a later grapheme that still fits",
                row.range
            ));
        }
    }
    Ok(())
}

fn lay_out(
    system: &WindowTextSystem,
    theme: &Theme,
    block: &Block,
    style: ParagraphStyle,
    column: f32,
) -> Result<BlockLayout, String> {
    catch_unwind(AssertUnwindSafe(|| {
        layout_block(
            block,
            &LayoutContext {
                text: system,
                typography: &Typography::STANDARD,
                style,
                theme,
                column,
                notes: estel_ui::prose::notes::Notes::OFF,
            },
        )
    }))
    .map_err(|payload| format!("laying out panicked: {}", panic_message(payload.as_ref())))
}

/// Marks that follow the rows of a layout: one row bold, the next italic, the
/// next plain, so that each mark begins and ends at a cut between rows.
fn marks_on_the_cuts(layout: &BlockLayout) -> Vec<Mark> {
    layout
        .rows
        .iter()
        .enumerate()
        .filter(|(_, row)| !row.range.is_empty())
        .filter_map(|(index, row)| {
            match index % 3 {
                0 => Some(MarkFlags::BOLD),
                1 => Some(MarkFlags::ITALIC),
                _ => None,
            }
            .map(|flags| Mark {
                range: row.range.clone(),
                flags,
            })
        })
        .collect()
}

/// Marks that strike text through, each from the middle of one row to the
/// middle of the next row of the same line, so that a struck stretch crosses a
/// cut and begins and ends inside text.
fn strike_marks(layout: &BlockLayout, text: &str) -> Vec<Mark> {
    // A writer's marks start and end between graphemes.
    let starts: Vec<usize> = std::iter::once(0)
        .chain(grapheme_starts(text))
        .chain(std::iter::once(text.len()))
        .collect();
    let middle = |range: &std::ops::Range<usize>| {
        let at = range.start + range.len() / 2;
        starts
            .iter()
            .rev()
            .copied()
            .find(|&start| start <= at)
            .unwrap_or(0)
    };
    layout
        .rows
        .chunks(3)
        .filter_map(|rows| {
            let (first, second) = (rows.first()?, rows.get(1)?);
            let (from, to) = (middle(&first.range), middle(&second.range));
            (second.range.start == first.range.end && from < to).then_some(Mark {
                range: from..to,
                flags: MarkFlags::STRIKE,
            })
        })
        .collect()
}

/// The lines through struck text lie where struck glyphs are and nowhere else:
/// of the glyphs of a piece that are drawn, the struck ones that have room
/// have a line over their start, and no line lies over a glyph that is not
/// struck. Glyphs that draw nothing are left out.
fn check_strikes(layout: &BlockLayout, text: &str, marks: &[Mark]) -> Result<(), String> {
    for row in &layout.rows {
        let text_end = row.range.start + row.text.trim_end_matches(' ').len();
        for piece in &row.pieces {
            check_piece_strikes(piece, text, text_end, marks)?;
        }
    }
    Ok(())
}

/// [`check_strikes`] for one piece of a row whose text ends at `text_end`.
pub(super) fn check_piece_strikes(
    piece: &Piece,
    text: &str,
    text_end: usize,
    marks: &[Mark],
) -> Result<(), String> {
    let struck = |byte: usize| marks.iter().any(|mark| mark.range.contains(&byte));
    // The bytes where a glyph starts: a glyph draws the characters from its
    // byte to the next one, which may be several of them (an accent, a joiner
    // and what it joins), and the glyphs of one cluster have the same byte.
    let starts: std::collections::BTreeSet<usize> = piece
        .line
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| piece.range.start + glyph.index)
        .collect();
    let cluster = |byte: usize| {
        let end = starts
            .range(byte + 1..)
            .next()
            .map_or(piece.range.end, |&end| end);
        &text[byte..end.min(text.len())]
    };
    // Whether the cluster that starts at `byte` is struck, or none when only
    // some of its characters are: which of its glyphs they are is not told by
    // the list.
    let cluster_struck = |byte: usize| {
        let mut chars = cluster(byte)
            .char_indices()
            .map(|(at, _)| struck(byte + at));
        let first = chars.next()?;
        chars.all(|struck| struck == first).then_some(first)
    };
    for strike in &piece.strikes {
        if strike.end <= strike.start {
            return Err(format!(
                "a line of {strike:?} in {:?} is empty",
                piece.range
            ));
        }
    }
    // The glyphs of the row's text that draw something, left to right.
    let mut glyphs: Vec<(f32, usize)> = piece
        .line
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| (f32::from(glyph.position.x), piece.range.start + glyph.index))
        .filter(|&(_, byte)| {
            byte < text_end
                && text[byte..]
                    .chars()
                    .next()
                    .is_some_and(|c| !BIDI_CONTROLS.contains(&c))
                && cluster(byte).chars().any(|c| !is_silent(c))
        })
        .collect();
    glyphs.sort_by(|a, b| a.0.total_cmp(&b.0));
    // A row whose glyphs lie apart (the glyphs of one byte with those of
    // others between them) cannot be cut out by bytes; what lies
    // between the glyphs of its piece is not text.
    if glyphs
        .windows(2)
        .any(|pair| pair[1].0 - pair[0].0 > WIDEST_GLYPH)
    {
        return Ok(());
    }
    for (at, &(x, byte)) in glyphs.iter().enumerate() {
        // Where the last glyph ends is not told by the list, which is all
        // there is: a point at its start is looked at in its place. A glyph
        // with no room (a mark listed at the pen, where a space that hangs
        // after it is listed too, or at the end of the piece) is left out.
        let next = match glyphs.get(at + 1) {
            Some(&(next, _)) => next,
            None => {
                let crowded = piece
                    .line
                    .runs
                    .iter()
                    .flat_map(|run| run.glyphs.iter())
                    .filter(|glyph| piece.range.start + glyph.index != byte)
                    .map(|glyph| f32::from(glyph.position.x))
                    .any(|other| other >= x && other - x < MEASURABLE);
                if crowded || x + 2.0 * MEASURABLE > piece.width {
                    continue;
                }
                x + 2.0 * MEASURABLE
            }
        };
        if next - x < MEASURABLE {
            continue;
        }
        let middle = (x + next) / 2.0;
        let covered = piece.strikes.iter().any(|strike| {
            strike.start - MEASURABLE / 2.0 <= middle && middle <= strike.end + MEASURABLE / 2.0
        });
        let Some(is_struck) = cluster_struck(byte) else {
            continue;
        };
        if is_struck && !covered {
            return Err(format!(
                "the struck glyph of byte {byte} at {x} has no line over it in {:?}: {:?}",
                piece.range, piece.strikes
            ));
        }
        if !is_struck
            && covered
            && piece.strikes.iter().any(|strike| {
                strike.start + MEASURABLE / 2.0 < middle && middle < strike.end - MEASURABLE / 2.0
            })
        {
            return Err(format!(
                "a line lies over the glyph of byte {byte} at {x}, which is not struck, in {:?}: {:?}",
                piece.range, piece.strikes
            ));
        }
    }
    Ok(())
}

#[test]
fn generated_text_always_wraps_into_rows_that_tile_fit_and_cut_at_graphemes() {
    let system = text_system();
    let theme = Theme::new(ThemeName::SlateDark);
    let started = Instant::now();
    let mut documents = 0;
    let mut rows = 0;
    let mut marked_rows = 0;
    let mut struck_rows = 0;
    let mut pieced_rows = 0;
    let mut apart_rows = 0;
    let mut unordered_lines = 0;
    let mut seen = std::collections::BTreeSet::new();
    let mut cases = Cases::new();
    for seed in seeds() {
        let mut random = Lcg(seed);
        for n in 0..DOCUMENTS_PER_SEED {
            let text = if n % 5 == 4 {
                right_to_left_document(&mut random)
            } else if n % 5 == 3 {
                mixed_document(&mut random)
            } else {
                document(&mut random)
            };
            seen.extend(text.chars().filter(|c| BIDI_CONTROLS.contains(c)));
            let kind = kind_for(n);
            let style = if n % 2 == 0 {
                ParagraphStyle::WebSerialBlock
            } else {
                ParagraphStyle::BookIndent
            };
            let column = COLUMNS[random.next(COLUMNS.len())];
            let mut block = Block::new(BlockId(1), kind, text.clone());
            let context = format!(
                "seed {seed}, document {n}: kind {kind:?}, style {style:?}, column {column}, text {text:?}"
            );
            let facts_of_text = || format!(", {}", facts(&text));
            let laid = cases.case(
                || context.clone(),
                || lay_out(&system, &theme, &block, style, column),
            );
            let Some(layout) = laid else { continue };
            cases.case(
                || format!("{context}{}", facts_of_text()),
                || check(&layout, &text, style, kind, column),
            );
            // The same text again with bold and italic marks that start and end
            // exactly where the rows were cut.
            if n % 2 == 0 {
                let marks = marks_on_the_cuts(&layout);
                block.set_text(text.clone(), marks.clone());
                let context = format!("{context}, marks {marks:?}");
                if let Some(marked) = cases.case(
                    || context.clone(),
                    || lay_out(&system, &theme, &block, style, column),
                ) {
                    cases.case(
                        || format!("{context}{}", facts_of_text()),
                        || check(&marked, &text, style, kind, column),
                    );
                    marked_rows += marked.rows.len();
                }
            } else {
                // The same text again with lines struck through, from the middle
                // of one row to the middle of the next.
                let marks = strike_marks(&layout, &text);
                block.set_text(text.clone(), marks.clone());
                let context = format!("{context}, marks {marks:?}");
                if let Some(struck) = cases.case(
                    || context.clone(),
                    || lay_out(&system, &theme, &block, style, column),
                ) {
                    cases.case(
                        || format!("{context}{}", facts_of_text()),
                        || check(&struck, &text, style, kind, column),
                    );
                    // The source of a raw block is shown as it is: no mark applies.
                    if kind != BlockKind::RawPassthrough {
                        cases.case(
                            || format!("{context}{}", facts_of_text()),
                            || check_strikes(&struck, &text, &marks),
                        );
                    }
                    struck_rows += struck.rows.len();
                }
            }
            for line in text.split('\n').filter(|line| !line.is_empty()) {
                let context = || {
                    format!(
                        "seed {seed}, document {n}: column {column}, line {line:?}, {}",
                        facts(line)
                    )
                };
                if let Some((apart, out_of_order)) =
                    check_cuts(&mut cases, &context, &system, line, column)
                {
                    apart_rows += apart;
                    unordered_lines += usize::from(out_of_order);
                }
            }
            documents += 1;
            rows += layout.rows.len();
            pieced_rows += layout
                .rows
                .iter()
                .filter(|row| row.pieces.len() > 1)
                .count();
        }
    }
    cases.finish("generated text");
    println!(
        "{documents} generated documents, {rows} rows, {marked_rows} rows again with marks, {struck_rows} rows again with strikethrough, \
         {pieced_rows} rows drawn in more than one piece, {apart_rows} rows with glyphs of one \
         byte lying apart, {unordered_lines} lines out of the order of their bytes, {:?}",
        started.elapsed()
    );
    // The generator reaches what it is meant to: every character that sets a
    // direction by itself, and rows cut from lines of mixed directions.
    for control in BIDI_CONTROLS {
        assert!(
            seen.contains(&control),
            "no generated text holds {control:?}"
        );
    }
    // Rows are cut in pieces only where the shaper gave a line out of the order
    // of its bytes, which it does for right-to-left letters only where the
    // machine has a font for them.
    assert!(
        unordered_lines == 0 || pieced_rows > 0,
        "{unordered_lines} lines are out of the order of their bytes, but no row was drawn in \
         more than one piece"
    );
}
