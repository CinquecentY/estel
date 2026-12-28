//! The shell around the page: the activity rail down the left edge and the
//! left dock beside it, each drawn at the rectangle the shell layout gives
//! it, and the grip on the dock's edge.

use estel_assets::icons::{self, Weight};
use estel_workspace::shell::{LEFT_DOCK, Rect, clamp_left_width};
use gpui_kit::base::Placement;
use gpui_kit::{
    AnyElement, Context, DragMoveEvent, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Role, StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px, svg,
};

use crate::MainWindow;
use crate::kit::resize_grip::{self, EdgeDrag};
use crate::kit::text::DOCK_TITLE;
use crate::kit::tooltip::{self, TooltipText};
use crate::shown_text as shown;
use crate::theme::{ActiveTheme, Token};

/// The key context of the rail, in which Enter and Space press its icon.
pub const RAIL_CONTEXT: &str = "ActivityRail";

/// The rail: space above the first icon, the square each icon stands in,
/// the target inside it, and the icon.
const RAIL_PADDING: f32 = 4.0;
pub const SLOT: f32 = 40.0;
pub const TARGET: f32 = 32.0;
const TARGET_LEFT: f32 = 4.0;
const TARGET_RADIUS: f32 = 4.0;
pub const ICON: f32 = 16.0;
/// The accent bar of the active view, and the target beside it.
pub const BAR: f32 = 2.0;
const ACTIVE_LEFT: f32 = 2.0;
const ACTIVE_WIDTH: f32 = 34.0;
/// The focus ring: its width and how far outside the control it stands.
pub const RING: f32 = 2.0;
const RING_GAP: f32 = 1.0;
/// The dock's header and the space either side of its title.
pub const HEADER: f32 = 34.0;
const HEADER_LEFT: f32 = 12.0;
const HEADER_RIGHT: f32 = 6.0;
/// How far the edge's tooltip stands from the edge and below its middle.
const HINT_RIGHT: f32 = 10.0;
const HINT_DOWN: f32 = 22.0;
/// The longest time between the two clicks of a double-click.
const DOUBLE_CLICK: std::time::Duration = std::time::Duration::from_millis(500);
/// The height of a tooltip of one line: padding, line and border.
const TOOLTIP_HEIGHT: f32 = 6.0 * 2.0 + tooltip::TEXT_SIZE * 1.45 + 2.0;

fn at(rect: Rect) -> gpui_kit::Div {
    div()
        .absolute()
        .left(px(rect.x))
        .top(px(rect.y))
        .w(px(rect.width))
        .h(px(rect.height))
}

/// The rectangle of the Manuscript icon's target in the window.
pub fn manuscript_target(rail: Rect) -> Rect {
    Rect::new(
        rail.x + TARGET_LEFT,
        rail.y + RAIL_PADDING + (SLOT - TARGET) / 2.0,
        TARGET,
        TARGET,
    )
}

/// The edge's tooltip text, its middle dot in the muted ink.
fn hint() -> TooltipText {
    match shown::RESIZE_HINT.split_once('·') {
        Some((before, after)) => TooltipText::pieces(vec![
            (before.to_owned().into(), false),
            ("·".into(), true),
            (after.to_owned().into(), false),
        ]),
        None => TooltipText::plain(shown::RESIZE_HINT),
    }
}

impl MainWindow {
    /// The activity rail at `rail`.
    pub(crate) fn rail(&self, rail: Rect, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let active = self.shell.left.open;
        let focused = self.rail_focus.is_focused(window);
        let colour = |token| theme.color(token).rgba();
        let target = manuscript_target(rail);
        let (icon_token, weight) = if active {
            (Token::AccentPrimary, Weight::Duotone)
        } else {
            (Token::TextSecondary, Weight::Regular)
        };
        let layer = self.tooltips.clone();
        let leave_layer = self.tooltips.clone();
        let press_layer = self.tooltips.clone();
        let mut button = div()
            .id("rail-manuscript")
            .group("rail-manuscript")
            .role(Role::Button)
            .aria_label(shown::MANUSCRIPT)
            .aria_toggled(active.into())
            .absolute()
            .top(px(RAIL_PADDING + (SLOT - TARGET) / 2.0))
            .h(px(TARGET))
            .flex()
            .items_center()
            .justify_center()
            .child(
                svg()
                    .path(icons::path("book-open-text", weight))
                    .size(px(ICON))
                    .text_color(colour(icon_token))
                    .when_hover_brightens(!active, colour(Token::TextPrimary)),
            )
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                // The click leaves the keyboard focus where it was.
                window.prevent_default();
                tooltip::dismiss(&press_layer, cx);
            })
            .on_click(cx.listener(|this, _, window, cx| this.toggle_left_dock(window, cx)))
            .on_hover(move |hovered, window, cx| {
                if *hovered {
                    tooltip::show(
                        &layer,
                        TooltipText::plain(shown::MANUSCRIPT),
                        tooltip::rect(target.x, target.y, target.width, target.height),
                        Placement::Right,
                        rail.right() - target.right() + RAIL_PADDING,
                        window,
                        cx,
                    );
                } else {
                    tooltip::leave(&leave_layer, window, cx);
                }
            })
            .test_support();
        button = if active {
            button
                .left(px(ACTIVE_LEFT))
                .w(px(ACTIVE_WIDTH))
                .pl(px(BAR))
                .rounded_r(px(TARGET_RADIUS))
                .bg(colour(Token::AccentSubtle))
        } else {
            button
                .left(px(TARGET_LEFT))
                .w(px(TARGET))
                .rounded(px(TARGET_RADIUS))
                .hover(|style| style.bg(colour(Token::BgHover)))
        };
        let slot_top = RAIL_PADDING;
        let ring = focused.then(|| {
            div()
                .id("rail-ring")
                .absolute()
                .left(px(TARGET_LEFT - RING - RING_GAP))
                .top(px(slot_top + (SLOT - TARGET) / 2.0 - RING - RING_GAP))
                .w(px(TARGET + 2.0 * (RING + RING_GAP)))
                .h(px(TARGET + 2.0 * (RING + RING_GAP)))
                .rounded(px(TARGET_RADIUS + RING + RING_GAP))
                .border(px(RING))
                .border_color(colour(Token::AccentPrimary))
                .test_support()
        });
        let bar = active.then(|| {
            div()
                .id("rail-bar")
                .absolute()
                .left_0()
                .top(px(slot_top + (SLOT - TARGET) / 2.0))
                .w(px(BAR))
                .h(px(TARGET))
                .bg(colour(Token::AccentPrimary))
                .test_support()
        });
        at(rail)
            .id("activity-rail")
            .role(Role::Toolbar)
            .aria_label(shown::ACTIVITY_RAIL)
            .key_context(RAIL_CONTEXT)
            .track_focus(&self.rail_focus)
            .bg(colour(Token::BgApp))
            .border_r_1()
            .border_color(colour(Token::BorderSubtle))
            .children(bar)
            .child(button)
            .children(ring)
            .test_support()
            .into_any_element()
    }

    /// The left dock at `dock`: its header, its empty body and its edge.
    pub(crate) fn left_dock(
        &self,
        dock: Rect,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let focused = self.dock_focus.is_focused(window);
        let header = div()
            .id("dock-header")
            .flex()
            .flex_none()
            .items_center()
            .h(px(HEADER))
            .pl(px(HEADER_LEFT))
            .pr(px(HEADER_RIGHT))
            .border_b_1()
            .border_color(colour(Token::BorderSubtle))
            .child(
                DOCK_TITLE
                    .apply(div(), &theme)
                    .id("dock-title")
                    .role(Role::Label)
                    .aria_label(shown::MANUSCRIPT)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(DOCK_TITLE.text(shown::MANUSCRIPT))
                    .test_support(),
            )
            .test_support();
        let body = div()
            .id("dock-body")
            .role(Role::Group)
            .aria_label(shown::MANUSCRIPT)
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .track_focus(&self.dock_focus)
            .children(focused.then(|| {
                div()
                    .id("dock-ring")
                    .absolute()
                    .inset_0()
                    .border(px(RING))
                    .border_color(colour(Token::AccentPrimary))
                    .test_support()
            }))
            .test_support();
        at(dock)
            .id("left-dock")
            .role(Role::Group)
            .aria_label(shown::MANUSCRIPT)
            .flex()
            .flex_col()
            .bg(colour(Token::BgSidebar))
            .border_r_1()
            .border_color(colour(Token::BorderSubtle))
            .font_weight(FontWeight::NORMAL)
            .child(header)
            .child(body)
            .test_support()
            .into_any_element()
    }

    /// The grip on the outer edge of the dock at `dock`, laid over the
    /// edge's hairline.
    pub(crate) fn dock_edge(&self, dock: Rect, cx: &mut Context<Self>) -> AnyElement {
        let layer = self.tooltips.clone();
        let leave_layer = self.tooltips.clone();
        let press_layer = self.tooltips.clone();
        let edge = dock.right();
        let hint_at = tooltip::rect(
            dock.right(),
            dock.y + dock.height / 2.0 + HINT_DOWN,
            HINT_RIGHT,
            TOOLTIP_HEIGHT,
        );
        let grip = resize_grip::vertical_grip("dock-edge")
            .role(Role::Splitter)
            .aria_label(shown::RESIZE_PANEL)
            .on_hover(move |hovered, window, cx| {
                if *hovered {
                    tooltip::show(&layer, hint(), hint_at, Placement::Right, 0.0, window, cx);
                } else {
                    tooltip::leave(&leave_layer, window, cx);
                }
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui_kit::MouseDownEvent, window, cx| {
                    window.prevent_default();
                    tooltip::dismiss(&press_layer, cx);
                    // Where on the grip the pointer took hold, so that the
                    // edge does not jump when the drag starts.
                    this.edge_grab = Some(edge - f32::from(event.position.x));
                    this.edge_dragged = false;
                }),
            )
            .on_click(cx.listener(|this, _, window, cx| this.edge_clicked(window, cx)));
        div()
            .id("dock-edge-place")
            .absolute()
            .left(px(dock.right() - resize_grip::LINE))
            .top(px(dock.y))
            .w(px(resize_grip::LINE))
            .h(px(dock.height))
            .child(grip)
            .into_any_element()
    }

    /// A click on the dock's edge. Two clicks in a row, the second within
    /// the double-click time of the first, put the dock back to its first
    /// width. The release that ends a drag is no click, and the count the
    /// system gives a click is not read, so a press that started a drag
    /// never counts towards a double-click.
    fn edge_clicked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        if std::mem::take(&mut self.edge_dragged) {
            self.edge_click = None;
            return;
        }
        match self.edge_click.take() {
            Some(first) if now.duration_since(first) <= DOUBLE_CLICK => {
                self.set_left_width(LEFT_DOCK, window, cx);
            }
            _ => self.edge_click = Some(now),
        }
    }

    /// The pointer dragging the dock's edge is at `event`: the dock follows,
    /// inside its limits.
    pub(crate) fn drag_edge(
        &mut self,
        event: &DragMoveEvent<EdgeDrag>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edge_dragged = true;
        let x = f32::from(event.event.position.x);
        let grab = self.edge_grab.unwrap_or(0.0);
        let left = self.layout.rail.right();
        // Whole pixels, so the hairline stays sharp.
        self.set_left_width(clamp_left_width((x + grab - left).round()), window, cx);
    }
}

/// Brightening an icon on hover when it is not active.
trait HoverInk {
    fn when_hover_brightens(self, brightens: bool, ink: gpui_kit::Rgba) -> Self;
}

impl HoverInk for gpui_kit::Svg {
    fn when_hover_brightens(self, brightens: bool, ink: gpui_kit::Rgba) -> Self {
        if brightens {
            self.group_hover("rail-manuscript", move |style| style.text_color(ink))
        } else {
            self
        }
    }
}
