//! The one menu of the program: a floating list of rows, each with an
//! optional icon (14 px unless the menu says otherwise), its label and an
//! optional shortcut or typed hint in mono on the right, with hairline
//! separators between groups.
//!
//! It opens at an anchor and stays inside the window: below and to the right
//! of the anchor, flipped above or to the left when it does not fit there,
//! then kept 8 px from every edge. Opened by the pointer it fades in over
//! 120 ms while it drifts 4 px into place from the anchor's side, and fades
//! out over 80 ms; opened by a key, or with reduced motion, it appears and
//! goes at once. It takes the keyboard focus while open (arrows, Home, End,
//! Enter, Space, `Esc`, a row's first letter) and closes on a press outside
//! it, when it loses the focus and on `Esc`. While it is open the shared
//! cover lies under it: a press outside, left or right, only closes it, and
//! nothing under it takes the pointer or the wheel. Whoever opened it gives
//! the focus back.

use std::rc::Rc;
use std::time::{Duration, Instant};

use estel_assets::icons::{self, Weight};
use gpui_kit::base::{A11yDisabledExt, Positioner};
use gpui_kit::{
    Anchor, App, BoxShadow, Context, EventEmitter, FocusHandle, InteractiveElement, IntoElement,
    KeyBinding, KeyDownEvent, MouseButton, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, anchored, deferred, div, point,
    prelude::*, px, svg,
};

use estel_workspace::overlay::Layer;

use crate::keymap::{Platform, Shortcut, shown};
use crate::kit::keycap::menu_keys;
use crate::kit::text::MENU_HEADING;
use crate::prose::layout::MONO_FONT;
use crate::prose::motion::ease_out;
use crate::theme::{ActiveTheme, Theme, Token, TokenValue};

/// The key context of an open menu.
pub const CONTEXT: &str = "EstelMenu";

/// The sizes of the design's menus.
pub const ROW_HEIGHT: f32 = 28.0;
pub const PADDING: f32 = 4.0;
pub const BORDER: f32 = 1.0;
pub const RADIUS: f32 = 8.0;
pub const ROW_RADIUS: f32 = 4.0;
pub const ROW_PADDING_X: f32 = 8.0;
pub const ROW_GAP: f32 = 10.0;
pub const ICON: f32 = 14.0;
pub const LABEL_SIZE: f32 = 13.0;
pub const SHORTCUT_SIZE: f32 = 11.5;
pub const SHORTCUT_GAP: f32 = 20.0;
/// A separator: a 1 px hairline with 4 px above and below and 6 px at the
/// sides.
pub const SEPARATOR: f32 = 1.0;
pub const SEPARATOR_MARGIN_Y: f32 = 4.0;
pub const SEPARATOR_MARGIN_X: f32 = 6.0;
/// A heading: 6 px above its words, 4 px below, 8 px at the sides.
pub const HEADING_PADDING: (f32, f32, f32) = (6.0, 4.0, 8.0);
/// How far a menu keeps from the window's edges.
pub const WINDOW_MARGIN: f32 = 8.0;
/// How far a menu opened by the pointer drifts into place.
pub const DRIFT: f32 = 4.0;
/// How long a menu opened by the pointer takes to appear and to go.
pub const FADE_IN: Duration = Duration::from_millis(120);
pub const FADE_OUT: Duration = Duration::from_millis(80);

/// What a chosen row does.
pub type MenuAction = Rc<dyn Fn(&mut Window, &mut App)>;

/// A row that acts on `view` once its menu has closed: while the row is
/// chosen the window is still busy with the close.
pub fn after_close<V: 'static>(
    view: gpui_kit::WeakEntity<V>,
    act: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> MenuAction {
    let act = Rc::new(act);
    Rc::new(move |window, cx| {
        let (view, act) = (view.clone(), act.clone());
        window.defer(cx, move |window, cx| {
            let _ = view.update(cx, |view, cx| act(view, window, cx));
        });
    })
}

/// One row: icon, label, shortcut or hint, and what it does.
#[derive(Clone)]
pub struct MenuItem {
    /// The Phosphor name of its icon, if it has one.
    pub icon: Option<&'static str>,
    pub label: SharedString,
    pub shortcut: Option<Shortcut>,
    /// Plain text in mono on the right, where a row shows what to type
    /// instead of a key.
    pub hint: Option<SharedString>,
    pub action: MenuAction,
    /// Shown in the muted ink; choosing it does nothing.
    pub muted: bool,
}

/// A row, a hairline between groups of rows, or the heading of a group,
/// which the keys and the pointer pass over as they pass the hairline.
#[derive(Clone)]
pub enum MenuEntry {
    Item(MenuItem),
    Separator,
    Heading(SharedString),
}

/// What the menu tells whoever opened it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuEvent {
    /// It closed: by a chosen row (its index among the entries) or without
    /// one. Sent once, at once, even while it still fades.
    Closed { chosen: Option<usize> },
    /// It is gone from the screen.
    Gone,
}

/// A rectangle in window pixels: left, top, width, height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Where a menu of `size` goes for `anchor` in a window `window` big.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub x: f32,
    pub y: f32,
    /// The menu is above the anchor.
    pub above: bool,
    /// The menu is to the left of the anchor.
    pub left: bool,
}

/// Puts a menu of `size` next to `anchor`: under it and from its left edge
/// when that fits, else above it, else on the side with more room; from
/// its left edge when that fits, else ending at its right edge; then kept
/// [`WINDOW_MARGIN`] inside the window, or as near the edge as the anchor
/// is when that is nearer. A menu hung off a button never covers it, even
/// where the window is too short for it on either side.
pub fn place_menu(anchor: Area, size: (f32, f32), window: (f32, f32)) -> Placed {
    let (width, height) = size;
    let (right_limit, bottom_limit) = (window.0 - WINDOW_MARGIN, window.1 - WINDOW_MARGIN);
    let below = bottom_limit - (anchor.y + anchor.height);
    let room_above = anchor.y - WINDOW_MARGIN;
    let above = height > below && (height <= room_above || room_above > below);
    let y = if above {
        anchor.y - height
    } else {
        anchor.y + anchor.height
    };
    let room_right = right_limit - anchor.x;
    let room_left = anchor.x + anchor.width - WINDOW_MARGIN;
    let left = width > room_right && (width <= room_left || room_left > room_right);
    let x = if left {
        anchor.x + anchor.width - width
    } else {
        anchor.x
    };
    // Hung off a button, a menu is never pushed further from the window's
    // edge than its button is; at the pointer it keeps the margin.
    let hung = anchor.width > 0.0 || anchor.height > 0.0;
    let margin = |room: f32| match hung {
        true => WINDOW_MARGIN.min(room.max(0.0)),
        false => WINDOW_MARGIN,
    };
    let clamp = |value: f32, size: f32, near: f32, far: f32, whole: f32| {
        value.min(whole - margin(far) - size).max(margin(near))
    };
    let inside_y = clamp(
        y,
        height,
        anchor.y,
        window.1 - anchor.y - anchor.height,
        window.1,
    );
    Placed {
        x: clamp(
            x,
            width,
            anchor.x,
            window.0 - anchor.x - anchor.width,
            window.0,
        ),
        y: match (hung, above) {
            (false, _) => inside_y,
            (true, true) => inside_y.min(anchor.y - height),
            (true, false) => inside_y.max(anchor.y + anchor.height),
        },
        above,
        left,
    }
}

/// How the menu looks at a moment: its opacity and how far it still is
/// from its place, across and down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub opacity: f32,
    pub dx: f32,
    pub dy: f32,
}

impl Pose {
    pub const REST: Pose = Pose {
        opacity: 1.0,
        dx: 0.0,
        dy: 0.0,
    };
    pub const GONE: Pose = Pose {
        opacity: 0.0,
        dx: 0.0,
        dy: 0.0,
    };
}

/// The pose of a menu `since_open` after it opened, or `since_close` after
/// it started to close. One opened by a key, or with reduced motion, has no
/// motion at all. Opened by the pointer, it comes 4 px from the anchor's
/// side (from above when it hangs below, from the right when it was flipped
/// to the left) and fades in on the one curve; it fades out without moving.
pub fn menu_pose(
    animated: bool,
    placed: Placed,
    since_open: Duration,
    since_close: Option<Duration>,
) -> Pose {
    if !animated {
        return if since_close.is_some() {
            Pose::GONE
        } else {
            Pose::REST
        };
    }
    let curve = ease_out();
    if let Some(closing) = since_close {
        let t = (closing.as_secs_f32() / FADE_OUT.as_secs_f32()).min(1.0);
        return Pose {
            opacity: 1.0 - curve.sample(t),
            dx: 0.0,
            dy: 0.0,
        };
    }
    let t = (since_open.as_secs_f32() / FADE_IN.as_secs_f32()).min(1.0);
    let eased = curve.sample(t);
    let left = (1.0 - eased) * DRIFT;
    Pose {
        opacity: eased,
        dx: if placed.left { left } else { 0.0 },
        dy: if placed.above { left } else { -left },
    }
}

/// The tokens of a row: its background (none unless it is highlighted, by
/// the pointer or a key) and the ink of its keys and hint, muted in every
/// state.
pub fn row_tokens(highlighted: bool) -> (Option<Token>, Token) {
    (highlighted.then_some(Token::BgActive), Token::TextMuted)
}

/// The height of a menu with these entries.
pub fn menu_height(entries: &[MenuEntry]) -> f32 {
    let rows: f32 = entries
        .iter()
        .map(|entry| match entry {
            MenuEntry::Item(_) => ROW_HEIGHT,
            MenuEntry::Separator => SEPARATOR + 2.0 * SEPARATOR_MARGIN_Y,
            MenuEntry::Heading(_) => {
                HEADING_PADDING.0 + MENU_HEADING.line_height + HEADING_PADDING.1
            }
        })
        .sum();
    rows + 2.0 * (PADDING + BORDER)
}

/// The index of the row after (or before, with `back`) `from`, round the
/// ends, skipping separators. From nothing it is the first (or last) row.
pub fn step(entries: &[MenuEntry], from: Option<usize>, back: bool) -> Option<usize> {
    let rows: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| matches!(entry, MenuEntry::Item(item) if !item.muted))
        .map(|(index, _)| index)
        .collect();
    let at = from.and_then(|from| rows.iter().position(|&row| row == from));
    step_in(rows.len(), at, back).map(|next| rows[next])
}

/// The rule of `step` for a list of `count` rows that can all be chosen:
/// one row on, round the ends; from nothing the first (or last) row.
pub fn step_in(count: usize, at: Option<usize>, back: bool) -> Option<usize> {
    if count == 0 {
        return None;
    }
    Some(match (at.filter(|&at| at < count), back) {
        (None, false) => 0,
        (None, true) => count - 1,
        (Some(at), false) => (at + 1) % count,
        (Some(at), true) => (at + count - 1) % count,
    })
}

/// The next row after `from` whose label starts with `letter`, round the
/// ends, ignoring case.
pub fn row_by_letter(entries: &[MenuEntry], from: Option<usize>, letter: char) -> Option<usize> {
    let wanted: String = letter.to_lowercase().collect();
    let count = entries.len();
    let start = from.map_or(0, |from| from + 1);
    (0..count)
        .map(|offset| (start + offset) % count)
        .find(|&index| match &entries[index] {
            MenuEntry::Item(item) => !item.muted && item.label.to_lowercase().starts_with(&wanted),
            MenuEntry::Separator | MenuEntry::Heading(_) => false,
        })
}

gpui_kit::actions!(
    estel_menu,
    [
        MenuNext,
        MenuPrevious,
        MenuFirst,
        MenuLast,
        MenuChoose,
        MenuDismiss
    ]
);

/// The menu's keys, in its own key context.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("down", MenuNext, Some(CONTEXT)),
        KeyBinding::new("up", MenuPrevious, Some(CONTEXT)),
        KeyBinding::new("home", MenuFirst, Some(CONTEXT)),
        KeyBinding::new("end", MenuLast, Some(CONTEXT)),
        KeyBinding::new("enter", MenuChoose, Some(CONTEXT)),
        KeyBinding::new("space", MenuChoose, Some(CONTEXT)),
        KeyBinding::new("escape", MenuDismiss, Some(CONTEXT)),
        KeyBinding::new("tab", MenuNext, Some(CONTEXT)),
        KeyBinding::new("shift-tab", MenuPrevious, Some(CONTEXT)),
    ]);
}

/// The shadow under every floating surface.
pub fn overlay_shadow(theme: &Theme) -> Vec<BoxShadow> {
    match theme.get(Token::ShadowOverlay) {
        TokenValue::Shadow(shadow) => vec![BoxShadow {
            color: shadow.color.rgba().into(),
            offset: point(px(shadow.x), px(shadow.y)),
            blur_radius: px(shadow.blur),
            spread_radius: px(0.0),
            inset: false,
        }],
        TokenValue::Color(_) => Vec::new(),
    }
}

/// What a menu is: its spoken name, its rows, its width and the size of
/// its rows' icons.
pub struct MenuSpec {
    pub name: SharedString,
    pub entries: Vec<MenuEntry>,
    pub width: f32,
    pub icon: f32,
}

/// An open menu.
pub struct MenuView {
    /// What the menu is called aloud.
    name: SharedString,
    entries: Vec<MenuEntry>,
    width: f32,
    icon: f32,
    placed: Placed,
    animated: bool,
    opened: Instant,
    closing: Option<Instant>,
    highlighted: Option<usize>,
    focus: FocusHandle,
    _blur: Option<gpui_kit::Subscription>,
    _fade: Option<gpui_kit::Task<()>>,
}

impl EventEmitter<MenuEvent> for MenuView {}

impl MenuView {
    /// A menu `width` wide of `entries` at `anchor` in `window`. Opened by a
    /// key its first row is highlighted and it has no motion; `reduced`
    /// takes the motion away too.
    pub fn new(
        menu: MenuSpec,
        anchor: Area,
        by_key: bool,
        reduced: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let MenuSpec {
            name,
            entries,
            width,
            icon,
        } = menu;
        let viewport = window.viewport_size();
        let placed = place_menu(
            anchor,
            (width, menu_height(&entries)),
            (f32::from(viewport.width), f32::from(viewport.height)),
        );
        let highlighted = by_key.then(|| step(&entries, None, false)).flatten();
        Self {
            name,
            entries,
            width,
            icon,
            placed,
            animated: !by_key && !reduced,
            opened: Instant::now(),
            closing: None,
            highlighted,
            focus: cx.focus_handle(),
            _blur: None,
            _fade: None,
        }
    }

    /// Takes the keyboard focus, and closes when it loses it.
    pub fn take_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self._blur = Some(cx.on_blur(&self.focus, window, |this, _, cx| {
            this.close(None, cx);
        }));
    }

    pub fn placed(&self) -> Placed {
        self.placed
    }

    pub fn highlighted(&self) -> Option<usize> {
        self.highlighted
    }

    pub fn entries(&self) -> &[MenuEntry] {
        &self.entries
    }

    pub fn is_closing(&self) -> bool {
        self.closing.is_some()
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// Closes the menu, with the row that was chosen, if one was. The menu
    /// says so at once and goes from the screen after its fade.
    pub fn close(&mut self, chosen: Option<usize>, cx: &mut Context<Self>) {
        if self.closing.is_some() {
            return;
        }
        self.closing = Some(Instant::now());
        self._blur = None;
        cx.emit(MenuEvent::Closed { chosen });
        if self.animated {
            let fade = cx.background_executor().timer(FADE_OUT);
            self._fade = Some(cx.spawn(async move |this, cx| {
                fade.await;
                let _ = this.update(cx, |_, cx| cx.emit(MenuEvent::Gone));
            }));
        } else {
            cx.emit(MenuEvent::Gone);
        }
        cx.notify();
    }

    fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        if matches!(self.entries.get(index), Some(MenuEntry::Item(item)) if !item.muted) {
            self.close(Some(index), cx);
        }
    }

    fn highlight(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        if self.closing.is_none() && self.highlighted != index {
            self.highlighted = index;
            cx.notify();
        }
    }

    fn pose(&self, now: Instant) -> Pose {
        menu_pose(
            self.animated,
            self.placed,
            now.saturating_duration_since(self.opened),
            self.closing
                .map(|closing| now.saturating_duration_since(closing)),
        )
    }

    fn row(
        &self,
        index: usize,
        item: &MenuItem,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let colour = |token| theme.color(token).rgba();
        let lit = self.highlighted == Some(index);
        let (row_token, shortcut_token) = row_tokens(lit);
        div()
            .id(("menu-row", index))
            .role(Role::MenuItem)
            .aria_label(item.label.clone())
            .aria_selected(lit)
            .h(px(ROW_HEIGHT))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(ROW_GAP))
            .px(px(ROW_PADDING_X))
            .rounded(px(ROW_RADIUS))
            .when_some(row_token, |row, token| row.bg(colour(token)))
            .text_color(colour(if item.muted {
                Token::TextMuted
            } else {
                Token::TextPrimary
            }))
            .whitespace_nowrap()
            .children(item.icon.map(|name| {
                svg()
                    .path(icons::path(name, Weight::Regular))
                    .size(px(self.icon))
                    .flex_none()
                    .text_color(colour(if item.muted {
                        Token::TextMuted
                    } else {
                        Token::TextSecondary
                    }))
            }))
            // A label too long for the menu ends in an ellipsis.
            .child(div().min_w_0().truncate().child(item.label.clone()))
            .children(item.shortcut.map(|shortcut| {
                trailing().child(menu_keys(
                    &format!("menu-keys-{index}"),
                    &shown(shortcut, Platform::of(cx)),
                    shortcut_token,
                    theme,
                ))
            }))
            .children(
                item.hint
                    .clone()
                    .map(|hint| trailing().text_color(colour(shortcut_token)).child(hint)),
            )
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                let muted =
                    matches!(this.entries.get(index), Some(MenuEntry::Item(item)) if item.muted);
                if *hovered && !muted {
                    this.highlight(Some(index), cx);
                }
            }))
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(cx.listener(move |this, _, _, cx| this.choose(index, cx)))
            .a11y_disabled(item.muted)
            .test_support()
            .into_any_element()
    }
}

/// The mono text at a row's right end: a shortcut's caps or a typed hint.
fn trailing() -> gpui_kit::Div {
    div()
        .ml_auto()
        .pl(px(SHORTCUT_GAP))
        .font_family(MONO_FONT)
        .text_size(px(SHORTCUT_SIZE))
}

impl Render for MenuView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<ActiveTheme>().0;
        let now = Instant::now();
        let pose = self.pose(now);
        if let Some(closing) = self.closing {
            if !self.animated || now.saturating_duration_since(closing) >= FADE_OUT {
                return div().into_any_element();
            }
            window.request_animation_frame();
        } else if self.animated && now.saturating_duration_since(self.opened) < FADE_IN {
            window.request_animation_frame();
        }
        let colour = |token| theme.color(token).rgba();
        let rows: Vec<gpui_kit::AnyElement> = self
            .entries
            .clone()
            .iter()
            .enumerate()
            .map(|(index, entry)| match entry {
                MenuEntry::Item(item) => self.row(index, item, &theme, cx),
                MenuEntry::Separator => div()
                    .h(px(SEPARATOR))
                    .my(px(SEPARATOR_MARGIN_Y))
                    .mx(px(SEPARATOR_MARGIN_X))
                    .flex_none()
                    .bg(colour(Token::BorderSubtle))
                    .into_any_element(),
                MenuEntry::Heading(words) => MENU_HEADING
                    .apply(div(), &theme)
                    .id(("menu-heading", index))
                    .role(Role::Heading)
                    .aria_label(words.clone())
                    .pt(px(HEADING_PADDING.0))
                    .pb(px(HEADING_PADDING.1))
                    .px(px(HEADING_PADDING.2))
                    .flex_none()
                    .child(MENU_HEADING.text(words))
                    .test_support()
                    .into_any_element(),
            })
            .collect();
        let closing = self.closing.is_some();
        let surface = div()
            .id("menu")
            .role(Role::Menu)
            .aria_label(self.name.clone())
            .key_context(CONTEXT)
            .w(px(self.width))
            .p(px(PADDING))
            .flex()
            .flex_col()
            .bg(colour(Token::BgOverlay))
            .border(px(BORDER))
            .border_color(colour(Token::BorderOverlay))
            .rounded(px(RADIUS))
            .shadow(overlay_shadow(&theme))
            .font_family(crate::UI_FONT)
            .text_size(px(LABEL_SIZE))
            .opacity(pose.opacity)
            .children(rows)
            .test_support()
            .track_focus(&self.focus)
            .when(!closing, |menu| {
                menu.on_action(cx.listener(|this, _: &MenuNext, _, cx| {
                    let next = step(&this.entries, this.highlighted, false);
                    this.highlight(next, cx);
                }))
                .on_action(cx.listener(|this, _: &MenuPrevious, _, cx| {
                    let next = step(&this.entries, this.highlighted, true);
                    this.highlight(next, cx);
                }))
                .on_action(cx.listener(|this, _: &MenuFirst, _, cx| {
                    let next = step(&this.entries, None, false);
                    this.highlight(next, cx);
                }))
                .on_action(cx.listener(|this, _: &MenuLast, _, cx| {
                    let next = step(&this.entries, None, true);
                    this.highlight(next, cx);
                }))
                .on_action(cx.listener(|this, _: &MenuChoose, _, cx| {
                    if let Some(index) = this.highlighted {
                        this.choose(index, cx);
                    }
                }))
                .on_action(cx.listener(|this, _: &MenuDismiss, _, cx| {
                    this.close(None, cx);
                }))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    let keystroke = &event.keystroke;
                    if keystroke.modifiers.modified() {
                        return;
                    }
                    let letter = keystroke
                        .key_char
                        .as_deref()
                        .and_then(|text| text.chars().next())
                        .filter(|c| c.is_alphanumeric());
                    if let Some(letter) = letter
                        && let Some(row) = row_by_letter(&this.entries, this.highlighted, letter)
                    {
                        this.highlight(Some(row), cx);
                        cx.stop_propagation();
                    }
                }))
            });
        let origin = point(px(self.placed.x + pose.dx), px(self.placed.y + pose.dy));
        // The placement already keeps the menu inside the window, nearer
        // the edge than the margin only where its button is.
        let viewport = window.viewport_size();
        let room = [
            self.placed.x,
            self.placed.y,
            f32::from(viewport.width) - self.placed.x - self.width,
            f32::from(viewport.height) - self.placed.y - menu_height(&self.entries),
        ];
        let margin = room.into_iter().fold(WINDOW_MARGIN, f32::min).max(0.0);
        let positioner = Positioner::corner(Anchor::TopLeft, origin).margin(px(margin));
        // A menu that is going takes no press any more.
        let positioner = if closing {
            positioner
        } else {
            positioner.occlude()
        };
        let menu = positioner.child(surface);
        // While the menu is open the cover under it takes every press, the
        // pointer and the wheel: a press outside only closes the menu.
        let layer = if closing {
            menu.into_any_element()
        } else {
            let this = cx.entity().downgrade();
            crate::kit::cover::outside("menu-cover", window.viewport_size(), move |_, cx| {
                let _ = this.update(cx, |menu, cx| menu.close(None, cx));
            })
            .child(menu)
            .into_any_element()
        };
        deferred(anchored().position(point(px(0.0), px(0.0))).child(layer))
            .with_priority(Layer::Transient.priority())
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: (f32, f32) = (1440.0, 900.0);

    fn point_at(x: f32, y: f32) -> Area {
        Area {
            x,
            y,
            width: 0.0,
            height: 0.0,
        }
    }

    #[test]
    fn a_menu_opens_below_and_right_of_its_anchor_when_it_fits() {
        let placed = place_menu(point_at(300.0, 200.0), (200.0, 100.0), WINDOW);
        assert_eq!(
            placed,
            Placed {
                x: 300.0,
                y: 200.0,
                above: false,
                left: false
            }
        );
    }

    #[test]
    fn a_menu_flips_above_and_left_near_the_bottom_right_corner() {
        let placed = place_menu(point_at(1400.0, 880.0), (200.0, 100.0), WINDOW);
        assert_eq!(
            placed,
            Placed {
                x: 1200.0,
                y: 780.0,
                above: true,
                left: true
            }
        );
        // From a pin's area it hangs from the area's edges.
        let pin = Area {
            x: 1380.0,
            y: 860.0,
            width: 12.0,
            height: 20.0,
        };
        let placed = place_menu(pin, (200.0, 100.0), WINDOW);
        assert_eq!((placed.x, placed.y), (1192.0, 760.0));
    }

    #[test]
    fn a_menu_that_fits_nowhere_is_kept_inside_the_window() {
        let placed = place_menu(point_at(100.0, 100.0), (200.0, 500.0), (400.0, 300.0));
        assert!(placed.y >= WINDOW_MARGIN && placed.x >= WINDOW_MARGIN);
        let placed = place_menu(point_at(2.0, 2.0), (200.0, 100.0), WINDOW);
        assert_eq!((placed.x, placed.y), (WINDOW_MARGIN, WINDOW_MARGIN));
    }

    /// A menu hung off a button is never pushed further from the window's
    /// edge than its button is; at the pointer it keeps the margin.
    #[test]
    fn a_menu_hung_off_a_button_stays_as_near_the_edge_as_its_button() {
        let button = |x: f32, width: f32| Area {
            x,
            y: 6.0,
            width,
            height: 30.0,
        };
        let cases = [
            // (anchor, the menu's left edge)
            (button(4.0, 70.0), 4.0),
            (button(0.0, 70.0), 0.0),
            (button(20.0, 70.0), 20.0),
            // At the right edge it ends where its button ends.
            (button(1366.0, 70.0), 1164.0),
            (button(1370.0, 70.0), 1168.0),
            (button(1300.0, 70.0), 1098.0),
            (point_at(2.0, 2.0), WINDOW_MARGIN),
            (point_at(1439.0, 2.0), 1440.0 - WINDOW_MARGIN - 272.0),
        ];
        let wrong: Vec<String> = cases
            .iter()
            .map(|(anchor, x)| (anchor, x, place_menu(*anchor, (272.0, 158.0), WINDOW).x))
            .filter(|(_, x, got)| (*got - **x).abs() > 0.001)
            .map(|(anchor, x, got)| format!("{anchor:?}: at {got}, not {x}"))
            .collect();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    fn placed(above: bool, left: bool) -> Placed {
        Placed {
            x: 0.0,
            y: 0.0,
            above,
            left,
        }
    }

    #[test]
    fn a_pointer_opened_menu_fades_in_over_120_ms_drifting_4_px_from_the_anchor() {
        let at = |ms| menu_pose(true, placed(false, false), Duration::from_millis(ms), None);
        let start = at(0);
        assert_eq!(start.opacity, 0.0);
        assert_eq!(start.dy, -DRIFT);
        assert_eq!(start.dx, 0.0);
        let middle = at(60);
        assert!(middle.opacity > 0.5 && middle.opacity < 1.0);
        assert!(middle.dy < 0.0 && middle.dy > -DRIFT);
        assert_eq!(at(120), Pose::REST);
        assert_eq!(at(500), Pose::REST);
        // Flipped above, it comes up into place; flipped left, from the right.
        let up = menu_pose(true, placed(true, true), Duration::ZERO, None);
        assert_eq!((up.dx, up.dy), (DRIFT, DRIFT));
    }

    #[test]
    fn a_pointer_opened_menu_fades_out_over_80_ms_without_moving() {
        let at = |ms| {
            menu_pose(
                true,
                placed(false, false),
                Duration::from_secs(1),
                Some(Duration::from_millis(ms)),
            )
        };
        assert_eq!(at(0).opacity, 1.0);
        let middle = at(40);
        assert!(middle.opacity > 0.0 && middle.opacity < 1.0);
        assert_eq!((middle.dx, middle.dy), (0.0, 0.0));
        assert_eq!(at(80).opacity, 0.0);
    }

    #[test]
    fn a_menu_opened_by_a_key_or_with_reduced_motion_has_no_motion() {
        let open = menu_pose(false, placed(false, false), Duration::ZERO, None);
        assert_eq!(open, Pose::REST);
        let closed = menu_pose(
            false,
            placed(false, false),
            Duration::ZERO,
            Some(Duration::ZERO),
        );
        assert_eq!(closed, Pose::GONE);
    }

    fn entries() -> Vec<MenuEntry> {
        let item = |label: &'static str| {
            MenuEntry::Item(MenuItem {
                icon: None,
                label: label.into(),
                shortcut: None,
                hint: None,
                action: Rc::new(|_, _| {}),
                muted: false,
            })
        };
        vec![
            item("Edit Note"),
            item("Keep as Text"),
            MenuEntry::Separator,
            item("Delete Marker"),
        ]
    }

    #[test]
    fn the_keys_step_over_separators_round_the_ends() {
        let entries = entries();
        assert_eq!(step(&entries, None, false), Some(0));
        assert_eq!(step(&entries, None, true), Some(3));
        assert_eq!(step(&entries, Some(1), false), Some(3));
        assert_eq!(step(&entries, Some(3), false), Some(0));
        assert_eq!(step(&entries, Some(0), true), Some(3));
        assert_eq!(step(&[], None, false), None);
    }

    #[test]
    fn a_first_letter_finds_the_next_row_with_it() {
        let entries = entries();
        assert_eq!(row_by_letter(&entries, None, 'k'), Some(1));
        assert_eq!(row_by_letter(&entries, Some(1), 'D'), Some(3));
        assert_eq!(row_by_letter(&entries, None, 'z'), None);
    }

    #[test]
    fn the_height_counts_rows_separators_padding_and_border() {
        assert_eq!(menu_height(&entries()), 3.0 * 28.0 + 9.0 + 10.0);
    }

    #[test]
    fn a_row_s_hint_and_keys_are_the_muted_ink_at_rest_and_highlighted_in_every_theme() {
        use crate::theme::ThemeName;
        let muted = [
            (ThemeName::SlateDark, (0x8A, 0x94, 0xA5)),
            (ThemeName::WarmLight, (0x67, 0x60, 0x57)),
            (ThemeName::SepiaDark, (0xA1, 0x94, 0x85)),
        ];
        for (name, rgb) in muted {
            let theme = Theme::new(name);
            for lit in [false, true] {
                let ink = theme.color(row_tokens(lit).1);
                assert_eq!((ink.red, ink.green, ink.blue), rgb, "{name:?}, lit {lit}");
            }
        }
        assert_eq!(row_tokens(true).0, Some(Token::BgActive));
        assert_eq!(row_tokens(false).0, None);
    }

    #[test]
    fn floating_surfaces_take_the_overlay_shadow_of_each_theme_and_nothing_else_has_one() {
        use crate::theme::ThemeName;
        for name in [
            ThemeName::SlateDark,
            ThemeName::WarmLight,
            ThemeName::SepiaDark,
        ] {
            let theme = Theme::new(name);
            let TokenValue::Shadow(token) = theme.get(Token::ShadowOverlay) else {
                panic!("the overlay shadow is a shadow");
            };
            let shadow = overlay_shadow(&theme);
            assert_eq!(shadow.len(), 1);
            assert_eq!(shadow[0].blur_radius, px(token.blur));
            assert_eq!(shadow[0].offset, point(px(token.x), px(token.y)));
        }
        // Only the menu, the toast and the dialog draw a shadow.
        let sources = [
            ("lib.rs", include_str!("../lib.rs")),
            ("shell.rs", include_str!("../shell.rs")),
            ("title_bar.rs", include_str!("../title_bar.rs")),
            ("prose/view.rs", include_str!("../prose/view.rs")),
            ("kit/tooltip.rs", include_str!("tooltip.rs")),
            ("kit/chrome.rs", include_str!("chrome.rs")),
            ("kit/resize_grip.rs", include_str!("resize_grip.rs")),
        ];
        for (name, source) in sources {
            assert!(!source.contains(".shadow("), "{name} draws a shadow");
        }
        for source in [include_str!("toast.rs"), include_str!("dialog.rs")] {
            assert!(source.contains(".shadow(overlay_shadow("));
        }
    }
}
