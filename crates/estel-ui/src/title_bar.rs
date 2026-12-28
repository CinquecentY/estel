//! The 36 px bar across the top of the window: the mark, the name, the
//! story's title, an empty middle that moves the window, and the window's
//! three buttons on the right.

use std::rc::Rc;

use estel_assets::icons::{self, Weight};
use gpui_kit::{
    App, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled,
    TestSupportExt, Window, div, prelude::FluentBuilder, px, svg,
};

use crate::kit::chrome::{Frame, Part};
use crate::mark::mark;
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
}

impl TitleBar {
    pub fn new(title: Option<SharedString>, close: CloseWindow) -> Self {
        Self {
            title,
            pressed: false,
            close,
        }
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
                    .test_support()
                    .into_any_element(),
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
                    // Where the Quick Open icon and the dock toggles go once
                    // they work. Empty until then.
                    .child(div().id("title-bar-slot").flex_none().test_support())
                    .children(buttons)
                    .test_support(),
            )
            .test_support()
    }
}
