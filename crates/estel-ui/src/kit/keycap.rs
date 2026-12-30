//! Keycaps: a shortcut outside menus, one cap per key. Keys pressed together
//! sit 3 px apart; the two steps of a chord are split by a small arrow. The
//! group says the whole shortcut aloud once; it is no stop for the keyboard
//! and takes no clicks.

use estel_assets::icons::{self, Weight};
use gpui_kit::{
    Div, ElementId, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px, svg,
};

use crate::keymap::{Cap, MenuPiece, Shown};
use crate::prose::layout::MONO_FONT;
use crate::theme::{Theme, Token};

/// A cap: its height and least width, the room either side of its label,
/// its corners and its label. Its edge is 1 px, and 2 px along the bottom.
pub const CAP_HEIGHT: f32 = 18.0;
pub const CAP_MIN_WIDTH: f32 = 18.0;
pub const CAP_PADDING_X: f32 = 4.0;
pub const CAP_RADIUS: f32 = 3.0;
pub const LABEL_SIZE: f32 = 10.5;
/// A symbol in a cap, and in a menu's shortcut.
pub const SYMBOL: f32 = 11.0;
/// The room between the caps of one step, between a step and the arrow,
/// and either side of the arrow; the arrow's size.
pub const CAP_GAP: f32 = 3.0;
pub const STEP_GAP: f32 = 4.0;
pub const ARROW_MARGIN: f32 = 1.0;
pub const ARROW: f32 = 10.0;
/// The room between the symbols and the key of a menu's shortcut.
pub const MENU_SYMBOL_GAP: f32 = 1.0;

/// The tokens of a cap: fill, edge and label; and of the arrow.
pub const CAP_FILL: Token = Token::BgApp;
pub const CAP_EDGE: Token = Token::BorderStrong;
pub const CAP_LABEL: Token = Token::TextSecondary;
pub const ARROW_INK: Token = Token::TextMuted;

/// One cap, without its label.
fn face(theme: &Theme) -> Div {
    let colour = |token| theme.color(token).rgba();
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(CAP_HEIGHT))
        .min_w(px(CAP_MIN_WIDTH))
        .px(px(CAP_PADDING_X))
        .rounded(px(CAP_RADIUS))
        .bg(colour(CAP_FILL))
        .border_1()
        .border_b_2()
        .border_color(colour(CAP_EDGE))
        .font_family(MONO_FONT)
        .text_size(px(LABEL_SIZE))
        .line_height(px(LABEL_SIZE))
        .text_color(colour(CAP_LABEL))
        .whitespace_nowrap()
}

/// The caps of `shown`, as the group `id`. Its caps are `<id>-cap` 0, 1, …
/// and the arrows `<id>-arrow` 0, 1, ….
pub fn keycaps(id: &str, shown: &Shown, theme: &Theme) -> impl IntoElement + use<> {
    let colour = |token| theme.color(token).rgba();
    let mut index = 0;
    let mut group = div()
        .id(SharedString::from(id.to_owned()))
        .role(Role::Image)
        .aria_label(shown.spoken.clone())
        .test_support()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(STEP_GAP));
    for (step_index, step) in shown.steps.iter().enumerate() {
        if step_index > 0 {
            group = group.child(
                svg()
                    .path(icons::path("caret-right", Weight::Regular))
                    .size(px(ARROW))
                    .mx(px(ARROW_MARGIN))
                    .flex_none()
                    .text_color(colour(ARROW_INK))
                    .id(ElementId::NamedInteger(
                        format!("{id}-arrow").into(),
                        step_index as u64 - 1,
                    ))
                    .test_support(),
            );
        }
        let mut caps = div().flex().flex_none().gap(px(CAP_GAP));
        for cap in step {
            let face = face(theme)
                .id(ElementId::NamedInteger(format!("{id}-cap").into(), index))
                .test_support();
            index += 1;
            caps = caps.child(match cap {
                Cap::Word(word) => face.child(word.clone()),
                Cap::Icon(name) => face.child(
                    svg()
                        .path(icons::path(name, Weight::Regular))
                        .size(px(SYMBOL))
                        .flex_none()
                        .text_color(colour(CAP_LABEL)),
                ),
            });
        }
        group = group.child(caps);
    }
    group
}

/// A menu's shortcut, as the group `id`: its text, and on macOS its
/// symbols before the key (`<id>-symbol` 0, 1, …), in `ink`.
pub fn menu_keys(id: &str, shown: &Shown, ink: Token, theme: &Theme) -> impl IntoElement + use<> {
    let colour = theme.color(ink).rgba();
    let mut symbol = 0;
    let mut group = div()
        .id(SharedString::from(id.to_owned()))
        .test_support()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(MENU_SYMBOL_GAP))
        .text_color(colour);
    for piece in &shown.menu {
        group = match piece {
            MenuPiece::Text(text) => group.child(SharedString::from(text.clone())),
            MenuPiece::Icon(name) => {
                symbol += 1;
                group.child(
                    svg()
                        .path(icons::path(name, Weight::Regular))
                        .size(px(SYMBOL))
                        .flex_none()
                        .text_color(colour)
                        .id(ElementId::NamedInteger(
                            format!("{id}-symbol").into(),
                            symbol - 1,
                        ))
                        .test_support(),
                )
            }
        };
    }
    group
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AbsoluteLength, Styled, px};

    use super::{ARROW_INK, CAP_EDGE, CAP_FILL, CAP_LABEL, face};
    use crate::theme::{Theme, ThemeName, Token};

    #[test]
    fn a_cap_has_the_corners_edges_fill_and_label_of_the_design_in_every_theme() {
        let at = |value: f32| Some(AbsoluteLength::Pixels(px(value)));
        for name in [
            ThemeName::SlateDark,
            ThemeName::WarmLight,
            ThemeName::SepiaDark,
        ] {
            let theme = Theme::new(name);
            let mut cap = face(&theme);
            let style = cap.style();
            let corners = &style.corner_radii;
            for corner in [
                corners.top_left,
                corners.top_right,
                corners.bottom_right,
                corners.bottom_left,
            ] {
                assert_eq!(corner, at(3.0), "{name:?}");
            }
            let edges = &style.border_widths;
            assert_eq!(
                (edges.top, edges.right, edges.bottom, edges.left),
                (at(1.0), at(1.0), at(2.0), at(1.0)),
                "{name:?}"
            );
            assert_eq!(
                style.text.font_family.as_ref().map(|f| f.as_ref()),
                Some("JetBrains Mono")
            );
            assert_eq!(style.text.font_size, at(10.5));
            assert_eq!(
                style.text.color,
                Some(theme.color(Token::TextSecondary).rgba().into())
            );
            assert_eq!(
                style.border_color,
                Some(theme.color(Token::BorderStrong).rgba().into())
            );
            assert_eq!(
                style.background,
                Some(theme.color(Token::BgApp).rgba().into())
            );
        }
    }

    #[test]
    fn a_cap_stands_out_on_a_tooltip_and_a_page_in_every_theme() {
        assert_eq!(
            (CAP_FILL, CAP_EDGE, CAP_LABEL, ARROW_INK),
            (
                Token::BgApp,
                Token::BorderStrong,
                Token::TextSecondary,
                Token::TextMuted
            )
        );
        for name in [
            ThemeName::SlateDark,
            ThemeName::WarmLight,
            ThemeName::SepiaDark,
        ] {
            let theme = Theme::new(name);
            for behind in [Token::BgOverlay, Token::BgSidebar, Token::BgCanvas] {
                assert_ne!(theme.color(CAP_FILL), theme.color(behind), "{name:?}");
            }
            assert_ne!(theme.color(CAP_EDGE), theme.color(CAP_FILL), "{name:?}");
            assert_ne!(theme.color(CAP_LABEL), theme.color(CAP_FILL), "{name:?}");
            assert_ne!(
                theme.color(ARROW_INK),
                theme.color(Token::BgOverlay),
                "{name:?}"
            );
        }
    }
}
