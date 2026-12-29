//! A one-line text field with its inks: the one place that gives a field its
//! colours. The toolkit's input draws its caret and selection from its own
//! style but its text in the ink of the element round it, so the field comes
//! with the element that carries that ink.

#[cfg(any(test, feature = "driver"))]
use std::cell::RefCell;
#[cfg(any(test, feature = "driver"))]
use std::collections::HashMap;

use gpui_kit::base::input::{Input, InputEditorStyle, InputState};
use gpui_kit::{
    AnyElement, App, Entity, IntoElement, ParentElement, Styled, TestSupportExt, div, prelude::*,
};
#[cfg(any(test, feature = "driver"))]
use gpui_kit::{Global, Hsla, canvas};

use crate::theme::{Theme, Token};

/// A field's inks in `theme`: its text and caret in the primary ink, its
/// placeholder muted, a selection in the theme's selection fill.
pub fn style(theme: &Theme) -> InputEditorStyle {
    let colour = |token| theme.color(token).rgba();
    InputEditorStyle {
        foreground: colour(Token::TextPrimary).into(),
        muted_foreground: colour(Token::TextMuted).into(),
        selection: colour(Token::SelectionBg).into(),
        caret: colour(Token::TextPrimary).into(),
        ..InputEditorStyle::default()
    }
}

/// The field `state`, its inks set from `theme`, inside the element `id`
/// that carries the ink its text is drawn in. The element grows to the room
/// its parent leaves.
pub fn field(
    id: &'static str,
    state: &Entity<InputState>,
    theme: &Theme,
    cx: &mut App,
) -> AnyElement {
    let style = style(theme);
    let ink = style.foreground;
    state.update(cx, |state, _| state.set_editor_style(style));
    let field = div().id(id).relative().flex_1().min_w_0().text_color(ink);
    // Test and driver builds record the ink the text is laid out in.
    #[cfg(any(test, feature = "driver"))]
    let field = field.child(
        canvas(
            move |_, window, cx| {
                if let Some(seen) = cx.try_global::<SeenInks>() {
                    seen.0.borrow_mut().insert(id, window.text_style().color);
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0(),
    );
    field
        .child(Input::new(state))
        .test_support()
        .into_any_element()
}

/// The ink each field's text was last laid out in, by the id of the element
/// that carries it. Kept only while a test has set this up.
#[cfg(any(test, feature = "driver"))]
#[derive(Default)]
pub struct SeenInks(pub RefCell<HashMap<&'static str, Hsla>>);

#[cfg(any(test, feature = "driver"))]
impl Global for SeenInks {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeName;

    #[test]
    fn the_caret_is_the_primary_ink_and_a_selection_the_selection_fill() {
        for name in ThemeName::ALL {
            let theme = Theme::new(name);
            let colour = |token| Hsla::from(theme.color(token).rgba());
            let style = style(&theme);
            assert_eq!(style.foreground, colour(Token::TextPrimary), "{name:?}");
            assert_eq!(style.caret, colour(Token::TextPrimary), "{name:?}");
            assert_eq!(style.selection, colour(Token::SelectionBg), "{name:?}");
        }
    }
}
