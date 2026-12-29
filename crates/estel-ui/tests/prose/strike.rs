//! The line through struck text, read from what the window painted. It lies
//! through the glyphs of the struck text of each row and nowhere else, as high
//! and as thick as for English, whichever way the text runs.

use std::ops::Range;

use estel_core::MarkFlags;
use estel_ui::prose::frame::RowGeometry;
use estel_ui::prose::layout::{BlockLayout, VisualRow};
use estel_ui::prose::typography::ParagraphStyle;
use estel_ui::theme::ThemeName;
use gpui_kit::AppContext;

use super::common::{Cases, arabic, blocks_of, facts, hebrew, tofu};
use super::page::{PANE_LEFT, Page};

/// The widths of the window, in logical pixels, from wider than the column to
/// narrower than a word of the text.
const WIDTHS: [f32; 6] = [1000.0, 500.0, 400.0, 340.0, 300.0, 260.0];

/// Tall enough for every row of the paragraphs below at the narrowest width.
const HEIGHT: f32 = 4000.0;

/// A glyph narrower than this has no middle worth asking about.
const WORTH_A_LINE: f32 = 1.0;

/// A line painted by the window, in logical pixels.
#[derive(Debug, Clone, Copy)]
struct Line {
    from: f32,
    to: f32,
    y: f32,
    height: f32,
}

/// Where one glyph is drawn, from its left to the left of the next glyph.
#[derive(Debug, Clone, Copy)]
struct Glyph {
    from: f32,
    to: f32,
    struck: bool,
}

/// How far a line may run past the end of a row's text over the spaces that
/// hang there. A row of text in one direction is struck through them with the
/// text before them, as it always has been.
const HANGING_SPACES: f32 = 12.0;

struct Drawn {
    scale: f32,
    rows: Vec<RowGeometry>,
    layout: std::rc::Rc<BlockLayout>,
    struck: Vec<Range<usize>>,
    lines: Vec<Line>,
}

fn open(markdown: &str, width: f32) -> Drawn {
    open_at(markdown, width, None)
}

/// As [`open`], on a screen of the given scale factor.
fn open_at(markdown: &str, width: f32, scale: Option<f32>) -> Drawn {
    let mut page = Page::open(
        &[("a.md".to_owned(), format!("{markdown}\n"))],
        ThemeName::SlateDark,
        ParagraphStyle::WebSerialBlock,
    );
    if let Some(scale) = scale {
        gpui_kit::VisualTestContext::from_window(page.handle, &page.cx)
            .simulate_scale_factor_change(scale);
    }
    page.resize(width, HEIGHT);
    let blocks = blocks_of(markdown);
    let struck = blocks[0]
        .marks()
        .iter()
        .filter(|mark| mark.flags.contains(MarkFlags::STRIKE))
        .map(|mark| mark.range.clone())
        .collect();
    let (rows, layout) = page.view.read_with(&page.cx, |window, cx| {
        let prose = window.prose().read(cx);
        let mut layouts = prose.cached_layouts();
        assert_eq!(layouts.len(), 1, "the page is one block");
        (prose.rows().to_vec(), layouts.remove(0))
    });
    // The page's top as laid out: each bar above it is rounded to whole
    // device pixels on its own.
    let (scale, underlines, top) = page
        .cx
        .update_window(page.handle, |_, window, _| {
            use gpui_kit::test::TestWindowExt;
            let top = f32::from(window.find("prose-editor").bounds().origin.y);
            (window.scale_factor(), window.painted_underlines(), top)
        })
        .expect("the window is open");
    let lines = underlines
        .iter()
        .map(|line| Line {
            from: line.bounds.origin.x.0 / scale - PANE_LEFT,
            to: (line.bounds.origin.x.0 + line.bounds.size.width.0) / scale - PANE_LEFT,
            y: line.bounds.origin.y.0 / scale - top,
            height: line.bounds.size.height.0 / scale,
        })
        .collect();
    assert_eq!(
        rows.len(),
        layout.rows.len(),
        "every row of the block shows"
    );
    Drawn {
        scale,
        rows,
        layout,
        struck,
        lines,
    }
}

fn is_struck(struck: &[Range<usize>], byte: usize) -> bool {
    struck.iter().any(|range| range.contains(&byte))
}

/// The glyphs of a row's text, each with the stretch of the page it takes. A glyph
/// takes the room up to the next glyph to its right, the last one up to where
/// the piece ends: where the next piece starts, or the end of the row's text.
fn glyphs_of(row: &VisualRow, geometry: &RowGeometry, struck: &[Range<usize>]) -> Vec<Glyph> {
    let text_end = row.range.start + row.text.trim_end_matches(' ').len();
    let mut taken = Vec::new();
    for (at, piece) in row.pieces.iter().enumerate() {
        let origin = geometry.x + piece.x - piece.shift;
        let end = geometry.x + row.pieces.get(at + 1).map_or(geometry.width, |next| next.x);
        let mut here: Vec<(usize, f32)> = piece
            .line
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter())
            .map(|glyph| {
                (
                    piece.range.start + glyph.index,
                    origin + f32::from(glyph.position.x),
                )
            })
            // The spaces that hang off the end of the row are not text.
            .filter(|&(byte, _)| byte < text_end)
            .collect();
        here.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (place, &(byte, x)) in here.iter().enumerate() {
            let next = here.get(place + 1).map_or(end, |&(_, next)| next);
            taken.push(Glyph {
                from: x,
                to: next.max(x),
                struck: is_struck(struck, byte),
            });
        }
    }
    taken
}

/// Asserts that the lines painted for one row run through its struck glyphs
/// and nowhere else.
fn check_row(row: &VisualRow, geometry: &RowGeometry, drawn: &Drawn, what: &str) {
    let tolerance = 1.0 / drawn.scale + 0.01;
    let glyphs = glyphs_of(row, geometry, &drawn.struck);
    let lines: Vec<Line> = drawn
        .lines
        .iter()
        .copied()
        .filter(|line| line.y >= geometry.y && line.y < geometry.y + geometry.height)
        .collect();
    // Worked out only when an assertion fails.
    let context = || {
        let text: String = drawn.layout.rows.iter().map(|row| &*row.text).collect();
        format!(
            "{what}: row {:?} {:?}, lines {lines:?} {}",
            row.range,
            row.text,
            facts(&text)
        )
    };
    let struck: Vec<&Glyph> = glyphs.iter().filter(|glyph| glyph.struck).collect();
    if struck.is_empty() {
        assert!(
            lines.is_empty(),
            "no line in a row without struck text; {}",
            context()
        );
        return;
    }
    let low = struck
        .iter()
        .map(|glyph| glyph.from)
        .fold(f32::MAX, f32::min);
    let high = struck.iter().map(|glyph| glyph.to).fold(f32::MIN, f32::max);
    let text_end = row.range.start + row.text.trim_end_matches(' ').len();
    let hanging = if row.pieces.len() == 1
        && text_end < row.range.end
        && is_struck(&drawn.struck, text_end)
    {
        HANGING_SPACES
    } else {
        0.0
    };
    let right = geometry.x + geometry.width + hanging;
    for line in &lines {
        assert!(
            line.from >= low - tolerance && line.to <= high + hanging + tolerance,
            "a line lies within the struck glyphs; {line:?} {}",
            context()
        );
        assert!(
            line.from >= geometry.x - tolerance && line.to <= right + tolerance,
            "a line lies within the row, so within the column; {line:?} {}",
            context()
        );
    }
    for glyph in glyphs
        .iter()
        .filter(|glyph| glyph.to - glyph.from > WORTH_A_LINE)
    {
        let middle = (glyph.from + glyph.to) / 2.0;
        let crossed = lines
            .iter()
            .any(|line| line.from - tolerance <= middle && middle <= line.to + tolerance);
        let inside = lines
            .iter()
            .any(|line| line.from + tolerance < middle && middle < line.to - tolerance);
        if glyph.struck {
            assert!(
                crossed,
                "a struck glyph has the line through it; {glyph:?} {}",
                context()
            );
        } else {
            assert!(
                !inside,
                "no line through a glyph that is not struck; {glyph:?} {}",
                context()
            );
        }
    }
}

fn check(cases: &mut Cases, markdown: &str, what: &str) {
    for width in WIDTHS {
        let drawn = open(markdown, width);
        cases.assert(String::new, || {
            assert!(!drawn.struck.is_empty(), "{what} has struck text");
        });
        for (row, geometry) in drawn.layout.rows.iter().zip(&drawn.rows) {
            cases.assert(String::new, || {
                check_row(row, geometry, &drawn, &format!("{what} at {width}"));
            });
        }
        cases.assert(String::new, || {
            assert!(
                !drawn.lines.is_empty(),
                "{what} at {width} has a line {}",
                facts(markdown)
            );
        });
    }
}

#[test]
fn english_has_the_line_through_its_struck_words() {
    let mut cases = Cases::new();
    check(
        &mut cases,
        "The lantern road was quiet when ~~she remembered the old mill near the calm lake~~ and \
         the tall reeds below the stone arch.",
        "English",
    );
    cases.finish("english_has_the_line_through_its_struck_words");
}

#[test]
fn hebrew_has_the_line_through_its_struck_words() {
    let mut cases = Cases::new();
    check(
        &mut cases,
        &format!(
            "{}~~{}~~ {}",
            hebrew(4),
            hebrew(5).trim_end(),
            hebrew(4).trim_end()
        ),
        "Hebrew",
    );
    check(
        &mut cases,
        &format!("~~{}~~", hebrew(12).trim_end()),
        "all Hebrew",
    );
    cases.finish("hebrew_has_the_line_through_its_struck_words");
}

#[test]
fn arabic_has_the_line_through_its_struck_words() {
    let mut cases = Cases::new();
    check(
        &mut cases,
        &format!(
            "{}~~{}~~ {}",
            arabic(4),
            arabic(5).trim_end(),
            arabic(4).trim_end()
        ),
        "Arabic",
    );
    check(
        &mut cases,
        &format!("~~{}~~", arabic(12).trim_end()),
        "all Arabic",
    );
    cases.finish("arabic_has_the_line_through_its_struck_words");
}

#[test]
fn letters_that_no_font_has_have_the_line_through_them_where_they_are_drawn() {
    let mut cases = Cases::new();
    check(
        &mut cases,
        &format!(
            "{}~~{}~~ {}",
            tofu(4),
            tofu(5).trim_end(),
            tofu(4).trim_end()
        ),
        "letters no font has",
    );
    check(
        &mut cases,
        &format!(
            "English ~~{}~~ and more English words to fill the row.",
            tofu(3).trim_end()
        ),
        "letters no font has among English",
    );
    cases.finish("letters_that_no_font_has_have_the_line_through_them_where_they_are_drawn");
}

#[test]
fn struck_text_that_crosses_a_change_of_direction_has_the_line_where_the_text_is() {
    let mut cases = Cases::new();
    let texts = [
        format!(
            "English {} ~~struck {} and more English~~ then the plain English words that finish \
             the paragraph.",
            hebrew(2),
            hebrew(3)
        ),
        format!(
            "The lantern road was quiet {}~~{} english words~~ and then {}more English words.",
            hebrew(2),
            hebrew(3),
            arabic(2)
        ),
        format!(
            "{}~~{}and the English~~ words {}",
            hebrew(3),
            hebrew(2),
            hebrew(3).trim_end()
        ),
        format!(
            "English ~~{}~~ and more English to fill the row, then {}",
            hebrew(3).trim_end(),
            arabic(3).trim_end()
        ),
    ];
    for (at, text) in texts.iter().enumerate() {
        check(&mut cases, text, &format!("mixed case {at}"));
    }
    cases.finish("struck_text_that_crosses_a_change_of_direction_has_the_line_where_the_text_is");
}

#[test]
fn struck_text_that_is_also_bold_or_italic_has_the_line_where_the_text_is() {
    let mut cases = Cases::new();
    check(
        &mut cases,
        &format!(
            "English then ~~**{}**~~ and ~~*{}*~~ and the rest of the English paragraph words.",
            hebrew(2).trim_end(),
            hebrew(2).trim_end()
        ),
        "bold and italic",
    );
    check(
        &mut cases,
        &format!(
            "{}~~**{}**~~ {}",
            hebrew(3),
            hebrew(3).trim_end(),
            hebrew(3).trim_end()
        ),
        "bold Hebrew",
    );
    cases.finish("struck_text_that_is_also_bold_or_italic_has_the_line_where_the_text_is");
}

#[test]
fn struck_text_in_a_quote_and_in_a_list_item_has_the_line_where_the_text_is() {
    let mut cases = Cases::new();
    let text = format!(
        "The lantern road was quiet {}~~{} english words~~ and then more English words.",
        hebrew(2),
        hebrew(3)
    );
    check(&mut cases, &format!("> {text}"), "a quote");
    check(&mut cases, &format!("- {text}"), "a list item");
    check(
        &mut cases,
        &format!(
            "> {}~~{}~~ {}",
            hebrew(3),
            hebrew(3).trim_end(),
            hebrew(3).trim_end()
        ),
        "a Hebrew quote",
    );
    cases.finish("struck_text_in_a_quote_and_in_a_list_item_has_the_line_where_the_text_is");
}

/// How far below the top of its row a line is, how thick it is, and how far
/// below the top of the row the text system puts the line through text of that
/// row's font: half way between the middle of the letters and the baseline.
/// What the font's height is depends on the fonts the machine has for the
/// letters, so the height is worked out from the row's own line.
fn place_in_row(drawn: &Drawn, line: &Line) -> (f32, f32, f32) {
    let at = drawn
        .rows
        .iter()
        .position(|row| line.y >= row.y && line.y < row.y + row.height)
        .expect("a line is in a row");
    let (row, shaped) = (&drawn.rows[at], &drawn.layout.rows[at].pieces[0].line);
    let (ascent, descent) = (f32::from(shaped.ascent), f32::from(shaped.descent));
    let padding = (row.height - ascent - descent) / 2.0;
    let expected = (ascent / 2.0 + (padding + ascent)) / 2.0;
    (line.y - row.y, line.height, expected)
}

#[test]
fn the_line_through_right_to_left_text_is_as_high_and_as_thick_as_through_english() {
    let english = open(
        "The lantern road was ~~quiet when she remembered the old mill~~ near the lake.",
        1000.0,
    );
    let pages = [
        english,
        open(
            &format!(
                "{}~~{}~~ {}",
                hebrew(2),
                hebrew(3).trim_end(),
                hebrew(2).trim_end()
            ),
            1000.0,
        ),
        open(&format!("~~{}~~", arabic(8).trim_end()), 500.0),
    ];
    let thickness = pages[0].lines[0].height;
    for page in &pages {
        assert!(!page.lines.is_empty());
        let tolerance = 1.0 / page.scale + 0.01;
        for line in &page.lines {
            let (here, thick, expected) = place_in_row(page, line);
            assert_eq!(thick, thickness, "as thick as through English");
            assert!(
                (here - expected).abs() <= tolerance,
                "as high in the row as the text system puts it for the font of the row: {here} \
                 against {expected}"
            );
        }
    }
}

#[test]
fn at_175_percent_the_line_is_one_device_pixel_thick_and_at_the_height_the_font_gives() {
    let drawn = open_at(
        "The lantern road was ~~quiet when she remembered the old mill~~ near the lake.",
        1000.0,
        Some(1.75),
    );
    assert_eq!(drawn.scale, 1.75);
    assert!(!drawn.lines.is_empty());
    let device = 1.0 / drawn.scale;
    for line in &drawn.lines {
        let (here, thick, expected) = place_in_row(&drawn, line);
        assert!(
            (thick - device).abs() < 0.001,
            "{thick} logical pixels is not one device pixel at 175 %, as for the other thin lines"
        );
        assert!(
            (here - expected).abs() <= device + 0.01,
            "{here} below the top of its row against {expected}"
        );
    }
}
