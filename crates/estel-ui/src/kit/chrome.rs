//! What a window without the system's frame needs from the toolkit: the
//! options it opens with, which parts of the title bar the system treats as
//! its caption and buttons, and on Linux the moving, resizing and buttons the
//! window does for itself when it draws its own frame.

use gpui_kit::{
    AnyElement, CursorStyle, Decorations, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, ResizeEdge, Size, Styled, TestSupportExt, TitlebarOptions, Window,
    WindowBounds, WindowControlArea, WindowDecorations, WindowOptions, div, px, size,
};

/// The smallest the window can be made.
pub fn min_size() -> Size<Pixels> {
    size(
        px(estel_io::config::MIN_WIDTH),
        px(estel_io::config::MIN_HEIGHT),
    )
}

/// The options of the main window: no frame from the system, a frame of its
/// own on Linux where the compositor allows one, the minimum size, and
/// `bounds` when there are any.
pub fn window_options(title: &str, bounds: Option<WindowBounds>) -> WindowOptions {
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(title.to_owned().into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        window_bounds: bounds,
        window_min_size: Some(min_size()),
        window_decorations: Some(WindowDecorations::Client),
        app_owns_titlebar_drag: true,
        ..Default::default()
    }
}

/// Who handles the frame of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    /// The system moves, snaps and resizes the window from the parts the
    /// title bar names, and runs its buttons (Windows).
    System,
    /// The window draws its own frame and does all of it itself (Linux with
    /// client-side decorations).
    Own,
    /// The compositor draws a frame with its own buttons around the window
    /// (Linux with server-side decorations): the bar draws no buttons.
    Compositor,
}

impl Frame {
    /// The frame on Linux (`linux`) or elsewhere, with `decorations`.
    pub fn of(linux: bool, decorations: Decorations) -> Self {
        match (linux, decorations) {
            (false, _) => Self::System,
            (true, Decorations::Client { .. }) => Self::Own,
            (true, Decorations::Server) => Self::Compositor,
        }
    }

    /// The frame of `window` on this system.
    pub fn of_window(window: &Window) -> Self {
        Self::of(cfg!(target_os = "linux"), window.window_decorations())
    }

    /// Whether the title bar draws the window's buttons.
    pub fn draws_buttons(self) -> bool {
        self != Self::Compositor
    }
}

/// A part of the title bar that acts on the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The empty middle: moves the window, double-click maximises.
    Caption,
    Minimise,
    Maximise,
    Close,
}

impl Part {
    /// What the system is told the part is.
    pub fn system_area(self) -> WindowControlArea {
        match self {
            Self::Caption => WindowControlArea::Drag,
            Self::Minimise => WindowControlArea::Min,
            Self::Maximise => WindowControlArea::Max,
            Self::Close => WindowControlArea::Close,
        }
    }
}

/// How wide the band is at the edges of a window with its own frame in which
/// a press resizes it.
const RESIZE_BAND: f32 = 4.0;

/// The bands at the edges and corners of a window that draws its own frame,
/// laid over the window. None while the window is maximised or tiled.
pub fn resize_bands(window: &Window) -> Vec<AnyElement> {
    let Decorations::Client { tiling } = window.window_decorations() else {
        return Vec::new();
    };
    if Frame::of_window(window) != Frame::Own
        || window.is_maximized()
        || tiling.is_tiled()
        || !window.is_resizable()
    {
        return Vec::new();
    }
    let band = px(RESIZE_BAND);
    let edge = |id: &'static str, edge: ResizeEdge, cursor: CursorStyle| {
        div()
            .id(id)
            .test_support()
            .absolute()
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                window.start_window_resize(edge);
            })
    };
    vec![
        edge("resize-top", ResizeEdge::Top, CursorStyle::ResizeUpDown)
            .top_0()
            .left(band)
            .right(band)
            .h(band)
            .into_any_element(),
        edge(
            "resize-bottom",
            ResizeEdge::Bottom,
            CursorStyle::ResizeUpDown,
        )
        .bottom_0()
        .left(band)
        .right(band)
        .h(band)
        .into_any_element(),
        edge(
            "resize-left",
            ResizeEdge::Left,
            CursorStyle::ResizeLeftRight,
        )
        .left_0()
        .top(band)
        .bottom(band)
        .w(band)
        .into_any_element(),
        edge(
            "resize-right",
            ResizeEdge::Right,
            CursorStyle::ResizeLeftRight,
        )
        .right_0()
        .top(band)
        .bottom(band)
        .w(band)
        .into_any_element(),
        edge(
            "resize-top-left",
            ResizeEdge::TopLeft,
            CursorStyle::ResizeUpLeftDownRight,
        )
        .top_0()
        .left_0()
        .size(band)
        .into_any_element(),
        edge(
            "resize-top-right",
            ResizeEdge::TopRight,
            CursorStyle::ResizeUpRightDownLeft,
        )
        .top_0()
        .right_0()
        .size(band)
        .into_any_element(),
        edge(
            "resize-bottom-left",
            ResizeEdge::BottomLeft,
            CursorStyle::ResizeUpRightDownLeft,
        )
        .bottom_0()
        .left_0()
        .size(band)
        .into_any_element(),
        edge(
            "resize-bottom-right",
            ResizeEdge::BottomRight,
            CursorStyle::ResizeUpLeftDownRight,
        )
        .bottom_0()
        .right_0()
        .size(band)
        .into_any_element(),
    ]
}

/// Holds a wrapper so that the bands sit over `content`.
pub fn with_resize_bands(content: impl IntoElement, window: &Window) -> impl IntoElement {
    div()
        .relative()
        .size_full()
        .child(content)
        .children(resize_bands(window))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::Tiling;

    #[test]
    fn each_part_is_its_own_system_area() {
        assert_eq!(Part::Caption.system_area(), WindowControlArea::Drag);
        assert_eq!(Part::Minimise.system_area(), WindowControlArea::Min);
        assert_eq!(Part::Maximise.system_area(), WindowControlArea::Max);
        assert_eq!(Part::Close.system_area(), WindowControlArea::Close);
    }

    #[test]
    fn the_buttons_are_drawn_unless_the_compositor_draws_its_own() {
        let client = Decorations::Client {
            tiling: Tiling::default(),
        };
        assert_eq!(Frame::of(false, Decorations::Server), Frame::System);
        assert_eq!(Frame::of(false, client), Frame::System);
        assert_eq!(Frame::of(true, client), Frame::Own);
        assert_eq!(Frame::of(true, Decorations::Server), Frame::Compositor);
        assert!(Frame::System.draws_buttons());
        assert!(Frame::Own.draws_buttons());
        assert!(!Frame::Compositor.draws_buttons());
    }

    #[test]
    fn the_window_has_no_system_frame_and_a_minimum_size() {
        let options = window_options("Estel", None);
        assert!(
            options
                .titlebar
                .as_ref()
                .is_some_and(|bar| bar.appears_transparent)
        );
        assert_eq!(options.window_min_size, Some(size(px(1024.0), px(680.0))));
        assert_eq!(options.window_decorations, Some(WindowDecorations::Client));
    }
}
