//! What the page paints, read from the frame the window drew: the colour of
//! each part comes from its theme token, in every theme, and the numbers of
//! the design are the numbers the design states.

use estel_ui::prose::layout::RowKind;
use estel_ui::prose::typography::{ParagraphStyle, Typography};
use estel_ui::theme::{Theme, ThemeName, Token};
use gpui_kit::{AppContext, Bounds, Hsla, Quad, Underline, VisualTestContext, fill};

use super::page::{PANE_BELOW, PANE_LEFT, PANE_RIGHT, Page};

/// The window the headless platform opens, in logical pixels, drawn at a
/// scale factor of 2.
const WINDOW_WIDTH: f32 = 1536.0;
const WINDOW_HEIGHT: f32 = 1080.0;
const SCALE: f32 = 2.0;

fn files() -> Vec<(String, String)> {
    vec![
        (
            "a.md".to_owned(),
            "# Title\n\nA paragraph with ~~struck~~ words.\n\n> A quotation.\n\n- an item\n\n\
             ---\n\nAfter the mark.\n\n```\nraw text\n```\n"
                .to_owned(),
        ),
        ("b.md".to_owned(), "The second scene.\n".to_owned()),
    ]
}

/// The colour a theme gives a token, worked out from the theme alone.
fn colour(theme: ThemeName, token: Token) -> Hsla {
    Hsla::from(Theme::new(theme).color(token).rgba())
}

/// Where the page's top is in device pixels: the window lays its parts out
/// on whole device pixels, each bar above the page rounded on its own.
fn page_top(window: &gpui_kit::Window) -> f32 {
    use gpui_kit::test::TestWindowExt;
    let top = f32::from(window.find("prose-editor").bounds().origin.y);
    (top * window.scale_factor()).round()
}

/// What the page painted, from the page's own top-left corner: the title
/// bar and the tab strip above it and the rail and dock beside it are left
/// out.
fn quads(page: &mut Page) -> Vec<Quad> {
    page.cx
        .update_window(page.handle, |_, window, _| {
            let scale = window.scale_factor();
            let top = page_top(window);
            let left = PANE_LEFT * scale;
            // Only the page's own: the story timeline to its right and the
            // status bar below it are drawn by the window.
            let viewport = window.viewport_size();
            // The rail starts on the device pixel the page's edge falls in.
            let right = ((f32::from(viewport.width) - PANE_RIGHT) * scale).floor();
            let bottom = (f32::from(viewport.height) - PANE_BELOW) * scale;
            window
                .painted_quads()
                .into_iter()
                .filter(|quad| {
                    let at = quad.bounds.origin;
                    at.y.0 >= top && at.x.0 >= left && at.x.0 < right && at.y.0 < bottom
                })
                .map(|mut quad| {
                    quad.bounds.origin.y.0 -= top;
                    quad.content_mask.bounds.origin.y.0 -= top;
                    quad.bounds.origin.x.0 -= left;
                    quad.content_mask.bounds.origin.x.0 -= left;
                    quad
                })
                .collect()
        })
        .expect("the window is open")
}

fn underlines(page: &mut Page) -> Vec<Underline> {
    page.cx
        .update_window(page.handle, |_, window, _| {
            let top = page_top(window);
            let left = PANE_LEFT * window.scale_factor();
            window
                .painted_underlines()
                .into_iter()
                .map(|mut line| {
                    line.bounds.origin.y.0 -= top;
                    line.bounds.origin.x.0 -= left;
                    line
                })
                .collect()
        })
        .expect("the window is open")
}

fn painted_as(quad: &Quad, colour: Hsla) -> bool {
    quad.background == fill(Bounds::default(), colour).background
}

fn row_colour(page: &Page, kind: RowKind) -> Hsla {
    page.view.read_with(&page.cx, |window, cx| {
        window
            .prose()
            .read(cx)
            .rows()
            .iter()
            .find(|row| row.kind == kind)
            .unwrap_or_else(|| panic!("no row of kind {kind:?}"))
            .color
    })
}

#[test]
fn the_numbers_of_the_design_are_the_numbers_the_design_states() {
    let t = Typography::STANDARD;
    assert_eq!(t.column_chars, 66.0);
    assert_eq!(t.pane_padding, 40.0);
    assert_eq!(t.focus_ring_width, 2.0);
    assert_eq!(t.quote_rule_width, 2.0);
    assert_eq!(t.divider_line_width, 1.0);
}

#[test]
fn every_part_is_painted_in_the_colour_of_its_token_in_every_theme() {
    let mut seen_primary: Vec<Hsla> = Vec::new();
    for theme in ThemeName::ALL {
        let mut page = Page::open(&files(), theme, ParagraphStyle::WebSerialBlock);

        let parts = [
            (RowKind::Paragraph, Token::TextPrimary, "a paragraph"),
            (RowKind::Heading(1), Token::TextPrimary, "a heading"),
            (RowKind::Quote, Token::TextPrimary, "a quotation"),
            (RowKind::ListItem, Token::TextPrimary, "a list item"),
            (RowKind::Raw, Token::TextPrimary, "a raw block"),
            (RowKind::SceneBreak, Token::TextMuted, "the scene break"),
            (
                RowKind::SceneDivider,
                Token::TextSecondary,
                "the divider title",
            ),
        ];
        for (kind, token, what) in parts {
            assert_eq!(
                row_colour(&page, kind),
                colour(theme, token),
                "{what} in {theme:?}"
            );
        }
        seen_primary.push(row_colour(&page, RowKind::Paragraph));

        let drawn = quads(&mut page);
        let pane = (WINDOW_WIDTH * SCALE, WINDOW_HEIGHT * SCALE);
        assert!(
            drawn
                .iter()
                .any(|quad| painted_as(quad, colour(theme, Token::BgCanvas))
                    && quad.bounds.size.width.0 == pane.0
                    && quad.bounds.size.height.0 == pane.1),
            "the canvas covers the pane in the canvas colour in {theme:?}"
        );
        let rule: Vec<&Quad> = drawn
            .iter()
            .filter(|quad| painted_as(quad, colour(theme, Token::BorderStrong)))
            .collect();
        assert_eq!(rule.len(), 1, "one quote rule in {theme:?}");
        assert_eq!(rule[0].bounds.size.width.0, 2.0 * SCALE);
        let lines: Vec<&Quad> = drawn
            .iter()
            .filter(|quad| painted_as(quad, colour(theme, Token::BorderSubtle)))
            .collect();
        assert_eq!(lines.len(), 2, "two lines around the divider in {theme:?}");
        for line in lines {
            assert_eq!(line.bounds.size.height.0, 1.0 * SCALE);
        }
        // The strikethrough is drawn by the glyph runs themselves, so it
        // shows the colour the text was really set in.
        let struck = underlines(&mut page);
        assert!(
            struck
                .iter()
                .any(|line| line.color == colour(theme, Token::TextPrimary)),
            "a struck word is drawn in the text colour in {theme:?}"
        );
    }
    seen_primary.dedup();
    assert_eq!(
        seen_primary.len(),
        3,
        "the three themes give three text colours"
    );
}

#[test]
fn the_focus_ring_is_a_two_pixel_accent_frame_at_the_edge_of_the_pane() {
    for theme in ThemeName::ALL {
        let mut page = Page::open(&files(), theme, ParagraphStyle::WebSerialBlock);
        let accent = colour(theme, Token::AccentPrimary);
        let strips = |page: &mut Page| -> Vec<Quad> {
            quads(page)
                .into_iter()
                .filter(|quad| painted_as(quad, accent))
                .collect()
        };
        assert!(
            strips(&mut page).is_empty(),
            "no ring at the start in {theme:?}"
        );
        super::common::traverse(&mut page);
        // A frame of equal edges reaches the screen as four quads over the
        // whole pane, each clipped to one strip along an edge of the pane as
        // thick as the ring.
        let (width, height) = (WINDOW_WIDTH * SCALE, WINDOW_HEIGHT * SCALE);
        let thick = 2.0 * SCALE;
        let mut found: Vec<[f32; 4]> = strips(&mut page)
            .iter()
            .map(|quad| {
                let strip = quad.content_mask.bounds;
                [
                    strip.origin.x.0,
                    strip.origin.y.0,
                    strip.size.width.0,
                    strip.size.height.0,
                ]
            })
            .collect();
        found.sort_by(|a, b| a.partial_cmp(b).expect("numbers"));
        let mut expected = vec![
            [0.0, 0.0, width, thick],
            [0.0, height - thick, width, thick],
            [0.0, thick, thick, height - 2.0 * thick],
            [width - thick, thick, thick, height - 2.0 * thick],
        ];
        expected.sort_by(|a, b| a.partial_cmp(b).expect("numbers"));
        assert_eq!(found, expected, "the ring in {theme:?}");
    }
}

const SCALES: [f32; 5] = [1.0, 1.25, 1.5, 1.75, 2.0];

/// The device pixels a line of this logical width takes the way a browser
/// draws a border: rounded down, at least one.
fn device_pixels(logical: f32, scale: f32) -> f32 {
    (logical * scale).floor().max(1.0)
}

fn on_a_device_pixel(value: f32) -> bool {
    (value - value.round()).abs() < 0.001
}

fn at_scale(page: &mut Page, scale: f32) {
    VisualTestContext::from_window(page.handle, &page.cx).simulate_scale_factor_change(scale);
    page.frame();
}

#[test]
fn thin_lines_are_whole_device_pixels_at_every_scale_and_window_width() {
    let theme = ThemeName::SlateDark;
    for scale in SCALES {
        for width in [1536.0, 1000.0, 811.0, 733.0, 600.0, 520.0] {
            let mut page = Page::open(&files(), theme, ParagraphStyle::WebSerialBlock);
            at_scale(&mut page, scale);
            page.resize(width, 900.0);
            let drawn = quads(&mut page);
            let rule: Vec<&Quad> = drawn
                .iter()
                .filter(|quad| painted_as(quad, colour(theme, Token::BorderStrong)))
                .collect();
            assert_eq!(rule.len(), 1, "one quote rule at {scale} and {width}");
            assert_eq!(
                rule[0].bounds.size.width.0,
                device_pixels(2.0, scale),
                "the rule at {scale} and {width}"
            );
            let lines: Vec<&Quad> = drawn
                .iter()
                .filter(|quad| painted_as(quad, colour(theme, Token::BorderSubtle)))
                .collect();
            assert_eq!(lines.len(), 2, "two divider lines at {scale} and {width}");
            for line in lines.iter().chain(&rule) {
                let b = line.bounds;
                for edge in [b.origin.x.0, b.origin.y.0, b.size.width.0, b.size.height.0] {
                    assert!(on_a_device_pixel(edge), "{edge} at {scale} and {width}");
                }
            }
            for line in lines {
                assert_eq!(
                    line.bounds.size.height.0,
                    device_pixels(1.0, scale),
                    "a divider line at {scale} and {width}"
                );
            }
        }
    }
}

#[test]
fn the_ring_and_the_strikethrough_are_the_same_thickness_as_the_other_thin_lines() {
    let theme = ThemeName::SlateDark;
    for scale in SCALES {
        let mut page = Page::open(&files(), theme, ParagraphStyle::WebSerialBlock);
        at_scale(&mut page, scale);
        super::common::traverse(&mut page);
        let accent = colour(theme, Token::AccentPrimary);
        let ring: Vec<Quad> = quads(&mut page)
            .into_iter()
            .filter(|quad| painted_as(quad, accent))
            .collect();
        assert!(!ring.is_empty(), "a ring at {scale}");
        let thick = device_pixels(2.0, scale);
        for strip in ring {
            let mask = strip.content_mask.bounds.size;
            assert_eq!(
                mask.width.0.min(mask.height.0),
                thick,
                "the ring at {scale}"
            );
        }
        let struck = underlines(&mut page);
        assert!(!struck.is_empty(), "a struck word at {scale}");
        for line in struck {
            assert_eq!(
                line.thickness.0,
                device_pixels(1.0, scale),
                "a strike at {scale}"
            );
        }
    }
}

fn selected_page(theme: ThemeName) -> Page {
    use gpui_kit::test::TestWindowExt;
    let mut page = Page::open(&files(), theme, ParagraphStyle::WebSerialBlock);
    super::common::activate(&mut page);
    page.with_window(|window, cx| window.press("ctrl-a", cx));
    page
}

#[test]
fn the_selection_is_filled_in_its_colour_in_every_theme() {
    for theme in [
        ThemeName::SlateDark,
        ThemeName::WarmLight,
        ThemeName::SepiaDark,
    ] {
        let mut page = selected_page(theme);
        let selected = colour(theme, Token::SelectionBg);
        let fills = quads(&mut page)
            .into_iter()
            .filter(|quad| painted_as(quad, selected))
            .count();
        assert!(fills >= 6, "{fills} fills in {theme:?}");
    }
}

#[test]
fn the_selection_fills_sit_on_device_pixels_and_neighbouring_rows_meet_at_every_scale() {
    let theme = ThemeName::SlateDark;
    for scale in SCALES {
        let mut page = selected_page(theme);
        at_scale(&mut page, scale);
        let selected = colour(theme, Token::SelectionBg);
        let mut fills: Vec<(f32, f32, f32, f32)> = quads(&mut page)
            .into_iter()
            .filter(|quad| painted_as(quad, selected))
            .map(|quad| {
                let bounds = quad.bounds;
                (
                    bounds.origin.x.0,
                    bounds.origin.y.0,
                    bounds.origin.x.0 + bounds.size.width.0,
                    bounds.origin.y.0 + bounds.size.height.0,
                )
            })
            .collect();
        assert!(!fills.is_empty(), "fills at {scale}");
        for (left, top, right, bottom) in &fills {
            for edge in [left, top, right, bottom] {
                assert!(
                    on_a_device_pixel(*edge),
                    "an edge at {edge} is not on a device pixel at {scale}"
                );
            }
        }
        // Wrapped rows of one block that start at one left edge meet: where
        // one ends the next one starts, or there is a block gap between them,
        // never an overlap and never a single device pixel of gap.
        fills.sort_by(|a, b| a.1.partial_cmp(&b.1).expect("numbers"));
        for pair in fills.windows(2) {
            let gap = pair[1].1 - pair[0].3;
            assert!(gap >= -0.001, "two fills overlap by {} at {scale}", -gap);
            assert!(
                gap.abs() < 0.001 || gap > 1.0,
                "a gap of {gap} device pixels at {scale}"
            );
        }
    }
}

#[test]
fn the_caret_is_one_bar_in_the_text_colour_that_comes_and_goes_with_the_blink() {
    let theme = ThemeName::SlateDark;
    let text = colour(theme, Token::TextPrimary);
    let mut page = Page::open(&files(), theme, ParagraphStyle::WebSerialBlock);
    super::common::activate(&mut page);
    let bars = |page: &mut Page| {
        quads(page)
            .into_iter()
            .filter(|quad| painted_as(quad, text))
            .count()
    };
    let shown = bars(&mut page);
    page.cx
        .executor()
        .advance_clock(std::time::Duration::from_millis(
            Typography::STANDARD.caret_phase_millis(),
        ));
    page.cx.run_until_parked();
    page.frame();
    let hidden = bars(&mut page);
    assert_eq!(shown, hidden + 1, "the bar is the only difference");
}
