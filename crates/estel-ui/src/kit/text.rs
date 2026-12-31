//! Text styles the shell shares.

use gpui_kit::{Div, FontWeight, Styled, px};

use crate::theme::{Theme, Token};

/// The type of a text style.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub weight: f32,
    pub line_height: f32,
    pub uppercase: bool,
    /// Extra space between letters, in ems. The toolkit cannot set it yet,
    /// so it is kept here for when it can.
    pub tracking_em: f32,
    pub ink: Token,
}

/// Section titles inside a panel ("In this scene").
pub const SECTION_TITLE: TextStyle = TextStyle {
    size: 12.0,
    weight: 600.0,
    line_height: 16.0,
    uppercase: true,
    tracking_em: 0.04,
    ink: Token::TextMuted,
};

/// A heading over a group of a menu's rows ("Recent projects"); the line
/// is the menu's own, as the design leaves it.
pub const MENU_HEADING: TextStyle = TextStyle {
    size: 11.0,
    weight: 600.0,
    line_height: 13.0,
    uppercase: true,
    tracking_em: 0.04,
    ink: Token::TextMuted,
};

/// The title in a dock's header ("Manuscript").
pub const DOCK_TITLE: TextStyle = TextStyle {
    size: 13.0,
    weight: 600.0,
    line_height: 16.0,
    uppercase: false,
    tracking_em: 0.0,
    ink: Token::TextPrimary,
};

impl TextStyle {
    /// `text` as the style shows it.
    pub fn text(&self, text: &str) -> String {
        if self.uppercase {
            text.to_uppercase()
        } else {
            text.to_owned()
        }
    }

    /// `element` set in this style.
    pub fn apply(&self, element: Div, theme: &Theme) -> Div {
        element
            .font_family(crate::UI_FONT)
            .text_size(px(self.size))
            .font_weight(FontWeight(self.weight))
            .line_height(px(self.line_height))
            .text_color(theme.color(self.ink).rgba())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_titles_are_twelve_pixels_semibold_uppercase_and_tracked() {
        assert_eq!(SECTION_TITLE.size, 12.0);
        assert_eq!(SECTION_TITLE.weight, 600.0);
        assert_eq!(SECTION_TITLE.line_height, 16.0);
        assert_eq!(SECTION_TITLE.tracking_em, 0.04);
        assert_eq!(SECTION_TITLE.text("In this scene"), "IN THIS SCENE");
    }

    #[test]
    fn a_dock_title_is_thirteen_pixels_semibold_in_the_primary_ink() {
        assert_eq!(DOCK_TITLE.size, 13.0);
        assert_eq!(DOCK_TITLE.weight, 600.0);
        assert_eq!(DOCK_TITLE.ink, Token::TextPrimary);
        assert_eq!(DOCK_TITLE.text("Manuscript"), "Manuscript");
    }
}
