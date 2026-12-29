//! Each theme's 47 tokens, read from the running theme, against the published
//! token blocks (kept word for word in `fixtures/tokens.css`, apart from three
//! Warm Light signals darkened to read on the page: the todo marker, the
//! milestone and the error colour).

use std::collections::BTreeMap;

use estel_ui::open_main_window;
use estel_ui::theme::{ActiveTheme, Color, Theme, ThemeName, Token, TokenValue};
use estel_workspace::WorkspaceSession;
use gpui_kit::TestAppContext;

const PUBLISHED: &str = include_str!("fixtures/tokens.css");

/// The value of a published token: a colour, or a shadow with its colour.
#[derive(Debug, PartialEq)]
enum Published {
    Color(Color),
    Shadow {
        x: f32,
        y: f32,
        blur: f32,
        color: Color,
    },
}

fn color(text: &str) -> Color {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix('#') {
        let value = u32::from_str_radix(hex, 16).expect("six hex digits");
        assert_eq!(hex.len(), 6, "{text}");
        return Color {
            red: (value >> 16) as u8,
            green: (value >> 8) as u8,
            blue: value as u8,
            alpha: 1.0,
        };
    }
    let inner = text
        .strip_prefix("rgba(")
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or_else(|| panic!("not a colour: {text}"));
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    assert_eq!(parts.len(), 4, "{text}");
    Color {
        red: parts[0].parse().expect("red"),
        green: parts[1].parse().expect("green"),
        blue: parts[2].parse().expect("blue"),
        alpha: parts[3].parse().expect("alpha as written"),
    }
}

fn published(text: &str) -> Published {
    let text = text.trim();
    if text.starts_with("rgba(") || text.starts_with('#') {
        return Published::Color(color(text));
    }
    // `0 8px 24px rgba(0, 0, 0, 0.42)`
    let (offsets, colour) = text.split_once("rgba").expect("a shadow colour");
    let parts: Vec<&str> = offsets.split_whitespace().collect();
    assert_eq!(parts.len(), 3, "{text}");
    let pixels = |part: &str| -> f32 {
        part.trim_end_matches("px")
            .parse()
            .expect("a length in pixels")
    };
    Published::Shadow {
        x: pixels(parts[0]),
        y: pixels(parts[1]),
        blur: pixels(parts[2]),
        color: color(&format!("rgba{colour}")),
    }
}

/// The token blocks by theme slug, then token name.
fn blocks() -> BTreeMap<String, BTreeMap<String, Published>> {
    let mut themes = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in PUBLISHED.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("[data-theme=\"") {
            let slug = rest.split('"').next().expect("a slug").to_owned();
            themes.insert(slug.clone(), BTreeMap::new());
            current = Some(slug);
        } else if line.starts_with("--") {
            let (name, value) = line.split_once(':').expect("name: value;");
            let value = value.trim().trim_end_matches(';');
            let theme = current.as_ref().expect("a token inside a block");
            themes
                .get_mut(theme)
                .expect("the block")
                .insert(name.to_owned(), published(value));
        }
    }
    themes
}

fn same(running: TokenValue, expected: &Published) -> bool {
    match (running, expected) {
        (TokenValue::Color(running), Published::Color(expected)) => running == *expected,
        (TokenValue::Shadow(running), Published::Shadow { x, y, blur, color }) => {
            running.x == *x && running.y == *y && running.blur == *blur && running.color == *color
        }
        _ => false,
    }
}

async fn check(cx: &mut TestAppContext, name: ThemeName) {
    cx.update(gpui_kit::init);
    cx.update(|cx| open_main_window(cx, name, WorkspaceSession::empty()))
        .await
        .expect("the main window opens");
    let running: Theme = cx.read_global(|active: &ActiveTheme, _| active.0);
    assert_eq!(running.name(), name);

    let blocks = blocks();
    let block = &blocks[name.slug()];
    assert_eq!(block.len(), 47, "the published block of {}", name.slug());
    assert_eq!(Token::ALL.len(), 47);
    for token in Token::ALL {
        let expected = block
            .get(token.css_name())
            .unwrap_or_else(|| panic!("{} is not in the published block", token.css_name()));
        assert!(
            same(running.get(token), expected),
            "{} in {}: running {:?}, published {:?}",
            token.css_name(),
            name.slug(),
            running.get(token),
            expected
        );
    }
    println!("{}: 47 of 47 tokens match the published block", name.slug());
}

#[gpui_kit::test]
async fn slate_dark_matches_the_published_block(cx: &mut TestAppContext) {
    check(cx, ThemeName::SlateDark).await;
}

#[gpui_kit::test]
async fn warm_light_matches_the_published_block(cx: &mut TestAppContext) {
    check(cx, ThemeName::WarmLight).await;
}

#[gpui_kit::test]
async fn sepia_dark_matches_the_published_block(cx: &mut TestAppContext) {
    check(cx, ThemeName::SepiaDark).await;
}

#[test]
fn the_three_published_blocks_hold_the_same_47_names() {
    let blocks = blocks();
    assert_eq!(blocks.len(), 3);
    let names: Vec<Vec<&String>> = blocks
        .values()
        .map(|block| block.keys().collect())
        .collect();
    assert_eq!(names[0].len(), 47);
    assert!(names.iter().all(|theme| *theme == names[0]));
}

#[test]
fn the_parser_reads_the_shadow_and_alpha_forms() {
    assert_eq!(
        published("0 8px 24px rgba(0, 0, 0, 0.42)"),
        Published::Shadow {
            x: 0.0,
            y: 8.0,
            blur: 24.0,
            color: Color {
                red: 0,
                green: 0,
                blue: 0,
                alpha: 0.42
            }
        }
    );
    assert_eq!(
        published("#0F1115"),
        Published::Color(Color {
            red: 0x0F,
            green: 0x11,
            blue: 0x15,
            alpha: 1.0
        })
    );
}

#[test]
fn a_changed_value_would_be_found() {
    let blocks = blocks();
    let slate = &blocks["slate-dark"];
    let wrong = TokenValue::Color(Color {
        red: 0,
        green: 0,
        blue: 0,
        alpha: 1.0,
    });
    assert!(!same(wrong, &slate["--bg-app"]));
}
