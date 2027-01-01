//! How a page's prose is set: the typography table for the writer's
//! settings, the font family and the paragraph style. Every page holds one;
//! the window gives the same one to all its pages.

use std::hash::{DefaultHasher, Hash, Hasher};

use gpui_kit::SharedString;

use super::layout::{MONO_FONT, PROSE_FONT};
use super::typography::{ParagraphStyle, Typography};
use crate::theme::ThemeName;

/// The prose fonts Estel brings with it, first in the list and always there.
pub const BUNDLED_PROSE_FONTS: [&str; 3] = [PROSE_FONT, crate::UI_FONT, MONO_FONT];

/// How the prose of a page is set.
#[derive(Debug, Clone, PartialEq)]
pub struct ProseLook {
    pub typography: Typography,
    /// The family the prose is drawn in: always one the system has.
    pub family: SharedString,
    pub style: ParagraphStyle,
    /// Typed quotes, dashes and ellipses become typographic ones. It changes
    /// no layout.
    pub smart_typography: bool,
}

impl ProseLook {
    /// The standard table in Merriweather, in `style`.
    pub fn standard(style: ParagraphStyle) -> Self {
        Self {
            typography: Typography::STANDARD,
            family: PROSE_FONT.into(),
            style,
            smart_typography: true,
        }
    }

    /// Whether blocks laid out for `other` would be laid out the same way
    /// for this look.
    pub fn same_layout(&self, other: &Self) -> bool {
        self.typography == other.typography
            && self.family == other.family
            && self.style == other.style
    }

    /// A number that changes when anything a laid-out block depends on
    /// changes: the table, the family, the paragraph style or the theme.
    pub fn hash(&self, theme: ThemeName) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.typography.hash(self.style, theme).hash(&mut hasher);
        self.family.hash(&mut hasher);
        hasher.finish()
    }
}

impl From<ParagraphStyle> for ProseLook {
    fn from(style: ParagraphStyle) -> Self {
        Self::standard(style)
    }
}

/// The family to draw prose in for the font the writer chose: the chosen
/// one when it is bundled or `installed` says the system has it, Merriweather
/// otherwise. The chosen name itself stays in the settings file.
pub fn prose_family(chosen: &str, installed: impl Fn(&str) -> bool) -> SharedString {
    let chosen = chosen.trim();
    if BUNDLED_PROSE_FONTS.contains(&chosen) || (!chosen.is_empty() && installed(chosen)) {
        chosen.to_owned().into()
    } else {
        PROSE_FONT.into()
    }
}

/// The fonts the Prose font list offers: the bundled ones first, then the
/// system's sorted without regard to case, each once. The display face of
/// the openings' titles is not offered.
pub fn font_choices(system: impl IntoIterator<Item = String>) -> Vec<SharedString> {
    let display = super::typography::opening::DISPLAY_FONT;
    let mut others: Vec<String> = system
        .into_iter()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .filter(|name| !BUNDLED_PROSE_FONTS.contains(&name.as_str()))
        .filter(|name| !name.starts_with("Fraunces") && name != display)
        .collect();
    others.sort_by_key(|name| name.to_lowercase());
    others.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    BUNDLED_PROSE_FONTS
        .iter()
        .map(|name| SharedString::from(*name))
        .chain(others.into_iter().map(SharedString::from))
        .collect()
}

impl super::view::ProseView {
    pub fn style(&self) -> ParagraphStyle {
        self.look.style
    }

    /// How the page's prose is set.
    pub fn look(&self) -> &ProseLook {
        &self.look
    }

    /// Shows the page in another paragraph style from the next frame on.
    pub fn set_style(&mut self, style: ParagraphStyle) {
        self.look.style = style;
    }

    /// Sets the page's prose another way from the next frame on.
    pub fn set_look(&mut self, look: ProseLook) {
        self.look = look;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one fallback rule, for every way a name can come.
    #[test]
    fn a_font_the_system_lacks_is_drawn_in_merriweather() {
        let system = |name: &str| ["Georgia", "Segoe UI"].contains(&name);
        let table: &[(&str, &str)] = &[
            ("Merriweather", "Merriweather"),
            ("Inter", "Inter"),
            ("JetBrains Mono", "JetBrains Mono"),
            ("Georgia", "Georgia"),
            ("A Font Nobody Has", "Merriweather"),
            ("", "Merriweather"),
            ("  ", "Merriweather"),
        ];
        for (chosen, drawn) in table {
            assert_eq!(prose_family(chosen, system).as_ref(), *drawn, "{chosen:?}");
        }
    }

    #[test]
    fn the_list_starts_with_the_bundled_fonts_then_the_systems_sorted_once_each() {
        let system = [
            "zapfino",
            "Arial",
            "Inter",
            "georgia",
            "Georgia",
            "Fraunces 72pt",
            "Fraunces",
            "Merriweather",
            "Bodoni",
            "",
        ]
        .map(String::from);
        let names: Vec<String> = font_choices(system)
            .into_iter()
            .map(|name| name.to_string())
            .collect();
        assert_eq!(
            names,
            [
                "Merriweather",
                "Inter",
                "JetBrains Mono",
                "Arial",
                "Bodoni",
                "georgia",
                "zapfino"
            ]
        );
    }

    #[test]
    fn the_hash_follows_the_family_the_table_and_the_style() {
        let base = ProseLook::standard(ParagraphStyle::WebSerialBlock);
        let theme = ThemeName::SlateDark;
        let mut other = base.clone();
        other.family = "Inter".into();
        assert_ne!(base.hash(theme), other.hash(theme));
        let mut other = base.clone();
        other.typography = Typography::from_settings(18.0, 1.75, 66.0);
        assert_ne!(base.hash(theme), other.hash(theme));
        let other = ProseLook::standard(ParagraphStyle::BookIndent);
        assert_ne!(base.hash(theme), other.hash(theme));
        assert_eq!(base.hash(theme), base.clone().hash(theme));
    }
}
