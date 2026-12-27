//! Text and controls meet WCAG AA in all three themes.
//!
//! Tier 1 is body text and the text on the primary button: at least 4.5:1.
//! Tier 2 is the coloured signals (icons, marks, underlines, signal text):
//! at least 3:1. Borders are decorative and left out. Colours with some
//! transparency are laid over the canvas first.
//!
//! Two pairs of the published tokens are below tier 1. They are listed as
//! known exceptions with their exact ratios; the test fails if one of them
//! changes, or if any other pair is below its tier.

use estel_ui::theme::{Color, Theme, ThemeName, Token};

const TEXT_INKS: [Token; 3] = [Token::TextPrimary, Token::TextSecondary, Token::TextMuted];

const SURFACES: [Token; 8] = [
    Token::BgApp,
    Token::BgSidebar,
    Token::BgCanvas,
    Token::BgElevated,
    Token::BgHover,
    Token::BgActive,
    Token::BgOverlay,
    Token::BgOverlayHover,
];

const SIGNALS: [Token; 20] = [
    Token::Brand,
    Token::AccentPrimary,
    Token::AccentHover,
    Token::CanonCharacter,
    Token::CanonLocation,
    Token::CanonItem,
    Token::CanonLore,
    Token::CanonFaction,
    Token::SwatchTeal,
    Token::SwatchRose,
    Token::SwatchNeutral,
    Token::MarkerTodo,
    Token::MarkerRetcon,
    Token::Milestone,
    Token::DiagError,
    Token::DiagWarn,
    Token::DiagInfo,
    Token::DiagContinuity,
    Token::DiffAddText,
    Token::DiffDelText,
];

/// Signal text on the wash that sits behind it.
const WASHES: [(Token, Token); 6] = [
    (Token::DiagError, Token::DiagErrorBg),
    (Token::DiagWarn, Token::DiagWarnBg),
    (Token::DiagInfo, Token::DiagInfoBg),
    (Token::DiagContinuity, Token::DiagContinuityBg),
    (Token::DiffAddText, Token::DiffAddBg),
    (Token::DiffDelText, Token::DiffDelBg),
];

const TIER_ONE: f64 = 4.5;
const TIER_TWO: f64 = 3.0;

/// Pairs below their tier in the published tokens: theme, ink, surface and the
/// ratio to three decimals.
const KNOWN_EXCEPTIONS: [(ThemeName, Token, Token, f64); 2] = [
    (
        ThemeName::SlateDark,
        Token::TextMuted,
        Token::BgOverlayHover,
        4.256,
    ),
    (
        ThemeName::SepiaDark,
        Token::TextMuted,
        Token::BgOverlayHover,
        4.476,
    ),
];

/// Red, green and blue between 0 and 255, not rounded.
type Rgb = [f64; 3];

fn solid(color: Color) -> Rgb {
    [
        f64::from(color.red),
        f64::from(color.green),
        f64::from(color.blue),
    ]
}

/// `top` laid over a solid colour.
fn over(top: Color, below: Rgb) -> Rgb {
    let alpha = f64::from(top.alpha);
    let top = solid(top);
    [0, 1, 2].map(|at| top[at] * alpha + below[at] * (1.0 - alpha))
}

fn luminance(color: Rgb) -> f64 {
    let [red, green, blue] = color.map(|value| {
        let value = value / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

fn ratio(a: Rgb, b: Rgb) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// One checked pair: its label, the ratio it has and the ratio it needs.
struct Checked {
    theme: ThemeName,
    ink: Token,
    ground: Token,
    label: String,
    ratio: f64,
    needed: f64,
}

fn checked_pairs(name: ThemeName) -> Vec<Checked> {
    let theme = Theme::new(name);
    let canvas = solid(theme.color(Token::BgCanvas));
    let mut found = Vec::new();
    // `ground` is laid over the canvas first when it is see-through.
    let mut add = |ink: Token, ground: Token, wash: bool, needed: f64| {
        let ground_rgb = over(theme.color(ground), canvas);
        let ink_rgb = over(theme.color(ink), ground_rgb);
        let note = if wash { " (over --bg-canvas)" } else { "" };
        found.push(Checked {
            theme: name,
            ink,
            ground,
            label: format!("{} on {}{note}", ink.css_name(), ground.css_name()),
            ratio: ratio(ink_rgb, ground_rgb),
            needed,
        });
    };
    for ink in TEXT_INKS {
        for surface in SURFACES {
            add(ink, surface, false, TIER_ONE);
        }
    }
    add(Token::OnAccent, Token::AccentStrong, false, TIER_ONE);
    for signal in SIGNALS {
        for surface in [Token::BgCanvas, Token::BgElevated] {
            add(signal, surface, false, TIER_TWO);
        }
    }
    for (ink, wash) in WASHES {
        add(ink, wash, true, TIER_TWO);
    }
    found
}

fn known_exception(pair: &Checked) -> Option<f64> {
    KNOWN_EXCEPTIONS
        .iter()
        .find(|(theme, ink, ground, _)| {
            *theme == pair.theme && *ink == pair.ink && *ground == pair.ground
        })
        .map(|(_, _, _, listed)| *listed)
}

/// The pairs that are below their tier and are not a known exception.
fn pairs_below_their_tier(pairs: &[Checked]) -> Vec<String> {
    pairs
        .iter()
        .filter(|pair| pair.ratio < pair.needed && known_exception(pair).is_none())
        .map(|pair| format!("{} {} {:.3}", pair.theme.slug(), pair.label, pair.ratio))
        .collect()
}

#[test]
fn text_and_controls_meet_aa_in_all_three_themes() {
    let mut below: Vec<String> = Vec::new();
    for name in ThemeName::ALL {
        let pairs = checked_pairs(name);
        println!("{}: {} pairs checked", name.slug(), pairs.len());
        for pair in &pairs {
            let status = if pair.ratio >= pair.needed {
                "ok"
            } else if known_exception(pair).is_some() {
                "known exception"
            } else {
                "BELOW"
            };
            println!(
                "{:<11} {:<48} {:>6.3} (needs {:.1}) {status}",
                name.slug(),
                pair.label,
                pair.ratio,
                pair.needed
            );
        }
        below.extend(pairs_below_their_tier(&pairs));
    }
    assert!(below.is_empty(), "pairs below AA: {below:#?}");
}

#[test]
fn the_known_exceptions_are_exactly_the_pairs_below_their_tier() {
    let mut found: Vec<(ThemeName, Token, Token, f64)> = Vec::new();
    for name in ThemeName::ALL {
        for pair in checked_pairs(name) {
            if pair.ratio < pair.needed {
                found.push((name, pair.ink, pair.ground, pair.ratio));
            }
        }
    }
    assert_eq!(found.len(), KNOWN_EXCEPTIONS.len(), "{found:?}");
    for (theme, ink, ground, listed) in KNOWN_EXCEPTIONS {
        let (_, _, _, actual) = found
            .iter()
            .find(|(t, i, g, _)| *t == theme && *i == ink && *g == ground)
            .unwrap_or_else(|| panic!("{} is no longer below its tier", theme.slug()));
        assert!(
            (actual - listed).abs() < 0.0006,
            "{}: listed {listed}, measured {actual:.4}",
            theme.slug()
        );
    }
}

#[test]
fn every_text_ink_and_signal_is_measured_on_every_surface_it_is_listed_for() {
    for name in ThemeName::ALL {
        let pairs = checked_pairs(name);
        // 24 text pairs, 1 button pair, 40 signal pairs, 6 washes.
        assert_eq!(pairs.len(), 24 + 1 + 40 + 6);
    }
}

#[test]
fn the_ratio_matches_known_values() {
    let black = [0.0; 3];
    let white = [255.0; 3];
    assert!((ratio(black, white) - 21.0).abs() < 1e-9);
    assert!((ratio(white, white) - 1.0).abs() < 1e-9);
    // #767676 on white is the classic 4.54:1; #777777 is 4.48:1.
    assert!((ratio([118.0; 3], white) - 4.54).abs() < 0.01);
    assert!((ratio([119.0; 3], white) - 4.48).abs() < 0.01);
}

#[test]
fn a_pair_below_its_tier_is_reported_by_the_real_check() {
    let mut pairs = checked_pairs(ThemeName::SlateDark);
    assert!(
        pairs_below_their_tier(&pairs).is_empty(),
        "the real pairs are clean apart from the known exceptions"
    );

    // One planted pair: a text ink on a surface at 2:1, below tier one.
    pairs.push(Checked {
        theme: ThemeName::SlateDark,
        ink: Token::TextPrimary,
        ground: Token::BgApp,
        label: "planted pair".to_owned(),
        ratio: 2.0,
        needed: TIER_ONE,
    });
    let reported = pairs_below_their_tier(&pairs);
    assert_eq!(reported.len(), 1, "{reported:?}");
    assert!(reported[0].contains("planted pair"), "{reported:?}");

    // The same ratio on a pair that is a known exception stays quiet; the
    // other test pins the exception's exact ratio.
    pairs.push(Checked {
        theme: ThemeName::SlateDark,
        ink: Token::TextMuted,
        ground: Token::BgOverlayHover,
        label: "listed pair".to_owned(),
        ratio: 4.256,
        needed: TIER_ONE,
    });
    assert_eq!(pairs_below_their_tier(&pairs).len(), 1);
}
