//! Drawing a frame: one element paints every row, quote rule, list marker,
//! scene divider line and the focus ring of the page.

use std::panic::Location;

use gpui_kit::{
    App, BorderStyle, Bounds, ContentMask, DispatchPhase, Element, ElementId, ElementInputHandler,
    Entity, FocusHandle, GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId,
    LayoutId, MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent,
    PathBuilder, Pixels, Point, ShapedLine, StrikethroughStyle, Style, TextAlign, Window, fill,
    outline, point, px, relative,
};

use super::frame::{NotePaint, PaintItem, Strike};
use super::notes::{self, FIRST_LINE_DROP, NOTE_LINE, PAD_FAR, PAD_NEAR};
use super::pins::{self, Side};
use super::typography::Typography;
use super::view::ProseView;

/// The whole of the room the parent gives, as a fraction of it.
const WHOLE: f32 = 1.0;

/// The least a line is ever drawn: one device pixel.
const ONE_DEVICE_PIXEL: f32 = 1.0;
/// The ring round the current match of Find.
const FOUND_RING: f32 = 1.0;

/// How thick a thin line is drawn, in whole device pixels: its logical width
/// times the display scale, rounded down, and never less than one. This is how
/// a browser draws a border, so a line of 1 px is one device pixel at 1.25 and
/// a rule of 2 px is two. The line then never lands across two device pixels.
pub fn line_device_pixels(logical: f32, scale: f32) -> f32 {
    (logical * scale).floor().max(ONE_DEVICE_PIXEL)
}

/// The room of a thin line in logical pixels, with every edge on a device
/// pixel: the short side is [`line_device_pixels`] thick from the device pixel
/// nearest its start, the long side runs between the device pixels nearest
/// its ends.
fn thin_bounds(origin: (f32, f32), size_logical: (f32, f32), scale: f32) -> Bounds<Pixels> {
    let (x, y) = origin;
    let (width, height) = size_logical;
    let edge = |at: f32| (at * scale).round();
    let (left, top) = (edge(x), edge(y));
    let (right, bottom) = if width <= height {
        (left + line_device_pixels(width, scale), edge(y + height))
    } else {
        (edge(x + width), top + line_device_pixels(height, scale))
    };
    Bounds::from_corners(
        point(px(left / scale), px(top / scale)),
        point(px(right.max(left) / scale), px(bottom.max(top) / scale)),
    )
}

/// Paints `line` with its baseline where its own paint would put it, each
/// glyph moved right by `tracking` for every glyph before it. A glyph that
/// cannot be drawn is skipped.
fn paint_tracked(
    window: &mut Window,
    line: &ShapedLine,
    origin: Point<Pixels>,
    line_height: f32,
    tracking: f32,
    color: Hsla,
) {
    let padding = (px(line_height) - line.ascent - line.descent) / 2.0;
    let baseline = origin.y + padding + line.ascent;
    let glyphs = line
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter().map(move |glyph| (run.font_id, glyph)));
    for (index, (font, glyph)) in glyphs.enumerate() {
        let at = point(
            origin.x + glyph.position.x + px(tracking * index as f32),
            baseline,
        );
        let _ = window.paint_glyph(at, font, glyph.id, line.font_size, color);
    }
}

/// A line through struck text, drawn the way the text system draws one for
/// text in one direction: through the height at which the middle of the
/// letters is, from `strike.from` to `strike.to` along the line of text
/// drawn at `origin`.
fn paint_strike(
    window: &mut Window,
    line: &ShapedLine,
    origin: Point<Pixels>,
    line_height: f32,
    strike: &Strike,
) {
    let padding = (px(line_height) - line.ascent - line.descent) / 2.0;
    let y = origin.y + (line.ascent / 2.0 + (padding + line.ascent)) / 2.0;
    let (start, end) = (origin.x + px(strike.from), origin.x + px(strike.to));
    // The toolkit rounds a stroke to the nearest device pixel, which makes a
    // one pixel line two pixels thick at 175 %; every other thin line of the
    // page is rounded down, so the strike is asked for in whole device pixels.
    let thickness = Typography::thin_line(strike.thickness, window.scale_factor());
    window.paint_strikethrough(
        point(start, y),
        end - start,
        &StrikethroughStyle {
            thickness: px(thickness),
            color: Some(strike.color),
        },
    );
}

/// A pin: the bar with its pen nib as one path, and the round head over it.
fn paint_pin(window: &mut Window, shape: &pins::PinShape, color: Hsla) {
    let mut path = PathBuilder::fill();
    for (at, (x, y)) in shape.outline.iter().enumerate() {
        let to = point(px(*x), px(*y));
        if at == 0 {
            path.move_to(to);
        } else {
            path.line_to(to);
        }
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
    let (x, y, radius) = shape.head;
    let mut head = fill(
        Bounds::from_corners(
            point(px(x - radius), px(y - radius)),
            point(px(x + radius), px(y + radius)),
        ),
        color,
    );
    head.corner_radii = px(radius).into();
    window.paint_quad(head);
}

/// The note of an open pin: the hairline from the pin outward and, under it,
/// the lines of words, both cut off at the share of the box the reveal says.
/// `shape` is the pin as it is drawn, which the hairline's place comes from.
fn paint_note(
    window: &mut Window,
    cx: &mut App,
    shape: &pins::OpenShape,
    side: Side,
    note: &NotePaint,
    line_color: Hsla,
    origin: f32,
) {
    let scale = window.scale_factor();
    let (box_left, box_right) = notes::box_span(side, shape.shape.bar_logical, note.box_width);
    let (reach_left, reach_right) = notes::reach(
        side,
        (box_left, box_right),
        note.next_left.map(|next| origin + next),
        note.prev_left.map(|prev| origin + prev),
        scale,
    );
    let width = (reach_right - reach_left) * note.reveal.clamp(0.0, WHOLE);
    let (from, to) = match side {
        Side::Right => (reach_left, reach_left + width),
        Side::Left => (reach_right - width, reach_right),
    };
    let top = shape.hairline_top;
    window.paint_quad(fill(
        Bounds::from_corners(
            point(px(from), px(top)),
            point(px(to), px(top + shape.hairline_height)),
        ),
        line_color,
    ));
    let Some(lines) = &note.lines else { return };
    let text_left = match side {
        Side::Right => box_left + PAD_NEAR,
        Side::Left => box_left + PAD_FAR,
    };
    let first = top + FIRST_LINE_DROP;
    let clip = Bounds::from_corners(
        point(px(from), px(top)),
        point(px(to), px(first + NOTE_LINE * lines.lines.len() as f32)),
    );
    window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
        for (at, line) in lines.lines.iter().enumerate() {
            let origin = point(px(text_left), px(first + NOTE_LINE * at as f32));
            let _ = line.paint(origin, px(NOTE_LINE), TextAlign::Left, None, window, cx);
        }
    });
}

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
    pointer: Option<Entity<ProseView>>,
    input: Option<FocusHandle>,
}

impl ProseCanvasElement {
    pub fn new(items: Vec<PaintItem>, ring: Option<Ring>) -> Self {
        Self {
            items,
            ring,
            pointer: None,
            input: None,
        }
    }

    /// Makes the page the text input of the window while `focus` has the
    /// focus: the input method reads and writes through the same view that
    /// takes the pointer.
    pub fn input(mut self, focus: FocusHandle) -> Self {
        self.input = Some(focus);
        self
    }

    /// Hands the left button's presses, moves and releases to `view`, in the
    /// coordinates of the pane. The listeners are the canvas's own so that a
    /// drag that leaves the pane still arrives.
    pub fn pointer(mut self, view: Entity<ProseView>) -> Self {
        self.pointer = Some(view);
        self
    }

    /// The page takes the pointer only where it is on top: a surface that
    /// lies over it and stops the pointer keeps the press and the hover.
    fn listen(&self, bounds: Bounds<Pixels>, hitbox: &Hitbox, window: &mut Window) {
        let Some(view) = &self.pointer else { return };
        let origin = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
        let local = move |at: Point<Pixels>| {
            (
                f32::from(at.x - bounds.origin.x),
                f32::from(at.y - bounds.origin.y),
            )
        };
        window.on_mouse_event({
            let view = view.clone();
            let hitbox = hitbox.clone();
            move |event: &MouseDownEvent, phase, window, cx| {
                // A control laid over the page's edge, such as the dock's
                // grip, takes its own presses and marks them as handled.
                if phase != DispatchPhase::Bubble
                    || event.button != MouseButton::Left
                    || !hitbox.is_hovered(window)
                    || window.default_prevented()
                {
                    return;
                }
                let (x, y) = local(event.position);
                let scale = window.scale_factor();
                view.update(cx, |view, cx| {
                    view.set_pane(origin, scale);
                    view.press(event.click_count, event.modifiers.shift, x, y, window, cx);
                });
            }
        });
        window.on_mouse_event({
            let view = view.clone();
            let hitbox = hitbox.clone();
            move |event: &MouseDownEvent, phase, window, cx| {
                // The right button over a pin asks for its menu and is the
                // page's; anywhere else it does nothing.
                if phase != DispatchPhase::Bubble
                    || event.button != MouseButton::Right
                    || !hitbox.is_hovered(window)
                    || window.default_prevented()
                {
                    return;
                }
                let (x, y) = local(event.position);
                let scale = window.scale_factor();
                let taken = view.update(cx, |view, cx| {
                    view.set_pane(origin, scale);
                    view.right_press(x, y, cx)
                });
                if taken {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }
        });
        window.on_mouse_event({
            let view = view.clone();
            let hitbox = hitbox.clone();
            move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                let (x, y) = local(event.position);
                let scale = window.scale_factor();
                let on_top = hitbox.is_hovered(window);
                view.update(cx, |view, cx| {
                    view.set_pane(origin, scale);
                    if event.pressed_button == Some(MouseButton::Left) {
                        view.drag_to(x, y, cx);
                    } else if on_top {
                        view.release(cx);
                        view.hover_at(x, y, cx);
                    } else {
                        view.release(cx);
                        view.hover_off(cx);
                    }
                });
            }
        });
        window.on_mouse_event({
            let view = view.clone();
            move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                    view.update(cx, |view, cx| view.release(cx));
                }
            }
        });
        window.on_mouse_event({
            let view = view.clone();
            move |_: &MouseExitEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble {
                    view.update(cx, |view, cx| {
                        view.stop_auto_scroll();
                        view.hover_off(cx);
                    });
                }
            }
        });
    }
}

impl Element for ProseCanvasElement {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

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
        style.size.width = relative(WHOLE).into();
        style.size.height = relative(WHOLE).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> Hitbox {
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.listen(bounds, hitbox, window);
        if let Some(view) = &self.pointer {
            let origin = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let scale = window.scale_factor();
            view.update(cx, |view, cx| {
                view.refresh_pane(origin, scale, cx);
                view.record_drawn(bounds);
            });
        }
        if let (Some(view), Some(focus)) = (&self.pointer, &self.input) {
            window.handle_input(focus, ElementInputHandler::new(bounds, view.clone()), cx);
        }
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for item in &self.items {
                match item {
                    PaintItem::Text {
                        line,
                        x,
                        y,
                        line_height,
                        strikes,
                    } => {
                        let origin = bounds.origin + point(px(*x), px(*y));
                        // A glyph that cannot be drawn is skipped by the text
                        // system; there is nothing to do about it here.
                        let _ =
                            line.paint(origin, px(*line_height), TextAlign::Left, None, window, cx);
                        for strike in strikes {
                            paint_strike(window, line, origin, *line_height, strike);
                        }
                    }
                    PaintItem::Fill {
                        left,
                        top,
                        right,
                        bottom,
                        color,
                    } => {
                        let scale = window.scale_factor();
                        let edge = |at: f32| (at * scale).round() / scale;
                        let (origin_x, origin_y) =
                            (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
                        window.paint_quad(fill(
                            Bounds::from_corners(
                                point(px(edge(origin_x + left)), px(edge(origin_y + top))),
                                point(px(edge(origin_x + right)), px(edge(origin_y + bottom))),
                            ),
                            *color,
                        ));
                    }
                    PaintItem::Tint {
                        left,
                        top,
                        right,
                        bottom,
                        radius,
                        color,
                        ring,
                    } => {
                        let scale = window.scale_factor();
                        let edge = |at: f32| (at * scale).round() / scale;
                        let (origin_x, origin_y) =
                            (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
                        let mut quad = fill(
                            Bounds::from_corners(
                                point(px(edge(origin_x + left)), px(edge(origin_y + top))),
                                point(px(edge(origin_x + right)), px(edge(origin_y + bottom))),
                            ),
                            *color,
                        );
                        quad.corner_radii = px(*radius).into();
                        if let Some(ring) = ring {
                            quad.border_widths =
                                px(line_device_pixels(FOUND_RING, scale) / scale).into();
                            quad.border_color = *ring;
                        }
                        window.paint_quad(quad);
                    }
                    PaintItem::Glyphs {
                        line,
                        x,
                        y,
                        line_height,
                        tracking,
                        color,
                    } => {
                        let origin = bounds.origin + point(px(*x), px(*y));
                        paint_tracked(window, line, origin, *line_height, *tracking, *color);
                    }
                    PaintItem::Shape { corners, color } => {
                        if let Some((first, rest)) = corners.split_first() {
                            let at = |(cx, cy): (f32, f32)| bounds.origin + point(px(cx), px(cy));
                            let mut path = PathBuilder::fill();
                            path.move_to(at(*first));
                            for &corner in rest {
                                path.line_to(at(corner));
                            }
                            path.close();
                            // An outline that cannot be built is skipped.
                            if let Ok(path) = path.build() {
                                window.paint_path(path, *color);
                            }
                        }
                    }
                    PaintItem::Pin {
                        left,
                        top,
                        height,
                        size,
                        side,
                        color,
                    } => {
                        let scale = window.scale_factor();
                        let shape = pins::pin_shape(
                            f32::from(bounds.origin.x) + left,
                            f32::from(bounds.origin.y) + top,
                            *height,
                            *size,
                            scale,
                            *side,
                        );
                        paint_pin(window, &shape, *color);
                    }
                    PaintItem::OpenPin {
                        left,
                        top,
                        height,
                        size,
                        side,
                        corner,
                        bar_height,
                        head_at_corner,
                        color,
                        line,
                        note,
                    } => {
                        let scale = window.scale_factor();
                        let shape = pins::open_pin_shape(
                            f32::from(bounds.origin.x) + left,
                            f32::from(bounds.origin.y) + top,
                            *height,
                            *size,
                            scale,
                            *side,
                            *corner,
                            *bar_height,
                            *head_at_corner,
                        );
                        if let Some(note) = note {
                            paint_note(
                                window,
                                cx,
                                &shape,
                                *side,
                                note,
                                *line,
                                f32::from(bounds.origin.x),
                            );
                        }
                        paint_pin(window, &shape.shape, *color);
                    }
                    PaintItem::Rect {
                        x,
                        y,
                        width,
                        height,
                        color,
                    } => {
                        let scale = window.scale_factor();
                        let rect = thin_bounds(
                            (
                                f32::from(bounds.origin.x) + x,
                                f32::from(bounds.origin.y) + y,
                            ),
                            (*width, *height),
                            scale,
                        );
                        window.paint_quad(fill(rect, *color));
                    }
                }
            }
            if let Some(ring) = self.ring {
                // One quad with a border of equal width on every side, so
                // the ring snaps to the same number of device pixels all
                // round at any display scale.
                let mut frame = outline(bounds, ring.color, BorderStyle::Solid);
                let scale = window.scale_factor();
                frame.border_widths = px(line_device_pixels(ring.width, scale) / scale).into();
                window.paint_quad(frame);
            }
        });
    }
}
