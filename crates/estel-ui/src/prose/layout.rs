//! One block of a scene as rows of shaped text.
//!
//! A block is laid out from its own content, the width of the column, the
//! paragraph style and the theme, and from nothing else, so a laid-out block
//! can be kept and reused as long as those stay the same.

use std::ops::Range;
use std::rc::Rc;

use estel_core::{Block, BlockKind, Mark, MarkFlags};
use gpui_kit::{
    Font, FontStyle, FontWeight, Hsla, ShapedLine, SharedString, StrikethroughStyle, TextRun,
    WindowTextSystem, font, px,
};

use super::notes::{self, Fit, NoteBox, Notes, Slot};
use super::pins::{Side, blanked, make_room, token_of};
use super::typography::ParagraphStyle;
use super::wrap::{Piece, rows_of_atoms, text_to_shape};
use crate::theme::{Theme, Token};

/// The family body text is set in.
pub const PROSE_FONT: &str = "Merriweather";
/// The family raw blocks are set in.
pub const MONO_FONT: &str = "JetBrains Mono";
/// The family of the line between scenes.
pub const TITLE_FONT: &str = "Inter";

/// What the writer sees a row as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Paragraph,
    Heading(u8),
    Quote,
    ListItem,
    /// The `---` line inside one scene: the core's `SceneDivider` block,
    /// drawn as a mark in the column.
    SceneBreak,
    Raw,
    /// The line this page draws between two scenes, with the title of the
    /// scene that follows. It is not the core's `SceneDivider` block, whose
    /// name is older: that block lies inside a scene and is a
    /// [`RowKind::SceneBreak`] here.
    SceneDivider,
}

/// Everything a block's layout depends on besides the block.
#[derive(Clone, Copy)]
pub struct LayoutContext<'a> {
    pub text: &'a WindowTextSystem,
    /// The table, the family and the paragraph style the prose is set in.
    pub look: &'a super::look::ProseLook,
    pub theme: &'a Theme,
    /// The width of the text column.
    pub column: f32,
    /// What the notes of marker pins need: where their shaped lines are kept,
    /// and whether the rows are lifted for them.
    pub notes: Notes<'a>,
}

/// One row of a block, as drawn.
#[derive(Clone)]
pub struct VisualRow {
    /// The bytes of the block's text this row shows. A forced break's `\n`
    /// belongs to no row.
    pub range: Range<usize>,
    /// What is drawn for the row, left to right: one piece of shaped text,
    /// or more where the row is cut from a line that mixes directions.
    /// Characters the shaper cannot take as they are (a tab, a line
    /// separator) are spaces in it. The pieces' ranges are in the block's
    /// text.
    pub pieces: Vec<Piece>,
    /// The row's text as the writer wrote it: the bytes of `range`. This is
    /// what the editor reports; `line` is only for drawing.
    pub text: SharedString,
    /// Where the row's text starts, from the left edge of the column.
    pub x: f32,
    /// The top of the row's line of text, from the top of the block. The room
    /// above it that [`lift`](Self::lift) gives the row belongs to the row.
    pub y: f32,
    /// How much room the row has above its line of text for the notes of its
    /// pins: nothing unless the rows are lifted and the row holds a pin.
    pub lift: f32,
    /// The room the row's notes need above its text when it is fully lifted.
    /// `lift` is as much of it as the row has now, while the lift slides.
    pub full_lift: f32,
    /// How wide the row's text is, without the spaces at its end: from `x` to
    /// the right edge of the last piece.
    pub width: f32,
    /// How wide the spaces at the end of the row are, which take room after
    /// text that runs left to right.
    pub hang: f32,
    /// The height of the row: the block's line height.
    pub height: f32,
    /// The size of the text of the row's block, which the caret's height and
    /// its place on the line are measured in.
    pub size: f32,
    /// The colour the row's text is set in.
    pub color: Hsla,
    /// The markers of the block that this row shows, or part of.
    pub pins: Vec<PinPlace>,
}

/// A marker of a block as one of its rows shows it.
#[derive(Debug, Clone)]
pub struct PinPlace {
    /// The bytes of the block's text the whole marker takes.
    pub range: Range<usize>,
    /// The marker's place in the registry.
    pub kind: usize,
    /// Whether the marker is a pin. When it is not, it is being edited and the
    /// row shows its source, tinted.
    pub collapsed: bool,
    /// Where the pin's room starts, from the left edge of the column. Only a
    /// collapsed pin has one.
    pub x: f32,
    /// The side the note of a collapsed pin would take, which is the side the
    /// pin's nib swells to.
    pub side: Side,
    /// The note, while the rows are lifted, for a collapsed pin.
    pub note: Option<NoteBox>,
}

/// The bullet or the number of a list item.
#[derive(Clone)]
pub struct Marker {
    pub line: Rc<ShapedLine>,
    /// The left edge of the marker, from the left edge of the column. It
    /// ends a fixed gap before the text and runs out to the left when it is
    /// wider than the room, so it can be negative.
    pub x: f32,
}

/// A block's rows and the space around them.
#[derive(Clone)]
pub struct BlockLayout {
    pub kind: RowKind,
    pub rows: Vec<VisualRow>,
    /// The rows' height together.
    pub content_height: f32,
    pub margin_top: f32,
    pub margin_bottom: f32,
    pub marker: Option<Marker>,
    /// Whether a rule runs along the left edge over all the rows.
    pub rule: bool,
}

impl BlockLayout {
    /// The layout with each row's lift taken to `scale` of what it is, from
    /// 0 to 1, and the rows below moved to follow it. Only the places move:
    /// nothing is wrapped or shaped again.
    pub(super) fn slid(&self, scale: f32) -> BlockLayout {
        let mut slid = self.clone();
        let mut lifted = 0.0;
        for (index, row) in slid.rows.iter_mut().enumerate() {
            row.lift = row.full_lift * scale;
            lifted += row.lift;
            row.y = index as f32 * row.height + lifted;
        }
        slid.content_height = slid
            .rows
            .iter()
            .map(|row| row.height + row.lift)
            .sum::<f32>();
        slid
    }
}

/// How GPUI names a colour it paints.
pub(super) type Paint = Hsla;

/// The colour the theme gives a token, as GPUI paints it.
pub(super) fn token_colour(theme: &Theme, token: Token) -> Paint {
    Hsla::from(theme.color(token).rgba())
}

/// What a text block is set in before its marks change it.
#[derive(Clone, Copy)]
pub(super) struct Face<'a> {
    pub(super) family: &'a str,
    pub(super) size: f32,
    pub(super) weight: f32,
    pub(super) bold_weight: f32,
    pub(super) italic: bool,
    pub(super) line_height: f32,
    pub(super) color: Hsla,
}

impl Face<'_> {
    pub(super) fn font(&self, flags: MarkFlags) -> Font {
        let mut requested = font(self.family);
        requested.weight = FontWeight(if flags.contains(MarkFlags::BOLD) {
            self.weight.max(self.bold_weight)
        } else {
            self.weight
        });
        if self.italic || flags.contains(MarkFlags::ITALIC) {
            requested.style = FontStyle::Italic;
        }
        requested
    }

    pub(super) fn run(&self, len: usize, flags: MarkFlags) -> TextRun {
        TextRun {
            len,
            font: self.font(flags),
            color: self.color,
            background_color: None,
            underline: None,
            // The page draws the line through struck text itself, from where
            // the glyphs are. A strikethrough as thick as nothing is drawn by
            // no one. Where the text system splits runs by style it still sets
            // the struck run apart, as it always did, so that glyphs are
            // placed exactly as before; a text system that splits them by font
            // alone places them the same either way. Nothing reads how many
            // runs a line has.
            strikethrough: flags
                .contains(MarkFlags::STRIKE)
                .then(StrikethroughStyle::default),
        }
    }

    /// A run for the source of a marker that is being edited: the monospace
    /// family in the marker's colour, never bold, italic or struck.
    pub(super) fn marker_run(&self, len: usize, color: Hsla, weight: f32) -> TextRun {
        let mut requested = font(MONO_FONT);
        requested.weight = FontWeight(weight);
        TextRun {
            len,
            font: requested,
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        }
    }

    pub(super) fn shape(
        &self,
        system: &WindowTextSystem,
        text: &str,
        runs: &[TextRun],
    ) -> ShapedLine {
        system.shape_line(
            SharedString::from(text.to_owned()),
            px(self.size),
            runs,
            None,
        )
    }
}

/// What `text[range]`, a line, is made of: the stretches of it that the marks
/// touching it set apart, with the marks that hold for each. They follow each
/// other without a gap. A mark whose range is not on character boundaries is
/// snapped to them rather than trusted.
fn segments_for(
    text: &str,
    range: &Range<usize>,
    marks: &[Mark],
) -> Vec<(Range<usize>, MarkFlags)> {
    if range.is_empty() {
        return Vec::new();
    }
    let snap = |at: usize| text.floor_char_boundary(at.min(text.len()));
    let mut segments: Vec<(Range<usize>, MarkFlags)> = Vec::new();
    let mut at = range.start;
    let mut push = |from: usize, to: usize, flags: MarkFlags| {
        if to > from {
            segments.push((from..to, flags));
        }
    };
    for mark in marks {
        let (start, end) = (snap(mark.range.start), snap(mark.range.end));
        let (start, end) = (start.max(range.start).max(at), end.min(range.end));
        if end <= start {
            continue;
        }
        push(at, start, MarkFlags::NONE);
        push(start, end, mark.flags);
        at = end;
    }
    push(at, range.end, MarkFlags::NONE);
    segments
}

/// How a stretch of a line is set: with the marks that hold for it, or as the
/// source of the marker that is being edited, in that marker's colour.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Marked(MarkFlags),
    Marker(Hsla),
}

/// `segments` with the stretch of the marker being edited, if it is in the
/// line, set apart: marks do not apply to its bytes.
fn looks_for(
    segments: &[(Range<usize>, MarkFlags)],
    editing: Option<(&Range<usize>, Hsla)>,
) -> Vec<(Range<usize>, Look)> {
    let mut looks: Vec<(Range<usize>, Look)> = Vec::new();
    for (range, flags) in segments {
        match editing {
            Some((marker, color)) if marker.start < range.end && range.start < marker.end => {
                let (inside_start, inside_end) =
                    (range.start.max(marker.start), range.end.min(marker.end));
                if range.start < inside_start {
                    looks.push((range.start..inside_start, Look::Marked(*flags)));
                }
                looks.push((inside_start..inside_end, Look::Marker(color)));
                if inside_end < range.end {
                    looks.push((inside_end..range.end, Look::Marked(*flags)));
                }
            }
            _ => looks.push((range.clone(), Look::Marked(*flags))),
        }
    }
    looks
}

/// Runs for the line `looks` were made for. The run lengths add up to the
/// line's length.
fn runs_for(face: &Face, looks: &[(Range<usize>, Look)], raw_weight: f32) -> Vec<TextRun> {
    looks
        .iter()
        .map(|(range, look)| match look {
            Look::Marked(flags) => face.run(range.len(), *flags),
            Look::Marker(color) => face.marker_run(range.len(), *color, raw_weight),
        })
        .collect()
}

/// The bytes of the line that are struck through, counted from the start of
/// the line, in order and apart.
fn struck_in(looks: &[(Range<usize>, Look)], line_start: usize) -> Vec<Range<usize>> {
    let mut struck: Vec<Range<usize>> = Vec::new();
    for (range, _) in looks.iter().filter(
        |(_, look)| matches!(look, Look::Marked(flags) if flags.contains(MarkFlags::STRIKE)),
    ) {
        let range = range.start - line_start..range.end - line_start;
        match struck.last_mut() {
            Some(last) if last.end == range.start => last.end = range.end,
            _ => struck.push(range),
        }
    }
    struck
}

/// The lines of `text` between its `\n`s, with where each one starts.
fn logical_lines(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut start = 0;
    let mut done = false;
    std::iter::from_fn(move || {
        if done {
            return None;
        }
        match text[start..].find('\n') {
            Some(offset) => {
                let line = start..start + offset;
                start += offset + 1;
                Some(line)
            }
            None => {
                done = true;
                Some(start..text.len())
            }
        }
    })
}

/// Where and how wide the rows of one block are.
struct Column {
    /// Where the text of every row starts.
    x: f32,
    /// How wide a row of text may be.
    width: f32,
    /// How far the first row of the block is pushed in.
    first_indent: f32,
}

/// A marker of a block as the layout sets it.
#[derive(Clone)]
struct Shown {
    range: Range<usize>,
    kind: usize,
    /// The note's bytes, as the writer typed them.
    note: Range<usize>,
    /// A pin, or (when it is the one being edited) its source.
    collapsed: bool,
    color: Hsla,
}

/// The markers of `block` as they are set when `editing` is the start of the
/// one being edited: an escaped marker is plain text and none are in a block
/// that holds none.
fn markers_shown(block: &Block, theme: &Theme, editing: Option<usize>) -> Vec<Shown> {
    block
        .markers()
        .into_iter()
        .filter(|marker| !marker.escaped)
        .map(|marker| Shown {
            collapsed: editing != Some(marker.found.range.start),
            color: token_colour(theme, token_of(marker.found.kind)),
            kind: marker.found.kind,
            note: marker.found.note,
            range: marker.found.range,
        })
        .collect()
}

/// Shapes each line of `text` once and cuts it into rows. A collapsed marker
/// is shaped as spaces and then given the room of a pin; it is never cut.
fn text_rows(
    ctx: &LayoutContext,
    face: &Face,
    text: &str,
    marks: &[Mark],
    column: &Column,
    markers: &[Shown],
) -> Vec<VisualRow> {
    let mut rows: Vec<VisualRow> = Vec::new();
    for line in logical_lines(text) {
        let source = &text[line.clone()];
        let here: Vec<&Shown> = markers
            .iter()
            .filter(|marker| marker.range.start >= line.start && marker.range.end <= line.end)
            .collect();
        let local = |marker: &Shown| marker.range.start - line.start..marker.range.end - line.start;
        let collapsed: Vec<Range<usize>> = here
            .iter()
            .filter(|marker| marker.collapsed)
            .map(|marker| local(marker))
            .collect();
        let open = here.iter().find(|marker| !marker.collapsed);
        let shaped_source = text_to_shape(source);
        let spaced = blanked(&shaped_source, &collapsed);
        let segments = segments_for(text, &line, marks);
        let looks = looks_for(&segments, open.map(|marker| (&marker.range, marker.color)));
        let shaped = make_room(
            &face.shape(
                ctx.text,
                &spaced,
                &runs_for(face, &looks, ctx.look.typography.raw_weight),
            ),
            &collapsed,
        );
        let struck = struck_in(&looks, line.start);
        let first_row = rows.is_empty();
        let indent = if first_row { column.first_indent } else { 0.0 };
        for (index, cut) in rows_of_atoms(
            &shaped,
            source,
            &struck,
            column.width - indent,
            column.width,
            &collapsed,
        )
        .into_iter()
        .enumerate()
        {
            let indent = if first_row && index == 0 {
                column.first_indent
            } else {
                0.0
            };
            let range = line.start + cut.range.start..line.start + cut.range.end;
            let pieces: Vec<Piece> = cut
                .pieces
                .into_iter()
                .map(|piece| Piece {
                    range: line.start + piece.range.start..line.start + piece.range.end,
                    ..piece
                })
                .collect();
            let x = column.x + indent;
            let in_row: Vec<&&Shown> = here
                .iter()
                .filter(|marker| {
                    marker.range.start < range.end.max(range.start + 1)
                        && range.start < marker.range.end
                })
                .collect();
            let mut pins: Vec<PinPlace> = in_row
                .iter()
                .map(|marker| PinPlace {
                    range: marker.range.clone(),
                    kind: marker.kind,
                    collapsed: marker.collapsed,
                    x: if marker.collapsed {
                        x + pin_left(&pieces, marker.range.start)
                    } else {
                        0.0
                    },
                    side: Side::Right,
                    note: None,
                })
                .collect();
            let lift = place_notes(
                ctx,
                text,
                &in_row,
                &mut pins,
                column.x,
                column.x + column.width,
            );
            rows.push(VisualRow {
                text: SharedString::from(text[range.clone()].to_owned()),
                pieces,
                range,
                x,
                y: 0.0,
                lift,
                full_lift: lift,
                width: cut.width,
                hang: cut.hang,
                height: face.line_height,
                size: face.size,
                color: face.color,
                pins,
            });
        }
    }
    // A row's lift is room above its text, so the text of the row after it
    // starts below it: each row is at its own place in the block's lines, and
    // the lifts of the rows up to it.
    let mut lifted = 0.0;
    for (index, row) in rows.iter_mut().enumerate() {
        lifted += row.lift;
        row.y = index as f32 * face.line_height + lifted;
    }
    rows
}

/// Gives each collapsed pin of a row the side its note takes and, while the
/// rows are lifted, its note. Returns how much room the row needs above its
/// text for the notes.
fn place_notes(
    ctx: &LayoutContext,
    text: &str,
    shown: &[&&Shown],
    pins: &mut [PinPlace],
    left: f32,
    right: f32,
) -> f32 {
    let collapsed: Vec<usize> = (0..pins.len()).filter(|&at| pins[at].collapsed).collect();
    if collapsed.is_empty() {
        return 0.0;
    }
    let words: Vec<String> = collapsed
        .iter()
        .map(|&at| notes::note_words(pins[at].kind, &text[shown[at].note.clone()]))
        .collect();
    ctx.notes.with(|cache| {
        let slots: Vec<Slot> = collapsed
            .iter()
            .zip(&words)
            .map(|(&at, words)| Slot {
                x: pins[at].x,
                measure: cache.measure(ctx.text, words, shown[at].color),
            })
            .collect();
        let placed = notes::place(&slots, left, right);
        let mut most = 0;
        for ((&at, words), placed) in collapsed.iter().zip(&words).zip(&placed) {
            pins[at].side = placed.side;
            if !ctx.notes.lifted {
                continue;
            }
            let color = shown[at].color;
            let (lines, box_width) = match placed.fit {
                Fit::OneLine => {
                    let lines = cache.lines(ctx.text, words, None, color);
                    let width = lines.box_width();
                    (Some(lines), width)
                }
                Fit::Wrapped(to) => {
                    let lines = cache.lines(ctx.text, words, Some(to), color);
                    let width = lines.box_width();
                    (Some(lines), width)
                }
                Fit::Bare(length) => (None, length),
            };
            most = most.max(lines.as_ref().map_or(1, |lines| lines.lines.len()));
            pins[at].note = Some(NoteBox {
                lines,
                box_width,
                words: words.clone(),
            });
        }
        notes::lift_of(most)
    })
}

/// Where the room of the pin that starts at `byte` begins, from the row's
/// origin: where the glyph of its first byte is drawn.
fn pin_left(pieces: &[Piece], byte: usize) -> f32 {
    pieces
        .iter()
        .find(|piece| piece.range.start <= byte && byte < piece.range.end)
        .and_then(|piece| {
            let index = byte - piece.range.start;
            piece
                .line
                .runs
                .iter()
                .flat_map(|run| run.glyphs.iter())
                .find(|glyph| glyph.index == index)
                .map(|glyph| piece.x - piece.shift + f32::from(glyph.position.x))
        })
        .unwrap_or(0.0)
}

pub(super) fn finish(
    kind: RowKind,
    rows: Vec<VisualRow>,
    line_height: f32,
    margin_top: f32,
    margin_bottom: f32,
) -> BlockLayout {
    BlockLayout {
        kind,
        content_height: rows.len() as f32 * line_height
            + rows.iter().map(|row| row.lift).sum::<f32>(),
        rows,
        margin_top,
        margin_bottom,
        marker: None,
        rule: false,
    }
}

fn body_face<'a>(ctx: &LayoutContext<'a>) -> Face<'a> {
    let t = &ctx.look.typography;
    Face {
        family: ctx.look.family.as_ref(),
        size: t.body_size,
        weight: t.body_weight,
        bold_weight: t.bold_weight,
        italic: false,
        line_height: t.body_line_height(),
        color: token_colour(ctx.theme, Token::TextPrimary),
    }
}

/// Lays out one block, every marker in it a pin.
pub fn layout_block(block: &Block, ctx: &LayoutContext) -> BlockLayout {
    layout_block_with(block, ctx, None)
}

/// Lays out one block with the marker that starts at byte `editing` shown as
/// its source, tinted, and every other marker a pin.
pub fn layout_block_with(
    block: &Block,
    ctx: &LayoutContext,
    editing: Option<usize>,
) -> BlockLayout {
    let markers = markers_shown(block, ctx.theme, editing);
    let t = &ctx.look.typography;
    let gap = t.paragraph_gap(ctx.look.style);
    let width = ctx.column;
    match block.kind() {
        BlockKind::Paragraph => {
            let face = body_face(ctx);
            let first_indent = match ctx.look.style {
                ParagraphStyle::WebSerialBlock => 0.0,
                ParagraphStyle::BookIndent => t.book_indent(),
            };
            let column = Column {
                x: 0.0,
                width,
                first_indent,
            };
            let rows = text_rows(ctx, &face, block.text(), block.marks(), &column, &markers);
            finish(RowKind::Paragraph, rows, face.line_height, 0.0, gap)
        }
        BlockKind::Heading(level) => {
            let level = level.clamp(1, 3);
            let face = Face {
                family: ctx.look.family.as_ref(),
                size: t.heading_size(level),
                weight: t.heading_weight,
                bold_weight: t.bold_weight,
                italic: false,
                line_height: t.heading_line_height(level),
                color: token_colour(ctx.theme, Token::TextPrimary),
            };
            let column = Column {
                x: 0.0,
                width,
                first_indent: 0.0,
            };
            let rows = text_rows(ctx, &face, block.text(), block.marks(), &column, &markers);
            finish(
                RowKind::Heading(level),
                rows,
                face.line_height,
                t.heading_above(level),
                t.heading_below(level),
            )
        }
        BlockKind::Blockquote => {
            let face = Face {
                family: ctx.look.family.as_ref(),
                size: t.quote_size,
                weight: t.body_weight,
                bold_weight: t.bold_weight,
                italic: true,
                line_height: t.quote_line_height(),
                color: token_colour(ctx.theme, Token::TextPrimary),
            };
            let x = t.quote_text_x();
            let column = Column {
                x,
                width: width - x,
                first_indent: 0.0,
            };
            let rows = text_rows(ctx, &face, block.text(), block.marks(), &column, &markers);
            let mut layout = finish(RowKind::Quote, rows, face.line_height, 0.0, gap);
            layout.rule = true;
            layout
        }
        BlockKind::ListItem {
            ordered,
            index,
            depth,
        } => {
            let face = body_face(ctx);
            let x = t.list_text_x(depth.min(2));
            let column = Column {
                x,
                width: width - x,
                first_indent: 0.0,
            };
            let rows = text_rows(ctx, &face, block.text(), block.marks(), &column, &markers);
            let label = if ordered {
                format!("{index}.")
            } else {
                "\u{2022}".to_owned()
            };
            let run = face.run(label.len(), MarkFlags::NONE);
            let line = face.shape(ctx.text, &label, std::slice::from_ref(&run));
            let end = x - t.list_marker_gap();
            let marker = Marker {
                x: end - f32::from(line.width()),
                line: Rc::new(line),
            };
            let mut layout = finish(
                RowKind::ListItem,
                rows,
                face.line_height,
                0.0,
                t.list_item_gap(),
            );
            layout.marker = Some(marker);
            layout
        }
        BlockKind::SceneDivider => super::scene_break::layout(ctx, &body_face(ctx), gap),
        BlockKind::RawPassthrough => {
            let face = Face {
                family: MONO_FONT,
                size: t.raw_size,
                weight: t.raw_weight,
                bold_weight: t.bold_weight,
                italic: false,
                line_height: t.raw_line_height(),
                color: token_colour(ctx.theme, Token::TextPrimary),
            };
            let column = Column {
                x: 0.0,
                width,
                first_indent: 0.0,
            };
            // The source is shown as it is: no marks apply to it.
            let rows = text_rows(ctx, &face, block.text(), &[], &column, &[]);
            finish(RowKind::Raw, rows, face.line_height, 0.0, gap)
        }
    }
}
