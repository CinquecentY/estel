//! The openings of a page: the story's title with the mark, an arc's label on
//! its hairline with the title below, a chapter's label with its title. They
//! stand at the top of their scene's place on the page and are only drawn:
//! no caret, selection, copy or file ever holds them.
//!
//! Space follows the rules of a web page: between two openings, and between
//! an opening and what is above it, the larger of the two spaces counts, not
//! their sum. At the top of the page the story's and an arc's space above is
//! added to the page's padding; a chapter's is the padding.

use std::rc::Rc;

use estel_workspace::outline::{Opening, OpeningKind};
use gpui_kit::{Font, FontWeight, Hsla, ShapedLine, SharedString, TextRun, font, px};

use super::layout::{LayoutContext, TITLE_FONT, token_colour};
use crate::theme::Token;

/// The family of the openings' titles.
pub const DISPLAY_FONT: &str = "Fraunces 72pt";

/// The label of an arc or a chapter: Inter 11 px, 600, tracked 0.14em.
pub const LABEL_SIZE: f32 = 11.0;
pub const LABEL_WEIGHT: f32 = 600.0;
/// The weight of every opening's title.
pub const TITLE_WEIGHT: f32 = 400.0;
/// How close the search for a balanced width gets, in pixels.
const BALANCE_STEP: f32 = 0.25;
pub const LABEL_TRACKING_EM: f32 = 0.14;

/// The story opening: the title in Fraunces 64/1.1 tracked -0.015em, the
/// 40 px mark 18 px below it, 72 px of space above and below.
pub const STORY_TITLE_SIZE: f32 = 64.0;
pub const STORY_TITLE_LINE: f32 = 1.1;
pub const STORY_TITLE_TRACKING_EM: f32 = -0.015;
pub const STORY_MARK_SIZE: f32 = 40.0;
pub const STORY_MARK_GAP: f32 = 18.0;
pub const STORY_SPACE_ABOVE: f32 = 72.0;
pub const STORY_SPACE_BELOW: f32 = 72.0;

/// The arc opening: the label in a 16 px row on a 1 px hairline that stays
/// 20 px clear of it, the title in Fraunces 44/1.15 tracked -0.01em 18 px
/// below, 88 px of space above and 72 px below.
pub const ARC_LABEL_LINE: f32 = 16.0;
pub const ARC_RULE_WIDTH: f32 = 1.0;
pub const ARC_RULE_CLEAR: f32 = 20.0;
pub const ARC_TITLE_SIZE: f32 = 44.0;
pub const ARC_TITLE_LINE: f32 = 1.15;
pub const ARC_TITLE_TRACKING_EM: f32 = -0.01;
pub const ARC_TITLE_GAP: f32 = 18.0;
pub const ARC_SPACE_ABOVE: f32 = 88.0;
pub const ARC_SPACE_BELOW: f32 = 72.0;

/// The chapter opening: the title in Fraunces 30/1.2 tracked -0.01em, 4 px
/// under the label and 22 px above the prose, left-aligned.
pub const CHAPTER_TITLE_SIZE: f32 = 30.0;
pub const CHAPTER_TITLE_LINE: f32 = 1.2;
pub const CHAPTER_TITLE_TRACKING_EM: f32 = -0.01;
pub const CHAPTER_TITLE_GAP: f32 = 4.0;
pub const CHAPTER_SPACE_BELOW: f32 = 22.0;
/// The space above a chapter opening that follows text: no source draws it;
/// settled so, and kept in this one place.
pub const CHAPTER_OPENING_SPACE_ABOVE: f32 = 72.0;

/// One line of an opening, set with tracking: every glyph after the first
/// stands `tracking` pixels further right per glyph before it.
#[derive(Clone)]
pub struct TrackedLine {
    pub line: ShapedLine,
    pub tracking: f32,
    /// From the left edge of the column, and from the top of the openings.
    pub x: f32,
    pub y: f32,
    pub line_height: f32,
    pub color: Hsla,
}

impl TrackedLine {
    pub fn width(&self) -> f32 {
        tracked_width(&self.line, self.tracking)
    }
}

/// The openings above one scene, laid out at the width of the column.
pub struct OpeningsLayout {
    /// From the top of the scene's place to the end of the last opening's
    /// content; the space below it is `below`.
    pub height: f32,
    /// The space the last opening asks for below it, to be collapsed with
    /// the first block's own space above.
    pub below: f32,
    pub lines: Vec<TrackedLine>,
    /// Hairlines: left (from the column), top, width.
    pub rules: Vec<(f32, f32, f32)>,
    /// The mark's box: left (from the column) and top, `STORY_MARK_SIZE`
    /// square.
    pub mark: Option<(f32, f32)>,
    /// What a screen reader hears, one heading per opening, in page order.
    pub headings: Vec<String>,
}

/// How many glyphs a shaped line has.
fn glyph_count(line: &ShapedLine) -> usize {
    line.runs.iter().map(|run| run.glyphs.iter().count()).sum()
}

/// The width of `line` with `tracking` after every glyph, as a web page adds
/// letter spacing.
pub fn tracked_width(line: &ShapedLine, tracking: f32) -> f32 {
    f32::from(line.width) + tracking * glyph_count(line) as f32
}

fn shape(
    ctx: &LayoutContext,
    text: &str,
    family: &str,
    weight: f32,
    size: f32,
    color: Hsla,
) -> ShapedLine {
    let mut requested: Font = font(family.to_owned());
    requested.weight = FontWeight(weight);
    let run = TextRun {
        len: text.len(),
        font: requested,
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    ctx.text.shape_line(
        SharedString::from(text.to_owned()),
        px(size),
        if text.is_empty() {
            &[]
        } else {
            std::slice::from_ref(&run)
        },
        None,
    )
}

/// The words of `text` and where each starts and ends.
fn words(text: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut start = None;
    for (at, character) in text.char_indices() {
        match (character.is_whitespace(), start) {
            (true, Some(from)) => {
                found.push((from, at));
                start = None;
            }
            (false, None) => start = Some(at),
            _ => {}
        }
    }
    if let Some(from) = start {
        found.push((from, text.len()));
    }
    found
}

/// The lines `text` wraps into at `width`, as byte ranges, each word whole:
/// a word wider than `width` gets a line of its own and is never cut.
/// `measure` gives the width of a range.
pub fn wrap_lines(
    text: &str,
    width: f32,
    measure: &dyn Fn(usize, usize) -> f32,
) -> Vec<(usize, usize)> {
    let words = words(text);
    let mut lines = Vec::new();
    let mut current: Option<(usize, usize)> = None;
    for (start, end) in words {
        current = match current {
            None => Some((start, end)),
            Some((from, _)) if measure(from, end) <= width => Some((from, end)),
            Some(line) => {
                lines.push(line);
                Some((start, end))
            }
        };
    }
    lines.extend(current);
    lines
}

/// The lines of a centred title: the fewest the column allows, then wrapped
/// at the narrowest width that keeps that many, so they come out about as
/// long as each other.
pub fn balanced_lines(
    text: &str,
    column: f32,
    measure: &dyn Fn(usize, usize) -> f32,
) -> Vec<(usize, usize)> {
    let lines = wrap_lines(text, column, measure);
    if lines.len() < 2 {
        return lines;
    }
    let count = lines.len();
    let (mut narrow, mut wide) = (0.0_f32, column);
    while wide - narrow > BALANCE_STEP {
        let middle = (narrow + wide) / 2.0;
        if wrap_lines(text, middle, measure).len() <= count {
            wide = middle;
        } else {
            narrow = middle;
        }
    }
    wrap_lines(text, wide, measure)
}

/// How a title is set: its size, line height, tracking, and whether its
/// lines are centred (and balanced) or left-aligned.
struct TitleStyle {
    size: f32,
    line: f32,
    tracking_em: f32,
    centred: bool,
}

/// The lines of `title` set in `style`, from `top`; returns where they end.
fn set_title(
    ctx: &LayoutContext,
    title: &str,
    style: &TitleStyle,
    top: f32,
    into: &mut Vec<TrackedLine>,
) -> f32 {
    let color = token_colour(ctx.theme, Token::TextPrimary);
    let tracking = style.size * style.tracking_em;
    let whole = shape(ctx, title, DISPLAY_FONT, TITLE_WEIGHT, style.size, color);
    let measure = |from: usize, to: usize| {
        let glyphs = title[from..to].chars().count() as f32;
        f32::from(whole.x_for_index(to)) - f32::from(whole.x_for_index(from)) + tracking * glyphs
    };
    let lines = if style.centred {
        balanced_lines(title, ctx.column, &measure)
    } else {
        wrap_lines(title, ctx.column, &measure)
    };
    let line_height = style.size * style.line;
    let mut y = top;
    for (from, to) in lines {
        let line = shape(
            ctx,
            &title[from..to],
            DISPLAY_FONT,
            TITLE_WEIGHT,
            style.size,
            color,
        );
        let width = tracked_width(&line, tracking);
        let x = if style.centred {
            (ctx.column - width) / 2.0
        } else {
            0.0
        };
        into.push(TrackedLine {
            line,
            tracking,
            x,
            y,
            line_height,
            color,
        });
        y += line_height;
    }
    y
}

/// The label of an arc or chapter, shaped and tracked.
fn label_line(ctx: &LayoutContext, label: &str) -> ShapedLine {
    shape(
        ctx,
        label,
        TITLE_FONT,
        LABEL_WEIGHT,
        LABEL_SIZE,
        token_colour(ctx.theme, Token::TextMuted),
    )
}

/// The space an opening asks for above and below itself.
fn spaces(kind: OpeningKind) -> (f32, f32) {
    match kind {
        OpeningKind::Story => (STORY_SPACE_ABOVE, STORY_SPACE_BELOW),
        OpeningKind::Arc => (ARC_SPACE_ABOVE, ARC_SPACE_BELOW),
        OpeningKind::Chapter => (CHAPTER_OPENING_SPACE_ABOVE, CHAPTER_SPACE_BELOW),
    }
}

/// The space a scene's place starts with when its first opening comes
/// after another scene: what the scene above has to leave below its text.
pub fn space_above(openings: &[Opening]) -> Option<f32> {
    openings.first().map(|first| spaces(first.kind).0)
}

/// Lays out `openings`, the outermost first. `story_title` is what the story
/// opening shows. On the page's first scene (`first_on_page`) the story's
/// and an arc's space above come below the page's padding and a chapter's
/// is the padding; otherwise the space above is left by the scene before.
pub fn lay_out_openings(
    openings: &[Opening],
    story_title: &str,
    first_on_page: bool,
    ctx: &LayoutContext,
) -> OpeningsLayout {
    let mut laid = OpeningsLayout {
        height: 0.0,
        below: 0.0,
        lines: Vec::new(),
        rules: Vec::new(),
        mark: None,
        headings: Vec::new(),
    };
    let mut y = 0.0;
    let mut below: Option<f32> = None;
    let label_tracking = LABEL_SIZE * LABEL_TRACKING_EM;
    for opening in openings {
        let (above, own_below) = spaces(opening.kind);
        y += match below {
            Some(below) => below.max(above),
            None if first_on_page && opening.kind != OpeningKind::Chapter => above,
            None => 0.0,
        };
        match opening.kind {
            OpeningKind::Story => {
                y = set_title(
                    ctx,
                    story_title,
                    &TitleStyle {
                        size: STORY_TITLE_SIZE,
                        line: STORY_TITLE_LINE,
                        tracking_em: STORY_TITLE_TRACKING_EM,
                        centred: true,
                    },
                    y,
                    &mut laid.lines,
                );
                y += STORY_MARK_GAP;
                laid.mark = Some(((ctx.column - STORY_MARK_SIZE) / 2.0, y));
                y += STORY_MARK_SIZE;
                laid.headings.push(story_title.to_owned());
            }
            OpeningKind::Arc => {
                let line = label_line(ctx, &opening.label.to_uppercase());
                let width = tracked_width(&line, label_tracking);
                let x = (ctx.column - width) / 2.0;
                let rule_y = y + (ARC_LABEL_LINE - ARC_RULE_WIDTH) / 2.0;
                let left_end = (x - ARC_RULE_CLEAR).max(0.0);
                let right_start = (x + width + ARC_RULE_CLEAR).min(ctx.column);
                laid.rules.push((0.0, rule_y, left_end));
                laid.rules
                    .push((right_start, rule_y, ctx.column - right_start));
                laid.lines.push(TrackedLine {
                    line,
                    tracking: label_tracking,
                    x,
                    y,
                    line_height: ARC_LABEL_LINE,
                    color: token_colour(ctx.theme, Token::TextMuted),
                });
                y += ARC_LABEL_LINE;
                if let Some(title) = &opening.title {
                    y = set_title(
                        ctx,
                        title,
                        &TitleStyle {
                            size: ARC_TITLE_SIZE,
                            line: ARC_TITLE_LINE,
                            tracking_em: ARC_TITLE_TRACKING_EM,
                            centred: true,
                        },
                        y + ARC_TITLE_GAP,
                        &mut laid.lines,
                    );
                }
                laid.headings.push(heading(opening));
            }
            OpeningKind::Chapter => {
                let line = label_line(ctx, &opening.label.to_uppercase());
                // The label's line box is the font's own: ascent and descent.
                let line_height = f32::from(line.ascent + line.descent);
                laid.lines.push(TrackedLine {
                    line,
                    tracking: label_tracking,
                    x: 0.0,
                    y,
                    line_height,
                    color: token_colour(ctx.theme, Token::TextMuted),
                });
                y += line_height;
                if let Some(title) = &opening.title {
                    y = set_title(
                        ctx,
                        title,
                        &TitleStyle {
                            size: CHAPTER_TITLE_SIZE,
                            line: CHAPTER_TITLE_LINE,
                            tracking_em: CHAPTER_TITLE_TRACKING_EM,
                            centred: false,
                        },
                        y + CHAPTER_TITLE_GAP,
                        &mut laid.lines,
                    );
                }
                laid.headings.push(heading(opening));
            }
        }
        below = Some(own_below);
    }
    laid.height = y;
    laid.below = below.unwrap_or(0.0);
    laid
}

/// What a screen reader hears for an arc or chapter opening: "Chapter 14:
/// The Deep Vault", as the tree writes it.
fn heading(opening: &Opening) -> String {
    match &opening.title {
        Some(title) => format!("{}: {title}", opening.label),
        None => opening.label.clone(),
    }
}

/// Laid-out openings are kept by what they show and how.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OpeningsKey {
    pub openings: Vec<Opening>,
    pub story_title: String,
    pub first_on_page: bool,
    pub width: u32,
    pub typography_hash: u64,
}

pub type SharedOpenings = Rc<OpeningsLayout>;

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character 10 px wide, spaces too.
    fn measure(text: &str) -> impl Fn(usize, usize) -> f32 + '_ {
        move |from, to| text[from..to].chars().count() as f32 * 10.0
    }

    #[test]
    fn a_title_wraps_at_words_and_a_long_word_is_never_cut() {
        let text = "The Deep Vault";
        assert_eq!(wrap_lines(text, 1000.0, &measure(text)), [(0, 14)]);
        assert_eq!(wrap_lines(text, 80.0, &measure(text)), [(0, 8), (9, 14)]);
        let long = "Unbreakablewordhere";
        assert_eq!(wrap_lines(long, 50.0, &measure(long)), [(0, 19)]);
        assert!(wrap_lines("", 50.0, &measure("")).is_empty());
    }

    #[test]
    fn balanced_lines_keep_the_greedy_count_and_one_step_narrower_adds_a_line() {
        let text = "Iron and Rust under the Long Grey Hills";
        let column = 300.0;
        let greedy = wrap_lines(text, column, &measure(text));
        let balanced = balanced_lines(text, column, &measure(text));
        assert_eq!(balanced.len(), greedy.len());
        assert_eq!(greedy.len(), 2);
        // The widest balanced line is the narrowest width that keeps two.
        let widest = balanced
            .iter()
            .map(|&(a, b)| measure(text)(a, b))
            .fold(0.0, f32::max);
        assert!(wrap_lines(text, widest - 1.0, &measure(text)).len() > greedy.len());
        // Balanced: the two lines are closer in length than the greedy ones.
        let spread = |lines: &[(usize, usize)]| {
            let widths: Vec<f32> = lines.iter().map(|&(a, b)| measure(text)(a, b)).collect();
            widths.iter().cloned().fold(0.0, f32::max)
                - widths.iter().cloned().fold(f32::MAX, f32::min)
        };
        assert!(spread(&balanced) <= spread(&greedy));
    }

    #[test]
    fn the_space_of_the_first_opening_is_what_the_scene_above_leaves() {
        let opening = |kind| Opening {
            kind,
            label: String::new(),
            title: None,
        };
        assert_eq!(space_above(&[opening(OpeningKind::Chapter)]), Some(72.0));
        assert_eq!(space_above(&[opening(OpeningKind::Arc)]), Some(88.0));
        assert_eq!(space_above(&[]), None);
    }
}
