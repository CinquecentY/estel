//! The notes of marker pins: the words a note shows, how wide it is, how it is
//! wrapped, and which side of its pin each note of a row stands on.
//!
//! A note is its marker's name and the writer's words after it, shaped on
//! one line of monospace type at the note's size. What decides a side is only
//! numbers: where the pins of a row stand, the edges of the text area and how
//! wide each note is on one line, so [`place`] is a pure function. Shaping goes
//! through [`NoteCache`], which keeps a note's width once per text and its
//! wrapped lines once per text and room, for as long as the block they are in
//! is laid out, and counts what it shapes.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use estel_core::BlockId;
use estel_core::marker::REGISTERED;
use estel_workspace::DocId;
use gpui_kit::{Hsla, ShapedLine, SharedString, TextRun, WindowTextSystem, font, px};

use super::layout::MONO_FONT;
use super::pins::{BAR_LEFT, BAR_WIDTH, Side, head_span};
use super::typography::Typography;
use super::wrap::{rows_of, text_to_shape};

/// The size of a note's type and the height of a line of it.
pub const NOTE_SIZE: f32 = 10.0;
pub const NOTE_LINE: f32 = 12.0;
/// The room round a note's text on the side of its pin and on the far side.
pub const PAD_NEAR: f32 = 6.0;
pub const PAD_FAR: f32 = 4.0;
/// How far under the top of the hairline the first line of a note starts.
pub const FIRST_LINE_DROP: f32 = 3.75;
/// The most lines a note has; the third ends in an ellipsis when it was cut.
pub const MAX_LINES: usize = 3;
/// The room a row gives up above its text for a note of one line, and for each
/// line after the first.
pub const LIFT_FIRST: f32 = 14.0;
pub const LIFT_STEP: f32 = 12.0;
/// The least width of text a note is wrapped to: less room than this and the
/// note keeps only its hairline.
pub const MIN_TEXT: f32 = 12.0;
/// The one character that stands for what was cut off.
pub const ELLIPSIS: &str = "\u{2026}";
/// The room of a side that has none, less than any room there is.
const NO_ROOM: f32 = -1.0;
/// How far the head of a pin reaches to the left of its bar and to the right of
/// it: the head is wider than the bar.
pub const HEAD_LEFT: f32 = 2.0;
pub const HEAD_RIGHT: f32 = 4.0;

/// The words of a note: the marker's registered name in capitals, then a colon,
/// a space and the writer's words, or the name alone when there are none.
pub fn note_words(kind: usize, note: &str) -> String {
    let name = REGISTERED.get(kind).copied().unwrap_or_default();
    let note = note.trim();
    if note.is_empty() {
        name.to_owned()
    } else {
        format!("{name}: {note}")
    }
}

/// How much room a row gives up above its text for notes of `lines` lines.
pub fn lift_of(lines: usize) -> f32 {
    if lines == 0 {
        0.0
    } else {
        LIFT_FIRST + LIFT_STEP * (lines.min(MAX_LINES) - 1) as f32
    }
}

/// The shaped lines of one note.
pub struct NoteLines {
    pub lines: Vec<ShapedLine>,
    /// How wide each line's text is.
    pub widths: Vec<f32>,
    /// Whether the third line ends in an ellipsis because more words follow.
    pub truncated: bool,
}

impl NoteLines {
    /// How wide the widest line is.
    pub fn text_width(&self) -> f32 {
        self.widths.iter().copied().fold(0.0, f32::max)
    }

    /// How wide the note's box is: its text and the room round it.
    pub fn box_width(&self) -> f32 {
        self.text_width() + PAD_NEAR + PAD_FAR
    }
}

/// A note of a pin as its row is laid out while the rows are lifted.
#[derive(Clone)]
pub struct NoteBox {
    /// The note's lines, or none when the pin has no room for words.
    pub lines: Option<Rc<NoteLines>>,
    /// How long the hairline is, which is how wide the note's box is.
    pub box_width: f32,
    /// The note's words, whole.
    pub words: String,
}

impl std::fmt::Debug for NoteBox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NoteBox")
            .field("lines", &self.lines.as_ref().map(|lines| lines.lines.len()))
            .field("box_width", &self.box_width)
            .finish()
    }
}

/// The key of a note's lines: its words, the room it was wrapped to (none for
/// one line) and its colour.
type LinesKey = (String, Option<u32>, [u32; 4]);

/// The block a note belongs to: the scene it is in and its id there.
pub type Owner = (DocId, BlockId);

/// What a note's words come to on one line, and the line itself in the colour
/// it was shaped in, so that a note that fits on one line is shaped once.
struct Measured {
    width: f32,
    whole: (ShapedLine, [u32; 4]),
    owners: HashSet<Owner>,
}

struct Wrapped {
    lines: Rc<NoteLines>,
    owners: HashSet<Owner>,
}

/// Notes shaped so far. What a note took to shape is kept for as long as the
/// block it is in is laid out, whether or not the page shows it open: a note
/// is shaped once per text, and once more per room it is wrapped to. A block
/// that is laid out again keeps what that layout asked for, so the old words
/// of a note that was edited, and the rooms a block no longer has, are let go.
#[derive(Default)]
pub struct NoteCache {
    measures: HashMap<String, Measured>,
    lines: HashMap<LinesKey, Wrapped>,
    /// The block the next notes are laid out for.
    current: Option<Owner>,
    /// What the layout that is being made asks for, until it is done.
    building: Option<Building>,
    /// The blocks the frame laid out, or took from the layout cache.
    alive: HashSet<Owner>,
    shaped: usize,
}

/// What one block's layout asks of the cache: the words of its notes and,
/// where it is laid out with the notes open, the lines it wrapped them to.
struct Building {
    owner: Owner,
    open: bool,
    words: HashSet<String>,
    lines: HashSet<LinesKey>,
}

fn shape(system: &WindowTextSystem, text: &str, color: Hsla) -> ShapedLine {
    let mut face = font(MONO_FONT);
    face.weight = gpui_kit::FontWeight(Typography::STANDARD.raw_weight);
    let run = TextRun {
        len: text.len(),
        font: face,
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    system.shape_line(
        SharedString::from(text.to_owned()),
        px(NOTE_SIZE),
        &[run],
        None,
    )
}

fn color_bits(color: Hsla) -> [u32; 4] {
    [
        color.h.to_bits(),
        color.s.to_bits(),
        color.l.to_bits(),
        color.a.to_bits(),
    ]
}

impl NoteCache {
    /// How many lines this cache has shaped since it began.
    pub fn shaped(&self) -> usize {
        self.shaped
    }

    /// The block whose notes are asked for next, which stays laid out this
    /// frame. A block laid out again from the layout cache is told too, so
    /// that its notes are kept.
    pub fn own(&mut self, owner: Owner) {
        self.alive.insert(owner);
        self.current = Some(owner);
    }

    /// A layout of the block's notes starts: what it asks for is noted until
    /// [`NoteCache::end_layout`], and the block's notes are kept as it is
    /// laid out. `open` says the page lifts its rows for the notes, which is
    /// when their wrapped lines are asked for.
    pub fn begin_layout(&mut self, owner: Owner, open: bool) {
        self.own(owner);
        self.building = Some(Building {
            owner,
            open,
            words: HashSet::new(),
            lines: HashSet::new(),
        });
    }

    /// The layout is made: the block keeps only what it asked for. A note
    /// whose words it does not have any more is let go, and so is a line
    /// wrapped to a room an open layout did not ask for. A closed layout does
    /// not wrap, so it keeps the lines of the words it still has: they are
    /// what it opens with.
    pub fn end_layout(&mut self) {
        let Some(built) = self.building.take() else {
            return;
        };
        let owner = built.owner;
        self.measures.retain(|words, found| {
            if !built.words.contains(words) {
                found.owners.remove(&owner);
            }
            !found.owners.is_empty()
        });
        self.lines.retain(|key, found| {
            let wanted = if built.open {
                built.lines.contains(key)
            } else {
                built.words.contains(&key.0)
            };
            if !wanted {
                found.owners.remove(&owner);
            }
            !found.owners.is_empty()
        });
    }

    /// How many notes and lines the cache holds. For tests.
    #[doc(hidden)]
    pub fn kept(&self) -> usize {
        self.measures.len() + self.lines.len()
    }

    /// How wide `words` is on one line, without the room round it. A note not
    /// shaped yet is shaped in `color`, and that line is kept for its own
    /// one-line setting.
    pub fn measure(&mut self, system: &WindowTextSystem, words: &str, color: Hsla) -> f32 {
        if let Some(building) = &mut self.building
            && !building.words.contains(words)
        {
            building.words.insert(words.to_owned());
        }
        if !self.measures.contains_key(words) {
            self.shaped += 1;
            let whole = shape(system, &text_to_shape(words), color);
            self.measures.insert(
                words.to_owned(),
                Measured {
                    width: f32::from(whole.width()),
                    whole: (whole, color_bits(color)),
                    owners: HashSet::new(),
                },
            );
        }
        let found = self.measures.get_mut(words).expect("just made");
        found.owners.extend(self.current);
        found.width
    }

    /// The note on one line in `color`: the one it was measured with, or one
    /// shaped now when it was measured in another colour.
    fn whole(&mut self, system: &WindowTextSystem, words: &str, color: Hsla) -> ShapedLine {
        let bits = color_bits(color);
        if let Some(found) = self.measures.get(words)
            && found.whole.1 == bits
        {
            return found.whole.0.clone();
        }
        let line = self.shape_counted(system, &text_to_shape(words), color);
        if let Some(found) = self.measures.get_mut(words) {
            found.whole = (line.clone(), bits);
        }
        line
    }

    /// The lines of `words` set in `color`: one line when `wrap_to` is none,
    /// else wrapped to that width of text, three lines at most.
    pub fn lines(
        &mut self,
        system: &WindowTextSystem,
        words: &str,
        wrap_to: Option<f32>,
        color: Hsla,
    ) -> Rc<NoteLines> {
        let key: LinesKey = (
            words.to_owned(),
            wrap_to.map(f32::to_bits),
            color_bits(color),
        );
        if let Some(building) = &mut self.building {
            building.words.insert(words.to_owned());
            building.lines.insert(key.clone());
        }
        if let Some(found) = self.lines.get_mut(&key) {
            found.owners.extend(self.current);
            return found.lines.clone();
        }
        let lines = Rc::new(self.wrap(system, words, wrap_to, color));
        self.lines.insert(
            key,
            Wrapped {
                lines: lines.clone(),
                owners: self.current.into_iter().collect(),
            },
        );
        lines
    }

    fn shape_counted(&mut self, system: &WindowTextSystem, text: &str, color: Hsla) -> ShapedLine {
        self.shaped += 1;
        shape(system, text, color)
    }

    fn wrap(
        &mut self,
        system: &WindowTextSystem,
        words: &str,
        wrap_to: Option<f32>,
        color: Hsla,
    ) -> NoteLines {
        let source = text_to_shape(words);
        let whole = self.whole(system, words, color);
        let width_of = |line: &ShapedLine| f32::from(line.width());
        let Some(limit) = wrap_to else {
            let widths = vec![width_of(&whole)];
            return NoteLines {
                lines: vec![whole],
                widths,
                truncated: false,
            };
        };
        let cuts = rows_of(&whole, &source, &[], limit, limit);
        if cuts.len() <= 1 {
            let widths = vec![width_of(&whole)];
            return NoteLines {
                lines: vec![whole],
                widths,
                truncated: false,
            };
        }
        let mut lines = Vec::new();
        for cut in cuts.iter().take(MAX_LINES.min(cuts.len())) {
            let text = source[cut.range.clone()].trim_end();
            lines.push((text.to_owned(), cut.range.start));
        }
        let truncated = cuts.len() > MAX_LINES;
        let mut shaped: Vec<ShapedLine> = Vec::new();
        for (index, (text, _)) in lines.iter().enumerate() {
            if truncated && index == MAX_LINES - 1 {
                shaped.push(self.ellipsised(system, text, limit, color));
            } else {
                shaped.push(self.shape_counted(system, text, color));
            }
        }
        let widths = shaped.iter().map(width_of).collect();
        NoteLines {
            lines: shaped,
            widths,
            truncated,
        }
    }

    /// `text` cut so that it and an ellipsis fit in `limit`: between words
    /// while a word is left, and at a grapheme only inside the first word when
    /// that word alone is too long.
    fn ellipsised(
        &mut self,
        system: &WindowTextSystem,
        text: &str,
        limit: f32,
        color: Hsla,
    ) -> ShapedLine {
        let ends = text
            .match_indices(' ')
            .map(|(at, _)| at)
            .chain(std::iter::once(text.len()));
        for end in ends.rev() {
            let prefix = text[..end].trim_end();
            if prefix.is_empty() {
                continue;
            }
            let line = self.shape_counted(system, &format!("{prefix}{ELLIPSIS}"), color);
            if f32::from(line.width()) <= limit {
                return line;
            }
        }
        let mut starts = estel_core::grapheme_starts(text);
        starts.push(text.len());
        let mut keep = starts.len();
        loop {
            keep -= 1;
            let prefix = &text[..starts[keep.min(starts.len() - 1)]];
            let candidate = format!("{prefix}{ELLIPSIS}");
            let line = self.shape_counted(system, &candidate, color);
            if keep == 0 || f32::from(line.width()) <= limit {
                return line;
            }
        }
    }

    /// Lets go of the notes of blocks the frame that just ended did not lay
    /// out: they are shaped again if the block comes back.
    pub fn finish_frame(&mut self) {
        let alive = std::mem::take(&mut self.alive);
        self.current = None;
        self.measures.retain(|_, found| {
            found.owners.retain(|owner| alive.contains(owner));
            !found.owners.is_empty()
        });
        self.lines.retain(|_, found| {
            found.owners.retain(|owner| alive.contains(owner));
            !found.owners.is_empty()
        });
    }
}

/// What a block's layout needs to know about notes: where the shaped ones are
/// kept and whether the page lifts its rows for them now.
#[derive(Clone, Copy)]
pub struct Notes<'a> {
    pub cache: Option<&'a RefCell<NoteCache>>,
    pub lifted: bool,
}

impl Notes<'static> {
    /// No cache of its own and no lift: a block is laid out as it is at rest.
    pub const OFF: Notes<'static> = Notes {
        cache: None,
        lifted: false,
    };
}

impl Notes<'_> {
    /// Runs `body` on the cache, or on one made for the call when there is no
    /// cache.
    pub fn with<R>(&self, body: impl FnOnce(&mut NoteCache) -> R) -> R {
        match self.cache {
            Some(cache) => body(&mut cache.borrow_mut()),
            None => body(&mut NoteCache::default()),
        }
    }
}

/// One pin of a row, to be given a side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slot {
    /// Where the pin's room starts on the row.
    pub x: f32,
    /// How wide its note is on one line, without the room round it.
    pub measure: f32,
}

/// How much of a note a pin has room for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fit {
    /// The whole note on one line.
    OneLine,
    /// Wrapped to this width of text.
    Wrapped(f32),
    /// No room for words: the hairline is this long.
    Bare(f32),
}

/// A pin's side and what the room there holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub side: Side,
    pub fit: Fit,
}

impl Placed {
    /// The width of the note's box (and of its hairline) for a note whose text
    /// is `text` wide.
    pub fn box_width(&self, text: f32) -> f32 {
        match self.fit {
            Fit::Bare(length) => length,
            _ => text + PAD_NEAR + PAD_FAR,
        }
    }
}

/// Where a note's box stands from the pin's bar as it is drawn: from its left
/// edge to its right edge. `bar` is the bar in logical pixels, left, top,
/// right and bottom.
pub fn box_span(side: Side, bar: [f32; 4], box_width: f32) -> (f32, f32) {
    match side {
        Side::Right => (bar[0], bar[0] + box_width),
        Side::Left => (bar[2] - box_width, bar[2]),
    }
}

/// How much of a box is drawn. The room of a note is worked out as if the pins
/// stood where the text puts them, and they are drawn on the device pixels at
/// `scale`, so the head of the pin on the row a box runs towards can stand a
/// part of a pixel in it. What is drawn of the box stops at that head: at the
/// head of the pin next on the right, whose room starts at `next_left`, for a
/// box on the right, and at the head of the pin before, for one on the left.
pub fn reach(
    side: Side,
    (left, right): (f32, f32),
    next_left: Option<f32>,
    prev_left: Option<f32>,
    scale: f32,
) -> (f32, f32) {
    match side {
        Side::Right => {
            let stop = next_left.map_or(right, |next| head_span(next, scale).0);
            (left, right.min(stop.max(left)))
        }
        Side::Left => {
            let stop = prev_left.map_or(left, |prev| head_span(prev, scale).1);
            (left.max(stop.min(right)), right)
        }
    }
}

/// Which side each of the pins of one row puts its note on.
///
/// `slots` are the pins in the order of the text; `left` and `right` are the
/// edges of the text area. A pin's room on the right runs from its bar's left
/// edge to the head of the next pin on the row, or to the right edge; its room
/// on the left, from the head of the previous pin, or the left edge, to its
/// bar's right edge. The pin that is earlier in the text chooses first: the
/// right if the whole note fits there on one line, else the left, else the
/// wider side that has room, wrapped; the room it takes is not the other pin's.
pub fn place(slots: &[Slot], left: f32, right: f32) -> Vec<Placed> {
    let count = slots.len();
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by(|a, b| slots[*a].x.total_cmp(&slots[*b].x));
    let mut rank = vec![0; count];
    for (at, index) in order.iter().enumerate() {
        rank[*index] = at;
    }
    let mut claimed = vec![false; count.saturating_sub(1)];
    let mut placed: Vec<Placed> = Vec::with_capacity(count);
    for (index, slot) in slots.iter().enumerate() {
        let at = rank[index];
        let bar_left = slot.x + BAR_LEFT;
        let bar_right = bar_left + BAR_WIDTH;
        let on_right = if at + 1 < count {
            let next = slots[order[at + 1]].x + BAR_LEFT - HEAD_LEFT;
            (!claimed[at]).then(|| (next - bar_left).max(0.0))
        } else {
            Some((right - bar_left).max(0.0))
        };
        let on_left = if at > 0 {
            let before = slots[order[at - 1]].x + BAR_LEFT + HEAD_RIGHT;
            (!claimed[at - 1]).then(|| (bar_right - before).max(0.0))
        } else {
            Some((bar_right - left).max(0.0))
        };
        let whole = slot.measure + PAD_NEAR + PAD_FAR;
        let wide_enough = |room: Option<f32>| room.filter(|r| *r >= PAD_NEAR + PAD_FAR + MIN_TEXT);
        let (side, fit) = if on_right.is_some_and(|room| whole <= room) {
            (Side::Right, Fit::OneLine)
        } else if on_left.is_some_and(|room| whole <= room) {
            (Side::Left, Fit::OneLine)
        } else {
            match (wide_enough(on_right), wide_enough(on_left)) {
                (Some(r), l) if l.is_none_or(|l| r >= l) => {
                    (Side::Right, Fit::Wrapped(r - PAD_NEAR - PAD_FAR))
                }
                (_, Some(l)) => (Side::Left, Fit::Wrapped(l - PAD_NEAR - PAD_FAR)),
                _ => {
                    let (r, l) = (on_right.unwrap_or(NO_ROOM), on_left.unwrap_or(NO_ROOM));
                    if l > r {
                        (Side::Left, Fit::Bare(l.max(0.0)))
                    } else {
                        (Side::Right, Fit::Bare(r.max(0.0)))
                    }
                }
            }
        };
        let taken = match (side, fit) {
            (_, Fit::Bare(length)) if length <= 0.0 => None,
            (Side::Right, _) => (at + 1 < count).then_some(at),
            (Side::Left, _) => at.checked_sub(1),
        };
        if let Some(gap) = taken {
            claimed[gap] = true;
        }
        placed.push(Placed { side, fit });
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(x: f32, measure: f32) -> Slot {
        Slot { x, measure }
    }

    #[test]
    fn the_words_are_the_name_in_capitals_then_the_note() {
        assert_eq!(note_words(0, "check the date"), "TODO: check the date");
        assert_eq!(note_words(1, "  new name  "), "RETCON: new name");
        assert_eq!(note_words(0, ""), "TODO");
        assert_eq!(note_words(1, " \t "), "RETCON");
    }

    #[test]
    fn a_lift_is_fourteen_and_twelve_for_each_line_after_the_first() {
        assert_eq!(lift_of(0), 0.0);
        assert_eq!(lift_of(1), 14.0);
        assert_eq!(lift_of(2), 26.0);
        assert_eq!(lift_of(3), 38.0);
        assert_eq!(lift_of(9), 38.0);
    }

    #[test]
    fn a_note_that_fits_goes_to_the_right() {
        let placed = place(&[slot(100.0, 60.0)], 0.0, 600.0);
        assert_eq!(placed[0].side, Side::Right);
        assert_eq!(placed[0].fit, Fit::OneLine);
    }

    #[test]
    fn a_note_that_does_not_fit_on_the_right_goes_to_the_left_if_it_fits_there() {
        let placed = place(&[slot(560.0, 60.0)], 0.0, 600.0);
        assert_eq!(placed[0].side, Side::Left);
        assert_eq!(placed[0].fit, Fit::OneLine);
    }

    #[test]
    fn a_note_that_fits_nowhere_is_wrapped_on_the_wider_side() {
        let placed = place(&[slot(300.0, 800.0)], 0.0, 600.0);
        assert_eq!(placed[0].side, Side::Left);
        assert!(matches!(placed[0].fit, Fit::Wrapped(width) if width > 280.0));
        let placed = place(&[slot(100.0, 800.0)], 0.0, 600.0);
        assert_eq!(placed[0].side, Side::Right);
        assert!(matches!(placed[0].fit, Fit::Wrapped(width) if width > 480.0));
    }

    #[test]
    fn the_earlier_pin_keeps_the_gap_it_takes() {
        // Two pins close together: the first note takes the gap to its right,
        // so the second goes to its own right.
        let placed = place(&[slot(100.0, 50.0), slot(190.0, 50.0)], 0.0, 600.0);
        assert_eq!(placed[0].side, Side::Right);
        assert_eq!(placed[1].side, Side::Right);
        // A first note too wide for the gap goes left; the second may use the
        // gap then, on its left.
        let placed = place(&[slot(100.0, 90.0), slot(120.0, 90.0)], 0.0, 160.0);
        assert_eq!(placed[0].side, Side::Left);
        assert!(!matches!(
            placed[1],
            Placed {
                side: Side::Left,
                fit: Fit::OneLine
            }
        ));
    }

    #[test]
    fn a_note_never_crosses_the_next_pin_or_the_edge() {
        for (x1, x2, m1, m2, right) in [
            (10.0, 100.0, 40.0, 40.0, 300.0),
            (10.0, 40.0, 200.0, 200.0, 300.0),
            (100.0, 110.0, 30.0, 30.0, 150.0),
            (0.0, 25.0, 300.0, 10.0, 60.0),
            (200.0, 20.0, 20.0, 20.0, 400.0),
        ] {
            let slots = [slot(x1, m1), slot(x2, m2)];
            let placed = place(&slots, 0.0, right);
            let mut spans = Vec::new();
            for (slot, placed) in slots.iter().zip(&placed) {
                let text = match placed.fit {
                    Fit::OneLine => slot.measure,
                    Fit::Wrapped(width) => width,
                    Fit::Bare(_) => 0.0,
                };
                let width = placed.box_width(text);
                let bar_left = slot.x + BAR_LEFT;
                let (from, to) = match placed.side {
                    Side::Right => (bar_left, bar_left + width),
                    Side::Left => (bar_left + BAR_WIDTH - width, bar_left + BAR_WIDTH),
                };
                assert!(
                    from >= -0.001 && to <= right + 0.001,
                    "{slots:?} {placed:?}"
                );
                spans.push((from, to));
            }
            let (a, b) = (spans[0], spans[1]);
            assert!(
                a.1 <= b.0 + 8.0 || b.1 <= a.0 + 8.0,
                "{slots:?} {placed:?} {spans:?}"
            );
        }
    }

    #[test]
    fn a_pin_with_no_room_keeps_a_hairline_as_long_as_its_room() {
        let placed = place(&[slot(100.0, 90.0)], 90.0, 112.0);
        assert!(matches!(placed[0].fit, Fit::Bare(length) if length < 22.0));
        // The room on the left holds the whole note.
        let placed = place(&[slot(100.0, 90.0)], 0.0, 100.0);
        assert_eq!((placed[0].side, placed[0].fit), (Side::Left, Fit::OneLine));
    }

    #[test]
    fn the_earlier_pin_in_the_text_chooses_first_even_on_the_right_of_the_row() {
        // Text order is not x order on a right-to-left row.
        let placed = place(&[slot(190.0, 50.0), slot(100.0, 50.0)], 0.0, 600.0);
        assert_eq!(placed[0].side, Side::Right);
        // The pin at 100 stands left of the first; its right gap is the first
        // pin's left gap, which the first did not claim.
        assert_eq!(placed[1].side, Side::Right);
    }
}
