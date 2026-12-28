//! The grip on a dock's edge: the toolkit's resize handle, drawn the way
//! Estel draws it. Idle it shows nothing; under the pointer a 1 px line on
//! the edge and a short grip; while dragged the line and grip turn to the
//! accent and the line is 2 px wide.

use std::rc::Rc;

use gpui_kit::base::{ResizeHandle, ResizeHandleState, resize_handle};
use gpui_kit::{
    Axis, Context, ElementId, IntoElement, ParentElement, Render, Styled, Window, div, px, relative,
};

use crate::theme::{ActiveTheme, Token};

/// The grip: a short rounded bar centred on the edge.
pub const GRIP_WIDTH: f32 = 5.0;
pub const GRIP_HEIGHT: f32 = 32.0;
const GRIP_RADIUS: f32 = 3.0;
/// The line under the pointer, and while dragged.
pub const LINE: f32 = 1.0;
pub const DRAG_LINE: f32 = 2.0;

/// What a drag of a dock's edge carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EdgeDrag;

/// Nothing follows the pointer while an edge is dragged; the dock itself
/// moves.
pub struct NoGhost;

impl Render for NoGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// The tokens of the line and the grip in each state, `None` for none.
pub fn colours(state: ResizeHandleState) -> Option<(Token, Token, f32)> {
    match state {
        ResizeHandleState::Idle => None,
        ResizeHandleState::Hovered => Some((Token::BorderStrong, Token::TextMuted, LINE)),
        ResizeHandleState::Pressed | ResizeHandleState::Dragging => {
            Some((Token::AccentPrimary, Token::AccentPrimary, DRAG_LINE))
        }
    }
}

/// A grip for a vertical edge, its line over the pixel the handle sits on.
pub fn vertical_grip(id: impl Into<ElementId>) -> ResizeHandle<EdgeDrag, NoGhost> {
    resize_handle(id, Axis::Horizontal)
        .on_drag(EdgeDrag, |_, _, _, cx| {
            gpui_kit::AppContext::new(cx, |_| NoGhost)
        })
        .with_appearance(Rc::new(|handle, _, cx| {
            let theme = cx.global::<ActiveTheme>().0;
            let mut edge = div().relative().h_full().w(px(LINE)).flex_none();
            if let Some((line, grip, width)) = colours(handle.state()) {
                edge = edge
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .h_full()
                            // The 2 px line grows to the left of the edge.
                            .left(px(LINE - width))
                            .w(px(width))
                            .bg(theme.color(line).rgba()),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px((LINE - GRIP_WIDTH) / 2.0))
                            .top(relative(0.5))
                            .mt(px(-GRIP_HEIGHT / 2.0))
                            .w(px(GRIP_WIDTH))
                            .h(px(GRIP_HEIGHT))
                            .rounded(px(GRIP_RADIUS))
                            .bg(theme.color(grip).rgba()),
                    );
            }
            Some(edge.into_any_element())
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grip_shows_a_line_and_grip_on_hover_and_turns_to_the_accent_when_dragged() {
        assert_eq!(colours(ResizeHandleState::Idle), None);
        assert_eq!(
            colours(ResizeHandleState::Hovered),
            Some((Token::BorderStrong, Token::TextMuted, 1.0))
        );
        for state in [ResizeHandleState::Pressed, ResizeHandleState::Dragging] {
            assert_eq!(
                colours(state),
                Some((Token::AccentPrimary, Token::AccentPrimary, 2.0))
            );
        }
        assert_eq!((GRIP_WIDTH, GRIP_HEIGHT), (5.0, 32.0));
    }
}
