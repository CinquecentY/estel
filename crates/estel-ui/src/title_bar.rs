//! The 36 px bar across the top of the window: the mark and the name, which
//! open the Estel menu, the story's title, which opens the story's menu, an
//! empty middle that moves the window, the Quick Open icon of a project
//! window, and the window's three buttons on the right.

use std::rc::Rc;

use estel_assets::icons::{self, Weight};
use gpui_kit::{
    AnyElement, App, Bounds, Context, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, Pixels, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, div, prelude::FluentBuilder, px,
    svg,
};

use crate::kit::chrome::{Frame, Part};
use crate::kit::tooltip::{self, TooltipText};
use crate::mark::mark;
use crate::shown_text as shown;
use crate::theme::{ActiveTheme, Token};

/// The height of the bar, in every state and at every size.
pub const HEIGHT: f32 = 36.0;
/// The space before the mark, and between the groups of the bar.
const PADDING: f32 = 12.0;
const GAP: f32 = 12.0;
/// The mark and the space between it and the name.
const MARK: f32 = 16.0;
const MARK_GAP: f32 = 8.0;
const TEXT_SIZE: f32 = 13.0;
/// The hairline between the name and the title.
const DIVIDER_HEIGHT: f32 = 16.0;
/// The narrowest the empty middle gets, so a long title never takes away the
/// place to move the window from.
const CAPTION_MIN: f32 = 48.0;
/// Each window button is as wide as the bar is high and fills the bar above
/// its hairline, with a small rounding.
const BUTTON: f32 = 36.0;
const BUTTON_RADIUS: f32 = 4.0;
const ICON: f32 = 16.0;
/// The `square` icon is drawn smaller so that it looks as heavy as the others.
const SQUARE_ICON: f32 = 13.0;

/// The Quick Open icon: 28 px square with 4 px corners, a 16 px icon, and a
/// 1 px hairline 8 px either side of it before the window buttons.
pub const QUICK_OPEN_BUTTON: f32 = 28.0;
const QUICK_OPEN_RADIUS: f32 = 4.0;
const SLOT_DIVIDER_MARGIN: f32 = 8.0;

/// The room between the Quick Open icon and the left-dock toggle.
const DOCK_TOGGLE_GAP: f32 = 6.0;

/// A menu button: 24 px high with 4 px corners, its fill 8 px beyond its
/// content on either side, taken back from the bar so nothing moves.
pub const MENU_BUTTON: f32 = 24.0;
pub const MENU_BUTTON_PAD: f32 = 8.0;
const MENU_BUTTON_RADIUS: f32 = 4.0;
/// The story button's caret and the room before it.
const CARET: f32 = 12.0;
const CARET_GAP: f32 = 6.0;

/// The bar's two menus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleMenu {
    Estel,
    Story,
}

impl TitleMenu {
    fn index(self) -> usize {
        match self {
            Self::Estel => 0,
            Self::Story => 1,
        }
    }
}

/// What a press on a menu button runs, told whether a key pressed it.
pub type PressMenu = Rc<dyn Fn(TitleMenu, bool, &mut Window, &mut App)>;

/// Which of the bar's menus is open now.
pub type OpenMenu = Rc<dyn Fn(&App) -> Option<TitleMenu>>;

/// The bar's two menu buttons: what a press on one runs, told whether a key
/// pressed it; which menu is open; whether the window shows its keyboard
/// ring; and the buttons' focus stops, the Estel button's first.
pub struct TitleMenus {
    pub press: PressMenu,
    pub open: OpenMenu,
    pub ring: Rc<dyn Fn(&App) -> bool>,
    pub focus: [FocusHandle; 2],
}

/// What an icon of the title bar's slot runs, and where its tooltip shows.
pub struct QuickOpenIcon {
    pub press: crate::launcher::Press,
    pub tooltips: gpui_kit::Entity<gpui_kit::base::TooltipOverlay>,
}

/// The left-dock toggle: what it runs and whether the dock is open.
pub struct DockToggle {
    pub icon: QuickOpenIcon,
    pub open: Rc<dyn Fn(&App) -> bool>,
}

/// One icon of the slot: what it is called, its shortcut, whether it shows
/// pressed, and where it stands from the window's left edge.
struct SlotIcon {
    id: &'static str,
    icon: &'static str,
    name: &'static str,
    shortcut: crate::keymap::Shortcut,
    pressed: bool,
    left: f32,
    /// Its spoken name says its keys too.
    label_keys: bool,
    /// A dock toggle: while its dock is open the icon takes the accent and
    /// its duotone weight.
    toggle: bool,
}

/// An icon of the title bar's slot: 28 px with 4 px corners, on the accent's
/// soft fill while pressed, its tooltip with its keys under the bar.
fn slot_icon(slot: SlotIcon, icon: &QuickOpenIcon, cx: &App) -> gpui_kit::AnyElement {
    let theme = cx.global::<ActiveTheme>().0;
    let colour = |token| theme.color(token).rgba();
    let keys = crate::keymap::shown(slot.shortcut, crate::keymap::Platform::of(cx));
    let top = (HEIGHT - QUICK_OPEN_BUTTON) / 2.0;
    let (layer, leave_layer, press_layer) = (
        icon.tooltips.clone(),
        icon.tooltips.clone(),
        icon.tooltips.clone(),
    );
    let press = icon.press.clone();
    let (name, left, open) = (slot.name, slot.left, slot.pressed);
    div()
        .id(slot.id)
        .group(slot.id)
        .role(Role::Button)
        .aria_label(if slot.label_keys {
            format!("{name} ({})", keys.plain())
        } else {
            name.to_owned()
        })
        .aria_toggled(open.into())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(QUICK_OPEN_BUTTON))
        .rounded(px(QUICK_OPEN_RADIUS))
        .when(open, |button| button.bg(colour(Token::AccentSubtle)))
        .when(!open, |button| {
            button
                .hover(|style| style.bg(colour(Token::BgHover)))
                .active(|style| style.bg(colour(Token::BgActive)))
        })
        .child({
            let (weight, ink) = if open && slot.toggle {
                (Weight::Duotone, Token::AccentPrimary)
            } else {
                (Weight::Regular, Token::TextSecondary)
            };
            svg()
                .path(icons::path(slot.icon, weight))
                .size(px(ICON))
                .text_color(colour(ink))
        })
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
            tooltip::dismiss(&press_layer, cx);
        })
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            press(window, cx);
        })
        .on_hover(move |hovered, window, cx| {
            if *hovered {
                // Clear of the bar's lower edge, not of the icon.
                tooltip::show(
                    &layer,
                    TooltipText::plain(name).with_keys(keys.clone()),
                    tooltip::rect(left, top, QUICK_OPEN_BUTTON, QUICK_OPEN_BUTTON),
                    gpui_kit::base::Placement::Bottom,
                    top + tooltip::CLEAR,
                    window,
                    cx,
                );
            } else {
                tooltip::leave(&leave_layer, window, cx);
            }
        })
        .test_support()
        .into_any_element()
}

/// What a window button is called aloud.
pub use crate::shown_text::{CLOSE, MAXIMISE, MINIMISE, RESTORE};

/// What closes the window when the bar's own close button is pressed.
pub type CloseWindow = Rc<dyn Fn(&mut Window, &mut App)>;

/// The window's three buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Button {
    Minimise,
    Maximise,
    Close,
}

impl Button {
    /// The part of the bar the button is.
    fn part(self) -> Part {
        match self {
            Self::Minimise => Part::Minimise,
            Self::Maximise => Part::Maximise,
            Self::Close => Part::Close,
        }
    }
}

/// The bar of one window.
pub struct TitleBar {
    /// The story's title; a window without a project has none.
    title: Option<SharedString>,
    /// A press on the empty middle that may still become a move.
    pressed: bool,
    close: CloseWindow,
    /// The Quick Open icon, in a window that can have one.
    quick_open: Option<QuickOpenIcon>,
    /// Quick Open is open: the icon shows pressed.
    quick_open_shown: bool,
    dock: Option<DockToggle>,
    menus: Option<TitleMenus>,
    /// Where each menu button was drawn last.
    seen: [tooltip::Seen; 2],
}

impl TitleBar {
    pub fn new(title: Option<SharedString>, close: CloseWindow) -> Self {
        Self {
            title,
            pressed: false,
            close,
            quick_open: None,
            quick_open_shown: false,
            dock: None,
            menus: None,
            seen: Default::default(),
        }
    }

    /// Makes the mark and the name, and the story's title, buttons that
    /// open the bar's two menus.
    pub fn set_title_menus(&mut self, menus: TitleMenus) {
        self.menus = Some(menus);
    }

    /// Where the button of `menu` was drawn last, in window pixels.
    pub fn drawn(&self, menu: TitleMenu) -> Option<Bounds<Pixels>> {
        self.seen[menu.index()].get()
    }

    /// The button of `menu` around `content`: on `--bg-hover` under the
    /// pointer and `--bg-active` while pressed or while its menu is open,
    /// with the ring while the keyboard brought the focus to it.
    fn menu_button(
        &self,
        menu: TitleMenu,
        label: SharedString,
        content: impl IntoElement,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let id = match menu {
            TitleMenu::Estel => "title-estel-menu",
            TitleMenu::Story => "title-story-menu",
        };
        let button = div()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .relative()
            .flex()
            .items_center()
            .h(px(MENU_BUTTON))
            .px(px(MENU_BUTTON_PAD))
            .mx(px(-MENU_BUTTON_PAD))
            .rounded(px(MENU_BUTTON_RADIUS))
            // Only the story's title gives way when the bar is short.
            .when(menu == TitleMenu::Estel, |button| button.flex_none())
            .when(menu == TitleMenu::Story, |button| button.min_w_0())
            .child(content)
            .child(tooltip::seen_by(&self.seen[menu.index()]));
        let Some(menus) = &self.menus else {
            return button.test_support().into_any_element();
        };
        let open = (menus.open)(cx) == Some(menu);
        let focus = &menus.focus[menu.index()];
        let ringed = (menus.ring)(cx) && focus.is_focused(window);
        let press = menus.press.clone();
        button
            .test_support()
            .track_focus(focus)
            .aria_expanded(open)
            .when(open, |button| button.bg(colour(Token::BgActive)))
            .when(!open, |button| {
                button
                    .hover(|style| style.bg(colour(Token::BgHover)))
                    .active(|style| style.bg(colour(Token::BgActive)))
            })
            .children(
                ringed.then(|| {
                    crate::kit::ring::found(colour(Token::AccentPrimary), MENU_BUTTON_RADIUS)
                }),
            )
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                press(menu, event.is_keyboard(), window, cx);
            })
            .into_any_element()
    }

    /// Gives the bar its Quick Open icon. It shows while the bar shows a
    /// story's title, so never on the Launcher.
    pub fn set_quick_open(&mut self, icon: QuickOpenIcon) {
        self.quick_open = Some(icon);
    }

    /// Gives the bar its left-dock toggle, beside the Quick Open icon.
    pub fn set_dock_toggle(&mut self, toggle: DockToggle) {
        self.dock = Some(toggle);
    }

    /// What the bar's own close button runs.
    pub fn close_window(&self) -> CloseWindow {
        self.close.clone()
    }

    /// Shows the icon pressed while Quick Open is open.
    pub fn show_quick_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.quick_open_shown != open {
            self.quick_open_shown = open;
            cx.notify();
        }
    }

    /// Whether the icon shows pressed.
    pub fn quick_open_shown(&self) -> bool {
        self.quick_open_shown
    }

    /// The Quick Open icon, the left-dock toggle and the hairline after
    /// them, `right` px from the window's right edge, when the bar shows a
    /// story.
    fn quick_open(
        &self,
        right: f32,
        window: &Window,
        cx: &App,
    ) -> Option<Vec<gpui_kit::AnyElement>> {
        let icon = self.quick_open.as_ref().filter(|_| self.title.is_some())?;
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let width = f32::from(window.viewport_size().width);
        let dock_left = width - right - QUICK_OPEN_BUTTON;
        let mut slot = Vec::new();
        let quick_left = match &self.dock {
            Some(_) => dock_left - DOCK_TOGGLE_GAP - QUICK_OPEN_BUTTON,
            None => dock_left,
        };
        slot.push(slot_icon(
            SlotIcon {
                id: "title-bar-quick-open",
                icon: "magnifying-glass",
                name: shown::QUICK_OPEN,
                shortcut: crate::keymap::Shortcut::QuickOpen,
                pressed: self.quick_open_shown,
                left: quick_left,
                label_keys: false,
                toggle: false,
            },
            icon,
            cx,
        ));
        if let Some(dock) = &self.dock {
            slot.push(
                div()
                    .ml(px(DOCK_TOGGLE_GAP))
                    .child(slot_icon(
                        SlotIcon {
                            id: "title-bar-left-dock",
                            icon: "sidebar-simple",
                            name: shown::TOGGLE_LEFT_DOCK,
                            shortcut: crate::keymap::Shortcut::ToggleLeftDock,
                            pressed: (dock.open)(cx),
                            left: dock_left,
                            label_keys: true,
                            toggle: true,
                        },
                        &dock.icon,
                        cx,
                    ))
                    .into_any_element(),
            );
        }
        slot.push(
            div()
                .id("title-bar-slot-divider")
                .flex_none()
                .mx(px(SLOT_DIVIDER_MARGIN))
                .w(px(1.0))
                .h(px(DIVIDER_HEIGHT))
                .bg(colour(Token::BorderStrong))
                .test_support()
                .into_any_element(),
        );
        Some(slot)
    }

    /// Shows `title` as the story's title, or none.
    pub fn set_title(&mut self, title: Option<SharedString>, cx: &mut Context<Self>) {
        self.title = title;
        cx.notify();
    }

    /// The empty middle. The system treats it as the caption on Windows;
    /// a window with its own frame moves itself from it.
    fn caption(&self, frame: Frame, cx: &mut Context<Self>) -> impl IntoElement {
        let caption = div()
            .id("title-bar-caption")
            .flex_1()
            .min_w(px(CAPTION_MIN))
            .h_full()
            .test_support();
        match frame {
            Frame::System => caption.window_control_area(Part::Caption.system_area()),
            Frame::Compositor => caption,
            Frame::Own => caption
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, window, _| {
                        // A second press toggles maximised; a first may
                        // become a move once the pointer goes.
                        this.pressed = event.click_count == 1;
                        if event.click_count == 2 {
                            window.zoom_window();
                        }
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, _| this.pressed = false),
                )
                .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, _| {
                    let moving = this.pressed && event.pressed_button == Some(MouseButton::Left);
                    this.pressed = false;
                    if moving {
                        window.start_window_move();
                    }
                }))
                .on_mouse_down(MouseButton::Right, |event, window, _| {
                    window.show_window_menu(event.position);
                }),
        }
    }

    /// One window button.
    fn button(&self, which: Button, frame: Frame, window: &Window, cx: &App) -> impl IntoElement {
        let theme = cx.global::<ActiveTheme>().0;
        let (id, icon, label, icon_size) = match which {
            Button::Minimise => ("window-minimise", "minus", MINIMISE, ICON),
            Button::Maximise if window.is_maximized() => {
                ("window-maximise", "square", RESTORE, SQUARE_ICON)
            }
            Button::Maximise => ("window-maximise", "square", MAXIMISE, SQUARE_ICON),
            Button::Close => ("window-close", "x", CLOSE, ICON),
        };
        let close = self.close.clone();
        let button = div()
            .id(id)
            .group(id)
            .role(Role::Button)
            .aria_label(label)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(BUTTON))
            // As high as the bar above its hairline.
            .h_full()
            .rounded(px(BUTTON_RADIUS))
            .hover(|style| style.bg(theme.color(Token::BgHover).rgba()))
            .active(|style| style.bg(theme.color(Token::BgActive).rgba()))
            .child(
                svg()
                    .path(icons::path(icon, Weight::Regular))
                    .size(px(icon_size))
                    .text_color(theme.color(Token::TextSecondary).rgba())
                    .group_hover(id, |style| {
                        style.text_color(theme.color(Token::TextPrimary).rgba())
                    }),
            )
            .test_support();
        match frame {
            Frame::System => button.window_control_area(which.part().system_area()),
            Frame::Own | Frame::Compositor => button
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    match which {
                        Button::Minimise => window.minimize_window(),
                        Button::Maximise => window.zoom_window(),
                        Button::Close => close(window, cx),
                    }
                }),
        }
    }
}

impl Render for TitleBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<ActiveTheme>().0;
        let frame = Frame::of_window(window);
        let text = theme.color(Token::TextPrimary).rgba();
        let wordmark = div()
            .id("title-bar-wordmark")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(MARK_GAP))
            .child(mark(MARK, &theme))
            .child(
                div()
                    .text_size(px(TEXT_SIZE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(text)
                    .child(crate::WINDOW_TITLE),
            )
            .test_support();
        let wordmark = self.menu_button(
            TitleMenu::Estel,
            crate::WINDOW_TITLE.into(),
            wordmark,
            window,
            cx,
        );
        let title = self.title.clone().map(|title| {
            [
                div()
                    .id("title-bar-divider")
                    .flex_none()
                    .w(px(1.0))
                    .h(px(DIVIDER_HEIGHT))
                    .bg(theme.color(Token::BorderStrong).rgba())
                    .test_support()
                    .into_any_element(),
                self.menu_button(
                    TitleMenu::Story,
                    title.clone(),
                    div()
                        .flex()
                        .items_center()
                        .min_w_0()
                        .gap(px(CARET_GAP))
                        .child(
                            div()
                                .id("title-bar-story")
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(TEXT_SIZE))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(text)
                                .child(title)
                                .test_support(),
                        )
                        .child(
                            div()
                                .id("title-bar-story-caret")
                                .flex_none()
                                .size(px(CARET))
                                .child(
                                    svg()
                                        .path(icons::path("caret-down", Weight::Regular))
                                        .size(px(CARET))
                                        .text_color(theme.color(Token::TextSecondary).rgba()),
                                )
                                .test_support(),
                        ),
                    window,
                    cx,
                ),
            ]
        });
        let controls = window.window_controls();
        let parts = [
            (Button::Minimise, controls.minimize),
            (Button::Maximise, controls.maximize),
            (Button::Close, true),
        ];
        let buttons: Vec<_> = if frame.draws_buttons() {
            parts
                .into_iter()
                .filter(|(_, offered)| *offered || frame == Frame::System)
                .map(|(which, _)| self.button(which, frame, window, cx).into_any_element())
                .collect()
        } else {
            Vec::new()
        };
        let right = buttons.len() as f32 * BUTTON + 2.0 * SLOT_DIVIDER_MARGIN + 1.0;
        let quick_open = self.quick_open(right, window, cx);
        div()
            .id("title-bar")
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .h(px(HEIGHT))
            .gap(px(GAP))
            .pl(px(PADDING))
            .bg(theme.color(Token::BgApp).rgba())
            .border_b_1()
            .border_color(theme.color(Token::BorderSubtle).rgba())
            .font_family(crate::UI_FONT)
            .child(wordmark)
            .when_some(title, |bar, title| bar.children(title))
            .child(self.caption(frame, cx))
            .child(
                div()
                    .id("title-bar-buttons")
                    .flex()
                    .flex_none()
                    .h_full()
                    .items_center()
                    // The Quick Open icon and the left-dock toggle; the
                    // right dock's joins them once it works.
                    .child(
                        div()
                            .id("title-bar-slot")
                            .flex()
                            .flex_none()
                            .items_center()
                            .children(quick_open.into_iter().flatten())
                            .test_support(),
                    )
                    .children(buttons)
                    .test_support(),
            )
            .test_support()
    }
}
