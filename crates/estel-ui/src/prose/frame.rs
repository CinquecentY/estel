//! What one frame shows: the rows that touch the pane, where they are, and
//! what is drawn for them.

use std::ops::Range;
use std::rc::Rc;
use std::time::Instant;

use gpui_kit::{Hsla, ShapedLine, SharedString};

use super::flow::SceneLayout;
use super::geometry::RowPoints;
use super::layout::{LayoutContext, RowKind, VisualRow, token_colour};
use super::motion::{PinKey, PinMotions, Pose};
use super::nav::{Pos, row_of};
use super::notes;
use super::notes::NoteLines;
use super::opening::OpeningsLayout;
use super::pins::{self, Hovered, Side};
use super::place::Selection;
use super::scene_break;
use super::typography::Typography;
use crate::theme::{Token, brightened, tinted};

/// The corner radius of the tint behind a match of Find.
const FOUND_RADIUS: f32 = 2.0;

/// One row of the last frame, in pane coordinates: logical pixels from the
/// pane's top-left corner.
#[derive(Debug, Clone, PartialEq)]
pub struct RowGeometry {
    /// The scene's place on the page.
    pub scene: usize,
    /// The block's index in its scene, or none for a scene divider.
    pub block: Option<usize>,
    pub kind: RowKind,
    /// The bytes of the block's text the row shows. Empty for a divider, a
    /// scene break or an empty line.
    pub range: Range<usize>,
    /// Where the row's text starts.
    pub x: f32,
    /// The top of the row's line box.
    pub y: f32,
    /// How wide the row's text is.
    pub width: f32,
    /// The height of the row's line box.
    pub height: f32,
    /// The colour the row's text is set in.
    pub color: Hsla,
}

/// A line through struck text. `from` and `to` are the ends of the line along
/// the line of text it belongs to, counted from where that text is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Strike {
    pub from: f32,
    pub to: f32,
    pub thickness: f32,
    pub color: Hsla,
}

/// Something the canvas draws, in pane coordinates.
#[derive(Clone)]
pub enum PaintItem {
    Text {
        line: Rc<ShapedLine>,
        x: f32,
        y: f32,
        line_height: f32,
        /// The lines through struck text. The text system draws none of its
        /// own.
        strikes: Vec<Strike>,
    },
    /// A thin line or bar: its short side is drawn in whole device pixels, at
    /// least one.
    Rect {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        color: Hsla,
    },
    /// A stretch of selection behind text: every edge is moved to the
    /// nearest device pixel, so stretches that share an edge meet exactly.
    Fill {
        left: f32,
        top: f32,
        right: f32,
        bottom: f32,
        color: Hsla,
    },
    /// A box with rounded corners behind text: the source of a marker being
    /// edited, a little larger than its text, or a match of Find, with a
    /// ring for the current one.
    Tint {
        left: f32,
        top: f32,
        right: f32,
        bottom: f32,
        radius: f32,
        color: Hsla,
        ring: Option<Hsla>,
    },
    /// A line of an opening, each glyph moved right by `tracking` per glyph
    /// before it.
    Glyphs {
        line: Rc<ShapedLine>,
        x: f32,
        y: f32,
        line_height: f32,
        tracking: f32,
        color: Hsla,
    },
    /// A filled outline, its corners in pane coordinates: a part of the mark.
    Shape {
        corners: Vec<(f32, f32)>,
        color: Hsla,
    },
    /// A collapsed marker. Its edges are put on device pixels where it is
    /// drawn, because only the canvas knows the display scale.
    Pin {
        /// Where the pin's room starts, and the row's line box it stands in.
        left: f32,
        top: f32,
        height: f32,
        /// The text size of the row.
        size: f32,
        side: Side,
        color: Hsla,
    },
    /// A pin that is open or moving: its bar runs up to `bar_height` above its
    /// foot, its head and hairline stand on the top of it, and its note, if it
    /// shows any of it, hangs from the hairline.
    OpenPin {
        left: f32,
        top: f32,
        height: f32,
        size: f32,
        side: Side,
        /// How tall the bar is when it rests at the corner of its lifted row,
        /// and how tall it is now.
        corner: f32,
        bar_height: f32,
        head_at_corner: bool,
        /// The colour of the bar and the head, brighter under the pointer.
        color: Hsla,
        /// The colour of the hairline.
        line: Hsla,
        note: Option<NotePaint>,
    },
}

/// The place the room of the pin next to the one at `x` starts at, on the right
/// of it or on the left, among the pins of a row.
fn neighbour(row: &VisualRow, x: f32, right: bool) -> Option<f32> {
    let others = row
        .pins
        .iter()
        .filter(|pin| pin.collapsed && pin.range.start >= row.range.start)
        .map(|pin| pin.x)
        .filter(|other| if right { *other > x } else { *other < x });
    if right {
        others.min_by(f32::total_cmp)
    } else {
        others.max_by(f32::total_cmp)
    }
}

/// The note of an open pin as it is painted.
#[derive(Clone)]
pub struct NotePaint {
    /// The note's lines, or none when the pin has no room for words and keeps
    /// its hairline only.
    pub lines: Option<Rc<NoteLines>>,
    /// How wide the note's box is, and how long the hairline.
    pub box_width: f32,
    /// How much of the note shows, from 0 to 1.
    pub reveal: f32,
    /// Where the room of the pin next on the row starts, to the right of this
    /// pin, and the one before it, to the left. The note keeps off the heads
    /// those pins are drawn with, which stand on the device pixels.
    pub next_left: Option<f32>,
    pub prev_left: Option<f32>,
}

/// What a marker is showing as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinState {
    /// A pin at rest.
    Collapsed,
    /// A pin with the pointer over it.
    Hover,
    /// A pin open for its note to show.
    Open,
    /// The marker's source, open for editing.
    Editing,
}

impl PinState {
    /// The word the driver and assistive technology are told.
    pub fn word(self) -> &'static str {
        match self {
            Self::Collapsed => "collapsed",
            Self::Hover => "hover",
            Self::Open => "open",
            Self::Editing => "editing",
        }
    }
}

/// A marker of a row of the last frame, in pane coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct PinGeometry {
    pub scene: usize,
    pub block: usize,
    /// The bytes of the block's text the marker takes.
    pub range: Range<usize>,
    /// The marker's place in the registry.
    pub kind: usize,
    pub state: PinState,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Whether the pin's row is lifted for its note, and the side, the number
    /// of lines and the room above the row. Zero lines for a pin with no room.
    pub open: bool,
    pub side: Side,
    pub note_lines: usize,
    pub lift: f32,
    /// How tall the bar is and how much of the note shows at the moment of the
    /// frame, for pins that are open or moving.
    pub bar_height: f32,
    pub reveal: f32,
    /// The note's words while the pin is open.
    pub words: String,
    /// While the pin is open: the top of the drawn bar, and the part of the
    /// note's box that shows (left, top, width, height), in the pane.
    pub bar_top: f32,
    pub note_box: Option<(f32, f32, f32, f32)>,
}

/// The rows of a frame and what is drawn for them.
#[derive(Clone, Default)]
pub struct FrameRows {
    rows: Vec<RowGeometry>,
    pins: Vec<PinGeometry>,
    texts: Vec<SharedString>,
    items: Vec<PaintItem>,
    openings: Vec<OpeningGeometry>,
}

/// An opening of the last frame, in pane coordinates: what a screen reader
/// hears for it and the box it takes.
#[derive(Debug, Clone, PartialEq)]
pub struct OpeningGeometry {
    pub scene: usize,
    pub heading: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl FrameRows {
    pub fn rows(&self) -> &[RowGeometry] {
        &self.rows
    }

    pub fn items(&self) -> &[PaintItem] {
        &self.items
    }

    /// The openings that show, top to bottom.
    pub fn openings(&self) -> &[OpeningGeometry] {
        &self.openings
    }

    /// The markers of the visible rows: where each is and what it shows.
    pub fn pins(&self) -> &[PinGeometry] {
        &self.pins
    }

    /// The text of row `index` as the writer wrote it.
    pub fn text(&self, index: usize) -> &str {
        &self.texts[index]
    }

    /// The text of the visible rows, one row to a line.
    pub fn rows_text(&self) -> String {
        self.texts
            .iter()
            .map(|text| &**text)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// The caret bar at `byte` of `row`, whose line box starts `y` from the top of
/// the pane: its left (from the column's left edge), top, width and height.
/// The one place that says where a caret is drawn; the input method's
/// candidate window is put where this says too.
pub fn caret_rect(
    typography: &Typography,
    row: &VisualRow,
    byte: usize,
    y: f32,
    column: f32,
    scene_break: bool,
) -> (f32, f32, f32, f32) {
    let x = if scene_break {
        scene_break::place_x(row)
    } else {
        RowPoints::new(row).caret_x(byte, column)
    };
    let height = typography.caret_height_em * row.size;
    let (ascent, descent) = row.pieces.first().map_or((0.0, 0.0), |piece| {
        (f32::from(piece.line.ascent), f32::from(piece.line.descent))
    });
    let top = if ascent + descent > 0.0 {
        let baseline = y + (row.height - ascent - descent) / 2.0 + ascent;
        baseline - typography.caret_above_baseline_em * row.size
    } else {
        y + (row.height - height) / 2.0
    };
    (x, top, typography.caret_width, height)
}

/// What the page marks on the text besides the text itself.
#[derive(Clone, Default)]
struct Marks {
    /// The selection, from its start to its end in the order of the page.
    selection: Option<(Pos, Pos)>,
    /// Where the caret bar is drawn, if it is shown.
    caret: Option<Pos>,
    /// The text an input method is composing: the scene's place on the page,
    /// the block and the bytes of its text.
    composing: Option<(usize, usize, Range<usize>)>,
    /// The pin the pointer is over.
    hovered: Option<Hovered>,
    /// The matches of Find: scene place, block, bytes, and whether it is
    /// the current one.
    found: Vec<(usize, usize, Range<usize>, bool)>,
}

/// Collects the scenes of a frame.
pub struct FrameBuilder<'a, 'b> {
    ctx: &'b LayoutContext<'a>,
    column_left: f32,
    viewport_height: f32,
    frame: FrameRows,
    marks: Marks,
    /// The motions of the pins and the moment of the frame.
    motions: Option<(&'b PinMotions, Instant, bool)>,
}

impl<'a, 'b> FrameBuilder<'a, 'b> {
    pub fn new(ctx: &'b LayoutContext<'a>, pane_width: f32, viewport_height: f32) -> Self {
        Self {
            ctx,
            column_left: ((pane_width - ctx.column) / 2.0).max(0.0),
            viewport_height,
            frame: FrameRows::default(),
            marks: Marks::default(),
            motions: None,
        }
    }

    /// Draws the pins that have a motion as it is at `now`.
    pub fn motion(&mut self, motions: &'b PinMotions, now: Instant, expanded: bool) {
        self.motions = Some((motions, now, expanded));
    }

    /// Shows `selection` as a fill behind its text, and `caret` as a bar, in
    /// the scenes added from now on. Either is left out when none.
    pub fn mark(&mut self, selection: Option<Selection<Pos>>, caret: Option<Pos>) {
        let composing = self.marks.composing.take();
        let hovered = self.marks.hovered;
        let found = std::mem::take(&mut self.marks.found);
        self.marks = Marks {
            composing,
            hovered,
            found,
            selection: selection
                .filter(|selection| !selection.is_empty())
                .map(|selection| (selection.start_by(Pos::order), selection.end_by(Pos::order))),
            caret,
        };
    }

    /// Draws the matches of Find behind their text.
    pub fn mark_found(&mut self, found: Vec<(usize, usize, Range<usize>, bool)>) {
        self.marks.found = found;
    }

    /// The tints of the matches of Find on a row: the current one with a
    /// ring, and its fill left to the selection when it is selected.
    fn found_row(&mut self, slot: usize, block: usize, row: &VisualRow, top: f32, bottom: f32) {
        let theme = self.ctx.theme;
        let selected = self.selected_in(slot, block);
        let mut tints = Vec::new();
        for (_, _, range, current) in self
            .marks
            .found
            .iter()
            .filter(|(at_slot, at_block, ..)| (*at_slot, *at_block) == (slot, block))
        {
            let (from, to) = (
                range.start.max(row.range.start),
                range.end.min(row.range.end),
            );
            if from >= to {
                continue;
            }
            let is_selection = selected.as_ref() == Some(range);
            let (color, ring) = match (current, is_selection) {
                // The selection's own fill is under it already.
                (true, true) => (
                    tinted(token_colour(theme, Token::SelectionBg), 0.0),
                    Some(Token::AccentPrimary),
                ),
                (true, false) => (
                    token_colour(theme, Token::SelectionBg),
                    Some(Token::AccentPrimary),
                ),
                (false, _) => (token_colour(theme, Token::AccentSubtle), None),
            };
            for (left, right) in RowPoints::new(row).spans(from, to, self.ctx.column) {
                tints.push(PaintItem::Tint {
                    left: self.column_left + left,
                    top,
                    right: self.column_left + right,
                    bottom,
                    radius: FOUND_RADIUS,
                    color,
                    ring: ring.map(|token| token_colour(theme, token)),
                });
            }
        }
        self.frame.items.extend(tints);
    }

    /// Draws the pin the pointer is over brighter.
    pub fn hover(&mut self, hovered: Option<Hovered>) {
        self.marks.hovered = hovered;
    }

    /// Underlines the text that is being composed: bytes `range` of block
    /// `block` of the scene at place `slot`.
    pub fn mark_composition(&mut self, composing: Option<(usize, usize, Range<usize>)>) {
        self.marks.composing = composing;
    }

    /// One thin line under each stretch of the row that holds composed text:
    /// a tenth of an em below the baseline, never lower than the bottom of the
    /// row's box.
    fn underline_row(&mut self, composed: &Range<usize>, row: &VisualRow, y: f32) {
        let (from, to) = (
            composed.start.max(row.range.start),
            composed.end.min(row.range.end),
        );
        if from >= to {
            return;
        }
        let t = &self.ctx.look.typography;
        let (ascent, descent) = row.pieces.first().map_or((0.0, 0.0), |piece| {
            (f32::from(piece.line.ascent), f32::from(piece.line.descent))
        });
        let baseline = y + (row.height - ascent - descent) / 2.0 + ascent;
        let top = (baseline + t.composition_underline_offset_em * row.size)
            .min(y + row.height - t.composition_underline_width);
        for (left, right) in RowPoints::new(row).spans(from, to, self.ctx.column) {
            self.frame.items.push(PaintItem::Rect {
                x: self.column_left + left,
                y: top,
                width: right - left,
                height: t.composition_underline_width,
                color: token_colour(self.ctx.theme, Token::TextPrimary),
            });
        }
    }

    /// The bytes of block `block` of scene `slot` that the selection covers,
    /// to the end of the block when it goes on.
    fn selected_in(&self, slot: usize, block: usize) -> Option<Range<usize>> {
        let (start, end) = self.marks.selection?;
        let here = (slot, block);
        if here < (start.scene, start.block) || here > (end.scene, end.block) {
            return None;
        }
        let from = if here == (start.scene, start.block) {
            start.byte
        } else {
            0
        };
        let to = if here == (end.scene, end.block) {
            end.byte
        } else {
            usize::MAX
        };
        Some(from..to)
    }

    /// The fills behind the selected text of a row, as stretches from the
    /// row's top to its bottom.
    fn fill_row(
        &mut self,
        selected: &Range<usize>,
        row: &VisualRow,
        top: f32,
        bottom: f32,
        scene_break: bool,
    ) {
        let (from, to) = (
            selected.start.max(row.range.start),
            selected.end.min(row.range.end),
        );
        let color = token_colour(self.ctx.theme, Token::SelectionBg);
        if scene_break {
            // A break has no bytes; it is selected when the selection holds
            // its one place, and then its drawn mark is filled.
            if selected.start < selected.end {
                let (left, right) = scene_break::extent(row);
                self.frame.items.push(PaintItem::Fill {
                    left: self.column_left + left,
                    top,
                    right: self.column_left + right,
                    bottom,
                    color,
                });
            }
            return;
        }
        if from >= to {
            return;
        }
        for (left, right) in RowPoints::new(row).spans(from, to, self.ctx.column) {
            self.frame.items.push(PaintItem::Fill {
                left: self.column_left + left,
                top,
                right: self.column_left + right,
                bottom,
                color,
            });
        }
    }

    /// The caret bar at `byte` of `row`, whose line box starts `y` from the
    /// top of the pane. The bar is `caret_height_em` of the row's text size
    /// tall, from `caret_above_baseline_em` above the baseline of the line;
    /// a line that has no height of its own gets it centred in the box.
    fn caret_bar(&mut self, row: &VisualRow, byte: usize, y: f32, scene_break: bool) {
        let (x, top, width, height) = caret_rect(
            &self.ctx.look.typography,
            row,
            byte,
            y,
            self.ctx.column,
            scene_break,
        );
        self.frame.items.push(PaintItem::Rect {
            x: self.column_left + x,
            y: top,
            width,
            height,
            color: token_colour(self.ctx.theme, Token::TextPrimary),
        });
    }

    /// The openings at the top of a scene whose top is `top`.
    fn add_openings(&mut self, slot: usize, top: f32, openings: &OpeningsLayout) {
        let left = self.column_left;
        for &(x, y, width) in &openings.rules {
            self.frame.items.push(PaintItem::Rect {
                x: left + x,
                y: top + y,
                width,
                height: super::typography::opening::ARC_RULE_WIDTH,
                color: token_colour(self.ctx.theme, Token::BorderStrong),
            });
        }
        for line in &openings.lines {
            self.frame.items.push(PaintItem::Glyphs {
                line: Rc::new(line.line.clone()),
                x: left + line.x,
                y: top + line.y,
                line_height: line.line_height,
                tracking: line.tracking,
                color: line.color,
            });
        }
        if let Some((x, y)) = openings.mark {
            for (outline, token) in crate::mark::shapes(super::typography::opening::STORY_MARK_SIZE)
            {
                self.frame.items.push(PaintItem::Shape {
                    corners: outline
                        .into_iter()
                        .map(|(px, py)| (left + x + px, top + y + py))
                        .collect(),
                    color: token_colour(self.ctx.theme, token),
                });
            }
        }
        // One box per opening for a screen reader: the whole stack, read in
        // page order.
        for heading in &openings.headings {
            self.frame.openings.push(OpeningGeometry {
                scene: slot,
                heading: heading.clone(),
                x: left,
                y: top,
                width: self.ctx.column,
                height: openings.height,
            });
        }
    }

    fn shows(&self, y: f32, height: f32) -> bool {
        y + height > 0.0 && y < self.viewport_height
    }

    /// Adds the visible rows of the scene at place `slot`, whose top is `top`
    /// pixels below the top of the pane.
    pub fn add_scene(&mut self, slot: usize, top: f32, scene: &SceneLayout) {
        let t = &self.ctx.look.typography;
        let left = self.column_left;
        if let Some(openings) = &scene.openings
            && self.shows(top, openings.height)
        {
            self.add_openings(slot, top, openings);
        }
        if let Some(divider) = &scene.divider
            && self.shows(top, divider.height)
        {
            let line = token_colour(self.ctx.theme, Token::BorderSubtle);
            let width = self.ctx.column;
            for y in [top, top + divider.height - t.divider_line_width] {
                self.frame.items.push(PaintItem::Rect {
                    x: left,
                    y,
                    width,
                    height: t.divider_line_width,
                    color: line,
                });
            }
            let y = top + divider.title_y;
            let title_width = f32::from(divider.title.width());
            self.frame.rows.push(RowGeometry {
                scene: slot,
                block: None,
                kind: RowKind::SceneDivider,
                range: 0..0,
                x: left,
                y,
                width: title_width,
                height: divider.title_height,
                color: divider.title_color,
            });
            self.frame.texts.push(divider.title.text.clone());
            self.frame.items.push(PaintItem::Text {
                line: Rc::new(divider.title.clone()),
                x: left,
                y,
                line_height: divider.title_height,
                strikes: Vec::new(),
            });
        }
        for (index, placed) in scene.blocks.iter().enumerate() {
            let block = &placed.layout;
            let block_top = top + placed.y;
            if !self.shows(block_top, block.content_height) {
                continue;
            }
            if block.rule {
                self.frame.items.push(PaintItem::Rect {
                    x: left,
                    y: block_top,
                    width: t.quote_rule_width,
                    height: block.content_height,
                    color: token_colour(self.ctx.theme, Token::BorderStrong),
                });
            }
            let selected = self.selected_in(slot, index);
            let composed = self
                .marks
                .composing
                .as_ref()
                .filter(|(at_slot, at_block, _)| (*at_slot, *at_block) == (slot, index))
                .map(|(_, _, range)| range.clone());
            let caret = self
                .marks
                .caret
                .filter(|at| (at.scene, at.block) == (slot, index));
            let caret_row = caret.map(|at| {
                let ranges: Vec<Range<usize>> =
                    block.rows.iter().map(|row| row.range.clone()).collect();
                row_of(&ranges, at.byte, at.upstream)
            });
            let mut lifted = 0.0;
            let mut ordinal = 0;
            for (row_index, row) in block.rows.iter().enumerate() {
                let y = block_top + row.y;
                lifted += row.lift;
                let first_ordinal = ordinal;
                ordinal += row
                    .pins
                    .iter()
                    .filter(|pin| pin.range.start >= row.range.start)
                    .count();
                if !self.shows(y - row.lift, row.height + row.lift) {
                    continue;
                }
                if let Some(selected) = &selected {
                    // The same expression for the bottom of one row and the
                    // top of the next, so that they meet to the last bit. The
                    // room a row lifts is not selected: the fill is the text's
                    // own line.
                    let top = block_top + row.y;
                    let bottom = block_top + ((row_index + 1) as f32 * row.height + lifted);
                    self.fill_row(
                        selected,
                        row,
                        top,
                        bottom,
                        block.kind == RowKind::SceneBreak,
                    );
                }
                if !self.marks.found.is_empty() {
                    let top = block_top + row.y;
                    self.found_row(slot, index, row, top, top + row.height);
                }
                for pin in row.pins.iter().filter(|pin| !pin.collapsed) {
                    // The source of the marker being edited, on a tint of its
                    // own colour.
                    for (left, right) in RowPoints::new(row).spans(
                        pin.range.start.max(row.range.start),
                        pin.range.end.min(row.range.end),
                        self.ctx.column,
                    ) {
                        self.frame.pins.push(PinGeometry {
                            scene: slot,
                            block: index,
                            range: pin.range.clone(),
                            kind: pin.kind,
                            state: PinState::Editing,
                            x: self.column_left + left,
                            y,
                            width: right - left,
                            height: row.height,
                            open: false,
                            side: Side::Right,
                            note_lines: 0,
                            lift: 0.0,
                            bar_height: 0.0,
                            reveal: 0.0,
                            words: String::new(),
                            bar_top: 0.0,
                            note_box: None,
                        });
                    }
                    let tint = tinted(
                        token_colour(self.ctx.theme, pins::token_of(pin.kind)),
                        pins::TINT_ALPHA,
                    );
                    let (ascent, descent) = row.pieces.first().map_or((0.0, 0.0), |piece| {
                        (f32::from(piece.line.ascent), f32::from(piece.line.descent))
                    });
                    let baseline = y + (row.height - ascent - descent) / 2.0 + ascent;
                    let (from, to) = (
                        pin.range.start.max(row.range.start),
                        pin.range.end.min(row.range.end),
                    );
                    if from < to {
                        for (left, right) in RowPoints::new(row).spans(from, to, self.ctx.column) {
                            self.frame.items.push(PaintItem::Tint {
                                left: self.column_left + left - pins::TINT_PAD_X,
                                top: baseline - ascent - pins::TINT_PAD_Y,
                                right: self.column_left + right + pins::TINT_PAD_X,
                                bottom: baseline + descent + pins::TINT_PAD_Y,
                                radius: pins::TINT_RADIUS,
                                color: tint,
                                ring: None,
                            });
                        }
                    }
                }
                if row_index == 0
                    && let Some(marker) = &block.marker
                {
                    self.frame.items.push(PaintItem::Text {
                        line: marker.line.clone(),
                        x: left + marker.x,
                        y,
                        line_height: row.height,
                        strikes: Vec::new(),
                    });
                }
                self.frame.rows.push(RowGeometry {
                    scene: slot,
                    block: Some(index),
                    kind: block.kind,
                    range: row.range.clone(),
                    x: left + row.x,
                    y,
                    width: row.width,
                    height: row.height,
                    color: row.color,
                });
                self.frame.texts.push(row.text.clone());
                for piece in &row.pieces {
                    self.frame.items.push(PaintItem::Text {
                        line: piece.line.clone(),
                        x: left + row.x + piece.x - piece.shift,
                        y,
                        line_height: row.height,
                        strikes: piece
                            .strikes
                            .iter()
                            .map(|strike| Strike {
                                from: strike.start,
                                to: strike.end,
                                thickness: t.strike_width,
                                color: row.color,
                            })
                            .collect(),
                    });
                }
                for (nth, pin) in row
                    .pins
                    .iter()
                    .filter(|pin| pin.range.start >= row.range.start)
                    .enumerate()
                {
                    let at = first_ordinal + nth;
                    if !pin.collapsed {
                        continue;
                    }
                    let base = token_colour(self.ctx.theme, pins::token_of(pin.kind));
                    let over = self.marks.hovered
                        == Some(Hovered {
                            scene: slot,
                            block: index,
                            start: pin.range.start,
                        });
                    let corner = pins::corner_height(row.height, row.size, row.full_lift);
                    let moving = self.motions.and_then(|(motions, now, _)| {
                        let key = PinKey {
                            scene: slot,
                            block: index,
                            ordinal: at,
                            who: PinKey::who(pin.kind, &pin.range),
                        };
                        motions
                            .get(&key)
                            .map(|motion| (motion.pose(now), motion.corner))
                    });
                    // A pin with a motion is as the motion has it; one with
                    // none is in the state the key chose, which is open at
                    // rest while the pins are open.
                    let expanded = self.motions.is_none_or(|(_, _, expanded)| expanded);
                    let shown = match (moving, &pin.note) {
                        (Some(moving), _) => Some(moving),
                        (None, Some(_)) if expanded => Some((Pose::open(corner), corner)),
                        (None, _) => None,
                    };
                    let color = if over {
                        brightened(base, pins::HOVER_BRIGHTNESS)
                    } else {
                        base
                    };
                    self.frame.pins.push(PinGeometry {
                        scene: slot,
                        block: index,
                        range: pin.range.clone(),
                        kind: pin.kind,
                        state: if over {
                            PinState::Hover
                        } else if shown.is_some() {
                            PinState::Open
                        } else {
                            PinState::Collapsed
                        },
                        x: left + pin.x,
                        y,
                        width: pins::FOOTPRINT,
                        height: row.height,
                        open: shown.is_some(),
                        side: pin.side,
                        note_lines: pin
                            .note
                            .as_ref()
                            .map_or(0, |note| note.lines.as_ref().map_or(0, |l| l.lines.len())),
                        lift: row.lift,
                        bar_height: shown.map_or(0.0, |(pose, _)| pose.bar),
                        reveal: shown.map_or(0.0, |(pose, _)| pose.reveal),
                        words: pin
                            .note
                            .as_ref()
                            .filter(|_| shown.is_some())
                            .map_or_else(String::new, |note| note.words.clone()),
                        bar_top: shown.map_or(0.0, |(pose, _)| {
                            y + row.height - pins::foot_rise(row.height, row.size) - pose.bar
                        }),
                        note_box: shown.and_then(|(pose, _)| {
                            let note = pin.note.as_ref()?;
                            let shown_width = note.box_width * pose.reveal;
                            let top =
                                y + row.height - pins::foot_rise(row.height, row.size) - pose.bar;
                            let lines = note.lines.as_ref().map_or(0, |l| l.lines.len());
                            let height = notes::FIRST_LINE_DROP + notes::NOTE_LINE * lines as f32;
                            let bar_left = left + pin.x + pins::BAR_LEFT;
                            let at = match pin.side {
                                Side::Right => bar_left,
                                Side::Left => bar_left + pins::BAR_WIDTH - shown_width,
                            };
                            Some((at, top, shown_width, height))
                        }),
                    });
                    match shown {
                        None => self.frame.items.push(PaintItem::Pin {
                            left: left + pin.x,
                            top: y,
                            height: row.height,
                            size: row.size,
                            side: pin.side,
                            color,
                        }),
                        Some((pose, corner)) => {
                            let note =
                                pin.note.as_ref().filter(|_| pose.reveal > 0.0).map(|note| {
                                    NotePaint {
                                        lines: note.lines.clone(),
                                        box_width: note.box_width,
                                        reveal: pose.reveal,
                                        next_left: neighbour(row, pin.x, true).map(|x| left + x),
                                        prev_left: neighbour(row, pin.x, false).map(|x| left + x),
                                    }
                                });
                            self.frame.items.push(PaintItem::OpenPin {
                                left: left + pin.x,
                                top: y,
                                height: row.height,
                                size: row.size,
                                side: pin.side,
                                corner,
                                bar_height: pose.bar,
                                head_at_corner: pose.head_at_corner,
                                color,
                                line: base,
                                note,
                            });
                        }
                    }
                }
                if let Some(composed) = &composed {
                    self.underline_row(composed, row, y);
                }
                if let (Some(at), Some(shown)) = (caret, caret_row)
                    && shown == row_index
                {
                    self.caret_bar(row, at.byte, y, block.kind == RowKind::SceneBreak);
                }
            }
        }
    }

    pub fn finish(self) -> FrameRows {
        self.frame
    }
}
