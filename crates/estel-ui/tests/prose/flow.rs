//! Stacking blocks: margins that collapse, the line before a scene, the end
//! of a scene.

use std::rc::Rc;

use estel_ui::prose::flow::{SceneLayout, layout_scene};
use estel_ui::prose::layout::{LayoutContext, layout_block};
use estel_ui::prose::typography::{ParagraphStyle, Typography};
use estel_ui::theme::{Theme, ThemeName};

use super::common::{blocks_of, text_system};

const COLUMN: f32 = 700.0;

fn near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.01,
        "{actual} is not {expected}"
    );
}

fn scene_in(
    markdown: &str,
    first_on_page: bool,
    style: ParagraphStyle,
    title: &str,
    column: f32,
) -> SceneLayout {
    scene_followed(markdown, first_on_page, false, style, title, column)
}

fn scene_followed(
    markdown: &str,
    first_on_page: bool,
    before_divider: bool,
    style: ParagraphStyle,
    title: &str,
    column: f32,
) -> SceneLayout {
    let system = text_system();
    let theme = Theme::new(ThemeName::SlateDark);
    let ctx = LayoutContext {
        text: &system,
        typography: &Typography::STANDARD,
        family: estel_ui::prose::layout::PROSE_FONT,
        style,
        theme: &theme,
        column,
        notes: estel_ui::prose::notes::Notes::OFF,
    };
    let blocks = blocks_of(markdown)
        .iter()
        .map(|block| Rc::new(layout_block(block, &ctx)))
        .collect();
    layout_scene(blocks, first_on_page, before_divider, title, &ctx)
}

fn scene_of(markdown: &str, first_on_page: bool, style: ParagraphStyle) -> SceneLayout {
    scene_in(markdown, first_on_page, style, "Title", COLUMN)
}

fn ys(scene: &SceneLayout) -> Vec<f32> {
    scene.blocks.iter().map(|block| block.y).collect()
}

const ROW: f32 = 28.875;
const WEB: f32 = 14.025;
const BOOK: f32 = 4.125;

#[test]
fn the_first_block_of_the_page_loses_its_top_margin() {
    let scene = scene_of("# Title\n\nText.\n", true, ParagraphStyle::WebSerialBlock);
    near(scene.blocks[0].y, 0.0);
    // The heading's 12 px below it is larger than the paragraph's nothing.
    near(scene.blocks[1].y, 32.4 + 12.0);
}

#[test]
fn paragraphs_follow_each_other_by_the_style_gap() {
    let web = scene_of("A.\n\nB.\n\nC.\n", true, ParagraphStyle::WebSerialBlock);
    let book = scene_of("A.\n\nB.\n\nC.\n", true, ParagraphStyle::BookIndent);
    let step = |gap: f32| vec![0.0, ROW + gap, 2.0 * (ROW + gap)];
    for (actual, expected) in ys(&web).into_iter().zip(step(WEB)) {
        near(actual, expected);
    }
    for (actual, expected) in ys(&book).into_iter().zip(step(BOOK)) {
        near(actual, expected);
    }
}

#[test]
fn a_heading_after_a_paragraph_takes_the_larger_margin_not_the_sum() {
    let scene = scene_of("A.\n\n# H\n", true, ParagraphStyle::WebSerialBlock);
    near(scene.blocks[1].y, ROW + 33.6);
    let book = scene_of("A.\n\n## H\n", true, ParagraphStyle::BookIndent);
    near(book.blocks[1].y, ROW + 28.0);
}

#[test]
fn a_paragraph_after_a_heading_and_a_heading_after_a_heading_collapse() {
    let after_h1 = scene_of("# H\n\nA.\n", true, ParagraphStyle::WebSerialBlock);
    near(after_h1.blocks[1].y, 32.4 + 12.0);
    let h2_after_h1 = scene_of("# H\n\n## I\n", true, ParagraphStyle::WebSerialBlock);
    near(h2_after_h1.blocks[1].y, 32.4 + 28.0);
}

#[test]
fn list_items_are_4_95_apart_and_the_last_one_leaves_the_paragraph_gap() {
    let web = scene_of("- a\n- b\n\nAfter.\n", true, ParagraphStyle::WebSerialBlock);
    near(web.blocks[1].y, ROW + 4.95);
    near(web.blocks[2].y, 2.0 * ROW + 4.95 + WEB);
    let book = scene_of("- a\n- b\n\nAfter.\n", true, ParagraphStyle::BookIndent);
    near(book.blocks[2].y, 2.0 * ROW + 4.95 + 4.95);
}

#[test]
fn a_list_at_the_end_of_a_scene_keeps_the_larger_margin_after_it() {
    let web = scene_of("- a\n", true, ParagraphStyle::WebSerialBlock);
    near(web.height, ROW + WEB);
    let book = scene_of("- a\n", true, ParagraphStyle::BookIndent);
    near(book.height, ROW + 4.95);
}

#[test]
fn quotes_raw_blocks_and_scene_breaks_take_the_paragraph_gap_below() {
    for markdown in ["> q\n\nA.\n", "```\nr\n```\n\nA.\n", "Z.\n\n---\n\nA.\n"] {
        let blocks = scene_of(markdown, true, ParagraphStyle::WebSerialBlock);
        let last = blocks.blocks.last().unwrap();
        let before = &blocks.blocks[blocks.blocks.len() - 2];
        near(
            last.y,
            before.y + before.layout.content_height + before.layout.margin_bottom,
        );
    }
}

#[test]
fn the_scene_ends_with_the_margin_of_its_last_block() {
    let scene = scene_of("A.\n", true, ParagraphStyle::WebSerialBlock);
    near(scene.height, ROW + WEB);
    let heading = scene_of("# H\n", true, ParagraphStyle::WebSerialBlock);
    near(heading.height, 32.4 + 12.0);
}

#[test]
fn a_scene_after_the_first_starts_with_its_divider() {
    let scene = scene_of("A.\n", false, ParagraphStyle::WebSerialBlock);
    let divider = scene.divider.as_ref().expect("a divider");
    near(divider.height, 30.0);
    near(divider.title_y, 5.0);
    near(divider.title_height, 20.0);
    // The divider's own 20 px below it is larger than the paragraph's 0.
    near(scene.blocks[0].y, 30.0 + 20.0);
    near(scene.height, 30.0 + 20.0 + ROW + WEB);
}

#[test]
fn the_first_scene_has_no_divider() {
    let scene = scene_of("A.\n", true, ParagraphStyle::WebSerialBlock);
    assert!(scene.divider.is_none());
}

#[test]
fn the_dividers_20_px_collapses_with_a_headings_larger_margin() {
    let scene = scene_of("# H\n", false, ParagraphStyle::WebSerialBlock);
    near(scene.blocks[0].y, 30.0 + 33.6);
}

#[test]
fn an_empty_scene_after_the_first_still_has_its_divider() {
    let scene = scene_of("", false, ParagraphStyle::WebSerialBlock);
    assert!(scene.blocks.is_empty());
    assert!(scene.divider.is_some());
    near(scene.height, 30.0 + 20.0);
    let first = scene_of("", true, ParagraphStyle::WebSerialBlock);
    near(first.height, 0.0);
}

#[test]
fn the_title_is_shown_whole_when_it_fits() {
    let scene = scene_of("A.\n", false, ParagraphStyle::WebSerialBlock);
    let divider = scene.divider.unwrap();
    assert_eq!(&*divider.title.text, "Title");
    assert_eq!(scene.title, "Title");
}

#[test]
fn a_title_that_does_not_fit_ends_with_an_ellipsis_inside_the_column() {
    let long = "A very long title that keeps going well past the width of the column ".repeat(4);
    let scene = scene_in("A.\n", false, ParagraphStyle::WebSerialBlock, &long, COLUMN);
    let divider = scene.divider.unwrap();
    assert!(divider.title.text.ends_with('\u{2026}'));
    assert!(!divider.title.text.contains('\n'));
    assert!(f32::from(divider.title.width()) <= COLUMN);
    assert!(divider.title.text.len() < long.len());
}

#[test]
fn a_title_in_a_column_too_narrow_for_any_letter_is_just_the_ellipsis() {
    let scene = scene_in("A.\n", false, ParagraphStyle::WebSerialBlock, "Wide", 1.0);
    assert_eq!(&*scene.divider.unwrap().title.text, "\u{2026}");
}

#[test]
fn a_divider_after_an_empty_scene_keeps_its_four_pixels_above() {
    // Nothing above the divider: the margin above it is all there is.
    let before = scene_followed("", true, true, ParagraphStyle::WebSerialBlock, "T", COLUMN);
    near(before.height, 4.0);
    let alone = scene_followed("", true, false, ParagraphStyle::WebSerialBlock, "T", COLUMN);
    near(alone.height, 0.0);
}

#[test]
fn the_four_pixels_above_a_divider_collapse_with_a_larger_margin() {
    // A paragraph leaves 14.025 below it, which is more than 4.
    let scene = scene_followed(
        "A.\n",
        true,
        true,
        ParagraphStyle::WebSerialBlock,
        "T",
        COLUMN,
    );
    near(scene.height, ROW + WEB);
    // The Book Indent gap of 4.125 is just more than 4.
    let book = scene_followed("A.\n", true, true, ParagraphStyle::BookIndent, "T", COLUMN);
    near(book.height, ROW + BOOK);
    // A heading's 12 px below it is more than 4 as well.
    let heading = scene_followed(
        "# H\n",
        true,
        true,
        ParagraphStyle::WebSerialBlock,
        "T",
        COLUMN,
    );
    near(heading.height, 32.4 + 12.0);
}
