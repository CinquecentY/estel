//! A pane as the window draws it: its tab strip, its page or the empty pane,
//! the keys of the strip, and a tab's menu.
//!
//! The strip is 34 px high and fixed. Its tabs keep to one line and scroll
//! sideways when they do not fit (the wheel scrolls them; the active tab is
//! brought into view). At its right stands `Split Pane`; the tabs run up
//! to it.

use estel_assets::icons::{self, Weight};
use estel_workspace::outline::Scope;
use estel_workspace::shell::Rect;
use estel_workspace::tabs::TabId;
use gpui_kit::base::Placement;
use gpui_kit::{
    AnyElement, App, Context, FontWeight, InteractiveElement, IntoElement, KeyBinding, MouseButton,
    ParentElement, Role, ScrollEvent, StatefulInteractiveElement, Styled, TestSupportExt, Window,
    div, point, prelude::*, px, svg,
};

use crate::keymap::Shortcut;
use crate::kit::menu::{Area, MenuEntry, MenuItem, MenuSpec};
use crate::kit::ring;
use crate::kit::tooltip::{self, TooltipText};
use crate::panes::STRIP;
use crate::shown_text as shown;
use crate::theme::{ActiveTheme, Token};
use crate::{
    MainWindow, OpenContextMenu, StripActivate, StripFirst, StripLast, StripLeave, StripNext,
    StripPrevious,
};

/// The key context of a tab strip.
pub const STRIP_CONTEXT: &str = "TabStrip";

/// A tab: side padding, the gap between its parts, its icon, its title's
/// size, the close mark, and how wide it may grow.
pub const TAB_PADDING: f32 = 12.0;
pub const TAB_GAP: f32 = 8.0;
pub const TAB_ICON: f32 = 14.0;
pub const TAB_TEXT: f32 = 13.0;
pub const CLOSE_MARK: f32 = 12.0;
pub const TAB_MAX: f32 = 240.0;
/// The accent bar along the active tab's top.
pub const ACTIVE_BAR: f32 = 2.0;
/// The buttons at the strip's right: their size, radius, icon, the gap
/// between them and the room after the last one.
pub const BUTTON: f32 = 28.0;

/// One icon button of the tab strip.
struct StripIcon<'a> {
    id: gpui_kit::ElementId,
    icon: &'static str,
    name: &'static str,
    focus: &'a gpui_kit::FocusHandle,
    /// Whether its menu is open, for a button that opens one: it shows
    /// pressed. `None` for a button that opens nothing.
    open: Option<bool>,
    pane: usize,
    /// From the pane's right edge to the button's left edge.
    from_right: f32,
}
const BUTTON_RADIUS: f32 = 4.0;
const BUTTON_ICON: f32 = 16.0;
/// Room between the strip's buttons: a focus ring reaches 3 px outside a
/// button and must end clear of the next.
pub const BUTTON_GAP: f32 = 4.0;
const EDITOR_MENU_WIDTH: f32 = 300.0;
const BUTTONS_RIGHT: f32 = 6.0;
/// The empty pane's text size.
pub const EMPTY_TEXT: f32 = 12.0;
/// The width of a tab's menu.
pub const TAB_MENU_WIDTH: f32 = 220.0;
/// The focus ring's width.
const RING: f32 = 2.0;

/// Binds the strip's own keys; the tab keys of the whole window are in the
/// keymap.
pub fn bind_keys(cx: &mut App) {
    let mut bindings: Vec<KeyBinding> = Vec::new();
    let strip = Some(STRIP_CONTEXT);
    bindings.extend([
        KeyBinding::new("right", StripNext, strip),
        KeyBinding::new("left", StripPrevious, strip),
        KeyBinding::new("home", StripFirst, strip),
        KeyBinding::new("end", StripLast, strip),
        KeyBinding::new("enter", StripActivate, strip),
        KeyBinding::new("space", StripActivate, strip),
        KeyBinding::new("escape", StripLeave, strip),
        KeyBinding::new("shift-f10", OpenContextMenu, strip),
        KeyBinding::new("menu", OpenContextMenu, strip),
    ]);
    cx.bind_keys(bindings);
}

/// The id of a part of pane `pane`: `name` for the first pane, `name-2`
/// for the second, as the driver finds them.
pub fn numbered(name: &str, pane: usize) -> gpui_kit::ElementId {
    if pane == 0 {
        gpui_kit::ElementId::Name(name.to_owned().into())
    } else {
        gpui_kit::ElementId::Name(format!("{name}-{}", pane + 1).into())
    }
}

fn at(rect: Rect) -> gpui_kit::Div {
    div()
        .absolute()
        .left(px(rect.x))
        .top(px(rect.y))
        .w(px(rect.width))
        .h(px(rect.height))
}

impl MainWindow {
    /// The pane `pane` at `rect`: its strip and, below it, its page or the
    /// empty pane.
    pub(crate) fn pane(
        &mut self,
        pane: usize,
        rect: Rect,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let page = self.panes.shown(pane).cloned();
        let scenes = !self.session.read(cx).store().ids().is_empty();
        let bars = page
            .as_ref()
            .map(|view| self.page_bars(pane, rect, view, window, cx));
        let peek = self.panes.peek[pane.min(1)]
            .as_ref()
            .map(|peek| peek.view.clone());
        let body = match page {
            Some(_) if scenes && peek.is_some() => {
                div().size_full().children(peek).into_any_element()
            }
            Some(view) if scenes => {
                let timeline = !self.shell.timeline_collapsed;
                let scale = window.scale_factor();
                let area = crate::panes::page_rect(rect, timeline, self.bars(pane), scale);
                let edge = self.page_edge(pane, area, &view, cx);
                // In Zen Mode the page is drawn apart from the chrome.
                let view = (!self.zen_lifts(pane, cx)).then_some(view);
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .child(div().flex_1().min_w_0().h_full().children(view))
                    .child(edge)
                    .into_any_element()
            }
            // A story without scenes has no page to show.
            Some(_) => div().size_full().into_any_element(),
            None => {
                let focused = self.panes.empty_focus.is_focused(window);
                let hint = shown::no_tab_hint(
                    &crate::keymap::shown(Shortcut::QuickOpen, crate::keymap::Platform::of(cx))
                        .plain(),
                );
                div()
                    .id("empty-pane")
                    .role(Role::Group)
                    .aria_label(hint.clone())
                    .track_focus(&self.panes.empty_focus)
                    .relative()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(colour(Token::BgCanvas))
                    .text_size(px(EMPTY_TEXT))
                    .text_color(colour(Token::TextMuted))
                    .child(hint)
                    .children(focused.then(|| {
                        div()
                            .absolute()
                            .inset_0()
                            .border(px(RING))
                            .border_color(colour(Token::AccentPrimary))
                    }))
                    .test_support()
                    .into_any_element()
            }
        };
        let strip = self.strip(pane, window, cx);
        at(rect)
            .id(numbered("pane", pane))
            .role(Role::Group)
            .flex()
            .flex_col()
            .on_any_mouse_down(cx.listener(move |this, _, window, cx| {
                this.end_tab_walk(cx);
                if this.panes.workspace.active_pane() != pane {
                    this.panes.workspace.focus_pane(pane);
                    this.sync_pages(window, cx);
                    cx.notify();
                }
            }))
            .child(strip)
            .children(bars)
            .child(
                div()
                    .id(("pane-body", pane))
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(body),
            )
            .test_support()
            .into_any_element()
    }

    /// The one hairline between two panes, on the edge of the second.
    pub(crate) fn pane_line(&self, second: Rect, stacked: bool, cx: &App) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let line = if stacked {
            Rect::new(second.x, second.y, second.width, 1.0)
        } else {
            Rect::new(second.x, second.y, 1.0, second.height)
        };
        at(line)
            .id("pane-line")
            .bg(theme.color(Token::BorderSubtle).rgba())
            .test_support()
            .into_any_element()
    }

    fn strip(&mut self, pane: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let tabs = self.panes.workspace.panes()[pane].tabs().to_vec();
        let active = self.panes.workspace.panes()[pane].active();
        // The active tab is brought into view when it changes or the strip
        // changes width, over the next frames, once the tabs are measured.
        let active_id = active.map(|index| tabs[index].id);
        let width = self.layout.panes.get(pane).map_or(0.0, |rect| rect.width);
        let seen = &mut self.panes.in_view[pane];
        if seen.0 != active_id || seen.1 != width {
            *seen = (active_id, width, 2);
        }
        if seen.2 > 0 {
            seen.2 -= 1;
            if let Some(index) = active {
                self.panes.scroll[pane].scroll_to_item(index);
            }
            window.request_animation_frame();
        }
        let elements: Vec<AnyElement> = tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                self.tab(
                    tab.id,
                    &tab.scope,
                    tab.preview,
                    active == Some(index),
                    window,
                    cx,
                )
            })
            .collect();
        let scroll = self.panes.scroll[pane].clone();
        let row = div()
            .id(numbered("tabs", pane))
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_x_scroll()
            .track_scroll(&self.panes.scroll[pane])
            .on_scroll(move |event: &ScrollEvent, _, cx| {
                // The wheel moves the tabs sideways.
                let delta = event.delta.pixel_delta(px(STRIP));
                let step = if f32::from(delta.x).abs() > f32::from(delta.y).abs() {
                    delta.x
                } else {
                    delta.y
                };
                let offset = scroll.offset();
                let most = scroll.max_offset();
                let x = (offset.x + step).min(px(0.0)).max(-most.x);
                scroll.set_offset(point(x, offset.y));
                cx.stop_propagation();
            })
            .children(elements)
            .test_support();
        let buttons = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(BUTTON_GAP))
            .pr(px(BUTTONS_RIGHT))
            .child(self.split_button(pane, active.is_some(), window, cx))
            .children(self.more_button(pane, active.is_some(), window, cx));
        div()
            .id(numbered("tab-strip", pane))
            .role(Role::TabList)
            .aria_label(shown::TABS)
            .key_context(STRIP_CONTEXT)
            .track_focus(&self.panes.strip_focus[pane])
            .relative()
            .flex()
            .flex_none()
            .w_full()
            .h(px(STRIP))
            .bg(colour(Token::BgSidebar))
            .font_weight(FontWeight::NORMAL)
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(1.0))
                    .bg(colour(Token::BorderSubtle)),
            )
            .child(row)
            .child(buttons)
            .on_action(cx.listener(move |this, _: &StripNext, window, cx| {
                this.strip_move(pane, Some(1), window, cx)
            }))
            .on_action(cx.listener(move |this, _: &StripPrevious, window, cx| {
                this.strip_move(pane, Some(-1), window, cx)
            }))
            .on_action(cx.listener(move |this, _: &StripFirst, window, cx| {
                this.strip_jump(pane, false, window, cx)
            }))
            .on_action(cx.listener(move |this, _: &StripLast, window, cx| {
                this.strip_jump(pane, true, window, cx)
            }))
            .on_action(cx.listener(move |this, _: &StripActivate, window, cx| {
                this.strip_activate(pane, window, cx)
            }))
            .on_action(cx.listener(move |this, _: &StripLeave, window, cx| {
                this.focus_page(window, cx);
            }))
            .on_action(cx.listener(move |this, _: &OpenContextMenu, window, cx| {
                if let Some(index) = this.focused_tab(pane, window) {
                    let anchor = this.tab_area(pane, index);
                    this.open_tab_menu(pane, index, anchor, true, window, cx);
                }
            }))
            .test_support()
            .into_any_element()
    }

    fn tab(
        &self,
        id: TabId,
        scope: &Scope,
        preview: bool,
        active: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let label = self.session.read(cx).label_of(scope);
        let icon = match scope {
            Scope::Manuscript => "scroll",
            _ => "file-text",
        };
        let focus = self.panes.tab_focus(id).cloned();
        let focused = focus.as_ref().is_some_and(|focus| focus.is_focused(window));
        let (ink, icon_ink) = if active {
            (Token::TextPrimary, Token::TextPrimary)
        } else {
            (Token::TextSecondary, Token::TextMuted)
        };
        let title = div()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(px(TAB_TEXT))
            .when(preview, |title| title.italic())
            .child(label.clone());
        let close = div()
            .id(("tab-close", id.0 as usize))
            .role(Role::Button)
            .aria_label(shown::CLOSE)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(16.0))
            .rounded(px(BUTTON_RADIUS))
            .hover(|style| style.bg(colour(Token::BgHover)))
            .child(
                svg()
                    .path(icons::path("x", Weight::Regular))
                    .size(px(CLOSE_MARK))
                    .text_color(colour(Token::TextMuted)),
            )
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                if let Some((pane, index)) = this.panes.workspace.find(id) {
                    this.close_tab(pane, index, window, cx);
                }
            }))
            .test_support();
        let mut tab = div()
            .id(("tab", id.0 as usize))
            .role(Role::Tab)
            .aria_label(label)
            .aria_selected(active)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(TAB_GAP))
            .h(px(STRIP))
            .max_w(px(TAB_MAX))
            .px(px(TAB_PADDING))
            .border_r_1()
            .border_color(colour(Token::BorderSubtle))
            .text_color(colour(ink))
            .child(
                svg()
                    .path(icons::path(icon, Weight::Regular))
                    .size(px(TAB_ICON))
                    .flex_none()
                    .text_color(colour(icon_ink)),
            )
            .child(title)
            .child(close)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui_kit::MouseDownEvent, window, cx| {
                    this.end_tab_walk(cx);
                    if let Some((pane, index)) = this.panes.workspace.find(id) {
                        if event.click_count >= 2 {
                            this.panes.workspace.keep_open(id);
                        }
                        this.activate_tab(pane, index, window, cx);
                    }
                    window.prevent_default();
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, _, window, cx| {
                    if let Some((pane, index)) = this.panes.workspace.find(id) {
                        this.close_tab(pane, index, window, cx);
                    }
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &gpui_kit::MouseDownEvent, window, cx| {
                    // The focus stays where it was, so the menu gives it
                    // back there when it closes.
                    if let Some((pane, index)) = this.panes.workspace.find(id) {
                        let anchor = Area {
                            x: f32::from(event.position.x),
                            y: f32::from(event.position.y),
                            width: 0.0,
                            height: 0.0,
                        };
                        this.open_tab_menu(pane, index, anchor, false, window, cx);
                    }
                    cx.stop_propagation();
                }),
            );
        if let Some(focus) = &focus {
            tab = tab.track_focus(focus);
        }
        tab = if active {
            tab.bg(colour(Token::BgCanvas))
                .font_weight(FontWeight::MEDIUM)
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(ACTIVE_BAR))
                        .bg(colour(Token::AccentPrimary)),
                )
        } else {
            tab.hover(|style| style.bg(colour(Token::BgHover)))
                .active(|style| style.bg(colour(Token::BgActive)))
        };
        tab.children(focused.then(|| {
            div()
                .id("tab-ring")
                .absolute()
                .inset_0()
                .border(px(RING))
                .border_color(colour(Token::AccentPrimary))
                .test_support()
        }))
        .test_support()
        .into_any_element()
    }

    /// `Split Pane`, or its empty place in a pane with no tab.
    fn split_button(
        &self,
        pane: usize,
        shown_here: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !shown_here {
            return div()
                .w(px(BUTTON))
                .h(px(BUTTON))
                .flex_none()
                .into_any_element();
        }
        let press = cx.listener(
            move |this: &mut Self, _: &gpui_kit::ClickEvent, window, cx| {
                this.panes.workspace.focus_pane(pane);
                this.split_pane(window, cx);
            },
        );
        let from_right = BUTTONS_RIGHT + BUTTON + BUTTON_GAP + BUTTON;
        self.strip_icon(
            StripIcon {
                id: numbered("split-pane", pane),
                icon: "columns",
                name: shown::SPLIT_PANE,
                focus: &self.panes.split_focus[pane],
                open: None,
                pane,
                from_right,
            },
            press,
            window,
            cx,
        )
    }

    /// `···`: the Editor menu of the pane's page.
    fn more_button(
        &self,
        pane: usize,
        shown_here: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !shown_here {
            return None;
        }
        let press = cx.listener(
            move |this: &mut Self, event: &gpui_kit::ClickEvent, window, cx| {
                this.open_editor_menu(pane, event.is_keyboard(), window, cx);
            },
        );
        let open = self.editor_menu_open(pane);
        Some(self.strip_icon(
            StripIcon {
                id: numbered("editor-menu", pane),
                icon: "dots-three",
                name: shown::MORE,
                focus: &self.panes.more_focus[pane],
                open: Some(open),
                pane,
                from_right: BUTTONS_RIGHT + BUTTON,
            },
            press,
            window,
            cx,
        ))
    }

    /// One icon button of the strip, `from_right` px from the pane's right
    /// edge to its left edge, its tooltip under the strip.
    fn strip_icon(
        &self,
        button: StripIcon<'_>,
        press: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let focused = button.focus.is_focused(window);
        let open = button.open == Some(true);
        let rect = self
            .layout
            .panes
            .get(button.pane)
            .copied()
            .unwrap_or_default();
        let top = (STRIP - BUTTON) / 2.0;
        let spot = Rect::new(
            rect.right() - button.from_right,
            rect.y + top,
            BUTTON,
            BUTTON,
        );
        let layer = self.tooltips.clone();
        let leave = self.tooltips.clone();
        let dismiss = self.tooltips.clone();
        let name = button.name;
        div()
            .id(button.id)
            .role(Role::Button)
            .aria_label(name)
            .when_some(button.open, |el, open| el.aria_expanded(open))
            .track_focus(button.focus)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(BUTTON))
            .rounded(px(BUTTON_RADIUS))
            .when(open, |el| el.bg(colour(Token::BgActive)))
            .when(!open, |el| {
                el.hover(|style| style.bg(colour(Token::BgHover)))
                    .active(|style| style.bg(colour(Token::BgActive)))
            })
            .child(
                svg()
                    .path(icons::path(button.icon, Weight::Regular))
                    .size(px(BUTTON_ICON))
                    .text_color(colour(Token::TextSecondary)),
            )
            .children(focused.then(|| ring::found(colour(Token::AccentPrimary), BUTTON_RADIUS)))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                // The press leaves the keyboard focus where it was.
                window.prevent_default();
                tooltip::dismiss(&dismiss, cx);
            })
            .on_click(press)
            .on_hover(move |hovered, window, cx| {
                if *hovered {
                    // Clear of the strip's lower edge, not of the button.
                    tooltip::show(
                        &layer,
                        TooltipText::plain(name),
                        tooltip::rect(spot.x, spot.y, spot.width, spot.height),
                        Placement::Bottom,
                        top + tooltip::CLEAR,
                        window,
                        cx,
                    );
                } else {
                    tooltip::leave(&leave, window, cx);
                }
            })
            .test_support()
            .into_any_element()
    }

    /// Whether the Editor menu of `pane` is open.
    fn editor_menu_open(&self, pane: usize) -> bool {
        let Some((at, menu)) = &self.panes.editor_menu else {
            return false;
        };
        *at == pane
            && self
                .overlays
                .menu
                .as_ref()
                .is_some_and(|open| open.view.downgrade() == *menu)
    }

    /// The Editor menu under `···`: Raw Markdown Peek, then Zen Mode
    /// unless Peek shows.
    fn open_editor_menu(
        &mut self,
        pane: usize,
        by_key: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.panes.workspace.focus_pane(pane);
        let rect = self.layout.panes.get(pane).copied().unwrap_or_default();
        let this = cx.entity().downgrade();
        let mut entries = vec![MenuEntry::Item(MenuItem {
            icon: Some("code"),
            label: shown::RAW_MARKDOWN_PEEK.into(),
            shortcut: None,
            hint: None,
            action: crate::kit::menu::after_close(this.clone(), |main, window, cx| {
                main.open_peek(window, cx)
            }),
            muted: false,
        })];
        if !self.peek_shows(pane) {
            entries.push(MenuEntry::Item(MenuItem {
                icon: Some("arrows-out"),
                label: shown::ZEN_MODE.into(),
                shortcut: Some(Shortcut::ZenMode),
                hint: None,
                action: crate::kit::menu::after_close(this, |main, window, cx| {
                    main.toggle_zen(window, cx)
                }),
                muted: false,
            }));
        }
        let menu = MenuSpec {
            name: shown::EDITOR_MENU.into(),
            entries,
            width: EDITOR_MENU_WIDTH,
            icon: crate::kit::menu::ICON,
        };
        let anchor = Area {
            x: rect.right() - BUTTONS_RIGHT - BUTTON,
            y: rect.y + (STRIP - BUTTON) / 2.0,
            width: BUTTON,
            height: BUTTON,
        };
        self.open_menu(menu, anchor, by_key, window, cx);
        self.panes.editor_menu = self
            .overlays
            .menu
            .as_ref()
            .map(|open| (pane, open.view.downgrade()));
        cx.notify();
    }

    /// The tabs and the `Split Pane` button of `pane`, in the order the
    /// strip's keys go through them.
    fn strip_stops(&self, pane: usize) -> Vec<gpui_kit::FocusHandle> {
        let p = &self.panes.workspace.panes()[pane];
        let mut stops: Vec<_> = p
            .tabs()
            .iter()
            .filter_map(|tab| self.panes.tab_focus(tab.id).cloned())
            .collect();
        if p.active().is_some() {
            stops.push(self.panes.split_focus[pane].clone());
            stops.push(self.panes.more_focus[pane].clone());
        }
        stops
    }

    fn strip_move(
        &mut self,
        pane: usize,
        by: Option<isize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stops = self.strip_stops(pane);
        if stops.is_empty() {
            return;
        }
        let at = stops
            .iter()
            .position(|stop| stop.is_focused(window))
            .unwrap_or(0) as isize;
        let count = stops.len() as isize;
        let next = (at + by.unwrap_or(0)).rem_euclid(count) as usize;
        window.focus(&stops[next], cx);
        cx.notify();
    }

    fn strip_jump(&mut self, pane: usize, end: bool, window: &mut Window, cx: &mut Context<Self>) {
        let stops = self.strip_stops(pane);
        if let Some(stop) = if end { stops.last() } else { stops.first() } {
            window.focus(stop, cx);
            cx.notify();
        }
    }

    fn strip_activate(&mut self, pane: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.panes.split_focus[pane].is_focused(window) {
            self.panes.workspace.focus_pane(pane);
            self.split_pane(window, cx);
        } else if self.panes.more_focus[pane].is_focused(window) {
            self.open_editor_menu(pane, true, window, cx);
        } else if let Some(index) = self.focused_tab(pane, window) {
            self.activate_tab(pane, index, window, cx);
        }
    }

    /// The tab of `pane` that has the keyboard focus.
    fn focused_tab(&self, pane: usize, window: &Window) -> Option<usize> {
        self.panes.workspace.panes()[pane]
            .tabs()
            .iter()
            .position(|tab| {
                self.panes
                    .tab_focus(tab.id)
                    .is_some_and(|focus| focus.is_focused(window))
            })
    }

    /// Where the tab at `index` of `pane` is in the window, about: for a
    /// menu opened by a key, under the tab.
    fn tab_area(&self, pane: usize, index: usize) -> Area {
        let rect = self.layout.panes.get(pane).copied().unwrap_or_default();
        let bounds = self.panes.scroll[pane].bounds_for_item(index);
        match bounds {
            Some(bounds) => Area {
                x: f32::from(bounds.origin.x) + f32::from(self.panes.scroll[pane].offset().x),
                y: rect.y,
                width: f32::from(bounds.size.width),
                height: STRIP,
            },
            None => Area {
                x: rect.x,
                y: rect.y,
                width: 0.0,
                height: STRIP,
            },
        }
    }

    /// The menu of the tab at `index` of `pane`.
    pub(crate) fn open_tab_menu(
        &mut self,
        pane: usize,
        index: usize,
        anchor: Area,
        by_key: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.panes.workspace.panes()[pane]
            .tabs()
            .get(index)
            .cloned()
        else {
            return;
        };
        let this = cx.entity().downgrade();
        let id = tab.id;
        // Each row finds its tab again by its id: the strip may have changed
        // since the menu opened.
        let act =
            |run: fn(&mut MainWindow, usize, usize, &mut Window, &mut Context<MainWindow>)| {
                crate::kit::menu::after_close(this.clone(), move |main, window, cx| {
                    if let Some((pane, index)) = main.panes.workspace.find(id) {
                        run(main, pane, index, window, cx);
                    }
                })
            };
        let item = |label: &'static str, icon, shortcut: Option<Shortcut>, muted, action| {
            MenuEntry::Item(MenuItem {
                icon,
                label: label.into(),
                shortcut,
                hint: None,
                action,
                muted,
            })
        };
        let (others, right) = self.panes.workspace.closable(pane, index);
        let mut entries = Vec::new();
        if tab.preview {
            entries.push(item(
                shown::KEEP_OPEN,
                None,
                None,
                false,
                act(|main, pane, index, window, cx| {
                    let id = main.panes.workspace.panes()[pane].tabs()[index].id;
                    main.panes.workspace.keep_open(id);
                    main.focus_page(window, cx);
                    cx.notify();
                }),
            ));
        }
        entries.extend([
            item(
                shown::OPEN_IN_OTHER_PANE,
                None,
                None,
                false,
                act(|main, pane, index, window, cx| {
                    main.open_in_other_pane(pane, index, window, cx)
                }),
            ),
            item(
                shown::MOVE_TO_OTHER_PANE,
                None,
                None,
                false,
                act(|main, pane, index, window, cx| {
                    main.move_to_other_pane(pane, index, window, cx);
                }),
            ),
            MenuEntry::Separator,
            item(
                shown::CLOSE,
                None,
                Some(Shortcut::CloseTab),
                false,
                act(|main, pane, index, window, cx| {
                    main.change_tabs(crate::panes::Then::FocusPage, window, cx, |w| {
                        w.close(pane, index)
                    });
                }),
            ),
            item(
                shown::CLOSE_OTHERS,
                None,
                None,
                others == 0,
                act(|main, pane, index, window, cx| {
                    main.change_tabs(crate::panes::Then::FocusPage, window, cx, |w| {
                        w.close_others(pane, index)
                    });
                }),
            ),
            item(
                shown::CLOSE_TO_THE_RIGHT,
                None,
                None,
                right == 0,
                act(|main, pane, index, window, cx| {
                    main.change_tabs(crate::panes::Then::FocusPage, window, cx, |w| {
                        w.close_to_the_right(pane, index)
                    });
                }),
            ),
        ]);
        let menu = MenuSpec {
            name: shown::TAB_MENU.into(),
            entries,
            width: TAB_MENU_WIDTH,
            icon: crate::kit::menu::ICON,
        };
        self.open_menu(menu, anchor, by_key, window, cx);
    }
}
