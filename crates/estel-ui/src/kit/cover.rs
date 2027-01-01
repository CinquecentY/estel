//! The cover that lies over the whole window while a surface that closes
//! on a press outside it is open: nothing under it takes a press, the
//! pointer or the wheel, and a press on it only closes the surface.

use gpui_kit::{App, ElementId, InteractiveElement, Pixels, Size, Stateful, Styled, Window, div};

/// A cover of `size` that runs `close` on any press and stops the press and
/// the wheel there.
pub fn outside(
    id: impl Into<ElementId>,
    size: Size<Pixels>,
    close: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .absolute()
        .top_0()
        .left_0()
        .w(size.width)
        .h(size.height)
        .occlude()
        .on_any_mouse_down(move |_, window, cx| {
            cx.stop_propagation();
            window.prevent_default();
            close(window, cx);
        })
        .on_scroll(|_, _, cx| cx.stop_propagation())
}
