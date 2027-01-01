//! Tooltips: the toolkit's tooltip layer, one per window, drawn in Estel's
//! look. A tooltip is asked for with the rectangle it belongs to and the
//! side it shows on; it shows after the toolkit's delay of 500 ms and goes
//! when the pointer leaves or presses.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::{Placement, TooltipDefaults, TooltipOverlay, TooltipRequest};
use gpui_kit::{
    AnyElement, AnyView, App, AppContext, Bounds, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, Pixels, Render, Role, SharedString, StatefulInteractiveElement, Styled,
    TestSupportExt, Window, canvas, div, point, px, size,
};

use crate::keymap::Shown;
use crate::kit::keycap::keycaps;
use crate::theme::{ActiveTheme, Token};

/// The look of a tooltip in the design: its padding, corners and type.
const PADDING_Y: f32 = 6.0;
const PADDING_X: f32 = 10.0;
const RADIUS: f32 = 8.0;
pub const TEXT_SIZE: f32 = 12.0;
const LINE_HEIGHT: f32 = 1.45;

/// How long the pointer rests before a tooltip shows, in milliseconds.
pub const DELAY_MS: u64 = 500;

/// The room between a tooltip's text and its keycaps.
pub const KEYS_GAP: f32 = 10.0;

/// The text of one tooltip: pieces in the primary ink, or in the muted ink,
/// and the keycaps of a shortcut after them, if it has one.
pub struct TooltipText {
    pieces: Vec<(SharedString, bool)>,
    keys: Option<Shown>,
}

impl TooltipText {
    /// One piece of text in the primary ink.
    pub fn plain(text: impl Into<SharedString>) -> Self {
        Self::pieces(vec![(text.into(), false)])
    }

    /// Pieces of text; those marked true are muted.
    pub fn pieces(pieces: Vec<(SharedString, bool)>) -> Self {
        Self { pieces, keys: None }
    }

    /// The text followed by the keycaps of `keys`.
    pub fn with_keys(mut self, keys: Shown) -> Self {
        self.keys = Some(keys);
        self
    }

    /// The whole text, as it reads; the keycaps say their own label.
    pub fn text(&self) -> String {
        self.pieces
            .iter()
            .map(|(piece, _)| piece.as_ref())
            .collect()
    }
}

impl Render for TooltipText {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<ActiveTheme>().0;
        let text = div()
            .id("tooltip-text")
            .role(Role::Label)
            .aria_label(self.text())
            .flex()
            .whitespace_nowrap()
            .test_support()
            .children(self.pieces.iter().map(|(piece, muted)| {
                let token = if *muted {
                    Token::TextMuted
                } else {
                    Token::TextPrimary
                };
                div()
                    .text_color(theme.color(token).rgba())
                    .child(piece.clone())
            }));
        div()
            .flex()
            .items_center()
            .gap(px(KEYS_GAP))
            .child(text)
            .children(
                self.keys
                    .as_ref()
                    .map(|keys| keycaps("tooltip-keys", keys, &theme)),
            )
    }
}

/// The tooltip layer of a window, drawn with Estel's tokens and without
/// motion. It also sets the delay for the whole program.
pub fn layer(cx: &mut App) -> Entity<TooltipOverlay> {
    TooltipDefaults::new()
        .with_show_delay(std::time::Duration::from_millis(DELAY_MS))
        .with_move_transition(false)
        .install(cx);
    cx.new(|_| {
        TooltipOverlay::new().render_with(|view, _, _, cx| {
            let theme = cx.global::<ActiveTheme>().0;
            div()
                .id("tooltip")
                .py(px(PADDING_Y))
                .px(px(PADDING_X))
                .bg(theme.color(Token::BgOverlay).rgba())
                .border_1()
                .border_color(theme.color(Token::BorderOverlay).rgba())
                .rounded(px(RADIUS))
                .font_family(crate::UI_FONT)
                .text_size(px(TEXT_SIZE))
                .line_height(gpui_kit::relative(LINE_HEIGHT))
                .child(view)
                .test_support()
                .into_any_element()
        })
    })
}

/// How far a tooltip stands clear of the outer edge of the bar, strip or
/// frame its control sits in, on every side it can take.
pub const CLEAR: f32 = 4.0;

/// Where an element was drawn last, for a tooltip to stand next to: the
/// drawn place, not the sum of the bars above, which rounds to device pixels
/// at each bar.
pub type Seen = Rc<Cell<Option<Bounds<Pixels>>>>;

/// An empty child that records where its parent was drawn into `seen`.
pub fn seen_by(seen: &Seen) -> AnyElement {
    let seen = seen.clone();
    canvas(move |bounds, _, _| seen.set(Some(bounds)), |_, _, _, _| {})
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .into_any_element()
}

/// A rectangle of the window, for a tooltip to stand next to.
pub fn rect(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
}

/// Asks `layer` for a tooltip showing `text` on the `side` of `trigger`,
/// `offset` away from it.
pub fn show(
    layer: &Entity<TooltipOverlay>,
    text: TooltipText,
    trigger: Bounds<Pixels>,
    side: Placement,
    offset: f32,
    window: &mut Window,
    cx: &mut App,
) {
    let view: AnyView = cx.new(|_| text).into();
    let request = TooltipRequest::new(trigger, move |_, _| view.clone())
        .with_placement(side)
        .with_offset(px(offset));
    layer.update(cx, |layer, cx| layer.request_show(request, window, cx));
}

/// The rectangle a tooltip stands beside: across, the control as drawn;
/// up and down, the surface it sits in, so the tooltip keeps [`CLEAR`] from
/// the surface's edge rather than the control's.
pub fn beside(control: &Seen, surface: &Seen) -> Option<Bounds<Pixels>> {
    let (control, surface) = (control.get()?, surface.get()?);
    Some(Bounds::new(
        point(control.origin.x, surface.origin.y),
        size(control.size.width, surface.size.height),
    ))
}

/// A plain tooltip `text` above the control drawn at `control` while it is
/// `hovered`, [`CLEAR`] from the surface drawn at `surface`; it goes when
/// the pointer leaves.
pub fn hover(
    layer: &Entity<TooltipOverlay>,
    text: &'static str,
    hovered: bool,
    control: &Seen,
    surface: &Seen,
    window: &mut Window,
    cx: &mut App,
) {
    match beside(control, surface) {
        Some(place) if hovered => show(
            layer,
            TooltipText::plain(text),
            place,
            Placement::Top,
            CLEAR,
            window,
            cx,
        ),
        _ => leave(layer, window, cx),
    }
}

/// The pointer left the trigger.
pub fn leave(layer: &Entity<TooltipOverlay>, window: &mut Window, cx: &mut App) {
    layer.update(cx, |layer, cx| layer.request_hide(window, cx));
}

/// The pointer pressed: the tooltip goes at once.
pub fn dismiss(layer: &Entity<TooltipOverlay>, cx: &mut App) {
    layer.update(cx, |layer, cx| layer.hide(cx));
}
