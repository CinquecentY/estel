//! The mark between two parts of one scene (a `---` line in the file).
//!
//! How it looks is provisional, pending the owner's choice. Everything that
//! decides the look is in this file, so changing it touches nothing else:
//! three asterisks, centred in the column, in the body font, muted, one body
//! line high, with the paragraph gap below.

use std::rc::Rc;

use gpui_kit::WindowTextSystem;

use super::layout::{BlockLayout, Face, LayoutContext, RowKind, VisualRow, finish, token_colour};
use super::wrap::Piece;
use crate::theme::Token;

/// What is drawn.
pub(super) const MARK: &str = "* * *";

/// Where the caret of the break's one place is drawn: the left edge of the
/// mark, from the left edge of the column.
pub(super) fn place_x(row: &VisualRow) -> f32 {
    row.x
}

/// The stretch of the row the drawn mark covers, from the left edge of the
/// column: what a selection over the break is filled behind.
pub(super) fn extent(row: &VisualRow) -> (f32, f32) {
    (row.x, row.x + row.width)
}

pub(super) fn layout(ctx: &LayoutContext, body: &Face, gap: f32) -> BlockLayout {
    let face = Face {
        color: token_colour(ctx.theme, Token::TextMuted),
        ..*body
    };
    let line = shape(ctx.text, &face);
    let width = f32::from(line.width());
    let row = VisualRow {
        range: 0..0,
        text: MARK.into(),
        x: ((ctx.column - width) / 2.0).max(0.0),
        y: 0.0,
        lift: 0.0,
        full_lift: 0.0,
        width,
        hang: 0.0,
        height: face.line_height,
        size: face.size,
        color: face.color,
        pins: Vec::new(),
        pieces: vec![Piece {
            range: 0..0,
            x: 0.0,
            shift: 0.0,
            width: f32::from(line.width()),
            strikes: Vec::new(),
            line: Rc::new(line),
        }],
    };
    finish(RowKind::SceneBreak, vec![row], face.line_height, 0.0, gap)
}

fn shape(system: &WindowTextSystem, face: &Face) -> gpui_kit::ShapedLine {
    let run = face.run(MARK.len(), estel_core::MarkFlags::NONE);
    face.shape(system, MARK, std::slice::from_ref(&run))
}
