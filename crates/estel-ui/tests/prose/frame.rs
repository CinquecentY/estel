//! The rows of a frame: where they are in the pane and which ones show.

use std::rc::Rc;

use estel_ui::prose::flow::{SceneLayout, layout_scene};
use estel_ui::prose::frame::{FrameBuilder, FrameRows, PaintItem};
use estel_ui::prose::layout::{LayoutContext, RowKind, layout_block};
use estel_ui::prose::typography::{ParagraphStyle, Typography};
use estel_ui::theme::{Theme, ThemeName, Token};

use super::common::{
    Cases, arabic, blocks_of, body_line, facts, hebrew, in_byte_order, text_system, tofu,
};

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
        family: estel_ui::prose::layout::PROSE_FONT,
        style: ParagraphStyle::WebSerialBlock,
        theme: &theme,
        column: COLUMN,
        notes: estel_ui::prose::notes::Notes::OFF,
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
            PaintItem::Text { .. }
            | PaintItem::Fill { .. }
            | PaintItem::Pin { .. }
            | PaintItem::OpenPin { .. }
            | PaintItem::Tint { .. }
            | PaintItem::Glyphs { .. }
            | PaintItem::Shape { .. } => None,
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
            PaintItem::Text { .. }
            | PaintItem::Fill { .. }
            | PaintItem::Pin { .. }
            | PaintItem::OpenPin { .. }
            | PaintItem::Tint { .. }
            | PaintItem::Glyphs { .. }
            | PaintItem::Shape { .. } => None,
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
            PaintItem::Rect { .. }
            | PaintItem::Fill { .. }
            | PaintItem::Pin { .. }
            | PaintItem::OpenPin { .. }
            | PaintItem::Tint { .. }
            | PaintItem::Glyphs { .. }
            | PaintItem::Shape { .. } => None,
        })
        .collect()
}

#[test]
fn wrapped_right_to_left_rows_are_drawn_inside_the_column() {
    // The column runs from 100 to 800 in the pane of 900.
    let mut cases = Cases::new();
    for (name, text) in [("Hebrew", hebrew(30)), ("Arabic", arabic(30))] {
        let frame = frame_of(&[(&format!("{text}\n"), 0.0)], 4000.0);
        let starts = glyph_starts(&frame);
        cases.assert(String::new, || {
            assert!(frame.rows().len() >= 2, "{name} wraps onto several rows");
            assert_eq!(starts.len(), frame.rows().len());
        });
        for (row, starts) in frame.rows().iter().zip(&starts) {
            cases.assert(String::new, || {
                assert!(!starts.is_empty(), "{name} row {row:?} has glyphs");
                let (first, last) = starts
                    .iter()
                    .fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)));
                assert!(
                    first >= 100.0 - 0.01,
                    "{name}: a glyph at {first} is left of the column {}",
                    facts(&text)
                );
                assert!(
                    last <= 800.0 + 0.01,
                    "{name}: a glyph at {last} is right of the column {}",
                    facts(&text)
                );
                // What is drawn is where the row says it is.
                near(first, row.x);
                assert!(
                    last <= row.x + row.width + 0.01,
                    "{name}: {last} past {row:?}"
                );
            });
        }
    }
    cases.finish("wrapped_right_to_left_rows_are_drawn_inside_the_column");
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
            PaintItem::Rect { .. }
            | PaintItem::Fill { .. }
            | PaintItem::Pin { .. }
            | PaintItem::OpenPin { .. }
            | PaintItem::Tint { .. }
            | PaintItem::Glyphs { .. }
            | PaintItem::Shape { .. } => None,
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
        family: estel_ui::prose::layout::PROSE_FONT,
        style: ParagraphStyle::WebSerialBlock,
        theme: &theme,
        column: COLUMN,
        notes: estel_ui::prose::notes::Notes::OFF,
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
        family: estel_ui::prose::layout::PROSE_FONT,
        style: ParagraphStyle::WebSerialBlock,
        theme: &theme,
        column: COLUMN,
        notes: estel_ui::prose::notes::Notes::OFF,
    };
    let title = "Night\u{85}\u{85}\u{85}\u{85}shift\u{2028}two";
    let scene = layout_scene(Vec::new(), false, false, title, &ctx);
    let mut builder = FrameBuilder::new(&ctx, PANE, 600.0);
    builder.add_scene(1, 0.0, &scene);
    assert_eq!(builder.finish().rows_text(), title);
}

/// Lines that mix a run drawn right to left with other content, or that
/// start with spaces before right-to-left letters.
fn mixed_lines() -> Vec<String> {
    vec![
        format!(
            "lead in words then {}and back to the end of the line.",
            hebrew(6)
        ),
        format!(
            "{}then some English words in the middle {}",
            arabic(4),
            hebrew(4)
        ),
        format!("  {}", hebrew(12)),
        format!("\u{a0}{}tail\u{2005}{}", arabic(5), hebrew(5)),
        format!(
            "one {} two {} three {} four",
            hebrew(3),
            arabic(3),
            hebrew(3)
        ),
    ]
}

#[test]
fn rows_of_a_line_that_mixes_directions_tile_it_at_every_width_without_panicking() {
    use estel_core::{Block, BlockId, BlockKind};
    let system = text_system();
    let theme = Theme::new(ThemeName::SlateDark);
    let mut cases = Cases::new();
    for style in [ParagraphStyle::WebSerialBlock, ParagraphStyle::BookIndent] {
        for column in [90.0, 160.0, 240.0, 400.0, 700.0] {
            let ctx = LayoutContext {
                text: &system,
                typography: &Typography::STANDARD,
                family: estel_ui::prose::layout::PROSE_FONT,
                style,
                theme: &theme,
                column,
                notes: estel_ui::prose::notes::Notes::OFF,
            };
            for text in mixed_lines() {
                cases.assert(String::new, || {
                    let block = Block::new(BlockId(1), BlockKind::Paragraph, text.clone());
                    let layout = layout_block(&block, &ctx);
                    let mut at = 0;
                    for row in &layout.rows {
                        assert_eq!(
                            row.range.start, at,
                            "{text:?} at {column}: a gap or an overlap"
                        );
                        assert!(row.range.end > at, "{text:?} at {column}: an empty row");
                        assert!(
                            text.is_char_boundary(row.range.end),
                            "{text:?} at {column}: a cut inside a character"
                        );
                        at = row.range.end;
                    }
                    assert_eq!(at, text.len(), "{text:?} at {column}: the rows stop early");
                    let shown: String = layout.rows.iter().map(|row| row.text.as_ref()).collect();
                    assert_eq!(shown, text, "{text:?} at {column}");
                });
            }
        }
    }
    cases.finish("rows_of_a_line_that_mixes_directions_tile_it_at_every_width_without_panicking");
}

/// What `check_mixed_rows` saw.
struct Mixed {
    /// How many rows were drawn in more than one piece.
    pieced: usize,
    /// Whether the shaper gave some line out of the order of its bytes, as it
    /// does for right-to-left letters only where the machine has a font for
    /// them.
    out_of_order: bool,
}

impl Mixed {
    /// A line the shaper gave out of the order of its bytes is drawn in
    /// stretches, and when a row is cut inside such a line one of them is cut.
    fn assert_cut_in_pieces(&self, cases: &mut Cases, what: &str) {
        cases.assert(String::new, || {
            assert!(
                !self.out_of_order || self.pieced > 0,
                "{what}: the shaper gave a line out of the order of its bytes, but no row is cut in pieces"
            );
        });
    }
}

/// Lays `text` out as a paragraph at each of `columns` and holds every row to
/// what has to be true of it on any font: its glyphs lie in the column, the
/// pieces come one after the other without overlapping, and the rows hold
/// the text. Returns how many rows were drawn in more than one piece.
fn check_mixed_rows(cases: &mut Cases, text: &str, columns: &[f32]) -> Mixed {
    use estel_core::{Block, BlockId, BlockKind};
    let system = text_system();
    let theme = Theme::new(ThemeName::SlateDark);
    let mut pieced = 0;
    // Whether the shaper put the glyphs of some line out of the order of the
    // bytes: it does only where the machine has a font for the letters.
    let out_of_order = text.split('\n').any(|line| {
        !in_byte_order(&body_line(
            &system,
            &estel_ui::prose::wrap::text_to_shape(line),
        ))
    });
    for &column in columns {
        cases.assert(String::new, || {
            let ctx = LayoutContext {
                text: &system,
                typography: &Typography::STANDARD,
                family: estel_ui::prose::layout::PROSE_FONT,
                style: ParagraphStyle::WebSerialBlock,
                theme: &theme,
                column,
                notes: estel_ui::prose::notes::Notes::OFF,
            };
            let block = Block::new(BlockId(1), BlockKind::Paragraph, text.to_owned());
            let layout = layout_block(&block, &ctx);
            let shown: String = layout.rows.iter().map(|row| row.text.as_ref()).collect();
            assert_eq!(
                shown,
                text,
                "{text:?} at {column}: the rows hold the text {}",
                facts(text)
            );
            for row in &layout.rows {
                pieced += usize::from(row.pieces.len() > 1);
                if row.width > column + 0.01 {
                    continue; // one grapheme wider than the column
                }
                let kept = row.text.trim_end_matches(' ').len();
                let mut reached = f32::MIN;
                let mut first_ink = f32::MAX;
                for piece in &row.pieces {
                    assert!(
                        piece.shift >= -0.01,
                        "{text:?} at {column}: the piece {:?} is drawn {} to the right of where it starts {}",
                        piece.range,
                        -piece.shift,
                        facts(text)
                    );
                    assert!(
                        piece.x >= reached - 0.01,
                        "{text:?} at {column}: the piece {:?} starts at {} where the one before it reaches {reached} {}",
                        piece.range,
                        piece.x,
                        facts(text)
                    );
                    for glyph in piece.line.runs.iter().flat_map(|run| run.glyphs.iter()) {
                        let at = piece.range.start + glyph.index;
                        let character = text[at..].chars().next();
                        if at >= row.range.start + kept
                            || character
                                .is_some_and(|c| matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}'))
                        {
                            continue;
                        }
                        let x = piece.x + f32::from(glyph.position.x) - piece.shift;
                        assert!(
                            (-0.01..=column + 0.01).contains(&x),
                            "{text:?} at {column}: a glyph of {:?} is at {x} {}",
                            row.range,
                            facts(text)
                        );
                        reached = reached.max(x);
                        first_ink = first_ink.min(x);
                    }
                }
                assert!(
                    first_ink == f32::MAX || first_ink.abs() <= FIRST_INK_REACH,
                    "{text:?} at {column}: the text of {:?} starts at {first_ink}, not at the row's origin {}",
                    row.range,
                    facts(text)
                );
            }
        });
    }
    Mixed {
        pieced,
        out_of_order,
    }
}

/// How far from the origin of its row the first letter of a row may be drawn,
/// in logical pixels: the shaper gives some glyphs a pen position of its own.
const FIRST_INK_REACH: f32 = 0.1;

const WIDTHS: [f32; 12] = [
    60.0, 90.0, 120.0, 160.0, 200.0, 240.0, 300.0, 360.0, 420.0, 500.0, 600.0, 700.0,
];

#[test]
fn english_with_a_hebrew_phrase_that_crosses_a_row_end_stays_in_the_column() {
    let mut cases = Cases::new();
    let text = format!(
        "She read the sign that said {} above the door of the old stone arch while the bells rang.",
        hebrew(5).trim_end()
    );
    check_mixed_rows(&mut cases, &text, &WIDTHS)
        .assert_cut_in_pieces(&mut cases, "a phrase cut by a row end");
    cases.finish("english_with_a_hebrew_phrase_that_crosses_a_row_end_stays_in_the_column");
}

#[test]
fn hebrew_with_a_year_stays_in_the_column() {
    let mut cases = Cases::new();
    let text = format!("{}2024 {}", hebrew(4), hebrew(4).trim_end());
    check_mixed_rows(&mut cases, &text, &WIDTHS);
    check_mixed_rows(
        &mut cases,
        &format!("{}in 1999 and 2024, {}", hebrew(3), hebrew(3)),
        &WIDTHS,
    );
    cases.finish("hebrew_with_a_year_stays_in_the_column");
}

#[test]
fn a_line_that_starts_with_spaces_before_right_to_left_text_stays_in_the_column() {
    let mut cases = Cases::new();
    for lead in ["  ", " ", "\u{a0}\u{a0}", "\u{2005}"] {
        check_mixed_rows(&mut cases, &format!("{lead}{}", hebrew(10)), &WIDTHS);
        check_mixed_rows(&mut cases, &format!("{lead}{}", arabic(10)), &WIDTHS);
    }
    cases.finish("a_line_that_starts_with_spaces_before_right_to_left_text_stays_in_the_column");
}

#[test]
fn arabic_then_english_stays_in_the_column() {
    let mut cases = Cases::new();
    let text = format!(
        "{}then the sentence goes on in English for long enough to take several rows.",
        arabic(5)
    );
    check_mixed_rows(&mut cases, &text, &WIDTHS)
        .assert_cut_in_pieces(&mut cases, "Arabic then English");
    cases.finish("arabic_then_english_stays_in_the_column");
}

#[test]
fn letters_that_no_font_has_stay_in_the_column() {
    let mut cases = Cases::new();
    // The code points are not assigned, so every font draws the box for a
    // missing glyph. This is what a machine without a Hebrew or an Arabic font
    // draws for those letters, and what the other tests of mixed text see
    // there: the glyphs come in the order of the bytes, and then a row is one
    // piece.
    for text in [
        format!(
            "English then {}and the sentence goes on in English to take several rows.",
            tofu(5)
        ),
        format!("{}then the English, wrapping the row.", tofu(6)),
        format!("  {}", tofu(10)),
        format!("{}and {}and {}", tofu(3), tofu(2), tofu(4)),
    ] {
        let mixed = check_mixed_rows(&mut cases, &text, &WIDTHS);
        cases.assert(String::new, || {
            assert!(
                mixed.out_of_order || mixed.pieced == 0,
                "{text:?}: a line in the order of its bytes is drawn in one piece per row"
            );
        });
    }
    cases.finish("letters_that_no_font_has_stay_in_the_column");
}

#[test]
fn an_arabic_letter_mark_before_english_moves_no_row_to_the_right() {
    let mut cases = Cases::new();
    for text in [
        "\u{61c}text and more words follow here to wrap the row over several rows".to_owned(),
        "words then \u{61c}text and more words follow here to wrap the row over several rows"
            .to_owned(),
        format!(
            "{}\u{61c}text and more words follow here, then {}",
            hebrew(3),
            arabic(3)
        ),
        format!(
            "\u{200f}text {}\u{200e}text again and more words to wrap",
            arabic(4)
        ),
    ] {
        check_mixed_rows(&mut cases, &text, &WIDTHS);
    }
    cases.finish("an_arabic_letter_mark_before_english_moves_no_row_to_the_right");
}

// Selection fills and the caret bar.

use estel_ui::prose::nav::Pos;
use estel_ui::prose::place::Selection;

fn marked(
    scenes: &[(&str, f32)],
    theme_name: ThemeName,
    selection: Option<Selection<Pos>>,
    caret: Option<Pos>,
) -> (FrameRows, Vec<estel_ui::prose::layout::BlockLayout>) {
    let system = text_system();
    let theme = Theme::new(theme_name);
    let ctx = LayoutContext {
        text: &system,
        typography: &Typography::STANDARD,
        family: estel_ui::prose::layout::PROSE_FONT,
        style: ParagraphStyle::WebSerialBlock,
        theme: &theme,
        column: COLUMN,
        notes: estel_ui::prose::notes::Notes::OFF,
    };
    let mut builder = FrameBuilder::new(&ctx, PANE, 4000.0);
    builder.mark(selection, caret);
    let mut layouts = Vec::new();
    for (slot, (markdown, top)) in scenes.iter().enumerate() {
        let blocks: Vec<_> = blocks_of(markdown)
            .iter()
            .map(|block| Rc::new(layout_block(block, &ctx)))
            .collect();
        layouts.extend(blocks.iter().map(|block| (**block).clone()));
        let scene: SceneLayout =
            layout_scene(blocks, slot == 0, false, &format!("Scene {slot}"), &ctx);
        builder.add_scene(slot, *top, &scene);
    }
    (builder.finish(), layouts)
}

fn fills(frame: &FrameRows) -> Vec<(f32, f32, f32, f32)> {
    frame
        .items()
        .iter()
        .filter_map(|item| match item {
            PaintItem::Fill {
                left,
                top,
                right,
                bottom,
                ..
            } => Some((*left, *top, *right, *bottom)),
            _ => None,
        })
        .collect()
}

fn pos(scene: usize, block: usize, byte: usize) -> Pos {
    Pos::at(scene, block, byte)
}

const LONG: &str = "The lantern was lit by the old road and she remembered the quiet river, \
    the bridge and the window that gathered the morning light across the empty field.\n";

#[test]
fn a_selection_inside_one_row_is_one_fill_the_height_of_the_row() {
    let (frame, _) = marked(
        &[("Some words here.\n", 40.0)],
        ThemeName::SlateDark,
        Some(Selection {
            anchor: pos(0, 0, 5),
            head: pos(0, 0, 10),
        }),
        None,
    );
    let found = fills(&frame);
    assert_eq!(found.len(), 1);
    let row = &frame.rows()[0];
    let (left, top, right, bottom) = found[0];
    assert!(left > row.x && right > left && right < row.x + row.width);
    near(top, row.y);
    near(bottom, row.y + row.height);
}

#[test]
fn a_selection_over_several_rows_has_a_fill_for_each_that_meets_the_next_exactly() {
    let (frame, _) = marked(
        &[(LONG, 40.0)],
        ThemeName::SlateDark,
        Some(Selection {
            anchor: pos(0, 0, 20),
            head: pos(0, 0, 150),
        }),
        None,
    );
    let found = fills(&frame);
    assert!(found.len() >= 2, "{found:?}");
    for pair in found.windows(2) {
        assert_eq!(pair[0].3, pair[1].1, "the rows meet to the last bit");
        // At every display scale the edges land on the same device pixel.
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            assert_eq!((pair[0].3 * scale).round(), (pair[1].1 * scale).round());
        }
    }
    // The first row is filled from the start of the selection and the last to
    // its end; the rows in between from the start of the row.
    let rows = frame.rows();
    assert!(found[0].0 > rows[0].x);
    near(found[1].0, rows[1].x);
    assert!(
        found.last().expect("a fill").2 < rows[found.len() - 1].x + rows[found.len() - 1].width
    );
}

#[test]
fn fills_of_one_selection_never_overlap_and_come_before_the_text() {
    let (frame, _) = marked(
        &[
            (LONG, 40.0),
            ("Second scene text goes here.\n\nAnd more.\n", 400.0),
        ],
        ThemeName::WarmLight,
        Some(Selection {
            anchor: pos(0, 0, 3),
            head: pos(1, 1, 3),
        }),
        None,
    );
    let found = fills(&frame);
    for (index, a) in found.iter().enumerate() {
        for b in &found[index + 1..] {
            let apart = a.2 <= b.0 || b.2 <= a.0 || a.3 <= b.1 || b.3 <= a.1;
            assert!(apart, "{a:?} overlaps {b:?}");
        }
    }
    let items = frame.items();
    let last_fill = items
        .iter()
        .rposition(|item| matches!(item, PaintItem::Fill { .. }))
        .expect("a fill");
    // The text of the last selected row is the first text after its fills.
    assert!(matches!(
        items.get(last_fill + 1),
        Some(PaintItem::Text { .. })
    ));
}

#[test]
fn nothing_is_filled_between_blocks_for_a_divider_or_for_an_empty_block() {
    let (frame, _) = marked(
        &[("First.\n\nSecond.\n", 40.0), ("Third.\n", 300.0)],
        ThemeName::SlateDark,
        Some(Selection {
            anchor: pos(0, 0, 0),
            head: pos(1, 0, 6),
        }),
        None,
    );
    let found = fills(&frame);
    let rows = frame.rows();
    // One fill for each of the three rows of text and none for the divider row.
    assert_eq!(found.len(), 3, "{found:?}");
    for (fill, row) in found
        .iter()
        .zip(rows.iter().filter(|row| row.block.is_some()))
    {
        near(fill.1, row.y);
        near(fill.3, row.y + row.height);
    }
    // The space between the first two blocks has no fill.
    assert!(found[0].3 < found[1].1);
}

#[test]
fn the_fill_takes_the_selection_colour_of_each_theme() {
    for name in ThemeName::ALL {
        let (frame, _) = marked(
            &[("Words.\n", 40.0)],
            name,
            Some(Selection {
                anchor: pos(0, 0, 0),
                head: pos(0, 0, 4),
            }),
            None,
        );
        let color = frame.items().iter().find_map(|item| match item {
            PaintItem::Fill { color, .. } => Some(*color),
            _ => None,
        });
        let expected = gpui_kit::Hsla::from(Theme::new(name).color(Token::SelectionBg).rgba());
        assert_eq!(color, Some(expected), "{name:?}");
    }
}

#[test]
fn a_caret_is_a_bar_of_the_designed_size_at_the_baseline_of_its_own_row() {
    let t = Typography::STANDARD;
    for (markdown, kind) in [
        ("Body text of a paragraph.\n", RowKind::Paragraph),
        ("# A heading\n", RowKind::Heading(1)),
        ("> A quoted line\n", RowKind::Quote),
    ] {
        let (frame, layouts) = marked(
            &[(markdown, 40.0)],
            ThemeName::SlateDark,
            None,
            Some(pos(0, 0, 2)),
        );
        let row = &layouts[0].rows[0];
        assert_eq!(layouts[0].kind, kind);
        let bars: Vec<_> = frame
            .items()
            .iter()
            .filter_map(|item| match item {
                PaintItem::Rect {
                    x,
                    y,
                    width,
                    height,
                    ..
                } if *width == t.caret_width => Some((*x, *y, *height)),
                _ => None,
            })
            .collect();
        assert_eq!(bars.len(), 1, "{kind:?}");
        let (x, y, height) = bars[0];
        near(height, t.caret_height_em * row.size);
        let line = &row.pieces[0].line;
        let (ascent, descent) = (f32::from(line.ascent), f32::from(line.descent));
        let baseline = frame.rows()[0].y + (row.height - ascent - descent) / 2.0 + ascent;
        near(y, baseline - t.caret_above_baseline_em * row.size);
        near(y + height, baseline + t.caret_below_baseline_em * row.size);
        assert!(x > frame.rows()[0].x, "after two letters, not at the start");
    }
}

#[test]
fn the_caret_takes_the_text_colour_of_each_theme() {
    for name in ThemeName::ALL {
        let (frame, _) = marked(&[("Words.\n", 40.0)], name, None, Some(pos(0, 0, 0)));
        let color = frame.items().iter().find_map(|item| match item {
            PaintItem::Rect { color, .. } => Some(*color),
            _ => None,
        });
        let expected = gpui_kit::Hsla::from(Theme::new(name).color(Token::TextPrimary).rgba());
        assert_eq!(color, Some(expected), "{name:?}");
    }
}

#[test]
fn the_caret_of_an_empty_row_is_at_its_start_and_the_scene_breaks_at_its_mark() {
    let block =
        estel_core::Block::new(estel_core::BlockId(1), estel_core::BlockKind::Paragraph, "");
    let system = text_system();
    let theme = Theme::new(ThemeName::SlateDark);
    let ctx = LayoutContext {
        text: &system,
        typography: &Typography::STANDARD,
        family: estel_ui::prose::layout::PROSE_FONT,
        style: ParagraphStyle::BookIndent,
        theme: &theme,
        column: COLUMN,
        notes: estel_ui::prose::notes::Notes::OFF,
    };
    let mut builder = FrameBuilder::new(&ctx, PANE, 4000.0);
    builder.mark(None, Some(pos(0, 0, 0)));
    let empty = Rc::new(layout_block(&block, &ctx));
    let row_x = empty.rows[0].x;
    let scene = layout_scene(vec![empty], true, false, "S", &ctx);
    builder.add_scene(0, 40.0, &scene);
    let frame = builder.finish();
    let bar = frame
        .items()
        .iter()
        .find_map(|item| match item {
            PaintItem::Rect { x, .. } => Some(*x),
            _ => None,
        })
        .expect("a caret");
    near(bar, 100.0 + row_x);
    assert!(row_x > 0.0, "indented");

    let (frame, _) = marked(
        &[("Before.\n\n---\n\nAfter.\n", 40.0)],
        ThemeName::SlateDark,
        None,
        Some(pos(0, 1, 0)),
    );
    let mark = frame
        .rows()
        .iter()
        .find(|row| row.kind == RowKind::SceneBreak)
        .expect("a scene break");
    let bar = frame
        .items()
        .iter()
        .find_map(|item| match item {
            PaintItem::Rect { x, .. } => Some(*x),
            _ => None,
        })
        .expect("a caret");
    near(bar, mark.x);
}

const WITH_BREAK: &str = "Before the break.\n\n---\n\nAfter the break.\n";

fn break_row(frame: &FrameRows) -> estel_ui::prose::frame::RowGeometry {
    frame
        .rows()
        .iter()
        .find(|row| row.kind == RowKind::SceneBreak)
        .expect("a scene break row")
        .clone()
}

#[test]
fn a_selection_over_a_scene_break_fills_the_drawn_mark_for_the_whole_row_pitch() {
    let (frame, _) = marked(
        &[(WITH_BREAK, 40.0)],
        ThemeName::SlateDark,
        Some(Selection {
            anchor: pos(0, 0, 3),
            head: pos(0, 2, 5),
        }),
        None,
    );
    let row = break_row(&frame);
    let on_row: Vec<_> = fills(&frame)
        .into_iter()
        .filter(|(_, top, _, bottom)| *top >= row.y - 0.01 && *bottom <= row.y + row.height + 0.01)
        .collect();
    assert_eq!(on_row.len(), 1, "one fill on the mark's row");
    let (left, top, right, bottom) = on_row[0];
    near(left, row.x);
    near(right, row.x + row.width);
    near(top, row.y);
    near(bottom, row.y + row.height);
    // It is behind the mark, and nothing overlaps.
    let found = fills(&frame);
    for (index, a) in found.iter().enumerate() {
        for b in &found[index + 1..] {
            let apart = a.2 <= b.0 || b.2 <= a.0 || a.3 <= b.1 || b.3 <= a.1;
            assert!(apart, "{a:?} overlaps {b:?}");
        }
    }
}

#[test]
fn a_selection_that_starts_at_the_break_fills_it_and_one_that_ends_at_it_does_not() {
    let starts = marked(
        &[(WITH_BREAK, 40.0)],
        ThemeName::SlateDark,
        Some(Selection {
            anchor: pos(0, 1, 0),
            head: pos(0, 2, 4),
        }),
        None,
    )
    .0;
    let row = break_row(&starts);
    assert!(
        fills(&starts)
            .iter()
            .any(|(left, top, ..)| (*left - row.x).abs() < 0.01 && (*top - row.y).abs() < 0.01),
        "the mark is filled when the selection starts at it"
    );
    let ends = marked(
        &[(WITH_BREAK, 40.0)],
        ThemeName::SlateDark,
        Some(Selection {
            anchor: pos(0, 0, 3),
            head: pos(0, 1, 0),
        }),
        None,
    )
    .0;
    let row = break_row(&ends);
    assert!(
        !fills(&ends)
            .iter()
            .any(|(_, top, _, bottom)| *top >= row.y - 0.01 && *bottom <= row.y + row.height + 0.01),
        "the mark is left out when the selection ends before it"
    );
}

/// What a frame draws for the caret: the left edge of each bar the width of
/// the caret.
fn caret_bars(frame: &FrameRows) -> Vec<f32> {
    frame
        .items()
        .iter()
        .filter_map(|item| match item {
            PaintItem::Rect { x, width, .. } if *width == Typography::STANDARD.caret_width => {
                Some(*x)
            }
            _ => None,
        })
        .collect()
}

/// Where the glyphs of a row that start at bytes of `selected` are drawn, from
/// the left of the pane. The glyphs are read whatever order the platform lists
/// them in.
fn glyph_starts_in(
    layout: &estel_ui::prose::layout::BlockLayout,
    frame: &FrameRows,
    row: usize,
    selected: &std::ops::Range<usize>,
) -> (Vec<f32>, Vec<f32>) {
    let geometry = &frame.rows()[row];
    let (mut inside, mut outside) = (Vec::new(), Vec::new());
    for piece in &layout.rows[row].pieces {
        for glyph in piece.line.runs.iter().flat_map(|run| run.glyphs.iter()) {
            let byte = piece.range.start + glyph.index;
            let text = &layout.rows[row].text[byte - layout.rows[row].range.start..];
            if text.starts_with(' ') {
                continue;
            }
            let x = geometry.x + piece.x - piece.shift + f32::from(glyph.position.x);
            if selected.contains(&byte) {
                inside.push(x);
            } else {
                outside.push(x);
            }
        }
    }
    (inside, outside)
}

#[test]
fn a_wrapped_right_to_left_paragraph_is_filled_and_carried_where_its_ink_is() {
    let space = f32::from(body_line(&text_system(), " ").width());
    let mut cases = Cases::new();
    for (name, text) in [("Hebrew", hebrew(12)), ("Arabic", arabic(12))] {
        let markdown = format!("{text}\n");
        let select = |from: usize, to: usize| {
            marked(
                &[(&markdown, 40.0)],
                ThemeName::SlateDark,
                Some(Selection {
                    anchor: pos(0, 0, from),
                    head: pos(0, 0, to),
                }),
                None,
            )
        };
        let (plain, layouts) = select(0, 0);
        let rows = plain.rows().to_vec();
        let layout = &layouts[0];
        cases.assert(String::new, || {
            assert!(rows.len() >= 3, "{name} wraps over three rows or more");
        });
        let end = rows.last().expect("a row").range.end;

        // The whole paragraph selected: each row's fill is its inked extent.
        let (frame, _) = select(0, end);
        let found = fills(&frame);
        for (index, row) in rows.iter().enumerate() {
            cases.assert(
                || format!("{name}, whole paragraph, row {index} of {}", rows.len()),
                || {
                    let ours: Vec<_> = found
                        .iter()
                        .filter(|fill| (fill.1 - row.y).abs() < 0.01)
                        .collect();
                    assert_eq!(ours.len(), 1, "one fill for the row: {found:?}");
                    let (left, _, right, _) = *ours[0];
                    let last = index + 1 == rows.len();
                    let allowance = if last { 0.01 } else { space + 0.01 };
                    assert!(
                        (left - row.x).abs() < 0.01,
                        "the fill starts at {left}, the row's ink at {}",
                        row.x
                    );
                    assert!(
                        right >= row.x + row.width - 0.01,
                        "the fill ends at {right}, short of the ink's end {}",
                        row.x + row.width
                    );
                    assert!(
                        right <= row.x + row.width + allowance,
                        "the fill ends at {right}, past the ink's end {}",
                        row.x + row.width
                    );
                },
            );
        }

        // The caret at the start of a row is at the right edge of its ink, and
        // at the end of the row before it, at the left edge of its ink.
        for (index, row) in rows.iter().enumerate() {
            cases.assert(
                || format!("{name}, the caret at the start of row {index}"),
                || {
                    let (frame, _) = marked(
                        &[(&markdown, 40.0)],
                        ThemeName::SlateDark,
                        None,
                        Some(pos(0, 0, row.range.start)),
                    );
                    let bars = caret_bars(&frame);
                    assert_eq!(bars.len(), 1, "one caret: {bars:?}");
                    near(bars[0], row.x + row.width);
                },
            );
            if index == 0 {
                continue;
            }
            let before = &rows[index - 1];
            cases.assert(
                || format!("{name}, the caret at the end of row {}", index - 1),
                || {
                    let upstream = estel_ui::prose::nav::Pos {
                        upstream: true,
                        ..pos(0, 0, row.range.start)
                    };
                    let (frame, _) = marked(
                        &[(&markdown, 40.0)],
                        ThemeName::SlateDark,
                        None,
                        Some(upstream),
                    );
                    let bars = caret_bars(&frame);
                    assert_eq!(bars.len(), 1, "one caret: {bars:?}");
                    near(bars[0], before.x);
                },
            );
        }

        // One letter at the start of a row has a fill over its own glyph.
        for (index, row) in rows.iter().enumerate() {
            cases.assert(
                || format!("{name}, the first letter of row {index}"),
                || {
                    let first = layout.rows[index].text.chars().next().expect("a letter");
                    let to = row.range.start + first.len_utf8();
                    let (frame, _) = select(row.range.start, to);
                    let found = fills(&frame);
                    assert_eq!(found.len(), 1, "one fill: {found:?}");
                    let (left, _, right, _) = found[0];
                    near(right, row.x + row.width);
                    assert!(right - left > 2.0, "the letter is filled: {left}..{right}");
                    let (inside, _) =
                        glyph_starts_in(layout, &frame, index, &(row.range.start..to));
                    assert!(
                        inside.iter().all(|x| *x + 1.0 > left && *x + 1.0 < right),
                        "the glyph at {inside:?} is in the fill {left}..{right}"
                    );
                },
            );
        }

        // A selection inside one row, and one over a row's end, cover the
        // glyphs of their bytes and no others.
        let word_starts = |row: &estel_ui::prose::frame::RowGeometry| -> Vec<usize> {
            let mut starts = vec![row.range.start];
            starts.extend(
                markdown[row.range.clone()]
                    .match_indices(' ')
                    .map(|(at, _)| row.range.start + at + 1)
                    .filter(|at| *at < row.range.end),
            );
            starts
        };
        let middle = &rows[1];
        let words = word_starts(middle);
        let next = word_starts(&rows[2]);
        let spans = [
            ("inside a row", words[1], words[3]),
            ("over a row end", words[2], next[2]),
        ];
        for (what, from, to) in spans {
            cases.assert(
                || format!("{name}, a selection {what}, bytes {from}..{to}"),
                || {
                    let (frame, layouts) = select(from, to);
                    let found = fills(&frame);
                    for (index, row) in frame.rows().iter().enumerate() {
                        let selected = from..to;
                        let (inside, outside) =
                            glyph_starts_in(&layouts[0], &frame, index, &selected);
                        let ours: Vec<_> = found
                            .iter()
                            .filter(|fill| (fill.1 - row.y).abs() < 0.01)
                            .collect();
                        let covered = |x: f32| ours.iter().any(|fill| fill.0 <= x && x <= fill.2);
                        for x in inside {
                            assert!(
                                covered(x + 1.0),
                                "row {index}: the glyph at {x} is not filled: {ours:?}"
                            );
                        }
                        for x in outside {
                            assert!(
                                !covered(x + 1.0),
                                "row {index}: the glyph at {x} is filled: {ours:?}"
                            );
                        }
                        for fill in ours {
                            assert!(
                                fill.0 >= row.x - 0.01
                                    && fill.2 <= row.x + row.width + space + 0.01,
                                "row {index}: the fill {fill:?} is outside the ink {}..{}",
                                row.x,
                                row.x + row.width
                            );
                        }
                    }
                },
            );
        }
    }
    cases.finish("a_wrapped_right_to_left_paragraph_is_filled_and_carried_where_its_ink_is");
}

#[test]
fn the_caret_at_the_end_of_a_mixed_row_that_ends_in_spaces_is_after_them() {
    let space = f32::from(body_line(&text_system(), " ").width());
    let phrase = format!(
        "The lantern road was quiet {}and the river ran past the old bridge ",
        hebrew(1)
    );
    let markdown = format!("{}\n", phrase.repeat(6));
    let (frame, layouts) = marked(&[(&markdown, 40.0)], ThemeName::SlateDark, None, None);
    let layout = &layouts[0];
    let mut cases = Cases::new();
    let mut tried = 0;
    for (index, row) in layout.rows.iter().enumerate() {
        let shown = row.text.trim_end_matches(' ');
        let spaces = row.text.len() - shown.len();
        let ends_in_english = shown
            .chars()
            .last()
            .is_some_and(|c| c.is_ascii_alphabetic());
        if row.pieces.len() < 2 || spaces == 0 || !ends_in_english || index + 1 == layout.rows.len()
        {
            continue;
        }
        tried += 1;
        let geometry = frame.rows()[index].clone();
        cases.assert(
            || format!("row {index} {:?}", row.text),
            || {
                // The caret at the start of the next row, taken upstream, is
                // drawn at the end of this one.
                let next = layout.rows[index + 1].range.start;
                let upstream = estel_ui::prose::nav::Pos {
                    upstream: true,
                    ..pos(0, 0, next)
                };
                let (frame, _) = marked(
                    &[(&markdown, 40.0)],
                    ThemeName::SlateDark,
                    None,
                    Some(upstream),
                );
                let bars = caret_bars(&frame);
                assert_eq!(bars.len(), 1, "one caret: {bars:?}");
                let want = geometry.x + geometry.width + spaces as f32 * space;
                assert!(
                    (bars[0] - want).abs() < 0.1,
                    "the caret is at {}, after the {spaces} space(s) it is at {want}",
                    bars[0]
                );
            },
        );
    }
    cases.assert(String::new, || {
        assert!(
            tried >= 2,
            "{tried} rows of a mixed line end in English and spaces"
        );
    });
    cases.finish("the_caret_at_the_end_of_a_mixed_row_that_ends_in_spaces_is_after_them");
}
