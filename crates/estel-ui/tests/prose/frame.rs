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
