//! The keyboard focus ring: 2 px of the accent, 1 px outside the control,
//! drawn over it without taking any room, so nothing moves when it shows.

use gpui_kit::{AnyElement, IntoElement, Rgba, Styled, div, px};

/// The ring's width and how far outside the control it stands.
pub const WIDTH: f32 = 2.0;
pub const GAP: f32 = 1.0;

/// A ring around its parent, which must be `relative()`. `radius` is the
/// parent's own corner radius.
pub fn outside(colour: Rgba, radius: f32) -> AnyElement {
    let out = -(WIDTH + GAP);
    div()
        .absolute()
        .top(px(out))
        .left(px(out))
        .right(px(out))
        .bottom(px(out))
        .rounded(px(radius + WIDTH + GAP))
        .border(px(WIDTH))
        .border_color(colour)
        .into_any_element()
}
