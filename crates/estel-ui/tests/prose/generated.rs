//! Wrapping over generated text. Hand-picked cases miss what a writer's file
//! can hold, so this lays out thousands of documents made from fragments that
//! are hard for shaping, breaking and bidirectional text, at widths from
//! narrower than one letter to wider than the text, and checks what has to be
//! true of every one of them. The seeds are fixed; a failure prints the seed,
//! the document and what was wrong.

use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

use estel_core::{Block, BlockId, BlockKind, Mark, MarkFlags, grapheme_starts};
use estel_ui::prose::layout::{BlockLayout, LayoutContext, layout_block};
use estel_ui::prose::typography::{ParagraphStyle, Typography};
use estel_ui::prose::wrap::{Piece, in_visual_order, rows_of, text_to_shape};
use estel_ui::theme::{Theme, ThemeName};
use gpui_kit::{ShapedLine, WindowTextSystem};

use super::common::{Lcg, body_line, describe, facts, listed_backwards, text_system};
use super::orders::{check as check_by_hand, is_silent, model_with, stretches_of};

/// A glyph or a line shorter than this is not told from none, in logical
/// pixels.
const MEASURABLE: f32 = 0.05;

/// No glyph of the text is wider than this, in logical pixels.
const WIDEST_GLYPH: f32 = 80.0;

const SEEDS: [u64; 4] = [1, 2, 3, 4];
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
            let single = !graphemes
                .iter()
                .any(|&g| line.start + g > row.range.start && line.start + g < row.range.end);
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

/// The rows of `line` against a line laid out by hand in a paragraph that runs
/// right to left, in both the lists the text systems give, with the width of
/// each character from `pushes` (rounded to a sixty-fourth of a pixel, so that
/// sums and differences of them are exact), unstruck and struck in the middle.
fn check_laid_out_by_hand(line: &str, pushes: &[f32], limit: f32) -> Result<(), String> {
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
    let drawing: Vec<(usize, char)> = line
        .char_indices()
        .filter(|&(at, c)| (at == 0 || graphemes.binary_search(&at).is_ok()) && !is_silent(c))
        .collect();
    // A line of one letter and characters that draw nothing is the same:
    // with a glyph of such a character drawn to the right of the letter and
    // listed first, the two text systems give one and the same list.
    let ambiguous = drawing.len() < 2 || drawing.iter().any(|&(at, c)| width(at, c) < 0.05);
    if ambiguous {
        return Ok(());
    }
    let laid = model_with(&borrowed, true, &width);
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
            let outcome = catch_unwind(AssertUnwindSafe(|| {
                check_by_hand(&laid, name, list, struck, limit);
            }));
            if let Err(payload) = outcome {
                let message = payload
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| {
                        payload
                            .downcast_ref::<&str>()
                            .map(|text| (*text).to_owned())
                    })
                    .unwrap_or_default();
                return Err(format!(
                    "laid out by hand, right to left paragraph: {message}"
                ));
            }
        }
    }
    Ok(())
}

/// The rows of one line, cut from its whole shaped line, against the glyphs of
/// that line: every row is as wide as its bytes push the pen (less the spaces
/// that hang), and the rows together are as wide as the line. Whoever calls
/// this prints the places of the glyphs of the line when it fails. This holds for
/// text drawn against the order of its bytes, which a piece cut from the line
/// cannot show.
fn check_cuts(system: &WindowTextSystem, line: &str, limit: f32) -> Result<(usize, bool), String> {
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
    // A line has a direction where its first and its last letter (the start of
    // a grapheme that draws something) are in different places.
    let starts = grapheme_starts(line);
    let silent = |c: char| {
        matches!(
            c,
            '\u{61c}'
                | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'
                | '\u{2066}'..='\u{2069}'
                | '\u{feff}'
        )
    };
    let letters: Vec<&(usize, f32)> = places
        .iter()
        .filter(|(index, _)| {
            (*index == 0 || starts.contains(index))
                && line[*index..].chars().next().is_some_and(|c| !silent(c))
        })
        .collect();
    let leftmost = |index: usize| {
        letters
            .iter()
            .filter(|letter| letter.0 == index)
            .map(|letter| letter.1)
            .fold(f32::MAX, f32::min)
    };
    let shows_direction = match (letters.first(), letters.last()) {
        (Some(first), Some(last)) => leftmost(first.0) < leftmost(last.0) - 0.5,
        _ => false,
    };
    if shows_direction && glyphs_of(&in_visual_order(&backwards)) != places {
        return Err("a list of glyphs read the other way round is not put back".to_owned());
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
        if describe(&rows) != describe(&other) {
            return Err(format!(
                "the rows differ when the list of glyphs is read the other way round, struck \
                 {struck:?}"
            ));
        }
    }
    // The line laid out by hand as the text system of Linux lays out a
    // paragraph that runs right to left, from the widths of its characters
    // alone, whatever way the machine's own text system listed it.
    check_laid_out_by_hand(line, &pushes(&screen), limit)?;
    let shaped = screen;
    let pushes = pushes(&shaped);
    let rows = rows_of(&listed, line, &[], limit, limit);
    let (apart_rows, out_of_order) = check_what_is_drawn(&shaped, line, limit, &rows)?;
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
    if (total - f32::from(shaped.width())).abs() > 0.05 {
        return Err(format!(
            "the rows take {total} together but the line is {} wide",
            shaped.width()
        ));
    }
    Ok((apart_rows, out_of_order))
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
fn check_what_is_drawn(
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
    let graphemes = grapheme_starts(line);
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
            let single = !graphemes.iter().any(|&g| g > start && g < end);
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
            let single = !graphemes.iter().any(|&g| g > start && g < end);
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
    context: &str,
) -> BlockLayout {
    let laid_out = catch_unwind(AssertUnwindSafe(|| {
        layout_block(
            block,
            &LayoutContext {
                text: system,
                typography: &Typography::STANDARD,
                style,
                theme,
                column,
            },
        )
    }));
    match laid_out {
        Ok(layout) => layout,
        Err(_) => panic!("{context}: laying out panicked"),
    }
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
    let middle =
        |range: &std::ops::Range<usize>| text.floor_char_boundary(range.start + range.len() / 2);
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
    let struck = |byte: usize| marks.iter().any(|mark| mark.range.contains(&byte));
    for row in &layout.rows {
        let text_end = row.range.start + row.text.trim_end_matches(' ').len();
        for piece in &row.pieces {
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
                continue;
            }
            for (at, &(x, byte)) in glyphs.iter().enumerate() {
                let Some(&(next, _)) = glyphs.get(at + 1) else {
                    continue;
                };
                if next - x < MEASURABLE {
                    continue;
                }
                let middle = (x + next) / 2.0;
                let covered = piece.strikes.iter().any(|strike| {
                    strike.start - MEASURABLE / 2.0 <= middle
                        && middle <= strike.end + MEASURABLE / 2.0
                });
                if struck(byte) && !covered {
                    return Err(format!(
                        "the struck glyph of byte {byte} at {x} has no line over it in {:?}: {:?}",
                        piece.range, piece.strikes
                    ));
                }
                if !struck(byte)
                    && covered
                    && piece.strikes.iter().any(|strike| {
                        strike.start + MEASURABLE / 2.0 < middle
                            && middle < strike.end - MEASURABLE / 2.0
                    })
                {
                    return Err(format!(
                        "a line lies over the glyph of byte {byte} at {x}, which is not struck, in {:?}: {:?}",
                        piece.range, piece.strikes
                    ));
                }
            }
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
    for seed in SEEDS {
        let mut random = Lcg(seed);
        for n in 0..DOCUMENTS_PER_SEED {
            let text = if n % 5 == 4 {
                right_to_left_document(&mut random)
            } else if n % 5 == 3 {
                mixed_document(&mut random)
            } else {
                document(&mut random)
            };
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
            let layout = lay_out(&system, &theme, &block, style, column, &context);
            if let Err(wrong) = check(&layout, &text, style, kind, column) {
                panic!("{context}: {wrong}, {}", facts(&text));
            }
            // The same text again with bold and italic marks that start and end
            // exactly where the rows were cut.
            if n % 2 == 0 {
                let marks = marks_on_the_cuts(&layout);
                block.set_text(text.clone(), marks.clone());
                let context = format!("{context}, marks {marks:?}");
                let marked = lay_out(&system, &theme, &block, style, column, &context);
                if let Err(wrong) = check(&marked, &text, style, kind, column) {
                    panic!("{context}: {wrong}, {}", facts(&text));
                }
                marked_rows += marked.rows.len();
            } else {
                // The same text again with lines struck through, from the middle
                // of one row to the middle of the next.
                let marks = strike_marks(&layout, &text);
                block.set_text(text.clone(), marks.clone());
                let context = format!("{context}, marks {marks:?}");
                let struck = lay_out(&system, &theme, &block, style, column, &context);
                if let Err(wrong) = check(&struck, &text, style, kind, column) {
                    panic!("{context}: {wrong}, {}", facts(&text));
                }
                // The source of a raw block is shown as it is: no mark applies.
                if kind != BlockKind::RawPassthrough
                    && let Err(wrong) = check_strikes(&struck, &text, &marks)
                {
                    panic!("{context}: {wrong}, {}", facts(&text));
                }
                struck_rows += struck.rows.len();
            }
            for line in text.split('\n').filter(|line| !line.is_empty()) {
                match check_cuts(&system, line, column) {
                    Ok((apart, out_of_order)) => {
                        apart_rows += apart;
                        unordered_lines += usize::from(out_of_order);
                    }
                    Err(wrong) => {
                        panic!(
                            "seed {seed}, document {n}: {wrong}; column {column}, line {line:?}, {}",
                            facts(line)
                        )
                    }
                }
            }
            documents += 1;
            rows += layout.rows.len();
            pieced_rows += layout
                .rows
                .iter()
                .filter(|row| row.pieces.len() > 1)
                .count();
            seen.extend(text.chars().filter(|c| BIDI_CONTROLS.contains(c)));
        }
    }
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
