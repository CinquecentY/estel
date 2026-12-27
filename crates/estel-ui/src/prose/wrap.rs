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
use std::sync::Arc;

use estel_core::{break_opportunities, grapheme_starts};
use gpui_kit::{
    LineLayout, ShapedGlyph, ShapedGlyphs, ShapedLine, ShapedRun, SharedString, point, px,
};

/// How far apart, in logical pixels, the first and the last letter of a list
/// have to be for the list to have a direction. Letters sit at least a glyph
/// apart; two that sit closer than this are in one place, and which of them
/// comes first says nothing.
const SAME_PLACE: f32 = 0.5;

/// One stretch of a row that is drawn as one piece of text.
///
/// Text in one direction is one piece. A row cut from a line that mixes
/// directions can hold stretches that lie apart on the whole line, with the
/// glyphs of other rows between them; each stretch is a piece, and the pieces
/// are drawn one after the other so that no gap is left where those glyphs
/// were. Characters at the start or the end of a piece that draw nothing (the
/// ones that set a direction by themselves) are pieces of their own, so that
/// the glyph of one of them, which the shaper puts to the side of the letter
/// next to it, does not move the text.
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
    /// leftmost glyph is at `x`. Pieces are cut so that no glyph lies left of
    /// the start of its line, which makes this 0 or more: 0 for text in the
    /// order of its bytes, and for text that is not, how far right of the
    /// start of the line its leftmost glyph is.
    pub shift: f32,
    /// Where the piece's glyphs end, in the coordinates of `line` (the same
    /// ones its glyphs are given in). Read this and not the width of `line`: a
    /// line that was cut from one drawn against the order of its bytes has no
    /// width to be read, its text system finds the width of a cut by the order
    /// of the bytes.
    pub width: f32,
    /// The shaped text of the piece. Glyph indices start at 0 at the start of
    /// `range`.
    pub line: Rc<ShapedLine>,
    /// Where lines run through struck text, as spans of the horizontal axis
    /// in the coordinates of `line`: each lies within the glyphs of struck
    /// text and nowhere else. The text system draws no strikethrough of its
    /// own for these lines, because it finds the ends of one by walking the
    /// glyphs in the order they are stored, which is only where they are on
    /// screen for text that is stored in the order it is read.
    pub strikes: Vec<Range<f32>>,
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
    /// How wide the spaces at the end of the row are. Pieces of a row that is
    /// cut in stretches do not hold them, so this is where to read it.
    pub hang: f32,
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
/// U+001C, U+001D and U+001E are one space each: the shaper of Linux takes
/// them, like the ones above, for ends of paragraphs and shapes each part
/// between them on its own, one after the other from the left, so that in a
/// right-to-left line the glyphs of the parts do not come in one order.
pub fn text_to_shape(source: &str) -> Cow<'_, str> {
    fn replacement(c: char) -> Option<char> {
        match c {
            '\t' | '\u{b}' | '\u{c}' | '\r' | '\u{1c}'..='\u{1e}' => Some(' '),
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

/// Whether the glyphs of `line` are listed from right to left: the first
/// letter of the list is to the right of the last one.
///
/// A letter is a glyph that starts a grapheme and draws something (a glyph
/// draws if any character of its cluster does; see `draws`); its place is the
/// leftmost of the glyphs of its byte. What does not count is what the shaper
/// draws beside a letter: a mark (it is no grapheme of its own), and the
/// glyphs of characters that draw nothing (`is_silent`) on their own, which
/// can sit to either side of the letter next to them, anywhere in the list. The list of a line
/// that has fewer than two letters, or whose first and last letter share a
/// place, has no direction by its letters and is left as it is, with one
/// exception (see `room_is_left_to_a_silent_glyph`).
fn listed_right_to_left(line: &ShapedLine) -> bool {
    let starts = grapheme_starts(&line.text);
    let clusters = glyph_starts(line);
    let letters = || {
        line.runs
            .iter()
            .flat_map(|run| run.glyphs.iter())
            .filter(|glyph| {
                (glyph.index == 0 || starts.binary_search(&glyph.index).is_ok())
                    && draws(&clusters, &line.text, glyph.index)
            })
    };
    let place = |index: usize| {
        letters()
            .filter(|glyph| glyph.index == index)
            .map(|glyph| f32::from(glyph.position.x))
            .fold(f32::MAX, f32::min)
    };
    match (letters().next(), letters().next_back()) {
        (Some(first), Some(last)) if place(first.index) > place(last.index) + SAME_PLACE => true,
        _ => room_is_left_to_a_silent_glyph(line),
    }
}

/// Whether all glyphs of `line` sit in one place, the line has a width, and
/// its list ends in a glyph that draws nothing after a first one that does.
/// The positions say nothing then, and the width of the line is left to the
/// last glyph of the list; that glyph is the one that has the room, so a list
/// of this kind is the mirrored one.
fn room_is_left_to_a_silent_glyph(line: &ShapedLine) -> bool {
    let glyphs = || line.runs.iter().flat_map(|run| run.glyphs.iter());
    let clusters = glyph_starts(line);
    let silent = |index: usize| !draws(&clusters, &line.text, index);
    let xs = || glyphs().map(|glyph| f32::from(glyph.position.x));
    let (least, most) = (xs().fold(f32::MAX, f32::min), xs().fold(f32::MIN, f32::max));
    match (glyphs().next(), glyphs().last()) {
        (Some(first), Some(last)) => {
            most - least <= SAME_PLACE
                && f32::from(line.width) > SAME_PLACE
                && !silent(first.index)
                && silent(last.index)
        }
        _ => false,
    }
}

/// `line` with the glyphs of its runs listed from left to right.
///
/// The text systems do not list the glyphs of right-to-left text the same way.
/// One lists them where they are on screen, positions growing along the list;
/// the other lists them in the order they are read, the whole line mirrored,
/// positions falling along the list and the first glyph the rightmost. Every
/// glyph keeps its byte and its position; only the order of the list changes,
/// and a line whose list already runs from left to right is returned as it is.
/// What is cut from a line, and how, follows the order of its list, so lines
/// are put in this order before they are cut.
pub fn in_visual_order(line: &ShapedLine) -> ShapedLine {
    if !listed_right_to_left(line) {
        return line.clone();
    }
    let runs = line
        .runs
        .iter()
        .rev()
        .map(|run| {
            let mut glyphs = run.glyphs.clone().into_vec();
            glyphs.reverse();
            ShapedRun {
                font_id: run.font_id,
                glyphs: ShapedGlyphs::from_vec(glyphs),
            }
        })
        .collect();
    let mut reordered = line.clone();
    *reordered = Arc::new(LineLayout {
        font_size: line.font_size,
        width: line.width(),
        ascent: line.ascent,
        descent: line.descent,
        runs,
        len: line.len(),
    });
    reordered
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
    /// Where each glyph starts, from the left edge of the line.
    starts: Vec<f32>,
    /// How far right of the edge the first glyph is drawn. Its advance
    /// reaches from the edge, so it holds this much that is not its own.
    lead: f32,
    /// The places in `glyphs`, sorted by the byte of the glyph.
    by_byte: Vec<(usize, usize)>,
    /// Every byte a glyph starts at, once, in order.
    clusters: Vec<usize>,
}

impl Drawn {
    fn new(glyphs: Vec<(usize, f32)>, lead: f32) -> Self {
        let mut by_byte: Vec<(usize, usize)> = glyphs
            .iter()
            .enumerate()
            .map(|(place, &(index, _))| (index, place))
            .collect();
        by_byte.sort_unstable();
        let mut clusters: Vec<usize> = by_byte.iter().map(|&(index, _)| index).collect();
        clusters.dedup();
        let mut pen = 0.0_f32;
        let mut starts: Vec<f32> = glyphs
            .iter()
            .map(|&(_, advance)| {
                let start = pen;
                pen += advance;
                start
            })
            .collect();
        if let Some(first) = starts.first_mut() {
            *first = lead;
        }
        Self {
            glyphs,
            starts,
            lead,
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

    /// Where the glyph at `place` is, from its left edge to its right, in the
    /// coordinates of a piece whose first glyph is the one at `first` and
    /// sits at `shift`. Every place a glyph's ink is read, for a line that is
    /// not drawn in the order of its bytes, is read here.
    fn ink(&self, place: usize, first: usize, shift: f32) -> Range<f32> {
        let from = self.starts[place] - self.starts[first] + shift;
        let own = self.glyphs[place].1 - if place == 0 { self.lead } else { 0.0 };
        from..from + own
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

/// Every byte a glyph of `line` starts at, once, in order.
fn glyph_starts(line: &ShapedLine) -> Vec<usize> {
    let mut starts: Vec<usize> = line
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| glyph.index)
        .collect();
    starts.sort_unstable();
    starts.dedup();
    starts
}

/// Where the cluster of the glyph that starts at `index` ends: at the start of
/// the next glyph, or at the end of `text`. A text system can put a character
/// that draws nothing into the cluster of the one next to it, and give all the
/// glyphs of that cluster the byte of the first character.
fn cluster_end(starts: &[usize], text: &str, index: usize) -> usize {
    let next = starts.partition_point(|&start| start <= index);
    starts.get(next).copied().unwrap_or(text.len())
}

/// Whether the glyph that starts at `index` draws anything: whether any
/// character of its cluster does. What a glyph draws is told by its cluster and
/// not by the character at its byte, which can be one that draws nothing with
/// an emoji or a letter behind it in the same cluster.
fn draws(starts: &[usize], text: &str, index: usize) -> bool {
    text.get(index..cluster_end(starts, text, index))
        .is_some_and(|cluster| cluster.chars().any(|c| !is_silent(c)))
}

/// Whether `byte` is in struck text. `struck` holds the struck byte ranges of
/// the line, in order and apart.
fn is_struck(struck: &[Range<usize>], byte: usize) -> bool {
    let at = struck.partition_point(|range| range.end <= byte);
    struck.get(at).is_some_and(|range| range.start <= byte)
}

/// The lines through the struck text of a row whose line is stored in the
/// order of its bytes: each begins at the first glyph of struck text and ends
/// where the next glyph, which is not struck, begins (or at the end of the
/// row). `start` is the byte of the line the row starts at.
fn strikes_in_order(row: &ShapedLine, start: usize, struck: &[Range<usize>]) -> Vec<Range<f32>> {
    if struck.is_empty() {
        return Vec::new();
    }
    let glyphs = || row.runs.iter().flat_map(|run| run.glyphs.iter());
    let clusters = glyph_starts(row);
    let row_end = glyphs()
        .next()
        .map_or(0.0, |glyph| f32::from(glyph.position.x))
        + f32::from(row.width());
    let mut strikes = Vec::new();
    let mut open: Option<f32> = None;
    for glyph in glyphs() {
        // A glyph that draws nothing does not begin or end a line: it can lie
        // to either side of the letter next to it.
        if !draws(&clusters, &row.text, glyph.index) {
            continue;
        }
        let x = f32::from(glyph.position.x);
        match (open, is_struck(struck, start + glyph.index)) {
            (None, true) => open = Some(x),
            (Some(from), false) => {
                strikes.push(from..x);
                open = None;
            }
            _ => {}
        }
    }
    if let Some(from) = open {
        strikes.push(from..row_end);
    }
    strikes.retain(|strike| strike.end > strike.start);
    strikes
}

/// The lines through the struck text of a piece cut from a line that is not
/// stored in the order of its bytes. `places` are the glyphs of the piece in
/// `drawn`, left to right; each line covers glyphs that are struck and next to
/// each other, from where the first begins to where the last one ends, and is
/// given in the coordinates of the piece's line, whose leftmost glyph is at
/// `shift`.
fn strikes_drawn(
    drawn: &Drawn,
    places: &[usize],
    source: &str,
    shift: f32,
    struck: &[Range<usize>],
) -> Vec<Range<f32>> {
    let Some(&first) = places.first() else {
        return Vec::new();
    };
    if struck.is_empty() {
        return Vec::new();
    }
    let mut strikes: Vec<Range<f32>> = Vec::new();
    let mut previous: Option<usize> = None;
    for &place in places {
        let (byte, _) = drawn.glyphs[place];
        if !draws(&drawn.clusters, source, byte) {
            continue;
        }
        if !is_struck(struck, byte) {
            previous = None;
            continue;
        }
        let ink = drawn.ink(place, first, shift);
        match (previous, strikes.last_mut()) {
            (Some(last), Some(open)) if place == last + 1 => open.end = ink.end,
            _ => strikes.push(ink),
        }
        previous = Some(place);
    }
    strikes.retain(|strike| strike.end > strike.start);
    strikes
}

/// Whether `c` sets a direction by itself or ends such a setting, or is a
/// zero-width mark. It draws nothing, but the shaper puts its glyph where it
/// likes, often to one side of the glyph of the letter next to it.
fn is_silent(c: char) -> bool {
    matches!(
        c,
        '\u{61c}'
            | '\u{200b}'
            | '\u{200c}'
            | '\u{200d}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'
            | '\u{2066}'..='\u{2069}'
            | '\u{feff}'
    )
}

/// Where the text of a piece is drawn from and the lines through it.
struct Ink {
    shift: f32,
    /// Where the glyphs end, in the coordinates of the piece's line.
    width: f32,
    strikes: Vec<Range<f32>>,
}

/// The pieces for `line`, which holds `range` of the source and is drawn
/// from `x`. `core` says where the left edge of the text that is drawn is
/// and where the lines through it run, for a piece's line and range.
/// `rebase` is for a line that is not drawn in the order of its bytes: what
/// is left of a piece after the cut starts at the piece's own first glyph.
///
/// Characters that draw nothing at the start or the end of the piece are cut
/// off it into pieces of their own, which have no ink. Their glyphs can sit to
/// the side of the glyph next to them, and the line is cut at the glyph of the
/// first byte: with the control in front, the letter next to it would lie left
/// of the start of the piece.
fn settle(
    line: &ShapedLine,
    range: Range<usize>,
    x: f32,
    source: &str,
    rebase: bool,
    core: &dyn Fn(&ShapedLine, &Range<usize>) -> Ink,
) -> Vec<Piece> {
    let text = &source[range.clone()];
    // Controls in front are cut off only where no glyph reaches over the cut: a
    // glyph whose cluster holds them draws what is behind them too, and keeps
    // them with it.
    let lead = outside_clusters(
        line,
        text,
        text.len() - text.trim_start_matches(is_silent).len(),
    );
    let trail = text.len() - text.trim_end_matches(is_silent).len();
    // Its glyphs take no room, so it ends where its last glyph is.
    let silent = |line: ShapedLine, range: Range<usize>, x: f32, shift: f32| Piece {
        range,
        x,
        shift,
        width: line
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter())
            .map(|glyph| f32::from(glyph.position.x))
            .reduce(f32::max)
            .unwrap_or(0.0),
        strikes: Vec::new(),
        line: Rc::new(line),
    };
    // A piece of only such characters has no ink to put at `x`; its glyphs go
    // there, wherever the shaper put them on the line the piece was cut from.
    if lead == text.len() {
        return vec![silent(
            line.clone(),
            range,
            x,
            leftmost(line, usize::MAX).max(0.0),
        )];
    }
    let inked = |line: ShapedLine, range: Range<usize>, x: f32| {
        let Ink {
            shift,
            width,
            strikes,
        } = core(&line, &range);
        // A cut starts the line at the first glyph of its list, which is not
        // always the leftmost one: a mark listed before the glyph it sits on
        // can be drawn to its right. Where a glyph lies left of that start,
        // every glyph is moved right by as much and the text is drawn that
        // much further left, so that nothing lies left of the start of the
        // line and nothing is drawn anywhere else.
        if shift < 0.0 {
            let by = -shift;
            return Piece {
                range,
                x,
                shift: 0.0,
                width: width + by,
                strikes: strikes
                    .into_iter()
                    .map(|strike| strike.start + by..strike.end + by)
                    .collect(),
                line: Rc::new(moved_right(&line, by)),
            };
        }
        Piece {
            range,
            x,
            shift,
            width,
            strikes,
            line: Rc::new(line),
        }
    };
    if lead == 0 && trail == 0 {
        return vec![inked(line.clone(), range, x)];
    }
    // The text between is cut at its end first, so that the line starts at its
    // own first glyph.
    let (start, stop) = (range.start + lead, range.end - trail);
    let before_tail = if trail > 0 {
        line.split_at(text.len() - trail).0
    } else {
        line.clone()
    };
    // The controls in front keep the positions they have on the line, which
    // can be anywhere along it, so they are drawn from the left edge of the
    // piece, wherever they lie.
    let head = (lead > 0).then(|| {
        let head = line.split_at(lead).0;
        let shift = leftmost(&head, usize::MAX).max(0.0);
        (head, shift)
    });
    let tail = (trail > 0).then(|| line.split_at(text.len() - trail).1);
    let middle = if lead > 0 || rebase {
        before_tail.split_at(lead).1
    } else {
        before_tail
    };
    let middle = inked(middle, start..stop, x);
    let reach = middle
        .line
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| f32::from(glyph.position.x) - middle.shift)
        .fold(0.0_f32, f32::max);
    let mut pieces = Vec::with_capacity(3);
    if let Some((head, shift)) = head {
        pieces.push(silent(head, range.start..start, x, shift));
    }
    pieces.push(middle);
    if let Some(tail) = tail {
        pieces.push(silent(tail, stop..range.end, x + reach, 0.0));
    }
    pieces
}

/// `at`, a place of `text` that a line is to be cut at, moved back to where a
/// glyph of `line` starts when the cluster of that glyph reaches over it. A cut
/// there would take the glyphs of the cluster with the bytes before it.
fn outside_clusters(line: &ShapedLine, text: &str, at: usize) -> usize {
    let starts = glyph_starts(line);
    let before = starts.partition_point(|&start| start < at);
    match before.checked_sub(1).map(|last| starts[last]) {
        Some(start) if at < cluster_end(&starts, text, start) => start,
        _ => at,
    }
}

/// `line` with every glyph `by` pixels further right.
fn moved_right(line: &ShapedLine, by: f32) -> ShapedLine {
    let runs = line
        .runs
        .iter()
        .map(|run| ShapedRun {
            font_id: run.font_id,
            glyphs: ShapedGlyphs::from_vec(
                run.glyphs
                    .iter()
                    .map(|glyph| ShapedGlyph {
                        position: point(glyph.position.x + px(by), glyph.position.y),
                        ..glyph.clone()
                    })
                    .collect(),
            ),
        })
        .collect();
    let mut moved = line.clone();
    *moved = Arc::new(LineLayout {
        font_size: line.font_size,
        width: line.width,
        ascent: line.ascent,
        descent: line.descent,
        runs,
        len: line.len(),
    });
    moved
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
    struck: &[Range<usize>],
    from: usize,
    end: usize,
    shown: usize,
) -> Vec<Piece> {
    // What is drawn for the glyphs `places` of a piece: where its left edge
    // is and the lines through its struck text.
    let ink = |places: &[usize], line: &ShapedLine, range: &Range<usize>, leftmost_of: usize| {
        let shift = leftmost(line, leftmost_of);
        let within: Vec<usize> = places
            .iter()
            .copied()
            .filter(|&place| range.contains(&drawn.glyphs[place].0))
            .collect();
        // Spaces that hang off the piece's end take room there like any
        // glyph, so the glyphs of every byte of the piece end it, and a piece
        // of nothing else but spaces is as wide as they are. A piece that
        // holds no glyph at all (a mark whose glyph the shaper put with the
        // character before it) draws nothing: it is empty at its own place.
        let all = drawn.places(range.start, range.end);
        let width = match (within.first().or(all.first()), all.last()) {
            (Some(&first), Some(&last)) => drawn.ink(last, first, shift).end,
            _ => shift,
        };
        Ink {
            shift,
            width,
            strikes: strikes_drawn(drawn, &within, source, shift, struck),
        }
    };
    let whole = |piece: &ShapedLine| {
        let places = drawn.places(from, shown);
        settle(piece, from..end, 0.0, source, true, &|line, range| {
            ink(&places, line, range, shown.saturating_sub(range.start))
        })
    };
    // Glyphs of one stretch follow each other in the whole line and run
    // through neighbouring bytes the same way, up or down.
    struct Stretch {
        first: usize,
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
                first: place,
                low: rank,
                high: rank,
                advance,
                glyphs: 1,
            });
            last = Some((place, rank, None));
        }
    }
    if stretches.len() <= 1 {
        return whole(piece);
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
            return whole(piece);
        }
        // Cut at the end first: the glyphs left are then the stretch's and the
        // ones after it, and the line starts at the stretch's own first glyph
        // rather than at a glyph of a stretch beyond it.
        let head = if stop < end {
            piece.split_at(stop - from).0
        } else {
            piece.clone()
        };
        let line = if start > from {
            head.split_at(start - from).1
        } else {
            head
        };
        // Glyphs of one byte can lie apart on the line with the glyphs of
        // others between them; cutting by bytes then takes glyphs that are
        // not this stretch's, and the row is not cut in stretches.
        let taken: usize = line.runs.iter().map(|run| run.glyphs.len()).sum();
        if taken != stretch.glyphs {
            return whole(piece);
        }
        let places: Vec<usize> = (stretch.first..stretch.first + stretch.glyphs).collect();
        pieces.extend(settle(
            &line,
            start..stop,
            x,
            source,
            true,
            &|line, range| ink(&places, line, range, usize::MAX),
        ));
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
/// without a gap in the bytes. `struck` holds the byte ranges of the line that
/// are struck through, in order and apart. Rows are cut in the order of the
/// bytes, which for right-to-left text is not the order of the glyphs on
/// screen; every row still fits its limit and holds whole graphemes. Where the
/// glyphs of `line` are listed from right to left they are put left to right
/// first, so a line gives the same rows whichever way its text system lists
/// right-to-left text.
pub fn rows_of(
    line: &ShapedLine,
    source: &str,
    struck: &[Range<usize>],
    first_limit: f32,
    limit: f32,
) -> Vec<Cut> {
    rows_of_atoms(line, source, struck, first_limit, limit, &[])
}

/// As `rows_of`, with `atoms`: byte ranges of the line that are never cut,
/// neither at a line-break opportunity nor between graphemes inside them.
/// A collapsed marker is one.
pub fn rows_of_atoms(
    line: &ShapedLine,
    source: &str,
    struck: &[Range<usize>],
    first_limit: f32,
    limit: f32,
    atoms: &[Range<usize>],
) -> Vec<Cut> {
    let len = source.len();
    if len == 0 {
        return vec![Cut {
            range: 0..0,
            line: line.clone(),
            width: 0.0,
            hang: 0.0,
            pieces: vec![Piece {
                range: 0..0,
                x: 0.0,
                shift: 0.0,
                width: f32::from(line.width()),
                strikes: Vec::new(),
                line: Rc::new(line.clone()),
            }],
        }];
    }
    // A layout that does not cover the text (a shaper that gave up on it) is
    // still cut, as a row of text nobody sees, rather than refused.
    let line = if line.len() == len && line.text.len() == len {
        in_visual_order(line)
    } else {
        let mut covering = in_visual_order(line).with_len(len);
        covering.text = SharedString::from(source.to_owned());
        covering
    };
    let outside_atoms = |at: &usize| !atoms.iter().any(|atom| *at > atom.start && *at < atom.end);
    let mut graphemes = grapheme_starts(source);
    graphemes.retain(outside_atoms);
    let mut breaks = break_opportunities(source);
    breaks.retain(outside_atoms);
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
    let drawn = (!in_byte_order).then(|| {
        Drawn::new(
            glyphs,
            leftmost(&line, len + 1).clamp(0.0, f32::from(line.width())),
        )
    });
    let mut cursor = in_byte_order.then(|| line.cursor());
    let mut from = 0;
    ends.into_iter()
        .map(|(end, width)| {
            let piece = match cursor.as_mut() {
                Some(cursor) => cursor.take_until(end),
                // Cut at the end first, so that the row's line starts at the
                // row's own first glyph. Cut the other way round, it would
                // start at a glyph of the text after the row, which in a
                // line that mixes directions can lie to either side.
                None => {
                    let head = if end < len {
                        line.split_at(end).0
                    } else {
                        line.clone()
                    };
                    if from > 0 {
                        head.split_at(from).1
                    } else {
                        head
                    }
                }
            };
            let pieces = match &drawn {
                Some(drawn) => {
                    let shown = without_trailing_spaces(source, from, end);
                    pieces_of(&piece, drawn, source, struck, from, end, shown)
                }
                // Text in the order of its bytes starts where the row does.
                // A glyph that sits left of that (what follows a zero-width
                // control that is drawn ahead of it) is moved onto it.
                None => settle(&piece, from..end, 0.0, source, false, &|line, range| Ink {
                    shift: leftmost(line, usize::MAX).min(0.0),
                    width: f32::from(line.width()),
                    strikes: strikes_in_order(line, range.start, struck),
                }),
            };
            let hang = up_to[end] - up_to[without_trailing_spaces(source, from, end)];
            let cut = Cut {
                range: from..end,
                line: piece,
                width,
                hang,
                pieces,
            };
            from = end;
            cut
        })
        .collect()
}
