//! Stacking the blocks of one scene, with the line before it.
//!
//! Vertical space follows the rules of a web page: the space between two
//! blocks is the larger of the bottom margin above and the top margin below,
//! not their sum. The top margin of the first block on the page is dropped,
//! because the pane's padding already gives that space.

use std::rc::Rc;

use gpui_kit::{Font, FontWeight, ShapedLine, SharedString, TextRun, font, px};

use super::layout::{BlockLayout, LayoutContext, Paint, RowKind, TITLE_FONT, token_colour};
use crate::theme::Token;

/// A block of the scene and where it starts.
#[derive(Clone)]
pub struct PlacedBlock {
    pub layout: Rc<BlockLayout>,
    /// The top of the block's rows, from the top of the scene.
    pub y: f32,
}

/// The line between a scene and the one before it: two hairlines around the
/// title of the scene that follows.
#[derive(Clone)]
pub struct DividerLayout {
    /// The whole box, lines and padding included.
    pub height: f32,
    /// The title as drawn: one line, cut with an ellipsis if it is too long.
    pub title: ShapedLine,
    /// The top of the title's line, from the top of the scene.
    pub title_y: f32,
    /// The height of the title's line.
    pub title_height: f32,
    /// The colour the title is set in.
    pub title_color: Paint,
}

/// One scene, laid out at the width of the column.
#[derive(Clone)]
pub struct SceneLayout {
    pub blocks: Vec<PlacedBlock>,
    pub divider: Option<DividerLayout>,
    /// From the top of the scene to the top of the next one, the margin after
    /// its last block included.
    pub height: f32,
    /// The name the scene goes by on the page.
    pub title: String,
    /// The openings at the top of the scene's place, when it has any: then
    /// it has no divider.
    pub openings: Option<super::opening::SharedOpenings>,
}

const ELLIPSIS: &str = "\u{2026}";

fn title_font(ctx: &LayoutContext) -> Font {
    let mut requested = font(TITLE_FONT);
    requested.weight = FontWeight(ctx.look.typography.divider_title_weight);
    requested
}

fn title_colour(ctx: &LayoutContext) -> Paint {
    token_colour(ctx.theme, Token::TextSecondary)
}

fn shape_title(ctx: &LayoutContext, text: &str) -> ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: title_font(ctx),
        color: title_colour(ctx),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    ctx.text.shape_line(
        SharedString::from(text.to_owned()),
        px(ctx.look.typography.divider_title_size),
        if text.is_empty() {
            &[]
        } else {
            std::slice::from_ref(&run)
        },
        None,
    )
}

/// The title on one line no wider than the column: whole if it fits, else cut
/// at a grapheme boundary and ended with an ellipsis.
fn title_line(ctx: &LayoutContext, title: &str) -> ShapedLine {
    let full = shape_title(ctx, title);
    if f32::from(full.width()) <= ctx.column {
        return full;
    }
    let ellipsis = f32::from(shape_title(ctx, ELLIPSIS).width());
    let kept = estel_core::grapheme_starts(title)
        .into_iter()
        .rev()
        .find(|&at| f32::from(full.x_for_index(at)) + ellipsis <= ctx.column)
        .unwrap_or(0);
    shape_title(ctx, &format!("{}{ELLIPSIS}", &title[..kept]))
}

/// The space below a block, given the block after it.
fn margin_below(block: &BlockLayout, next: Option<&BlockLayout>, ctx: &LayoutContext) -> f32 {
    let ends_a_list =
        block.kind == RowKind::ListItem && next.is_none_or(|next| next.kind != RowKind::ListItem);
    if ends_a_list {
        block
            .margin_bottom
            .max(ctx.look.typography.paragraph_gap(ctx.look.style))
    } else {
        block.margin_bottom
    }
}

/// Stacks `blocks`. A scene that is not the first on the page starts with its
/// divider, titled `title`. When another scene follows (`before_divider`),
/// the space after this one is the larger of its last block's bottom margin
/// and the margin above the divider that comes next, so an empty scene still
/// leaves that space.
pub fn layout_scene(
    blocks: Vec<Rc<BlockLayout>>,
    first_on_page: bool,
    before_divider: bool,
    title: &str,
    ctx: &LayoutContext,
) -> SceneLayout {
    let next = before_divider.then_some(ctx.look.typography.divider_margin_above);
    layout_scene_with(blocks, first_on_page, next, title, None, ctx)
}

/// Stacks `blocks` as [`layout_scene`] does, under `openings` when the scene
/// has any (then it has no divider). `next_space` is the space the scene
/// after this one asks for above it (its divider's margin, or its first
/// opening's space), none for the last scene of the page; the space after
/// this scene is the larger of that and its last block's own margin.
pub fn layout_scene_with(
    blocks: Vec<Rc<BlockLayout>>,
    first_on_page: bool,
    next_space: Option<f32>,
    title: &str,
    openings: Option<super::opening::SharedOpenings>,
    ctx: &LayoutContext,
) -> SceneLayout {
    let t = &ctx.look.typography;
    let mut y = 0.0;
    // The margin the next block has to collapse with: the divider's own
    // margin below it, or nothing at the very top of the page.
    let mut above: Option<f32> = None;
    let mut divider = None;
    if let Some(openings) = &openings {
        y = openings.height;
        above = Some(openings.below);
    } else if !first_on_page {
        let height = t.divider_height();
        let content_top = t.divider_line_width + t.divider_padding;
        divider = Some(DividerLayout {
            height,
            title: title_line(ctx, title),
            title_y: content_top,
            title_height: t.divider_content_min,
            title_color: title_colour(ctx),
        });
        y = height;
        above = Some(t.divider_margin_below);
    }

    let mut placed = Vec::with_capacity(blocks.len());
    for (index, block) in blocks.iter().enumerate() {
        if let Some(above) = above {
            y += above.max(block.margin_top);
        }
        placed.push(PlacedBlock {
            layout: block.clone(),
            y,
        });
        y += block.content_height;
        above = Some(margin_below(
            block,
            blocks.get(index + 1).map(|next| &**next),
            ctx,
        ));
    }
    let trailing = above.unwrap_or(0.0);
    let trailing = match next_space {
        Some(space) => trailing.max(space),
        None => trailing,
    };
    SceneLayout {
        blocks: placed,
        divider,
        height: y + trailing,
        title: title.to_owned(),
        openings,
    }
}
