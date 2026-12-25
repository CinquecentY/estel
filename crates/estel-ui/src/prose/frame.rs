//! What one frame shows: the rows that touch the pane, where they are, and
//! what is drawn for them.

use std::ops::Range;
use std::rc::Rc;

use gpui_kit::{Hsla, ShapedLine, SharedString};

use super::flow::SceneLayout;
use super::layout::{LayoutContext, RowKind, token_colour};
use crate::theme::Token;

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
    Rect {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        color: Hsla,
    },
}

/// The rows of a frame and what is drawn for them.
#[derive(Clone, Default)]
pub struct FrameRows {
    rows: Vec<RowGeometry>,
    texts: Vec<SharedString>,
    items: Vec<PaintItem>,
}

impl FrameRows {
    pub fn rows(&self) -> &[RowGeometry] {
        &self.rows
    }

    pub fn items(&self) -> &[PaintItem] {
        &self.items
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

/// Collects the scenes of a frame.
pub struct FrameBuilder<'a, 'b> {
    ctx: &'b LayoutContext<'a>,
    column_left: f32,
    viewport_height: f32,
    frame: FrameRows,
}

impl<'a, 'b> FrameBuilder<'a, 'b> {
    pub fn new(ctx: &'b LayoutContext<'a>, pane_width: f32, viewport_height: f32) -> Self {
        Self {
            ctx,
            column_left: ((pane_width - ctx.column) / 2.0).max(0.0),
            viewport_height,
            frame: FrameRows::default(),
        }
    }

    fn shows(&self, y: f32, height: f32) -> bool {
        y + height > 0.0 && y < self.viewport_height
    }

    /// Adds the visible rows of the scene at place `slot`, whose top is `top`
    /// pixels below the top of the pane.
    pub fn add_scene(&mut self, slot: usize, top: f32, scene: &SceneLayout) {
        let t = self.ctx.typography;
        let left = self.column_left;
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
            for (row_index, row) in block.rows.iter().enumerate() {
                let y = block_top + row.y;
                if !self.shows(y, row.height) {
                    continue;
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
            }
        }
    }

    pub fn finish(self) -> FrameRows {
        self.frame
    }
}
