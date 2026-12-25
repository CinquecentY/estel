//! Cutting one shaped line into rows.
//!
//! A line is shaped once. Where it may be cut comes from the Unicode
//! line-breaking rules; when a word is wider than a row it is cut between
//! graphemes instead. The shaped line is then split into one piece per row
//! without shaping again.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::ops::Range;
use std::rc::Rc;

use estel_core::{break_opportunities, grapheme_starts};
use gpui_kit::{ShapedLine, SharedString};

/// One stretch of a row that is drawn as one piece of text.
///
/// Text in one direction is one piece. A row cut from a line that mixes
/// directions can hold stretches that lie apart on the whole line, with the
/// glyphs of other rows between them; each stretch is a piece, and the pieces
/// are drawn one after the other so that no gap is left where those glyphs
/// were.
///
/// To find where a byte of the row is drawn: take the piece whose `range`
/// holds it, the glyph of `line` whose `index` is the byte less `range.start`,
/// and add to the row's own origin `x` plus that glyph's `position.x` less
/// `shift`.
#[derive(Clone)]
pub struct Piece {
    /// The bytes this piece holds, in the coordinates of the line the row was
    /// cut from.
    pub range: Range<usize>,
    /// Where the piece's left edge is, from the row's origin.
    pub x: f32,
    /// How far left of `x` the piece's line has to be drawn so that its
    /// leftmost glyph is at `x`: a piece cut from right-to-left text keeps the
    /// positions its glyphs had in the whole line.
    pub shift: f32,
    /// The shaped text of the piece. Glyph indices start at 0 at the start of
    /// `range`.
    pub line: Rc<ShapedLine>,
}

/// One row cut from a line.
#[derive(Clone)]
pub struct Cut {
    /// The bytes of the line this row holds, trailing spaces included.
    pub range: Range<usize>,
    /// The row's shaped text with glyph indices counted from the start of
    /// the row. Where the line mixes directions its glyphs may lie apart; the
    /// pieces say how the row is drawn.
    pub line: ShapedLine,
    /// How wide the row's text is without the spaces at its end. It is the
    /// width the pieces take together.
    pub width: f32,
    /// What is drawn, left to right.
    pub pieces: Vec<Piece>,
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

/// The glyphs of a line in the order they are drawn, each with the byte it
/// belongs to and its advance: the distance from where it is drawn to where
/// the next one is drawn, the first starting at 0 and the last reaching to the
/// end of the line. A glyph that is drawn before the one ahead of it (an
/// accent with an offset of its own) takes nothing. The advances add up to the
/// width of the line.
///
/// The order is the one the shaper gave when that is the order of the bytes.
/// Otherwise (right-to-left text) it is from left to right by position, glyphs
/// at the same place keeping the shaper's order.
fn advances(line: &ShapedLine, len: usize, in_byte_order: bool) -> Vec<(usize, f32)> {
    let end = f32::from(line.width());
    let mut glyphs: Vec<(usize, f32)> = line
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| {
            (
                glyph.index.min(len),
                f32::from(glyph.position.x).clamp(0.0, end),
            )
        })
        .collect();
    if !in_byte_order {
        glyphs.sort_by(|a, b| a.1.total_cmp(&b.1));
    }
    let mut pen = 0.0_f32;
    let mut taken = Vec::with_capacity(glyphs.len());
    for (at, &(index, _)) in glyphs.iter().enumerate() {
        let next = glyphs.get(at + 1).map_or(end, |&(_, x)| x.max(pen));
        taken.push((index, next - pen));
        pen = next;
    }
    taken
}

/// How wide the text is up to each byte of the line: `up_to[b]` is the sum of
/// the advances of the glyphs that start before byte `b`, in the order of the
/// bytes. The width of any stretch of the line is then a difference of two of
/// these numbers, which grows with the stretch whatever order the glyphs are
/// drawn in (right-to-left text draws them against the order of the bytes).
fn widths_up_to(drawn: &[(usize, f32)], len: usize) -> Vec<f32> {
    let mut per_byte = vec![0.0_f32; len + 1];
    for &(index, advance) in drawn {
        per_byte[index] += advance;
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

/// Where the glyphs of a line sit from left to right, to find the glyphs of
/// any stretch of bytes quickly.
struct Drawn {
    /// Each glyph's byte and advance, left to right.
    glyphs: Vec<(usize, f32)>,
    /// The places in `glyphs`, sorted by the byte of the glyph.
    by_byte: Vec<(usize, usize)>,
    /// Every byte a glyph starts at, once, in order.
    clusters: Vec<usize>,
}

impl Drawn {
    fn new(glyphs: Vec<(usize, f32)>) -> Self {
        let mut by_byte: Vec<(usize, usize)> = glyphs
            .iter()
            .enumerate()
            .map(|(place, &(index, _))| (index, place))
            .collect();
        by_byte.sort_unstable();
        let mut clusters: Vec<usize> = by_byte.iter().map(|&(index, _)| index).collect();
        clusters.dedup();
        Self {
            glyphs,
            by_byte,
            clusters,
        }
    }

    /// The places left to right of the glyphs of the bytes `from..to`.
    fn places(&self, from: usize, to: usize) -> Vec<usize> {
        let first = self.by_byte.partition_point(|&(index, _)| index < from);
        let last = self.by_byte.partition_point(|&(index, _)| index < to);
        let mut places: Vec<usize> = self.by_byte[first..last]
            .iter()
            .map(|&(_, place)| place)
            .collect();
        places.sort_unstable();
        places
    }

    /// Which of the bytes a glyph starts at `index` is.
    fn rank(&self, index: usize) -> usize {
        self.clusters.partition_point(|&cluster| cluster < index)
    }
}

/// The left edge of the glyphs of `line` that start before byte `shown`.
fn leftmost(line: &ShapedLine, shown: usize) -> f32 {
    line.runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .filter(|glyph| glyph.index < shown)
        .map(|glyph| f32::from(glyph.position.x))
        .reduce(f32::min)
        .unwrap_or(0.0)
}

/// How a row cut from a line that is not drawn in the order of its bytes is
/// drawn. `piece` is the row's own piece of the line (glyph indices from 0 at
/// the row's start), `from..end` its bytes and `shown` where its trailing
/// spaces begin.
///
/// The glyphs of the row are taken from left to right. Those that are next to
/// each other in the whole line and hold neighbouring bytes form
/// one stretch, which is cut out of the row by its bytes; glyphs of other rows
/// between two stretches are left out, and the stretches are put one after
/// the other, each starting where the advances of the glyphs before it end.
/// Nothing is shaped again, and the row takes the width its bytes push the
/// pen. A row whose glyphs cannot be cut out by bytes without taking another
/// stretch's (the glyphs of one byte lying apart) is one stretch.
fn pieces_of(
    piece: &ShapedLine,
    drawn: &Drawn,
    source: &str,
    from: usize,
    end: usize,
    shown: usize,
) -> Vec<Piece> {
    let whole = |piece: &ShapedLine| Piece {
        range: from..end,
        x: 0.0,
        shift: leftmost(piece, shown - from),
        line: Rc::new(piece.clone()),
    };
    // Glyphs of one stretch follow each other in the whole line and run
    // through neighbouring bytes the same way, up or down.
    struct Stretch {
        low: usize,
        high: usize,
        advance: f32,
        glyphs: usize,
    }
    let mut stretches: Vec<Stretch> = Vec::new();
    let mut last: Option<(usize, usize, Option<bool>)> = None;
    for place in drawn.places(from, shown) {
        let (index, advance) = drawn.glyphs[place];
        let rank = drawn.rank(index);
        let continues = last.and_then(|(last_place, last_rank, up)| {
            if place != last_place + 1 {
                return None;
            }
            match rank.cmp(&last_rank) {
                Ordering::Equal => Some(up),
                Ordering::Greater if rank == last_rank + 1 && up != Some(false) => Some(Some(true)),
                Ordering::Less if rank + 1 == last_rank && up != Some(true) => Some(Some(false)),
                _ => None,
            }
        });
        if let (Some(up), Some(stretch)) = (continues, stretches.last_mut()) {
            stretch.low = stretch.low.min(rank);
            stretch.high = stretch.high.max(rank);
            stretch.advance += advance;
            stretch.glyphs += 1;
            last = Some((place, rank, up));
        } else {
            stretches.push(Stretch {
                low: rank,
                high: rank,
                advance,
                glyphs: 1,
            });
            last = Some((place, rank, None));
        }
    }
    if stretches.len() <= 1 {
        return vec![whole(piece)];
    }
    let mut pieces = Vec::with_capacity(stretches.len());
    let mut x = 0.0;
    for stretch in &stretches {
        let start = drawn.clusters[stretch.low];
        let stop = drawn
            .clusters
            .get(stretch.high + 1)
            .copied()
            .unwrap_or(end)
            .min(end);
        if !source.is_char_boundary(start) || !source.is_char_boundary(stop) {
            return vec![whole(piece)];
        }
        let tail = if start > from {
            piece.split_at(start - from).1
        } else {
            piece.clone()
        };
        let line = if stop < end {
            tail.split_at(stop - start).0
        } else {
            tail
        };
        // Glyphs of one byte can lie apart on the line with the glyphs of
        // others between them; cutting by bytes then takes glyphs that are
        // not this stretch's, and the row is not cut in stretches.
        let taken: usize = line.runs.iter().map(|run| run.glyphs.len()).sum();
        if taken != stretch.glyphs {
            return vec![whole(piece)];
        }
        pieces.push(Piece {
            range: start..stop,
            x,
            shift: leftmost(&line, usize::MAX),
            line: Rc::new(line),
        });
        x += stretch.advance;
    }
    pieces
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
            pieces: vec![Piece {
                range: 0..0,
                x: 0.0,
                shift: 0.0,
                line: Rc::new(line.clone()),
            }],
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
    // The cursor below splits the line by whether its glyphs are in the order
    // of its bytes as the shaper gave them.
    let in_byte_order = line
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter().map(|glyph| glyph.index))
        .is_sorted();
    let glyphs = advances(&line, len, in_byte_order);
    let up_to = widths_up_to(&glyphs, len);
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

    // Only text drawn against the order of its bytes can lie in stretches.
    let drawn = (!in_byte_order).then(|| Drawn::new(glyphs));
    let mut cursor = line.cursor();
    let mut from = 0;
    ends.into_iter()
        .map(|(end, width)| {
            let piece = cursor.take_until(end);
            let pieces = match &drawn {
                Some(drawn) => {
                    let shown = without_trailing_spaces(source, from, end);
                    pieces_of(&piece, drawn, source, from, end, shown)
                }
                // Text in the order of its bytes starts where the row does.
                // A glyph that sits left of that (what follows a zero-width
                // control that is drawn ahead of it) is moved onto it.
                None => vec![Piece {
                    range: from..end,
                    x: 0.0,
                    shift: leftmost(&piece, end - from).min(0.0),
                    line: Rc::new(piece.clone()),
                }],
            };
            let cut = Cut {
                range: from..end,
                line: piece,
                width,
                pieces,
            };
            from = end;
            cut
        })
        .collect()
}
