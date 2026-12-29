//! The keyboard focus ring: 2 px of the accent, 1 px outside the control,
//! drawn over it without taking any room, so nothing moves when it shows.

#[cfg(any(test, feature = "driver"))]
use std::cell::RefCell;

use gpui_kit::{
    AnyElement, InteractiveElement, IntoElement, ParentElement, Rgba, Styled, TestSupportExt, div,
    px,
};
#[cfg(any(test, feature = "driver"))]
use gpui_kit::{Global, Hsla, canvas};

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

/// [`outside`], standing in a layer of its parent's size that a test can
/// find as `focus-ring`; its colour goes into [`SeenRing`] when a test has
/// set that up. Only one control has the focus, so only one shows.
pub fn found(colour: Rgba, radius: f32) -> AnyElement {
    let layer = div()
        .id("focus-ring")
        .absolute()
        .top_0()
        .left_0()
        .size_full();
    // Test and driver builds record the colour the ring is drawn in.
    #[cfg(any(test, feature = "driver"))]
    let layer = layer.child(
        canvas(
            move |_, _, cx| {
                if let Some(seen) = cx.try_global::<SeenRing>() {
                    *seen.0.borrow_mut() = Some(Hsla::from(colour));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0(),
    );
    layer
        .child(outside(colour, radius))
        .test_support()
        .into_any_element()
}

/// The colour [`found`] last drew its ring in. Kept only while a test has
/// set this up.
#[cfg(any(test, feature = "driver"))]
#[derive(Default)]
pub struct SeenRing(pub RefCell<Option<Hsla>>);

#[cfg(any(test, feature = "driver"))]
impl Global for SeenRing {}
