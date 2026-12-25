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

use super::typography::{ParagraphStyle, Typography};
use super::wrap::{Piece, rows_of, text_to_shape};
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
    pub typography: &'a Typography,
    pub style: ParagraphStyle,
    pub theme: &'a Theme,
    /// The width of the text column.
    pub column: f32,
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
    /// The top of the row, from the top of the block.
    pub y: f32,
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

/// How GPUI names a colour it paints.
pub(super) type Paint = Hsla;

/// The colour the theme gives a token, as GPUI paints it.
pub(super) fn token_colour(theme: &Theme, token: Token) -> Paint {
    Hsla::from(theme.color(token).rgba())
}

/// What a text block is set in before its marks change it.
#[derive(Clone, Copy)]
pub(super) struct Face {
    pub(super) family: &'static str,
    pub(super) size: f32,
    pub(super) weight: f32,
    pub(super) bold_weight: f32,
    pub(super) italic: bool,
    pub(super) line_height: f32,
    pub(super) color: Hsla,
}

impl Face {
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

/// Runs for the line `segments` were made for. The run lengths add up to the
/// line's length.
fn runs_for(face: &Face, segments: &[(Range<usize>, MarkFlags)]) -> Vec<TextRun> {
    segments
        .iter()
        .map(|(range, flags)| face.run(range.len(), *flags))
        .collect()
}

/// The bytes of the line that are struck through, counted from the start of
/// the line, in order and apart.
fn struck_in(segments: &[(Range<usize>, MarkFlags)], line_start: usize) -> Vec<Range<usize>> {
    let mut struck: Vec<Range<usize>> = Vec::new();
    for (range, _) in segments
        .iter()
        .filter(|(_, flags)| flags.contains(MarkFlags::STRIKE))
    {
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

/// Shapes each line of `text` once and cuts it into rows.
fn text_rows(
    ctx: &LayoutContext,
    face: &Face,
    text: &str,
    marks: &[Mark],
    column: &Column,
) -> Vec<VisualRow> {
    let mut rows: Vec<VisualRow> = Vec::new();
    for line in logical_lines(text) {
        let source = &text[line.clone()];
        let shaped_source = text_to_shape(source);
        let segments = segments_for(text, &line, marks);
        let shaped = face.shape(ctx.text, &shaped_source, &runs_for(face, &segments));
        let struck = struck_in(&segments, line.start);
        let first_row = rows.is_empty();
        let indent = if first_row { column.first_indent } else { 0.0 };
        for (index, cut) in rows_of(
            &shaped,
            source,
            &struck,
            column.width - indent,
            column.width,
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
            rows.push(VisualRow {
                text: SharedString::from(text[range.clone()].to_owned()),
                pieces: cut
                    .pieces
                    .into_iter()
                    .map(|piece| Piece {
                        range: line.start + piece.range.start..line.start + piece.range.end,
                        ..piece
                    })
                    .collect(),
                range,
                x: column.x + indent,
                y: rows.len() as f32 * face.line_height,
                width: cut.width,
                hang: cut.hang,
                height: face.line_height,
                size: face.size,
                color: face.color,
            });
        }
    }
    rows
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
        content_height: rows.len() as f32 * line_height,
        rows,
        margin_top,
        margin_bottom,
        marker: None,
        rule: false,
    }
}

fn body_face(ctx: &LayoutContext) -> Face {
    let t = ctx.typography;
    Face {
        family: PROSE_FONT,
        size: t.body_size,
        weight: t.body_weight,
        bold_weight: t.bold_weight,
        italic: false,
        line_height: t.body_line_height(),
        color: token_colour(ctx.theme, Token::TextPrimary),
    }
}

/// Lays out one block.
pub fn layout_block(block: &Block, ctx: &LayoutContext) -> BlockLayout {
    let t = ctx.typography;
    let gap = t.paragraph_gap(ctx.style);
    let width = ctx.column;
    match block.kind() {
        BlockKind::Paragraph => {
            let face = body_face(ctx);
            let first_indent = match ctx.style {
                ParagraphStyle::WebSerialBlock => 0.0,
                ParagraphStyle::BookIndent => t.book_indent(),
            };
            let column = Column {
                x: 0.0,
                width,
                first_indent,
            };
            let rows = text_rows(ctx, &face, block.text(), block.marks(), &column);
            finish(RowKind::Paragraph, rows, face.line_height, 0.0, gap)
        }
        BlockKind::Heading(level) => {
            let level = level.clamp(1, 3);
            let face = Face {
                family: PROSE_FONT,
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
            let rows = text_rows(ctx, &face, block.text(), block.marks(), &column);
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
                family: PROSE_FONT,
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
            let rows = text_rows(ctx, &face, block.text(), block.marks(), &column);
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
            let rows = text_rows(ctx, &face, block.text(), block.marks(), &column);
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
            let rows = text_rows(ctx, &face, block.text(), &[], &column);
            finish(RowKind::Raw, rows, face.line_height, 0.0, gap)
        }
    }
}
