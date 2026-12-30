//! How one block becomes rows: fonts, sizes, line heights, margins, marks,
//! forced breaks and tabs.

use estel_core::Block;
use estel_ui::prose::layout::{BlockLayout, LayoutContext, RowKind, layout_block};
use estel_ui::prose::typography::{ParagraphStyle, Typography};
use estel_ui::theme::{Theme, ThemeName};
use gpui_kit::{FontId, WindowTextSystem};

use super::common::{blocks_of, font_of, text_system};

const COLUMN: f32 = 700.0;

fn near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.01,
        "{actual} is not {expected}"
    );
}

fn layout_in(
    system: &WindowTextSystem,
    block: &Block,
    style: ParagraphStyle,
    column: f32,
) -> BlockLayout {
    let theme = Theme::new(ThemeName::SlateDark);
    layout_block(
        block,
        &LayoutContext {
            text: system,
            typography: &Typography::STANDARD,
            family: estel_ui::prose::layout::PROSE_FONT,
            style,
            theme: &theme,
            column,
            notes: estel_ui::prose::notes::Notes::OFF,
        },
    )
}

fn layout_of(markdown: &str) -> (std::rc::Rc<WindowTextSystem>, BlockLayout) {
    let system = text_system();
    let blocks = blocks_of(markdown);
    let layout = layout_in(&system, &blocks[0], ParagraphStyle::WebSerialBlock, COLUMN);
    (system, layout)
}

/// The font GPUI settles on for a request. A family that is not installed
/// would fall back to one stand-in font, which the test of the four cuts
/// below catches because it would give them all one id.
fn font_id(system: &WindowTextSystem, family: &str, weight: f32, italic: bool) -> FontId {
    system.resolve_font(&font_of(family, weight, italic))
}

/// The fonts a row's line is drawn in, one after the other. A text system may
/// split a stretch of one font into several runs or not, so neighbours of the
/// same font count once.
fn fonts_of(row: &estel_ui::prose::layout::VisualRow) -> Vec<FontId> {
    let mut fonts: Vec<FontId> = row.pieces[0]
        .line
        .runs
        .iter()
        .map(|run| run.font_id)
        .collect();
    fonts.dedup();
    fonts
}

/// The font the glyph of the character at `byte` of a row's line is drawn in.
fn font_at(row: &estel_ui::prose::layout::VisualRow, byte: usize) -> FontId {
    row.pieces[0]
        .line
        .runs
        .iter()
        .find(|run| run.glyphs.iter().any(|glyph| glyph.index == byte))
        .unwrap_or_else(|| panic!("a glyph for byte {byte} of {:?}", row.text))
        .font_id
}

#[test]
fn a_paragraph_is_merriweather_400_at_16_5_with_a_line_height_of_28_875() {
    let (system, layout) = layout_of("A short paragraph.\n");
    assert_eq!(layout.kind, RowKind::Paragraph);
    let row = &layout.rows[0];
    assert_eq!(
        fonts_of(row),
        [font_id(&system, "Merriweather", 400.0, false)]
    );
    near(f32::from(row.pieces[0].line.font_size), 16.5);
    near(row.height, 28.875);
    near(layout.content_height, 28.875);
    near(layout.margin_top, 0.0);
    near(layout.margin_bottom, 14.025);
}

#[test]
fn the_bundled_cuts_are_four_different_fonts() {
    let system = text_system();
    let mut ids: Vec<FontId> = [(400.0, false), (400.0, true), (700.0, false), (700.0, true)]
        .into_iter()
        .map(|(weight, italic)| font_id(&system, "Merriweather", weight, italic))
        .collect();
    ids.push(font_id(&system, "JetBrains Mono", 400.0, false));
    ids.push(font_id(&system, "Inter", 500.0, false));
    ids.sort_by_key(|id| id.0);
    ids.dedup();
    assert_eq!(ids.len(), 6);
}

#[test]
fn headings_are_bold_at_24_20_and_17_5_with_their_line_heights_and_margins() {
    for (markdown, size, line, above, below) in [
        ("# One\n", 24.0, 32.4, 33.6, 12.0),
        ("## Two\n", 20.0, 27.0, 28.0, 10.0),
        ("### Three\n", 17.5, 23.625, 24.5, 8.75),
    ] {
        let (system, layout) = layout_of(markdown);
        let row = &layout.rows[0];
        assert_eq!(
            fonts_of(row),
            [font_id(&system, "Merriweather", 700.0, false)],
            "{markdown}"
        );
        near(f32::from(row.pieces[0].line.font_size), size);
        near(row.height, line);
        near(layout.margin_top, above);
        near(layout.margin_bottom, below);
    }
}

#[test]
fn a_heading_with_an_italic_mark_is_bold_italic() {
    let (system, layout) = layout_of("## Two *slanted* words\n");
    let bold_italic = font_id(&system, "Merriweather", 700.0, true);
    let bold = font_id(&system, "Merriweather", 700.0, false);
    assert_eq!(fonts_of(&layout.rows[0]), [bold, bold_italic, bold]);
}

#[test]
fn a_setext_heading_is_drawn_as_the_second_level() {
    let (_, layout) = layout_of("Under line\n----------\n");
    assert_eq!(layout.kind, RowKind::Heading(2));
}

#[test]
fn a_quote_is_italic_16_with_a_line_height_of_27_2_and_text_from_18() {
    let (system, layout) = layout_of("> Said once.\n");
    assert_eq!(layout.kind, RowKind::Quote);
    assert!(layout.rule);
    let row = &layout.rows[0];
    assert_eq!(
        fonts_of(row),
        [font_id(&system, "Merriweather", 400.0, true)]
    );
    near(f32::from(row.pieces[0].line.font_size), 16.0);
    near(row.height, 27.2);
    near(row.x, 18.0);
    near(layout.margin_bottom, 14.025);
}

#[test]
fn in_a_quote_an_italic_mark_stays_italic_and_a_bold_mark_is_bold_italic() {
    let (system, layout) = layout_of("> plain *slanted* and **strong** end\n");
    let italic = font_id(&system, "Merriweather", 400.0, true);
    let bold_italic = font_id(&system, "Merriweather", 700.0, true);
    // The italic mark changes nothing, so the runs around the bold one merge.
    assert_eq!(fonts_of(&layout.rows[0]), [italic, bold_italic, italic]);
}

#[test]
fn a_quote_wraps_where_its_text_width_ends_not_at_the_column() {
    let system = text_system();
    let blocks = blocks_of(&format!("> {}\n", "word ".repeat(80)));
    let layout = layout_in(&system, &blocks[0], ParagraphStyle::WebSerialBlock, COLUMN);
    assert!(layout.rows.len() > 2);
    for row in &layout.rows {
        near(row.x, 18.0);
        assert!(row.width <= COLUMN - 18.0 + 0.01);
    }
}

#[test]
fn a_list_item_sits_in_from_the_column_by_depth_and_has_a_marker() {
    let system = text_system();
    let blocks = blocks_of("- one\n  - two\n    - three\n");
    assert_eq!(blocks.len(), 3);
    for (block, text_x) in blocks.iter().zip([24.75, 49.5, 74.25]) {
        let layout = layout_in(&system, block, ParagraphStyle::WebSerialBlock, COLUMN);
        assert_eq!(layout.kind, RowKind::ListItem);
        let row = &layout.rows[0];
        near(row.x, text_x);
        near(row.height, 28.875);
        near(layout.margin_bottom, 4.95);
        let marker = layout.marker.as_ref().expect("a marker");
        assert_eq!(&*marker.line.text, "\u{2022}");
        // It ends 8.25 px before the text.
        near(marker.x + f32::from(marker.line.width()), text_x - 8.25);
    }
}

#[test]
fn a_wide_number_runs_out_to_the_left_and_the_text_does_not_move() {
    let system = text_system();
    let blocks = blocks_of("100. hundredth\n");
    let layout = layout_in(&system, &blocks[0], ParagraphStyle::WebSerialBlock, COLUMN);
    let marker = layout.marker.as_ref().expect("a marker");
    assert_eq!(&*marker.line.text, "100.");
    assert!(marker.x < 0.0, "the number reaches into the padding");
    near(layout.rows[0].x, 24.75);
    near(marker.x + f32::from(marker.line.width()), 24.75 - 8.25);
}

#[test]
fn a_raw_block_is_jetbrains_mono_13_5_and_keeps_its_lines_and_spaces() {
    let system = text_system();
    let blocks = blocks_of("```\nfn main() {\n    let x = 1;\n}\n```\n");
    let layout = layout_in(&system, &blocks[0], ParagraphStyle::WebSerialBlock, COLUMN);
    assert_eq!(layout.kind, RowKind::Raw);
    let texts: Vec<&str> = layout
        .rows
        .iter()
        .map(|row| &*row.pieces[0].line.text)
        .collect();
    assert_eq!(
        texts,
        ["```", "fn main() {", "    let x = 1;", "}", "```"],
        "exact source lines with their leading spaces"
    );
    for row in &layout.rows {
        assert_eq!(
            fonts_of(row),
            [font_id(&system, "JetBrains Mono", 400.0, false)]
        );
        near(f32::from(row.pieces[0].line.font_size), 13.5);
        near(row.height, 23.625);
    }
    near(layout.margin_bottom, 14.025);
}

#[test]
fn a_heading_deeper_than_three_shows_as_its_source() {
    let system = text_system();
    let blocks = blocks_of("#### Four\n");
    let layout = layout_in(&system, &blocks[0], ParagraphStyle::WebSerialBlock, COLUMN);
    assert_eq!(layout.kind, RowKind::Raw);
    assert_eq!(&*layout.rows[0].pieces[0].line.text, "#### Four");
}

#[test]
fn the_scene_break_is_three_asterisks_centred_and_muted() {
    let system = text_system();
    let blocks = blocks_of("Before.\n\n---\n\nAfter.\n");
    let layout = layout_in(&system, &blocks[1], ParagraphStyle::WebSerialBlock, COLUMN);
    assert_eq!(layout.kind, RowKind::SceneBreak);
    let row = &layout.rows[0];
    assert_eq!(&*row.pieces[0].line.text, "* * *");
    near(row.height, 28.875);
    near(row.x * 2.0 + row.width, COLUMN);
    near(layout.margin_bottom, 14.025);
}

#[test]
fn bold_italic_and_strikethrough_marks_use_the_bundled_cuts() {
    let (system, layout) = layout_of("a **b** *i* ***bi*** ~~s~~ z\n");
    let regular = font_id(&system, "Merriweather", 400.0, false);
    let bold = font_id(&system, "Merriweather", 700.0, false);
    let italic = font_id(&system, "Merriweather", 400.0, true);
    let both = font_id(&system, "Merriweather", 700.0, true);
    let row = &layout.rows[0];
    assert_eq!(&*row.pieces[0].line.text, "a b i bi s z");
    // The font of each character: the struck one is drawn in the cut it would
    // have without the mark.
    for (byte, want) in [
        (0, regular),
        (2, bold),
        (4, italic),
        (6, both),
        (7, both),
        (9, regular),
        (11, regular),
    ] {
        assert_eq!(font_at(row, byte), want, "byte {byte}");
    }
    assert_eq!(
        fonts_of(row),
        [regular, bold, regular, italic, regular, both, regular]
    );
}

#[test]
fn a_mark_that_crosses_a_row_cut_keeps_its_style_on_both_rows() {
    let system = text_system();
    let blocks = blocks_of(&format!(
        "plain **{}** plain\n",
        "bold words that go on and on ".repeat(6).trim_end()
    ));
    let layout = layout_in(&system, &blocks[0], ParagraphStyle::WebSerialBlock, 300.0);
    let bold = font_id(&system, "Merriweather", 700.0, false);
    assert!(layout.rows.len() >= 3);
    let middle = &layout.rows[1];
    assert_eq!(
        fonts_of(middle),
        [bold],
        "a row inside the mark is all bold"
    );
    assert!(
        layout.rows[0].pieces[0]
            .line
            .runs
            .iter()
            .any(|run| run.font_id == bold)
    );
}

#[test]
fn a_forced_break_starts_a_new_row_without_an_indent_even_in_book_indent() {
    let system = text_system();
    let blocks = blocks_of("First line\nSecond line\n");
    assert_eq!(blocks[0].text(), "First line\nSecond line");
    let web = layout_in(&system, &blocks[0], ParagraphStyle::WebSerialBlock, COLUMN);
    assert_eq!(web.rows.len(), 2);
    assert_eq!(web.rows[0].range, 0..10);
    assert_eq!(web.rows[1].range, 11..22);
    let book = layout_in(&system, &blocks[0], ParagraphStyle::BookIndent, COLUMN);
    near(book.rows[0].x, 24.75);
    near(book.rows[1].x, 0.0);
    near(book.rows[1].y, 28.875);
}

#[test]
fn the_rows_and_the_removed_line_ends_reproduce_the_text() {
    let system = text_system();
    // The second text has a tab and a no-break space where a row can end, and
    // a forced break after both.
    for text in [
        "one two three\nfour five six seven eight nine ten\n\nlast",
        "one\ttwo\u{a0}three\tfour\u{a0}\u{a0}five six\tseven\neight\u{a0}nine\tten\t\u{a0}\nlast",
    ] {
        for column in [40.0, 90.0, 140.0] {
            let mut block = blocks_of("x\n").remove(0);
            block.set_text(text, Vec::new());
            let layout = layout_in(&system, &block, ParagraphStyle::WebSerialBlock, column);
            let mut rebuilt = String::new();
            let mut at = 0;
            for row in &layout.rows {
                if row.range.start > at {
                    rebuilt.push_str(&text[at..row.range.start]);
                }
                rebuilt.push_str(&text[row.range.clone()]);
                assert_eq!(
                    row.pieces[0].line.text.len(),
                    row.range.len(),
                    "a row's text has the length of its bytes in {text:?} at {column}"
                );
                at = row.range.end;
            }
            rebuilt.push_str(&text[at..]);
            assert_eq!(rebuilt, text, "at {column}");
            assert!(
                layout.rows.iter().any(|row| row.range.is_empty()) || !text.contains("\n\n"),
                "the empty line is a row"
            );
        }
    }
}

#[test]
fn a_tab_is_one_space_and_keeps_every_offset() {
    let system = text_system();
    let mut block = blocks_of("x\n").remove(0);
    block.set_text("a\tb\tc", Vec::new());
    let layout = layout_in(&system, &block, ParagraphStyle::WebSerialBlock, COLUMN);
    assert_eq!(layout.rows.len(), 1);
    assert_eq!(layout.rows[0].range, 0..5);
    assert_eq!(&*layout.rows[0].pieces[0].line.text, "a b c");
}

#[test]
fn book_indent_pushes_in_the_first_row_of_a_paragraph_only() {
    let system = text_system();
    let blocks = blocks_of(&format!("{}\n", "word ".repeat(60)));
    let web = layout_in(&system, &blocks[0], ParagraphStyle::WebSerialBlock, COLUMN);
    let book = layout_in(&system, &blocks[0], ParagraphStyle::BookIndent, COLUMN);
    near(web.rows[0].x, 0.0);
    near(book.rows[0].x, 24.75);
    assert!(book.rows.iter().skip(1).all(|row| row.x == 0.0));
    assert!(book.rows[0].width <= COLUMN - 24.75 + 0.01);
    near(book.margin_bottom, 4.125);
    near(web.margin_bottom, 14.025);
}

#[test]
fn book_indent_does_not_touch_quotes_lists_or_raw_blocks() {
    let system = text_system();
    for markdown in ["> quoted\n", "- item\n", "```\nraw\n```\n"] {
        let blocks = blocks_of(markdown);
        let web = layout_in(&system, &blocks[0], ParagraphStyle::WebSerialBlock, COLUMN);
        let book = layout_in(&system, &blocks[0], ParagraphStyle::BookIndent, COLUMN);
        assert_eq!(web.rows[0].x, book.rows[0].x, "{markdown}");
    }
}

#[test]
fn a_mark_that_is_not_on_character_boundaries_is_not_trusted() {
    use estel_core::{Mark, MarkFlags};
    let system = text_system();
    let mut block = blocks_of("x\n").remove(0);
    // The range cuts the two-byte letter in half and runs past the end.
    block.set_text(
        "caf\u{e9} au lait",
        vec![Mark {
            range: 4..400,
            flags: MarkFlags::BOLD,
        }],
    );
    let layout = layout_in(&system, &block, ParagraphStyle::WebSerialBlock, COLUMN);
    let total: usize = layout.rows[0].pieces[0]
        .line
        .runs
        .iter()
        .map(|run| run.glyphs.len())
        .sum();
    assert!(total > 0);
    assert_eq!(&*layout.rows[0].pieces[0].line.text, "caf\u{e9} au lait");
}
