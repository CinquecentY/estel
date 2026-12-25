//! Cutting one shaped line into rows.
//!
//! A line is shaped once. Where it may be cut comes from the Unicode
//! line-breaking rules; when a word is wider than a row it is cut between
//! graphemes instead. The shaped line is then split into one piece per row
//! without shaping again.

use std::borrow::Cow;
use std::ops::Range;

use estel_core::{break_opportunities, grapheme_starts};
use gpui_kit::{ShapedLine, SharedString};

/// One row cut from a line.
#[derive(Clone)]
pub struct Cut {
    /// The bytes of the line this row holds, trailing spaces included.
    pub range: Range<usize>,
    /// The row's shaped text, starting at x = 0.
    pub line: ShapedLine,
    /// How wide the row's text is without the spaces at its end.
    pub width: f32,
    /// How far left of the row's own origin its first glyph is. Zero for text
    /// drawn in the order of its bytes. A piece cut from a line that has
    /// right-to-left text keeps the positions its glyphs had in the whole
    /// line, so it has to be drawn this much to the left to start at its own
    /// origin.
    pub shift: f32,
}

/// The text to hand to the shaper for `source`: the same bytes in the same
/// places, with every character that cannot be shaped safely or that has no
/// width of its own replaced by one space of the same length in bytes, so that
/// every offset in the line is still the writer's.
///
/// A tab is one space of the font. U+000B, U+000C, U+000D, U+0085, U+2028 and
/// U+2029 are separators the shaper of Windows does not return a layout for
/// when four of them follow each other (it returns one of length 0, which can
/// then not be cut); each becomes the space of its length in bytes: U+0020,
/// U+00A0 (a space of the same width) or U+2005 (four-per-em, 4.1 px at the
/// body size against 4.6 for a space, the nearest space of three bytes).
pub fn text_to_shape(source: &str) -> Cow<'_, str> {
    fn replacement(c: char) -> Option<char> {
        match c {
            '\t' | '\u{b}' | '\u{c}' | '\r' => Some(' '),
            '\u{85}' => Some('\u{a0}'),
            '\u{2028}' | '\u{2029}' => Some('\u{2005}'),
            _ => None,
        }
    }
    if !source.chars().any(|c| replacement(c).is_some()) {
        return Cow::Borrowed(source);
    }
    Cow::Owned(
        source
            .chars()
            .map(|c| replacement(c).unwrap_or(c))
            .collect(),
    )
}

/// Where the spaces at the end of `text[start..end]` begin. Only U+0020 hangs
/// off the end of a row.
fn without_trailing_spaces(text: &str, start: usize, end: usize) -> usize {
    let bytes = text.as_bytes();
    let mut end = end;
    while end > start && bytes[end - 1] == b' ' {
        end -= 1;
    }
    end
}

/// How wide the text is up to each byte of the line: `up_to[b]` is the sum of
/// the advances of the glyphs that start before byte `b`, in the order of the
/// bytes. The width of any stretch of the line is then a difference of two of
/// these numbers, which grows with the stretch whatever order the glyphs are
/// drawn in (right-to-left text draws them against the order of the bytes).
///
/// A glyph's advance is the distance from where it is drawn to where the next
/// one in drawing order is drawn, the first starting at 0 and the last
/// reaching to the end of the line. A glyph that is drawn before the one
/// ahead of it (an accent or an emoji part with an offset of its own) takes
/// nothing, so the advances always add up to the width of the line.
fn widths_up_to(line: &ShapedLine, len: usize) -> Vec<f32> {
    let end = f32::from(line.width());
    let mut pen = 0.0_f32;
    let mut per_byte = vec![0.0_f32; len + 1];
    let mut glyphs = line
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| {
            (
                glyph.index.min(len),
                f32::from(glyph.position.x).clamp(0.0, end),
            )
        })
        .peekable();
    while let Some((index, _)) = glyphs.next() {
        let next = glyphs.peek().map_or(end, |&(_, x)| x.max(pen));
        per_byte[index] += next - pen;
        pen = next;
    }
    let mut up_to = Vec::with_capacity(len + 1);
    let mut sum = 0.0_f32;
    for advance in per_byte.iter().take(len) {
        up_to.push(sum);
        sum += advance;
    }
    up_to.push(sum);
    up_to
}

/// Cuts `line` into rows. `source` is the text the writer wrote, which has the
/// same length in bytes as the shaped line; where a row may end and which
/// spaces hang are decided from it. The first row may hold up to
/// `first_limit` pixels of text and every other row up to `limit`.
///
/// A row ends after the last line-break opportunity that still fits, else at
/// the last grapheme boundary that fits, and holds at least one grapheme
/// even when that is wider than the limit. A cut is never inside a grapheme
/// cluster. An empty line is one empty row. The rows follow each other
/// without a gap in the bytes. Rows are cut in the order of the bytes, which
/// for right-to-left text is not the order of the glyphs on screen; every row
/// still fits its limit and holds whole graphemes.
pub fn rows_of(line: &ShapedLine, source: &str, first_limit: f32, limit: f32) -> Vec<Cut> {
    let len = source.len();
    if len == 0 {
        return vec![Cut {
            range: 0..0,
            line: line.clone(),
            width: 0.0,
            shift: 0.0,
        }];
    }
    // A layout that does not cover the text (a shaper that gave up on it) is
    // still cut, as a row of text nobody sees, rather than refused.
    let line = if line.len() == len && line.text.len() == len {
        line.clone()
    } else {
        let mut covering = line.clone().with_len(len);
        covering.text = SharedString::from(source.to_owned());
        covering
    };
    let graphemes = grapheme_starts(source);
    let breaks = break_opportunities(source);
    let up_to = widths_up_to(&line, len);
    let width = |from: usize, to: usize| up_to[to] - up_to[from];

    let mut ends: Vec<(usize, f32)> = Vec::new();
    let (mut next_break, mut next_grapheme) = (0, 0);
    let mut start = 0;
    while start < len {
        let room = if ends.is_empty() { first_limit } else { limit }.max(0.0);
        let last_text = without_trailing_spaces(source, start, len);
        if width(start, last_text) <= room {
            ends.push((len, width(start, last_text)));
            break;
        }
        while breaks.get(next_break).is_some_and(|&at| at <= start) {
            next_break += 1;
        }
        while graphemes.get(next_grapheme).is_some_and(|&at| at <= start) {
            next_grapheme += 1;
        }
        let mut best = None;
        for &at in &breaks[next_break..] {
            let shown = without_trailing_spaces(source, start, at);
            if width(start, shown) <= room {
                best = Some((at, width(start, shown)));
            } else {
                break;
            }
        }
        if best.is_none() {
            for &at in &graphemes[next_grapheme..] {
                let shown = without_trailing_spaces(source, start, at);
                if width(start, shown) <= room {
                    best = Some((at, width(start, shown)));
                } else {
                    break;
                }
            }
        }
        let (end, row_width) = best.unwrap_or_else(|| {
            let end = graphemes.get(next_grapheme).copied().unwrap_or(len);
            let shown = without_trailing_spaces(source, start, end);
            (end, width(start, shown))
        });
        ends.push((end, row_width));
        start = end;
    }

    let in_byte_order = line
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter().map(|glyph| glyph.index))
        .is_sorted();
    let mut cursor = line.cursor();
    let mut from = 0;
    ends.into_iter()
        .map(|(end, width)| {
            let piece = cursor.take_until(end);
            let shift = if in_byte_order {
                0.0
            } else {
                let shown = without_trailing_spaces(source, from, end) - from;
                piece
                    .runs
                    .iter()
                    .flat_map(|run| run.glyphs.iter())
                    .filter(|glyph| glyph.index < shown)
                    .map(|glyph| f32::from(glyph.position.x))
                    .reduce(f32::min)
                    .unwrap_or(0.0)
            };
            let cut = Cut {
                range: from..end,
                line: piece,
                width,
                shift,
            };
            from = end;
            cut
        })
        .collect()
}
