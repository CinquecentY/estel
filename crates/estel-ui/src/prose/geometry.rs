//! Where the places of a row are drawn: the caret of a byte, the byte nearest
//! to a point, and the stretches a selection covers.
//!
//! Everything comes from the glyphs of the pieces a row is drawn as, through
//! one reading point, [`GlyphPoints::of`]. It takes from each glyph its byte
//! and where it is and nothing else: it does not rely on the order of the
//! list, on the positions growing with the bytes or on how the text system
//! split the line into runs.

use std::ops::Range;

use estel_core::grapheme_starts;

use super::flow::SceneLayout;
use super::layout::VisualRow;
use super::nav::row_of;
use super::wrap::Piece;

/// How far apart the left edges of two glyphs have to be, in logical pixels,
/// to tell which one lies to the left. Marks drawn over a letter differ from
/// it by less.
const SAME_PLACE: f32 = 0.5;

/// How far right of a cluster's own glyphs the glyph of another cluster has
/// to be to be the next place to its right.
const NEXT_PLACE: f32 = 0.005;

/// A grapheme of a piece and the room it takes, from where its glyph starts
/// to where the next glyph of another character starts.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Cell {
    /// The bytes of the grapheme in the piece's text.
    start: usize,
    end: usize,
    left: f32,
    right: f32,
    /// Whether the character runs from right to left.
    rtl: bool,
}

/// What is known about where the glyphs of one piece are: for each grapheme
/// of its text the room it takes and the way it runs, which is all that a
/// caret, a hit test or a selection need.
///
/// One glyph can stand for several graphemes (the ligature of "fi"). Their
/// places are spread evenly over the glyph's room, so the caret can stop
/// between the two letters and half a ligature can be selected.
#[derive(Debug, Clone, PartialEq)]
pub struct GlyphPoints {
    cells: Vec<Cell>,
    /// Where the piece starts, for a piece with no text.
    origin: f32,
}

/// Whether `c` is written from right to left.
fn is_right_to_left(c: char) -> bool {
    matches!(
        c as u32,
        0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF
    )
}

/// One run of graphemes that a glyph stands for.
struct Cluster {
    /// The first grapheme, and how many there are.
    first: usize,
    count: usize,
    /// Whether any glyph has this cluster's bytes.
    seen: bool,
    left: f32,
    own_max: f32,
}

impl GlyphPoints {
    /// The places of a piece from its glyphs, given as `(byte, x)` where the
    /// byte is counted from the start of the piece's `text` and `x` is where
    /// the glyph is drawn, in any order. `width` is where the piece ends and
    /// `origin` where it starts.
    pub fn new(glyphs: &[(usize, f32)], origin: f32, width: f32, text: &str) -> Self {
        if text.is_empty() {
            return Self {
                cells: Vec::new(),
                origin,
            };
        }
        let mut starts = vec![0];
        starts.extend(grapheme_starts(text));
        let count = starts.len();
        let last = text.len() - 1;
        let owner = |index: usize| starts.partition_point(|&start| start <= index.min(last)) - 1;

        // The graphemes that have a glyph, and where.
        let mut own: Vec<Option<(f32, f32)>> = vec![None; count];
        for &(index, x) in glyphs {
            let slot = &mut own[owner(index)];
            *slot = Some(slot.map_or((x, x), |(low, high)| (low.min(x), high.max(x))));
        }
        let least_x = glyphs.iter().map(|&(_, x)| x).fold(f32::INFINITY, f32::min);
        let least_x = if least_x.is_finite() { least_x } else { origin };

        // A grapheme without a glyph of its own is part of the glyph before
        // it; those at the start of the text, with none before them, take no
        // room.
        let mut clusters: Vec<Cluster> = Vec::new();
        let mut cluster_of = vec![0; count];
        for (grapheme, glyph) in own.iter().enumerate() {
            match (glyph, clusters.last_mut()) {
                (None, Some(open)) => open.count += 1,
                (None, None) => clusters.push(Cluster {
                    first: grapheme,
                    count: 1,
                    seen: false,
                    left: least_x,
                    own_max: least_x,
                }),
                (&Some((low, high)), _) => clusters.push(Cluster {
                    first: grapheme,
                    count: 1,
                    seen: true,
                    left: low,
                    own_max: high,
                }),
            }
            cluster_of[grapheme] = clusters.len() - 1;
        }

        // Where every glyph of a cluster is, in order of position, to find the
        // next place to the right that belongs to another cluster.
        let mut by_place: Vec<(f32, usize)> = glyphs
            .iter()
            .map(|&(index, x)| (x, cluster_of[owner(index)]))
            .collect();
        by_place.sort_by(|a, b| a.0.total_cmp(&b.0));
        let right_of = |id: usize, cluster: &Cluster| {
            if !cluster.seen {
                return cluster.left;
            }
            let from = by_place.partition_point(|&(x, _)| x <= cluster.own_max + NEXT_PLACE);
            by_place[from..]
                .iter()
                .find(|&&(_, other)| other != id)
                .map_or(width, |&(x, _)| x)
                .max(cluster.left)
        };

        // Which way each cluster runs, from where the next one (or, for the
        // last one, the one before) lies.
        let runs_right_to_left = |id: usize| {
            let me = &clusters[id];
            let lies = |other: &Cluster| other.seen && (other.left - me.left).abs() > SAME_PLACE;
            if let Some(next) = clusters[id + 1..].iter().find(|other| lies(other)) {
                return next.left < me.left;
            }
            if let Some(previous) = clusters[..id].iter().rev().find(|other| lies(other)) {
                return previous.left > me.left;
            }
            let end = starts
                .get(me.first + me.count)
                .copied()
                .unwrap_or(text.len());
            text[starts[me.first]..end]
                .chars()
                .find(|c| c.is_alphabetic() || is_right_to_left(*c))
                .is_some_and(is_right_to_left)
        };

        let mut cells = Vec::with_capacity(count);
        for (id, cluster) in clusters.iter().enumerate() {
            let right = right_of(id, cluster);
            let rtl = runs_right_to_left(id);
            let share = (right - cluster.left) / cluster.count as f32;
            for k in 0..cluster.count {
                let grapheme = cluster.first + k;
                let (left, edge) = if rtl {
                    (right - (k + 1) as f32 * share, right - k as f32 * share)
                } else {
                    (
                        cluster.left + k as f32 * share,
                        cluster.left + (k + 1) as f32 * share,
                    )
                };
                cells.push(Cell {
                    start: starts[grapheme],
                    end: starts.get(grapheme + 1).copied().unwrap_or(text.len()),
                    left,
                    right: edge,
                    rtl,
                });
            }
        }
        Self { cells, origin }
    }

    /// The places of `piece`, whose text is `text`. This is the one place in
    /// the program that reads the glyphs of a shaped line. A glyph is drawn at
    /// the row's origin plus the piece's `x` plus its position less the
    /// piece's `shift`; the places are given from the row's origin.
    pub fn of(piece: &Piece, text: &str) -> Self {
        let offset = piece.x - piece.shift;
        let glyphs: Vec<(usize, f32)> = piece
            .line
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter())
            .map(|glyph| (glyph.index, f32::from(glyph.position.x) + offset))
            .collect();
        let width = piece.width + offset;
        Self::new(&glyphs, piece.x, width, text)
    }

    /// Every place of the piece as `(byte, x)` in the order of the bytes: a
    /// place before each grapheme and one at the end.
    pub fn places(&self) -> Vec<(usize, f32)> {
        let mut places: Vec<(usize, f32)> = (0..self.cells.len())
            .map(|boundary| (self.cells[boundary].start, self.stop(boundary)))
            .collect();
        match self.cells.last() {
            Some(last) => places.push((last.end, self.stop(self.cells.len()))),
            None => places.push((0, self.origin)),
        }
        places
    }

    /// Where the caret is drawn at the boundary before grapheme `boundary`
    /// (the end of the text for the last one).
    fn stop(&self, boundary: usize) -> f32 {
        let before = boundary.checked_sub(1).map(|at| self.cells[at]);
        let after = self.cells.get(boundary);
        match (before, after) {
            (Some(before), _) if before.rtl => before.left,
            (_, Some(after)) if after.rtl => after.right,
            (_, Some(after)) => after.left,
            (Some(before), None) => before.right,
            (None, None) => self.origin,
        }
    }

    /// Where the caret is drawn at `byte`. A byte inside a grapheme is the
    /// start of that grapheme; a byte past the text is its end.
    pub fn caret_x(&self, byte: usize) -> f32 {
        let before = self.cells.partition_point(|cell| cell.start < byte);
        let boundary = match self.cells.get(before) {
            Some(cell) if cell.start == byte => before,
            _ if before > 0 && byte < self.cells[before - 1].end => before - 1,
            _ => before,
        };
        self.stop(boundary)
    }

    /// Whether the character before `byte` runs from right to left.
    pub fn runs_right_to_left_before(&self, byte: usize) -> bool {
        self.cells
            .iter()
            .rfind(|cell| cell.end <= byte)
            .is_some_and(|cell| cell.rtl)
    }

    /// From where the graphemes in `from..to` start to where they end on the
    /// line, in the piece's own coordinates, or none when it holds none.
    pub fn span(&self, from: usize, to: usize) -> Option<(f32, f32)> {
        self.cells
            .iter()
            .filter(|cell| cell.start >= from && cell.end <= to)
            .map(|cell| (cell.left, cell.right))
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }
}

/// What a row is made of, ready to be asked where its places are.
pub struct RowPoints {
    /// Where the row starts, from the left edge of the column.
    x: f32,
    range: Range<usize>,
    /// Where the text of the row ends: its range without the spaces at the
    /// end.
    text_end: usize,
    /// How wide the spaces at the end of the row are, when the row says.
    hang: Option<f32>,
    pieces: Vec<(Range<usize>, GlyphPoints)>,
    /// The bytes of the collapsed markers of the row. A caret never stops
    /// inside one: a pin is one place wide.
    atoms: Vec<Range<usize>>,
}

impl RowPoints {
    pub fn new(row: &VisualRow) -> Self {
        let text = &*row.text;
        let pieces = row
            .pieces
            .iter()
            .map(|piece| {
                let from = piece.range.start.saturating_sub(row.range.start);
                let to = piece.range.end.saturating_sub(row.range.start);
                let own = text.get(from..to).unwrap_or("");
                (piece.range.clone(), GlyphPoints::of(piece, own))
            })
            .collect();
        let mut points =
            Self::from_pieces(row.x, row.range.clone(), text, pieces).with_hang(row.hang);
        points.atoms = row
            .pins
            .iter()
            .filter(|pin| pin.collapsed)
            .map(|pin| pin.range.clone())
            .collect();
        points
    }

    /// The byte a caret at `byte` is drawn at: a byte inside a collapsed
    /// marker is the marker's start.
    fn outside_atoms(&self, byte: usize) -> usize {
        self.atoms
            .iter()
            .find(|atom| atom.start < byte && byte < atom.end)
            .map_or(byte, |atom| atom.start)
    }

    /// The row with the room its end spaces take given, which is read from the
    /// row and not from the pieces, for pieces of a row cut in stretches do not
    /// hold them.
    pub fn with_hang(mut self, hang: f32) -> Self {
        self.hang = Some(hang);
        self
    }

    /// A row from the places of its pieces, which hold `range` of a block
    /// between them. `text` is the text of the row, `x` where it starts.
    pub fn from_pieces(
        x: f32,
        range: Range<usize>,
        text: &str,
        pieces: Vec<(Range<usize>, GlyphPoints)>,
    ) -> Self {
        Self {
            x,
            text_end: range.start + text.trim_end_matches(' ').len(),
            range,
            hang: None,
            pieces,
            atoms: Vec::new(),
        }
    }

    /// The piece that holds `byte`: the one that starts at or before it and
    /// ends after it. For the end of the row (and the spaces that hang off it)
    /// it is the piece that holds the last bytes, which is the one furthest
    /// right only where the row's text runs left to right.
    fn piece_of(&self, byte: usize) -> Option<&(Range<usize>, GlyphPoints)> {
        self.pieces
            .iter()
            .find(|(range, _)| range.start <= byte && byte < range.end)
            .or_else(|| self.pieces.iter().max_by_key(|(range, _)| range.end))
    }

    /// Where the caret is drawn at `byte`, from the left edge of the column,
    /// kept between the start of the row and `right`, the right edge of the
    /// column. Spaces at the end of a row of text that runs left to right
    /// take room, so a caret in or after them is at the end of the text plus
    /// the room of the spaces before it; after text that runs right to left
    /// it is at the end of the text.
    pub fn caret_x(&self, byte: usize, right: f32) -> f32 {
        let byte = self.outside_atoms(byte.clamp(self.range.start, self.range.end));
        let after_text = byte > self.text_end
            && self
                .piece_of(self.text_end.saturating_sub(1))
                .is_some_and(|(range, points)| {
                    points.runs_right_to_left_before(self.text_end.saturating_sub(range.start))
                });
        let (byte, room) = match self.hang {
            // The spaces take their room after the end of the text, whether
            // or not a piece holds them: a row cut in stretches has none that
            // does.
            Some(hang) if byte > self.text_end && !after_text => {
                let spaces = self.range.end - self.text_end;
                let taken = byte - self.text_end;
                (self.text_end, hang * taken as f32 / spaces as f32)
            }
            _ if after_text => (self.text_end, 0.0),
            _ => (byte, 0.0),
        };
        let x = self.piece_of(byte).map_or(0.0, |(range, points)| {
            points.caret_x(byte.saturating_sub(range.start))
        }) + room;
        (self.x + x).clamp(self.x, right.max(self.x))
    }

    /// Every place of the row, by byte.
    pub fn bytes(&self) -> Vec<usize> {
        let mut bytes: Vec<usize> = self
            .pieces
            .iter()
            .flat_map(|(range, points)| {
                points
                    .places()
                    .into_iter()
                    .map(move |(byte, _)| range.start + byte)
            })
            .filter(|byte| self.range.contains(byte) || *byte == self.range.end)
            .filter(|byte| self.outside_atoms(*byte) == *byte)
            .collect();
        bytes.sort_unstable();
        bytes.dedup();
        bytes
    }

    /// The byte whose place is nearest to `x`, from the left edge of the
    /// column; the lower byte where two are as near.
    pub fn byte_at(&self, x: f32, right: f32) -> usize {
        let mut best = (f32::INFINITY, self.range.start);
        for byte in self.bytes() {
            let distance = (self.caret_x(byte, right) - x).abs();
            if distance < best.0 {
                best = (distance, byte);
            }
        }
        best.1
    }

    /// The stretches of the row, from the left edge of the column, that the
    /// bytes `from..to` of the block take, left to right and apart, kept
    /// between the start of the row and `right`.
    pub fn spans(&self, from: usize, to: usize, right: f32) -> Vec<(f32, f32)> {
        let mut found: Vec<(f32, f32)> = self
            .pieces
            .iter()
            .filter_map(|(range, points)| {
                let (low, high) = (from.max(range.start), to.min(range.end));
                if low >= high {
                    return None;
                }
                points.span(low - range.start, high - range.start)
            })
            .map(|(left, edge)| {
                (
                    (self.x + left).clamp(self.x, right.max(self.x)),
                    (self.x + edge).clamp(self.x, right.max(self.x)),
                )
            })
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f32, f32)> = Vec::with_capacity(found.len());
        for (left, edge) in found {
            match merged.last_mut() {
                Some(last) if left <= last.1 => last.1 = last.1.max(edge),
                _ => merged.push((left, edge)),
            }
        }
        merged.retain(|(left, edge)| edge > left);
        merged
    }
}

/// The row of `rows` that holds `byte`, on the side of a wrap `upstream` says.
pub(super) fn row_holding(rows: &[VisualRow], byte: usize, upstream: bool) -> usize {
    let ranges: Vec<_> = rows.iter().map(|row| row.range.clone()).collect();
    row_of(&ranges, byte, upstream)
}

/// The room the rows lift in a scene above the text line that holds `byte`
/// of block `block` (on the side of a wrap `upstream` says), that line's own
/// included.
pub(super) fn lift_through(scene: &SceneLayout, block: usize, byte: usize, upstream: bool) -> f32 {
    let above: f32 = scene.blocks[..block.min(scene.blocks.len())]
        .iter()
        .map(|placed| placed.layout.rows.iter().map(|row| row.lift).sum::<f32>())
        .sum();
    let Some(placed) = scene.blocks.get(block) else {
        return above;
    };
    let rows = &placed.layout.rows;
    let held = row_holding(rows, byte, upstream);
    above + rows.iter().take(held + 1).map(|row| row.lift).sum::<f32>()
}

/// Where the row of `block` that holds `byte` is in `scene`: how far its top is
/// from the scene's top, and how tall it is.
pub(super) fn row_inside(
    scene: &SceneLayout,
    block: usize,
    byte: usize,
    upstream: bool,
) -> Option<(f32, f32)> {
    let placed = scene.blocks.get(block)?;
    let row = placed
        .layout
        .rows
        .get(row_holding(&placed.layout.rows, byte, upstream))?;
    Some((placed.y + row.y, row.height))
}
