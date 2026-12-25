//! Drawing a frame: one element paints every row, quote rule, list marker,
//! scene divider line and the focus ring of the page.

use std::panic::Location;

use gpui_kit::{
    App, Bounds, ContentMask, Element, ElementId, GlobalElementId, Hsla, InspectorElementId,
    LayoutId, Pixels, Style, TextAlign, Window, fill, point, px, relative, size,
};

use super::frame::PaintItem;

/// A frame around the pane, drawn just inside its edge.
#[derive(Clone, Copy)]
pub struct Ring {
    pub width: f32,
    pub color: Hsla,
}

/// The one element that draws the page. It paints what the view prepared in
/// pane coordinates and does no layout of its own.
pub struct ProseCanvasElement {
    items: Vec<PaintItem>,
    ring: Option<Ring>,
}

impl ProseCanvasElement {
    pub fn new(items: Vec<PaintItem>, ring: Option<Ring>) -> Self {
        Self { items, ring }
    }
}

impl Element for ProseCanvasElement {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = relative(1.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for item in &self.items {
                match item {
                    PaintItem::Text {
                        line,
                        x,
                        y,
                        line_height,
                    } => {
                        let origin = bounds.origin + point(px(*x), px(*y));
                        // A glyph that cannot be drawn is skipped by the text
                        // system; there is nothing to do about it here.
                        let _ =
                            line.paint(origin, px(*line_height), TextAlign::Left, None, window, cx);
                    }
                    PaintItem::Rect {
                        x,
                        y,
                        width,
                        height,
                        color,
                    } => {
                        let rect = Bounds::new(
                            bounds.origin + point(px(*x), px(*y)),
                            size(px(*width), px(*height)),
                        );
                        window.paint_quad(fill(rect, *color));
                    }
                }
            }
            if let Some(ring) = self.ring {
                let thickness = px(ring.width);
                let (width, height) = (bounds.size.width, bounds.size.height);
                let side = height - thickness * 2.0;
                for rect in [
                    Bounds::new(bounds.origin, size(width, thickness)),
                    Bounds::new(
                        bounds.origin + point(px(0.0), height - thickness),
                        size(width, thickness),
                    ),
                    Bounds::new(
                        bounds.origin + point(px(0.0), thickness),
                        size(thickness, side),
                    ),
                    Bounds::new(
                        bounds.origin + point(width - thickness, thickness),
                        size(thickness, side),
                    ),
                ] {
                    window.paint_quad(fill(rect, ring.color));
                }
            }
        });
    }
}
