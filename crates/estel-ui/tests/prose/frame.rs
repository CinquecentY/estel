//! The rows of a frame: where they are in the pane and which ones show.

use std::rc::Rc;

use estel_ui::prose::flow::{SceneLayout, layout_scene};
use estel_ui::prose::frame::{FrameBuilder, FrameRows, PaintItem};
use estel_ui::prose::layout::{LayoutContext, RowKind, layout_block};
use estel_ui::prose::typography::{ParagraphStyle, Typography};
use estel_ui::theme::{Theme, ThemeName};

use super::common::{blocks_of, text_system};

const COLUMN: f32 = 700.0;
const PANE: f32 = 900.0;

fn near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.01,
        "{actual} is not {expected}"
    );
}

fn frame_of(scenes: &[(&str, f32)], viewport: f32) -> FrameRows {
    let system = text_system();
    let theme = Theme::new(ThemeName::SlateDark);
    let ctx = LayoutContext {
        text: &system,
        typography: &Typography::STANDARD,
        style: ParagraphStyle::WebSerialBlock,
        theme: &theme,
        column: COLUMN,
    };
    let mut builder = FrameBuilder::new(&ctx, PANE, viewport);
    for (slot, (markdown, top)) in scenes.iter().enumerate() {
        let blocks = blocks_of(markdown)
            .iter()
            .map(|block| Rc::new(layout_block(block, &ctx)))
            .collect();
        let scene: SceneLayout =
            layout_scene(blocks, slot == 0, false, &format!("Scene {slot}"), &ctx);
        builder.add_scene(slot, *top, &scene);
    }
    builder.finish()
}

#[test]
fn rows_are_in_pane_coordinates_with_the_column_centred() {
    let frame = frame_of(&[("One.\n\nTwo.\n", 40.0)], 600.0);
    let rows = frame.rows();
    assert_eq!(rows.len(), 2);
    near(rows[0].x, 100.0);
    near(rows[0].y, 40.0);
    near(rows[1].y, 40.0 + 28.875 + 14.025);
    assert_eq!(rows[0].scene, 0);
    assert_eq!(rows[0].block, Some(0));
    assert_eq!(rows[1].block, Some(1));
    assert_eq!(rows[0].kind, RowKind::Paragraph);
    assert_eq!(rows[0].range, 0..4);
    near(rows[0].height, 28.875);
    assert_eq!(frame.rows_text(), "One.\nTwo.");
    assert_eq!(frame.text(1), "Two.");
}

#[test]
fn only_rows_that_touch_the_pane_are_kept() {
    let text = (0..20)
        .map(|n| format!("Paragraph {n}.\n"))
        .collect::<Vec<_>>()
        .join("\n");
    let frame = frame_of(&[(&text, -100.0)], 200.0);
    let first = &frame.rows()[0];
    // The first paragraph ends at -71.125 and is gone; the second ends at
    // -28.225 and is gone; the third starts at 14.675.
    assert_eq!(frame.text(0), "Paragraph 2.");
    assert!(first.y + first.height > 0.0);
    for row in frame.rows() {
        assert!(row.y < 200.0 && row.y + row.height > 0.0);
    }
    assert!(frame.rows().len() < 20);
}

#[test]
fn a_scene_after_the_first_shows_its_divider_with_two_lines_and_a_title() {
    let frame = frame_of(&[("One.\n", 40.0), ("Two.\n", 100.0)], 600.0);
    let divider: Vec<_> = frame
        .rows()
        .iter()
        .filter(|row| row.kind == RowKind::SceneDivider)
        .collect();
    assert_eq!(divider.len(), 1);
    assert_eq!(divider[0].scene, 1);
    assert_eq!(divider[0].block, None);
    near(divider[0].x, 100.0);
    near(divider[0].y, 105.0);
    near(divider[0].height, 20.0);
    let lines: Vec<(f32, f32, f32, f32)> = frame
        .items()
        .iter()
        .filter_map(|item| match item {
            PaintItem::Rect {
                x,
                y,
                width,
                height,
                ..
            } => Some((*x, *y, *width, *height)),
            PaintItem::Text { .. } => None,
        })
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0], (100.0, 100.0, 700.0, 1.0));
    assert_eq!(lines[1], (100.0, 129.0, 700.0, 1.0));
    assert!(frame.rows_text().contains("Scene 1"));
}

#[test]
fn a_quote_has_a_rule_over_all_its_rows_at_the_columns_left_edge() {
    let long = format!("> {}\n", "word ".repeat(100));
    let frame = frame_of(&[(&long, 40.0)], 600.0);
    let rows: Vec<_> = frame.rows().iter().collect();
    assert!(rows.len() > 2);
    let rules: Vec<_> = frame
        .items()
        .iter()
        .filter_map(|item| match item {
            PaintItem::Rect {
                x,
                y,
                width,
                height,
                ..
            } => Some((*x, *y, *width, *height)),
            PaintItem::Text { .. } => None,
        })
        .collect();
    assert_eq!(rules.len(), 1);
    let (x, y, width, height) = rules[0];
    near(x, 100.0);
    near(y, 40.0);
    near(width, 2.0);
    near(height, rows.len() as f32 * 27.2);
    near(rows[0].x, 118.0);
}

#[test]
fn a_list_marker_is_drawn_with_the_first_row_of_its_item() {
    let frame = frame_of(&[("1. first\n2. second\n", 40.0)], 600.0);
    let markers: Vec<&str> = frame
        .items()
        .iter()
        .filter_map(|item| match item {
            PaintItem::Text { line, .. } if line.text.ends_with('.') => Some(&*line.text),
            _ => None,
        })
        .collect();
    assert_eq!(markers, ["1.", "2."]);
    // The markers are not rows: the rows hold the words only.
    assert_eq!(frame.rows_text(), "first\nsecond");
}

#[test]
fn nothing_shows_when_the_scene_is_outside_the_pane() {
    let frame = frame_of(&[("One.\n", 5000.0)], 600.0);
    assert!(frame.rows().is_empty());
    assert!(frame.items().is_empty());
    assert_eq!(frame.rows_text(), "");
}

/// Where the glyphs of each drawn row start, from the left edge of the pane,
/// leaving out the spaces that hang off the end of a row (nobody sees them).
fn glyph_starts(frame: &FrameRows) -> Vec<Vec<f32>> {
    frame
        .items()
        .iter()
        .filter_map(|item| match item {
            PaintItem::Text { line, x, .. } => {
                let shown = line.text.trim_end_matches(' ').len();
                Some(
                    line.runs
                        .iter()
                        .flat_map(|run| run.glyphs.iter())
                        .filter(|glyph| glyph.index < shown)
                        .map(|glyph| x + f32::from(glyph.position.x))
                        .collect(),
                )
            }
            PaintItem::Rect { .. } => None,
        })
        .collect()
}

fn hebrew(words: usize) -> String {
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd} \u{5d6}\u{5d4} \u{5de}\u{5e9}\u{5e4}\u{5d8} "
        .repeat(words)
}

fn arabic(words: usize) -> String {
    "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645} \u{643}\u{64a}\u{641} "
        .repeat(words)
}

#[test]
fn wrapped_right_to_left_rows_are_drawn_inside_the_column() {
    // The column runs from 100 to 800 in the pane of 900.
    for (name, text) in [("Hebrew", hebrew(30)), ("Arabic", arabic(30))] {
        let frame = frame_of(&[(&format!("{text}\n"), 0.0)], 4000.0);
        assert!(frame.rows().len() >= 5, "{name} wraps onto several rows");
        let starts = glyph_starts(&frame);
        assert_eq!(starts.len(), frame.rows().len());
        for (row, starts) in frame.rows().iter().zip(&starts) {
            assert!(!starts.is_empty(), "{name} row {row:?} has glyphs");
            let (first, last) = starts
                .iter()
                .fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)));
            assert!(
                first >= 100.0 - 0.01,
                "{name}: a glyph at {first} is left of the column"
            );
            assert!(
                last <= 800.0 + 0.01,
                "{name}: a glyph at {last} is right of the column"
            );
            // What is drawn is where the row says it is.
            near(first, row.x);
            assert!(
                last <= row.x + row.width + 0.01,
                "{name}: {last} past {row:?}"
            );
        }
    }
}

#[test]
fn rows_of_left_to_right_text_are_drawn_exactly_where_they_always_were() {
    let text =
        "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi \
                rho sigma tau upsilon phi chi psi omega and then some more words to fill the column"
            .repeat(4);
    let frame = frame_of(&[(&format!("{text}\n"), 0.0)], 4000.0);
    assert!(frame.rows().len() >= 3);
    let drawn: Vec<f32> = frame
        .items()
        .iter()
        .filter_map(|item| match item {
            PaintItem::Text { x, .. } => Some(*x),
            PaintItem::Rect { .. } => None,
        })
        .collect();
    for (row, x) in frame.rows().iter().zip(drawn) {
        assert_eq!(x, row.x, "a row of Latin text is drawn at its own x");
    }
}

#[test]
fn the_rows_report_the_writers_own_characters_not_the_ones_the_shaper_got() {
    use estel_core::{Block, BlockId, BlockKind};
    let system = text_system();
    let theme = Theme::new(ThemeName::SlateDark);
    let ctx = LayoutContext {
        text: &system,
        typography: &Typography::STANDARD,
        style: ParagraphStyle::WebSerialBlock,
        theme: &theme,
        column: COLUMN,
    };
    // One of each character that is shaped as another.
    let text =
        "tab\there vt\u{b}here ff\u{c}here cr\rhere nel\u{85}here ls\u{2028}here ps\u{2029}here";
    let block = Block::new(BlockId(1), BlockKind::Paragraph, text.to_owned());
    let scene = layout_scene(
        vec![Rc::new(layout_block(&block, &ctx))],
        true,
        false,
        "Scene",
        &ctx,
    );
    let mut builder = FrameBuilder::new(&ctx, PANE, 600.0);
    builder.add_scene(0, 0.0, &scene);
    let frame = builder.finish();
    assert_eq!(frame.rows().len(), 1);
    assert_eq!(frame.rows_text(), text);
    assert_eq!(frame.text(0), text);
}

#[test]
fn a_divider_title_with_separators_is_reported_as_the_writer_wrote_it() {
    let system = text_system();
    let theme = Theme::new(ThemeName::SlateDark);
    let ctx = LayoutContext {
        text: &system,
        typography: &Typography::STANDARD,
        style: ParagraphStyle::WebSerialBlock,
        theme: &theme,
        column: COLUMN,
    };
    let title = "Night\u{85}\u{85}\u{85}\u{85}shift\u{2028}two";
    let scene = layout_scene(Vec::new(), false, false, title, &ctx);
    let mut builder = FrameBuilder::new(&ctx, PANE, 600.0);
    builder.add_scene(1, 0.0, &scene);
    assert_eq!(builder.finish().rows_text(), title);
}
