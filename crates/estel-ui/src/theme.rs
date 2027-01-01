//! The three themes and their 47 tokens. Every colour in the program is
//! written here and nowhere else.
//!
//! One table holds all of it: a row per token with its name, then its value in
//! Slate Dark, Warm Light and Sepia Dark.

use gpui_kit::{Global, Hsla, Rgba};

/// A colour with its opacity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    /// 0.0 is clear, 1.0 is solid.
    pub alpha: f32,
}

impl Color {
    /// The colour as GPUI paints it.
    pub fn rgba(self) -> Rgba {
        Rgba {
            r: f32::from(self.red) / 255.0,
            g: f32::from(self.green) / 255.0,
            b: f32::from(self.blue) / 255.0,
            a: self.alpha,
        }
    }
}

/// A shadow below a floating surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub color: Color,
}

/// What a token holds: 46 of the 47 are colours and one is a shadow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TokenValue {
    Color(Color),
    Shadow(Shadow),
}

const fn hex(rgb: u32) -> TokenValue {
    TokenValue::Color(Color {
        red: (rgb >> 16) as u8,
        green: (rgb >> 8) as u8,
        blue: rgb as u8,
        alpha: 1.0,
    })
}

const fn rgba(red: u8, green: u8, blue: u8, alpha: f32) -> TokenValue {
    TokenValue::Color(Color {
        red,
        green,
        blue,
        alpha,
    })
}

const fn shadow(x: f32, y: f32, blur: f32, color: TokenValue) -> TokenValue {
    match color {
        TokenValue::Color(color) => TokenValue::Shadow(Shadow { x, y, blur, color }),
        TokenValue::Shadow(_) => panic!("a shadow takes a colour"),
    }
}

macro_rules! tokens {
    ($($variant:ident, $css:literal, $slate:expr, $warm:expr, $sepia:expr;)*) => {
        /// The number of tokens every theme has.
        pub const TOKEN_COUNT: usize = [$($css),*].len();

        /// A named value that every theme defines.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Token {
            $($variant),*
        }

        impl Token {
            pub const ALL: [Token; TOKEN_COUNT] = [$(Token::$variant),*];

            /// The name the token has in the design, such as `--bg-app`.
            pub const fn css_name(self) -> &'static str {
                match self {
                    $(Token::$variant => $css),*
                }
            }
        }

        const SLATE_DARK: [TokenValue; TOKEN_COUNT] = [$($slate),*];
        const WARM_LIGHT: [TokenValue; TOKEN_COUNT] = [$($warm),*];
        const SEPIA_DARK: [TokenValue; TOKEN_COUNT] = [$($sepia),*];
    };
}

tokens! {
    BgApp, "--bg-app", hex(0x0F1115), hex(0xEAE5DC), hex(0x14100E);
    BgSidebar, "--bg-sidebar", hex(0x14171D), hex(0xF2EEE6), hex(0x1A1512);
    BgCanvas, "--bg-canvas", hex(0x181B22), hex(0xFAF7F1), hex(0x201A17);
    BgElevated, "--bg-elevated", hex(0x1E222B), hex(0xFFFDF9), hex(0x28211D);
    BgHover, "--bg-hover", hex(0x232833), hex(0xE9E4DA), hex(0x2F2722);
    BgActive, "--bg-active", hex(0x272D3A), hex(0xE1DBD0), hex(0x362D27);
    BgOverlay, "--bg-overlay", hex(0x232833), hex(0xFFFFFF), hex(0x2F2722);
    BgOverlayHover, "--bg-overlay-hover", hex(0x2A3140), hex(0xF3EFE8), hex(0x372E28);
    BorderSubtle, "--border-subtle", hex(0x262B36), hex(0xDDD6CA), hex(0x332A24);
    BorderStrong, "--border-strong", hex(0x384152), hex(0xC4BBAE), hex(0x4A3E36);
    BorderOverlay, "--border-overlay", hex(0x384152), hex(0xB0A596), hex(0x4A3E36);
    TextPrimary, "--text-primary", hex(0xE4E7EE), hex(0x221F1B), hex(0xE8DFD3);
    TextSecondary, "--text-secondary", hex(0xA1AAB8), hex(0x544E46), hex(0xB3A697);
    TextMuted, "--text-muted", hex(0x8A94A5), hex(0x676057), hex(0xA19485);
    Brand, "--brand", hex(0xD9A35B), hex(0xA8711F), hex(0xD9A35B);
    AccentPrimary, "--accent-primary", hex(0x5E8BFF), hex(0x3A66C2), hex(0xD49B54);
    AccentHover, "--accent-hover", hex(0x759CFF), hex(0x2E56AB), hex(0xE0AC69);
    AccentStrong, "--accent-strong", hex(0x3F6FE0), hex(0x3A66C2), hex(0xD49B54);
    AccentSubtle, "--accent-subtle", rgba(94, 139, 255, 0.16), rgba(58, 102, 194, 0.12), rgba(212, 155, 84, 0.16);
    OnAccent, "--on-accent", hex(0xFFFFFF), hex(0xFFFFFF), hex(0x14100E);
    SelectionBg, "--selection-bg", rgba(94, 139, 255, 0.28), rgba(58, 102, 194, 0.22), rgba(212, 155, 84, 0.26);
    CanonCharacter, "--canon-character", hex(0x6FA3F7), hex(0x2E66B8), hex(0x7AA3D9);
    CanonLocation, "--canon-location", hex(0x64B88E), hex(0x2A7D56), hex(0x75B38E);
    CanonItem, "--canon-item", hex(0xD9A756), hex(0xA16B17), hex(0xD9A552);
    CanonLore, "--canon-lore", hex(0xA78BFA), hex(0x6D4CC2), hex(0xB094E0);
    CanonFaction, "--canon-faction", hex(0xE07A7A), hex(0xB84242), hex(0xD97C73);
    SwatchTeal, "--swatch-teal", hex(0x58B8C2), hex(0x1E7E8A), hex(0x6FB5B0);
    SwatchRose, "--swatch-rose", hex(0xD676A8), hex(0xB0447E), hex(0xD4859F);
    SwatchNeutral, "--swatch-neutral", hex(0x8B95A7), hex(0x6B6358), hex(0x9A8C7E);
    MarkerTodo, "--marker-todo", hex(0xD9A24B), hex(0x9B6610), hex(0xE5844F);
    MarkerRetcon, "--marker-retcon", hex(0xE07070), hex(0xB83838), hex(0xE07070);
    Milestone, "--milestone", hex(0xD9A24B), hex(0x9B6610), hex(0xD9A24B);
    DiagError, "--diag-error", hex(0xE56B6F), hex(0xBB343A), hex(0xE56B6F);
    DiagErrorBg, "--diag-error-bg", rgba(229, 107, 111, 0.10), rgba(201, 59, 66, 0.09), rgba(229, 107, 111, 0.10);
    DiagWarn, "--diag-warn", hex(0xE0A44E), hex(0xB57414), hex(0xE5844F);
    DiagWarnBg, "--diag-warn-bg", rgba(224, 164, 78, 0.10), rgba(181, 116, 20, 0.09), rgba(229, 132, 79, 0.10);
    DiagInfo, "--diag-info", hex(0x58B8C2), hex(0x1E7E8A), hex(0x58B8C2);
    DiagInfoBg, "--diag-info-bg", rgba(88, 184, 194, 0.10), rgba(30, 126, 138, 0.09), rgba(88, 184, 194, 0.10);
    DiagContinuity, "--diag-continuity", hex(0xA78BFA), hex(0x6D4CC2), hex(0xB094E0);
    DiagContinuityBg, "--diag-continuity-bg", rgba(167, 139, 250, 0.10), rgba(109, 76, 194, 0.09), rgba(176, 148, 224, 0.10);
    CommentAnchorBg, "--comment-anchor-bg", rgba(228, 231, 238, 0.10), rgba(34, 31, 27, 0.07), rgba(232, 223, 211, 0.10);
    DiffAddText, "--diff-add-text", hex(0x7FD9A2), hex(0x1B6B3A), hex(0x7FD9A2);
    DiffAddBg, "--diff-add-bg", rgba(72, 187, 120, 0.16), rgba(34, 139, 76, 0.14), rgba(72, 187, 120, 0.16);
    DiffDelText, "--diff-del-text", hex(0xF08A8A), hex(0xA6262C), hex(0xF08A8A);
    DiffDelBg, "--diff-del-bg", rgba(229, 107, 111, 0.16), rgba(201, 59, 66, 0.12), rgba(229, 107, 111, 0.16);
    ShadowOverlay, "--shadow-overlay", shadow(0.0, 8.0, 24.0, rgba(0, 0, 0, 0.42)), shadow(0.0, 8.0, 24.0, rgba(24, 20, 15, 0.14)), shadow(0.0, 8.0, 24.0, rgba(0, 0, 0, 0.48));
    BackdropDim, "--backdrop-dim", rgba(8, 10, 14, 0.56), rgba(24, 20, 15, 0.32), rgba(12, 9, 7, 0.58);
}

/// One of the three themes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ThemeName {
    #[default]
    SlateDark,
    WarmLight,
    SepiaDark,
}

impl ThemeName {
    pub const ALL: [ThemeName; 3] = [Self::SlateDark, Self::WarmLight, Self::SepiaDark];

    /// The name used on the command line: `slate-dark`, `warm-light` or
    /// `sepia-dark`.
    pub const fn slug(self) -> &'static str {
        match self {
            Self::SlateDark => "slate-dark",
            Self::WarmLight => "warm-light",
            Self::SepiaDark => "sepia-dark",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|name| name.slug() == slug)
    }
}

/// The 47 values of one theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    name: ThemeName,
    values: &'static [TokenValue; TOKEN_COUNT],
    /// A token that takes the value of another one here.
    standing_in: Option<(Token, Token)>,
    /// Every colour as seen through a layer of this strength laid over
    /// this colour.
    seen_through: Option<(Color, f32)>,
}

impl Theme {
    pub fn new(name: ThemeName) -> Self {
        let values = match name {
            ThemeName::SlateDark => &SLATE_DARK,
            ThemeName::WarmLight => &WARM_LIGHT,
            ThemeName::SepiaDark => &SEPIA_DARK,
        };
        Self {
            name,
            values,
            standing_in: None,
            seen_through: None,
        }
    }

    /// The theme with `token` drawn in the value of `instead`, for a
    /// surface that sets its text in another colour than the page does.
    pub fn with(self, token: Token, instead: Token) -> Self {
        Self {
            standing_in: Some((token, instead)),
            ..self
        }
    }

    /// The theme as seen through a layer of `strength`, from 0 to 1, laid
    /// over the colour of `under`: what a surface drawn whole and then
    /// faded as one shows.
    pub fn seen_through(self, under: Token, strength: f32) -> Self {
        Self {
            seen_through: Some((self.color(under), strength)),
            ..self
        }
    }

    pub fn name(&self) -> ThemeName {
        self.name
    }

    pub fn get(&self, token: Token) -> TokenValue {
        let token = match self.standing_in {
            Some((from, to)) if from == token => to,
            _ => token,
        };
        let value = self.values[token as usize];
        let Some((under, strength)) = self.seen_through else {
            return value;
        };
        let mix =
            |u: u8, o: u8| (f32::from(u) + (f32::from(o) - f32::from(u)) * strength).round() as u8;
        let seen = |color: Color| Color {
            red: mix(under.red, color.red),
            green: mix(under.green, color.green),
            blue: mix(under.blue, color.blue),
            alpha: color.alpha,
        };
        match value {
            TokenValue::Color(color) => TokenValue::Color(seen(color)),
            TokenValue::Shadow(shadow) => TokenValue::Shadow(Shadow {
                color: seen(shadow.color),
                ..shadow
            }),
        }
    }

    /// The colour of a token. For the shadow token it is the shadow's colour.
    pub fn color(&self, token: Token) -> Color {
        match self.get(token) {
            TokenValue::Color(color) => color,
            TokenValue::Shadow(shadow) => shadow.color,
        }
    }
}

/// The knob of a switch: white in every theme, on the accent and off it.
pub const SWITCH_KNOB: Color = Color {
    red: 0xFF,
    green: 0xFF,
    blue: 0xFF,
    alpha: 1.0,
};

/// The theme the program is showing. It is a GPUI global, so every window
/// reads the same one.
pub struct ActiveTheme(pub Theme);

impl Global for ActiveTheme {}
/// `color` with each channel scaled by `factor`, no channel above full.
pub fn brightened(color: Hsla, factor: f32) -> Hsla {
    let rgb = color.to_rgb();
    let up = |channel: f32| (channel * factor).min(1.0);
    Hsla::from(Rgba {
        r: up(rgb.r),
        g: up(rgb.g),
        b: up(rgb.b),
        a: rgb.a,
    })
}

/// `share` of `over` mixed into `into`, channel by channel, as CSS
/// `color-mix(in srgb, over share, into)` does.
pub fn mixed(over: Color, into: Color, share: f32) -> Rgba {
    let (a, b) = (over.rgba(), into.rgba());
    let mix = |x: f32, y: f32| x * share + y * (1.0 - share);
    Rgba {
        r: mix(a.r, b.r),
        g: mix(a.g, b.g),
        b: mix(a.b, b.b),
        a: mix(a.a, b.a),
    }
}

/// `color` with its opacity scaled by `alpha`.
pub fn tinted(color: Hsla, alpha: f32) -> Hsla {
    Hsla {
        a: color.a * alpha,
        ..color
    }
}

#[cfg(test)]
mod tests {
    use estel_assets::mark::TILES;

    use super::{Theme, ThemeName, Token};

    fn rgb(theme: &Theme, token: Token) -> [u8; 3] {
        let color = theme.color(token);
        [color.red, color.green, color.blue]
    }

    #[test]
    fn every_theme_has_one_app_icon_tile() {
        for name in ThemeName::ALL {
            let count = TILES
                .iter()
                .filter(|tile| tile.theme == name.slug())
                .count();
            assert_eq!(count, 1, "{}", name.slug());
        }
        assert_eq!(TILES.len(), ThemeName::ALL.len());
    }

    #[test]
    fn each_tile_draws_the_mark_in_its_theme_colours() {
        for tile in &TILES {
            let theme = Theme::new(ThemeName::from_slug(tile.theme).expect("a theme"));
            assert_eq!(tile.top_star, rgb(&theme, Token::Brand), "{}", tile.theme);
            if tile.theme != "warm-light" {
                assert_eq!(
                    tile.background,
                    rgb(&theme, Token::BgElevated),
                    "{}",
                    tile.theme
                );
                assert_eq!(
                    tile.lower_stars,
                    rgb(&theme, Token::TextPrimary),
                    "{}",
                    tile.theme
                );
            }
        }
        let slate = TILES
            .iter()
            .find(|tile| tile.theme == "slate-dark")
            .expect("slate");
        let edge = rgb(&Theme::new(ThemeName::SlateDark), Token::BorderStrong);
        assert_eq!(slate.border, Some(edge));
    }

    #[test]
    fn the_light_tile_colours_are_its_own_and_in_no_theme_token() {
        let warm = TILES
            .iter()
            .find(|tile| tile.theme == "warm-light")
            .expect("warm");
        assert_eq!(warm.background, [0xF4, 0xEE, 0xE3]);
        assert_eq!(warm.lower_stars, [0x3B, 0x32, 0x28]);
        assert_eq!(warm.border, None);
        for name in ThemeName::ALL {
            let theme = Theme::new(name);
            for token in Token::ALL {
                let value = rgb(&theme, token);
                assert_ne!(
                    value,
                    warm.background,
                    "{} {}",
                    name.slug(),
                    token.css_name()
                );
                assert_ne!(
                    value,
                    warm.lower_stars,
                    "{} {}",
                    name.slug(),
                    token.css_name()
                );
            }
        }
    }
}
