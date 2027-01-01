//! The recent list of the launcher: rows or cover tiles, one keyboard stop
//! with the arrows inside it, and the card of an entry whose folder is
//! gone.

use std::time::{Duration, Instant};

use estel_assets::icons::{self, Weight};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, TestSupportExt, Window, div, img, px,
    relative, svg,
};

use super::entry::{self, Look};
use super::keys::{LIST_CONTEXT, ListKey, RecentKey, TILES_PER_LINE, step};
use super::{MONO_FONT, PATH_TEXT, ROW, ROW_GAP, ROW_ICON, ROW_PADDING_X, ROW_RADIUS, ROW_TEXT};
use crate::kit::menu::Area;
use crate::kit::ring::{self, Reach};
use crate::kit::tooltip;
use crate::shown_text as shown;
use crate::theme::{Theme, Token, mixed, tinted};
use crate::{MainWindow, OpenContextMenu};

/// A row's right padding, its line's size and the `×` button.
pub const ROW_PADDING_RIGHT: f32 = 6.0;
pub const LINE_TEXT: f32 = 11.5;
pub const CROSS: f32 = 24.0;
/// The least room a row's path keeps: a letter and its ellipsis.
pub const PATH_LEAST: f32 = 20.0;
pub const CROSS_ICON: f32 = 14.0;
/// A tile: its cover, corners, the room between tiles and lines, the
/// placeholder's inset frame and its type.
pub const TILE_WIDTH: f32 = 96.0;
pub const TILE_HEIGHT: f32 = 144.0;
pub const TILE_RADIUS: f32 = 4.0;
pub const TILE_GAP: f32 = 20.0;
pub const TILE_TINT: f32 = 0.30;
pub const FRAME_INSET: f32 = 6.0;
pub const FRAME_RADIUS: f32 = 2.0;
pub const PLACEHOLDER_PADDING_X: f32 = 10.0;
pub const PLACEHOLDER_GAP: f32 = 8.0;
pub const PLACEHOLDER_TEXT: f32 = 13.0;
pub const PLACEHOLDER_LINE: f32 = 1.2;
pub const TILE_TITLE: f32 = 12.5;
pub const TILE_TITLE_ABOVE: f32 = 8.0;
pub const TILE_LINE: f32 = 11.0;
/// The ring of a tile stands 3 px out with 6 px corners, as the design
/// draws it; the ring adds its reach to the radius it is given.
const TILE_RING_RADIUS: f32 = 6.0 - (ring::WIDTH + ring::GAP);
/// The room the list keeps round its tiles, which it clips: their ring's
/// reach.
pub const RING_ROOM: f32 = ring::WIDTH + ring::GAP;
/// The card of an entry whose folder is gone.
pub const CARD_RADIUS: f32 = 6.0;
pub const CARD_HEAD: f32 = 40.0;
pub const CARD_PADDING: f32 = 12.0;
pub const CARD_BUTTON: f32 = 28.0;
pub const CARD_BUTTON_GAP: f32 = 8.0;
pub const CARD_BUTTONS_ABOVE: f32 = 10.0;
/// How long the path and the `×` of a hovered row take to fade in.
pub const HOVER_FADE: Duration = Duration::from_millis(120);

/// How far the path and `×` of a row hovered `since` ago have faded in.
pub fn hover_opacity(since: Duration, reduced: bool) -> f32 {
    if reduced {
        return 1.0;
    }
    let t = (since.as_secs_f32() / HOVER_FADE.as_secs_f32()).min(1.0);
    crate::prose::motion::ease_out().sample(t)
}

impl MainWindow {
    /// The recent list, as rows or tiles, with the card of a gone folder.
    pub(super) fn recent_list(
        &mut self,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.want_covers(window, cx);
        // The list's focus lands on its first entry when it has none.
        if self.recents.current.is_none() && self.launcher.list.is_focused(window) {
            self.recents.current = (!self.recents.list.is_empty()).then_some(0);
        }
        let now = estel_io::recent::now();
        let looks: Vec<Look> = self
            .recents
            .list
            .iter()
            .map(|project| entry::look(project, &now))
            .collect();
        let list = div()
            .id("launcher-recents")
            .role(Role::List)
            .aria_label(shown::RECENT_PROJECTS)
            .key_context(LIST_CONTEXT)
            .track_focus(&self.launcher.list)
            .on_action(cx.listener(|this, key: &RecentKey, window, cx| {
                this.list_key(key.0, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenContextMenu, window, cx| {
                this.menu_by_key(window, cx);
            }))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.recents.scroll)
            .test_support();
        let card_at = self.card_index();
        let list = if self.recents.tiles {
            // The list clips what it scrolls: room round the tiles keeps
            // their outside ring whole without moving them.
            let mut list = list
                .flex()
                .flex_col()
                .gap(px(TILE_GAP))
                .mx(px(-RING_ROOM))
                .p(px(RING_ROOM));
            for (line, chunk) in looks.chunks(TILES_PER_LINE).enumerate() {
                let first = line * TILES_PER_LINE;
                list = list.child(
                    div().flex().flex_none().gap(px(TILE_GAP)).children(
                        chunk
                            .iter()
                            .enumerate()
                            .map(|(at, look)| self.tile(first + at, look, theme, window, cx)),
                    ),
                );
                if let Some(card) = card_at.filter(|card| card / TILES_PER_LINE == line) {
                    list = list.child(self.card(card, &looks[card], theme, window, cx));
                }
            }
            list
        } else {
            list.flex()
                .flex_col()
                .children(looks.iter().enumerate().map(|(at, look)| {
                    if card_at == Some(at) {
                        self.card(at, look, theme, window, cx)
                    } else {
                        self.row(at, look, theme, window, cx)
                    }
                }))
        };
        list.into_any_element()
    }

    /// The place in the list of the entry whose card is open.
    pub(super) fn card_index(&self) -> Option<usize> {
        let card = self.recents.card.as_ref()?;
        self.recents
            .list
            .iter()
            .position(|entry| &entry.path == card)
    }

    /// Whether entry `at` carries the list's focus now.
    fn is_current(&self, at: usize, window: &Window) -> bool {
        self.recents.current == Some(at) && self.launcher.list.is_focused(window)
    }

    /// Whether the keyboard ring shows on entry `at`.
    fn rings(&self, at: usize, window: &Window) -> bool {
        self.keyboard_ring && self.is_current(at, window)
    }

    /// What an entry takes from the pointer: a left press opens it, a right
    /// press opens its menu where it lands, and hovering marks it.
    fn pointer<E: InteractiveElement + StatefulInteractiveElement>(
        &self,
        element: E,
        at: usize,
        cx: &mut Context<Self>,
    ) -> E {
        element
            .on_click(cx.listener(move |this, _, window, cx| this.open_recent(at, window, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &gpui_kit::MouseDownEvent, window, cx| {
                    this.menu_at_pointer(at, event, window, cx);
                }),
            )
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                let now = this.recents.hovered.map(|(was, _)| was);
                if *hovered && now != Some(at) {
                    this.recents.hovered = Some((at, Instant::now()));
                    cx.notify();
                } else if !*hovered && now == Some(at) {
                    this.recents.hovered = None;
                    cx.notify();
                }
            }))
    }

    /// Board one's row: icon, title, path and `×` on hover or focus, the
    /// count and age at the right.
    fn row(
        &self,
        at: usize,
        look: &Look,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colour = |token| theme.color(token).rgba();
        let hovered = self.recents.hovered.filter(|(index, _)| *index == at);
        let current = self.is_current(at, window);
        let fade = match hovered {
            Some(_) if current => 1.0,
            Some((_, since)) => hover_opacity(since.elapsed(), cx.reduce_motion()),
            None if current => 1.0,
            None => 0.0,
        };
        if fade > 0.0 && fade < 1.0 {
            window.request_animation_frame();
        }
        let active = fade > 0.0;
        let title = look.title.clone();
        let cross = active.then(|| {
            let layer = self.tooltips.clone();
            let (button, surface) = (
                self.recents.seen.cross.clone(),
                self.recents.seen.hovered.clone(),
            );
            div()
                .id(("launcher-recent-remove", at))
                .role(Role::Button)
                .aria_label(SharedString::from(format!(
                    "{}, {title}",
                    shown::REMOVE_FROM_RECENT
                )))
                .relative()
                .flex_none()
                .size(px(CROSS))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(ROW_RADIUS))
                .opacity(fade)
                .child(tooltip::seen_by(&button))
                .child(
                    svg()
                        .path(icons::path("x", Weight::Regular))
                        .size(px(CROSS_ICON))
                        .text_color(colour(Token::TextSecondary)),
                )
                .on_hover(move |hovered, window, cx| {
                    tooltip::hover(
                        &layer,
                        shown::REMOVE_FROM_RECENT,
                        *hovered,
                        &button,
                        &surface,
                        window,
                        cx,
                    );
                })
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    tooltip::dismiss(&this.tooltips, cx);
                    this.remove_recent(at, window, cx);
                }))
                .test_support()
        });
        let row =
            div()
                .id(("launcher-recent", at))
                .role(Role::ListItem)
                .aria_label(SharedString::from(look.title.clone()))
                .relative()
                .w_full()
                .h(px(ROW))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(ROW_GAP))
                .pl(px(ROW_PADDING_X))
                .pr(px(ROW_PADDING_RIGHT))
                .rounded(px(ROW_RADIUS))
                .text_size(px(ROW_TEXT))
                .when(hovered.is_some() || current, |row| {
                    row.bg(colour(Token::BgHover))
                })
                .children(hovered.map(|_| tooltip::seen_by(&self.recents.seen.hovered)))
                .children(current.then(|| tooltip::seen_by(&self.recents.seen.current)))
                .child(
                    svg()
                        .path(icons::path("folder", Weight::Regular))
                        .flex_none()
                        .size(px(ROW_ICON))
                        .text_color(colour(Token::TextSecondary)),
                )
                .child(
                    // The title gives way when the row is short of room.
                    div()
                        .flex_initial()
                        .min_w_0()
                        .max_w(relative(0.6))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_color(colour(Token::TextPrimary))
                        .child(look.title.clone()),
                )
                .child(
                    div()
                        .id(("launcher-recent-path", at))
                        .when(active, |path| {
                            path.aria_label(SharedString::from(look.path.clone()))
                        })
                        .flex_1()
                        .min_w(px(PATH_LEAST))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .font_family(MONO_FONT)
                        .text_size(px(PATH_TEXT))
                        .text_color(colour(Token::TextMuted))
                        .opacity(fade)
                        .when(active, |path| path.child(look.path.clone()))
                        .test_support(),
                )
                .child(
                    div()
                        .id(("launcher-recent-line", at))
                        .aria_label(SharedString::from(look.row_line.clone()))
                        .flex_none()
                        .font_family(MONO_FONT)
                        .text_size(px(LINE_TEXT))
                        .text_color(colour(Token::TextMuted))
                        .child(look.row_line.clone())
                        .test_support(),
                )
                .children(cross)
                .when(!active, |row| row.child(div().flex_none().size(px(CROSS))))
                .children(self.rings(at, window).then(|| {
                    ring::found_at(Reach::Inside, colour(Token::AccentPrimary), ROW_RADIUS)
                }));
        self.pointer(row, at, cx).test_support().into_any_element()
    }

    /// Board two's tile: the cover or its placeholder, the title and the
    /// short count and age under it.
    fn tile(
        &self,
        at: usize,
        look: &Look,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colour = |token| theme.color(token).rgba();
        let path = &self.recents.list[at].path;
        let hovered = self.recents.hovered.is_some_and(|(index, _)| index == at);
        let menu_open = self.recents.menu_for.as_ref() == Some(path);
        let accent = colour(Token::AccentPrimary);
        let ring = if self.rings(at, window) {
            Some(ring::found_at(Reach::Outside, accent, TILE_RING_RADIUS))
        } else if hovered || menu_open {
            Some(ring::outside(accent, TILE_RING_RADIUS))
        } else {
            None
        };
        let face = match self.recents.covers.image(path) {
            Some(image) => img(image)
                .id(("launcher-cover", at))
                .size_full()
                .rounded(px(TILE_RADIUS))
                .test_support()
                .into_any_element(),
            None => self.placeholder(at, look, theme),
        };
        let cover = div()
            .relative()
            .w(px(TILE_WIDTH))
            .h(px(TILE_HEIGHT))
            .rounded(px(TILE_RADIUS))
            .child(
                div()
                    .absolute()
                    .top(px(-1.0))
                    .left(px(-1.0))
                    .right(px(-1.0))
                    .bottom(px(-1.0))
                    .rounded(px(TILE_RADIUS + 1.0))
                    .border_1()
                    .border_color(colour(Token::BorderSubtle)),
            )
            .child(face)
            .children(
                self.is_current(at, window)
                    .then(|| tooltip::seen_by(&self.recents.seen.current)),
            )
            .children(ring);
        let tile = div()
            .id(("launcher-recent", at))
            .role(Role::ListItem)
            .aria_label(SharedString::from(look.title.clone()))
            .relative()
            .w(px(TILE_WIDTH))
            .flex_none()
            .child(cover)
            .child(
                div()
                    .mt(px(TILE_TITLE_ABOVE))
                    .text_size(px(TILE_TITLE))
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .text_color(colour(Token::TextPrimary))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(look.title.clone()),
            )
            .child(
                div()
                    .id(("launcher-recent-line", at))
                    .aria_label(SharedString::from(look.tile_line.clone()))
                    .mt(px(1.0))
                    .font_family(MONO_FONT)
                    .text_size(px(TILE_LINE))
                    .text_color(colour(Token::TextMuted))
                    .whitespace_nowrap()
                    .child(look.tile_line.clone())
                    .test_support(),
            );
        self.pointer(tile, at, cx).test_support().into_any_element()
    }

    /// A tile without a cover: the tint mixed into the page colour, an
    /// inset frame, the title in the display face and the mark.
    fn placeholder(&self, at: usize, look: &Look, theme: &Theme) -> AnyElement {
        let ink = theme.color(Token::TextPrimary);
        div()
            .id(("launcher-placeholder", at))
            .relative()
            .size_full()
            .overflow_hidden()
            .rounded(px(TILE_RADIUS))
            .bg(mixed(
                theme.color(look.tint),
                theme.color(Token::BgApp),
                TILE_TINT,
            ))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(PLACEHOLDER_GAP))
            .px(px(PLACEHOLDER_PADDING_X))
            .child(
                div()
                    .absolute()
                    .top(px(FRAME_INSET))
                    .left(px(FRAME_INSET))
                    .right(px(FRAME_INSET))
                    .bottom(px(FRAME_INSET))
                    .rounded(px(FRAME_RADIUS))
                    .border_1()
                    .border_color(tinted(ink.rgba().into(), 0.16)),
            )
            .child(
                div()
                    .id(("launcher-placeholder-title", at))
                    .aria_label(SharedString::from(look.title.clone()))
                    .w_full()
                    .text_center()
                    .font_family(crate::prose::typography::opening::DISPLAY_FONT)
                    .text_size(px(PLACEHOLDER_TEXT))
                    .line_height(relative(PLACEHOLDER_LINE))
                    .text_color(ink.rgba())
                    .child(look.title.clone())
                    .test_support(),
            )
            .child(
                div()
                    .id(("launcher-placeholder-mark", at))
                    .text_size(px(PLACEHOLDER_TEXT))
                    .line_height(relative(1.0))
                    .text_color(tinted(ink.rgba().into(), 0.55))
                    .child(shown::ASTERISM)
                    .test_support(),
            )
            .test_support()
            .into_any_element()
    }

    /// Board fifty-one's card for entry `at`, whose folder is gone.
    fn card(
        &self,
        at: usize,
        look: &Look,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colour = |token| theme.color(token).rgba();
        let current = self.is_current(at, window);
        let button = |index: usize, id: &'static str, label: &'static str| {
            let focus = &self.launcher.card[index];
            let focused = self.keyboard_ring && focus.is_focused(window);
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(label)
                .relative()
                .h(px(CARD_BUTTON))
                .px(px(ROW_PADDING_X))
                .flex()
                .items_center()
                .rounded(px(ROW_RADIUS))
                .text_size(px(13.0))
                .text_color(colour(Token::TextPrimary))
                .bg(tinted(colour(Token::TextPrimary).into(), 0.10))
                .child(label)
                .children(focused.then(|| {
                    ring::found_at(Reach::Outside, colour(Token::AccentPrimary), ROW_RADIUS)
                }))
                .track_focus(focus)
                .on_click(
                    cx.listener(move |this, _, window, cx| this.press_card(index, window, cx)),
                )
                .test_support()
        };
        div()
            .id("launcher-card")
            .role(Role::Group)
            .aria_label(SharedString::from(look.title.clone()))
            .relative()
            .w_full()
            .flex_none()
            .rounded(px(CARD_RADIUS))
            .border_1()
            .border_color(colour(Token::BorderSubtle))
            .bg(colour(Token::BgElevated))
            .children(current.then(|| tooltip::seen_by(&self.recents.seen.current)))
            .child(
                div()
                    .h(px(CARD_HEAD))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(CARD_PADDING))
                    .text_size(px(13.0))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_color(colour(Token::TextSecondary))
                            .child(look.title.clone()),
                    )
                    .child(
                        div()
                            .ml_auto()
                            .flex_none()
                            .font_family(MONO_FONT)
                            .text_size(px(LINE_TEXT))
                            .text_color(colour(Token::TextMuted))
                            .child(look.row_line.clone()),
                    ),
            )
            .child(
                div()
                    .px(px(CARD_PADDING))
                    .pb(px(CARD_PADDING))
                    .text_size(px(13.0))
                    .child(
                        div()
                            .id("launcher-card-text")
                            .aria_label(shown::NOT_FOUND_TITLE)
                            .line_height(px(20.0))
                            .text_color(colour(Token::TextPrimary))
                            .child(shown::NOT_FOUND_TITLE)
                            .test_support(),
                    )
                    .child(
                        div()
                            .id("launcher-card-path")
                            .aria_label(SharedString::from(look.path.clone()))
                            .font_family(MONO_FONT)
                            .text_size(px(LINE_TEXT))
                            .line_height(px(18.0))
                            .text_color(colour(Token::TextSecondary))
                            .child(look.path.clone())
                            .test_support(),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(CARD_BUTTON_GAP))
                            .mt(px(CARD_BUTTONS_ABOVE))
                            .child(button(0, "launcher-card-locate", shown::LOCATE_FOLDER))
                            .child(button(1, "launcher-card-remove", shown::REMOVE_FROM_RECENT)),
                    ),
            )
            // In tiles the tile keeps the one ring; in rows the card is
            // the entry.
            .children(
                (self.rings(at, window) && !self.recents.tiles).then(|| {
                    ring::found_at(Reach::Inside, colour(Token::AccentPrimary), CARD_RADIUS)
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &gpui_kit::MouseDownEvent, window, cx| {
                    this.menu_at_pointer(at, event, window, cx);
                }),
            )
            .test_support()
            .into_any_element()
    }

    /// A key of the recent list.
    fn list_key(&mut self, key: ListKey, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.recents.list.len();
        match key {
            ListKey::Open => {
                if let Some(index) = self.launcher.card.iter().position(|f| f.is_focused(window)) {
                    self.press_card(index, window, cx);
                } else if let Some(at) = self.recents.current.filter(|at| *at < count)
                    && self.card_index() != Some(at)
                {
                    self.open_recent(at, window, cx);
                }
            }
            ListKey::Remove => {
                if let Some(at) = self
                    .recents
                    .current
                    .filter(|at| *at < count && self.launcher.list.is_focused(window))
                {
                    self.remove_recent(at, window, cx);
                }
            }
            ListKey::Close => {
                if self.recents.card.take().is_some() {
                    window.focus(&self.launcher.list, cx);
                    cx.notify();
                }
            }
            _ => {
                let to = step(self.recents.tiles, count, self.recents.current, key);
                if to != self.recents.current || !self.launcher.list.is_focused(window) {
                    if self.card_index() != to {
                        self.recents.card = None;
                    }
                    self.recents.current = to;
                    window.focus(&self.launcher.list, cx);
                }
                // The entry with the focus comes into view: a row is a child
                // of the list, a tile sits in its line, with no card above
                // it once the focus has moved.
                if let Some(to) = to {
                    let child = if self.recents.tiles {
                        to / TILES_PER_LINE
                    } else {
                        to
                    };
                    self.recents.scroll.scroll_to_item(child);
                    // The scroll lands as the frame is laid out; the next
                    // one asks for the covers it brought into view.
                    cx.on_next_frame(window, |_, _, cx| cx.notify());
                }
                // Arrows light the ring; Home and End leave it as it is.
                if matches!(
                    key,
                    ListKey::Up | ListKey::Down | ListKey::Left | ListKey::Right
                ) {
                    self.keyboard_ring = true;
                }
                cx.notify();
            }
        }
    }

    /// A right press on entry `at`: it becomes the list's entry with the
    /// focus, and its menu opens where the pointer pressed.
    fn menu_at_pointer(
        &mut self,
        at: usize,
        event: &gpui_kit::MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.prevent_default();
        cx.stop_propagation();
        self.recents.current = Some(at);
        window.focus(&self.launcher.list, cx);
        let anchor = Area {
            x: f32::from(event.position.x),
            y: f32::from(event.position.y),
            width: 0.0,
            height: 0.0,
        };
        self.open_entry_menu(at, anchor, false, window, cx);
    }

    /// `Shift+F10` or the menu key: the menu of the current entry, at the
    /// place it was drawn.
    fn menu_by_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self
            .recents
            .current
            .filter(|at| *at < self.recents.list.len())
        else {
            return;
        };
        let Some(drawn) = self.recents.seen.current.get() else {
            return;
        };
        // A tile's ring stands outside it: the menu keeps clear of the ring.
        let out = if self.recents.tiles {
            ring::WIDTH + ring::GAP + tooltip::CLEAR
        } else {
            0.0
        };
        let anchor = Area {
            x: f32::from(drawn.origin.x) - out,
            y: f32::from(drawn.origin.y) - out,
            width: f32::from(drawn.size.width) + 2.0 * out,
            height: f32::from(drawn.size.height) + 2.0 * out,
        };
        self.open_entry_menu(at, anchor, true, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hovered_row_fades_its_extras_in_over_120_ms() {
        let at = |ms| hover_opacity(Duration::from_millis(ms), false);
        assert_eq!(at(0), 0.0);
        assert!(at(60) > 0.5 && at(60) < 1.0, "{}", at(60));
        assert_eq!(at(120), 1.0);
        assert_eq!(at(500), 1.0);
        assert_eq!(hover_opacity(Duration::ZERO, true), 1.0);
    }
}
