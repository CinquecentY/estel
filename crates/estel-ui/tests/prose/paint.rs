//! What the page paints, read from the frame the window drew: the colour of
//! each part comes from its theme token, in every theme, and the numbers of
//! the design are the numbers the design states.

use estel_ui::prose::layout::RowKind;
use estel_ui::prose::typography::{ParagraphStyle, Typography};
use estel_ui::theme::{Theme, ThemeName, Token};
use gpui_kit::{AppContext, Bounds, Hsla, Quad, Underline, fill};

use super::page::Page;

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

fn quads(page: &mut Page) -> Vec<Quad> {
    page.cx
        .update_window(page.handle, |_, window, _| window.painted_quads())
        .expect("the window is open")
}

fn underlines(page: &mut Page) -> Vec<Underline> {
    page.cx
        .update_window(page.handle, |_, window, _| window.painted_underlines())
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
        page.with_window(|window, cx| {
            use gpui_kit::test::TestWindowExt;
            window.press("tab", cx);
        });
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
