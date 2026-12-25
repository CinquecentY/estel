//! Cutting one shaped line into rows.
//!
//! A line is shaped once. Where it may be cut comes from the Unicode
//! line-breaking rules; when a word is wider than a row it is cut between
//! graphemes instead. The shaped line is then split into one piece per row
//! without shaping again.

use std::ops::Range;

use estel_core::{break_opportunities, grapheme_starts};
use gpui_kit::ShapedLine;

/// One row cut from a line.
#[derive(Clone)]
pub struct Cut {
    /// The bytes of the line this row holds, trailing spaces included.
    pub range: Range<usize>,
    /// The row's shaped text, starting at x = 0.
    pub line: ShapedLine,
    /// How wide the row's text is without the spaces at its end.
    pub width: f32,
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

/// Cuts `line` into rows. The first row may hold up to `first_limit` pixels
/// of text and every other row up to `limit`.
///
/// A row ends after the last line-break opportunity that still fits, else at
/// the last grapheme boundary that fits, and holds at least one grapheme
/// even when that is wider than the limit. An empty line is one empty row.
/// The rows follow each other without a gap in the bytes. Rows are cut in the
/// order of the bytes, which for right-to-left text is not the order of the
/// glyphs on screen.
pub fn rows_of(line: &ShapedLine, first_limit: f32, limit: f32) -> Vec<Cut> {
    let text: &str = &line.text;
    let len = text.len();
    if len == 0 {
        return vec![Cut {
            range: 0..0,
            line: line.clone(),
            width: 0.0,
        }];
    }
    let breaks = break_opportunities(text);
    let graphemes = grapheme_starts(text);
    let x = |index: usize| f32::from(line.x_for_index(index));

    let mut ends: Vec<(usize, f32)> = Vec::new();
    let (mut next_break, mut next_grapheme) = (0, 0);
    let mut start = 0;
    while start < len {
        let room = if ends.is_empty() { first_limit } else { limit }.max(0.0);
        let left = x(start);
        let last_text = without_trailing_spaces(text, start, len);
        if x(last_text) - left <= room {
            ends.push((len, x(last_text) - left));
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
            let shown = without_trailing_spaces(text, start, at);
            if x(shown) - left <= room {
                best = Some((at, x(shown) - left));
            } else {
                break;
            }
        }
        if best.is_none() {
            for &at in &graphemes[next_grapheme..] {
                if x(at) - left <= room {
                    best = Some((at, x(at) - left));
                } else {
                    break;
                }
            }
        }
        let (end, width) = best.unwrap_or_else(|| {
            let end = graphemes.get(next_grapheme).copied().unwrap_or(len);
            (end, x(end) - left)
        });
        ends.push((end, width));
        start = end;
    }

    let mut cursor = line.cursor();
    let mut from = 0;
    ends.into_iter()
        .map(|(end, width)| {
            let piece = cursor.take_until(end);
            let cut = Cut {
                range: from..end,
                line: piece,
                width,
            };
            from = end;
            cut
        })
        .collect()
}
