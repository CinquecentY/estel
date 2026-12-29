//! The dialog host: the toolkit's modal dialog in Estel's look. A dimmed
//! backdrop covers the window below the title bar (the bar still moves,
//! minimises and closes the window); on it a 420 px surface with a heading,
//! one sentence and its buttons, right-aligned, the primary one last. The
//! keyboard focus stays inside while it is open; `Esc` and the first button
//! cancel. It fades in place over 120 ms, at once with reduced motion.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::base::Dialog;
use gpui_kit::{
    App, FocusHandle, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};

use super::menu::overlay_shadow;
use super::ring;
use crate::prose::motion::ease_out;
use crate::theme::{ActiveTheme, Theme, Token, tinted};

pub const WIDTH: f32 = 420.0;
pub const PADDING_TOP: f32 = 14.0;
pub const PADDING_X: f32 = 16.0;
pub const PADDING_BOTTOM: f32 = 16.0;
pub const RADIUS: f32 = 8.0;
pub const BORDER: f32 = 1.0;
pub const TEXT_SIZE: f32 = 13.0;
pub const LINE: f32 = 20.0;
/// Between the heading and the sentence, and above the buttons.
pub const BODY_GAP: f32 = 4.0;
pub const BUTTONS_GAP: f32 = 14.0;
pub const BUTTON_SPACING: f32 = 8.0;
/// A button: 28 px high, 12 px either side of its label, 4 px corners.
pub const BUTTON_HEIGHT: f32 = 28.0;
pub const BUTTON_PADDING_X: f32 = 12.0;
pub const BUTTON_RADIUS: f32 = 4.0;
/// How strong the secondary button's fill of the primary ink is.
pub const SECONDARY_FILL: f32 = 0.10;
/// What pressing a button does.
pub type Press = Rc<dyn Fn(&mut Window, &mut App)>;

pub const FADE_IN: Duration = Duration::from_millis(120);

/// The opacity of a dialog `since` it opened.
pub fn dialog_opacity(since: Duration, reduced: bool) -> f32 {
    if reduced {
        return 1.0;
    }
    ease_out().sample((since.as_secs_f32() / FADE_IN.as_secs_f32()).min(1.0))
}

/// The dialog's surface and its border.
pub const SURFACE: Token = Token::BgElevated;
pub const SURFACE_BORDER: Token = Token::BorderStrong;

/// A button's fill, how much of it shows, and its ink.
pub fn button_tokens(kind: ButtonKind) -> (Token, f32, Token) {
    match kind {
        ButtonKind::Secondary => (Token::TextPrimary, SECONDARY_FILL, Token::TextPrimary),
        ButtonKind::Primary => (Token::AccentStrong, 1.0, Token::OnAccent),
    }
}

/// A button's look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    /// `--text-primary` on a 10 % fill of it; `--bg-active` while pressed.
    Secondary,
    /// `--on-accent` on `--accent-strong`, weight 500.
    Primary,
}

/// A 28 px button with a label and the focus ring, which shows while it
/// has the focus and `ring` says the keyboard moved it. `focus` makes it a
/// Tab stop.
#[allow(clippy::too_many_arguments)]
pub fn button(
    id: &'static str,
    label: SharedString,
    kind: ButtonKind,
    focus: &FocusHandle,
    ring: bool,
    theme: &Theme,
    window: &Window,
    on_press: Press,
) -> impl IntoElement {
    let colour = |token| theme.color(token).rgba();
    let focused = ring && focus.is_focused(window);
    let (fill_token, share, ink_token) = button_tokens(kind);
    let fill = tinted(theme.color(fill_token).rgba().into(), share);
    let ink = colour(ink_token);
    let pressed = colour(Token::BgActive);
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .relative()
        .h(px(BUTTON_HEIGHT))
        .px(px(BUTTON_PADDING_X))
        .flex()
        .items_center()
        .rounded(px(BUTTON_RADIUS))
        .bg(fill)
        .text_color(ink)
        .text_size(px(TEXT_SIZE))
        .when_primary(kind)
        .when_secondary_pressed(kind, pressed)
        .child(label)
        .children(focused.then(|| ring::found(colour(Token::AccentPrimary), BUTTON_RADIUS)))
        .on_click(move |_, window, cx| on_press(window, cx))
        .test_support()
        .track_focus(focus)
}

trait ButtonStyle: Styled + StatefulInteractiveElement + Sized {
    fn when_primary(self, kind: ButtonKind) -> Self {
        if kind == ButtonKind::Primary {
            self.font_weight(FontWeight::MEDIUM)
        } else {
            self
        }
    }

    fn when_secondary_pressed(self, kind: ButtonKind, pressed: gpui_kit::Rgba) -> Self {
        if kind == ButtonKind::Secondary {
            self.active(|style| style.bg(pressed))
        } else {
            self
        }
    }
}

impl<T: Styled + StatefulInteractiveElement + Sized> ButtonStyle for T {}

/// The focus handles a dialog keeps from frame to frame.
#[derive(Clone)]
pub struct DialogFocus {
    pub host: FocusHandle,
    pub cancel: FocusHandle,
    pub middle: FocusHandle,
    pub primary: FocusHandle,
}

impl DialogFocus {
    pub fn new(cx: &mut App) -> Self {
        Self {
            host: cx.focus_handle(),
            cancel: cx.focus_handle().tab_stop(true),
            middle: cx.focus_handle().tab_stop(true),
            primary: cx.focus_handle().tab_stop(true),
        }
    }
}

/// A dialog with a heading, a sentence, Cancel, perhaps a second button,
/// and one primary button.
#[derive(IntoElement)]
pub struct AlertDialog {
    pub title: SharedString,
    pub body: SharedString,
    pub cancel_label: SharedString,
    /// A button between Cancel and the primary one, and what it does.
    pub middle: Option<(SharedString, Press)>,
    pub primary_label: SharedString,
    pub focus: DialogFocus,
    /// The keyboard moved the focus last, so the focused button shows its
    /// ring.
    pub ring: bool,
    /// Where the backdrop starts: below the title bar.
    pub top: f32,
    pub opened: Instant,
    pub reduced: bool,
    pub on_cancel: Press,
    pub on_primary: Press,
}

impl RenderOnce for AlertDialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let since = Instant::now().saturating_duration_since(self.opened);
        let opacity = dialog_opacity(since, self.reduced);
        if opacity < 1.0 {
            window.request_animation_frame();
        }
        let viewport = window.viewport_size();
        let height = (f32::from(viewport.height) - self.top).max(0.0);
        let cancel = self.on_cancel.clone();
        let escape = self.on_cancel.clone();
        let (primary, enter_primary) = (self.on_primary.clone(), self.on_primary.clone());
        let enter_cancel = self.on_cancel.clone();
        let cancel_focus = self.focus.cancel.clone();
        let middle_focus = self.focus.middle.clone();
        let enter_middle = self.middle.as_ref().map(|(_, press)| press.clone());
        let middle = self.middle.clone().map(|(label, press)| {
            button(
                "dialog-middle",
                label,
                ButtonKind::Secondary,
                &self.focus.middle,
                self.ring,
                &theme,
                window,
                press,
            )
        });
        let surface = div()
            .id("dialog")
            .w(px(WIDTH))
            .pt(px(PADDING_TOP))
            .px(px(PADDING_X))
            .pb(px(PADDING_BOTTOM))
            .bg(colour(SURFACE))
            .border(px(BORDER))
            .border_color(colour(SURFACE_BORDER))
            .rounded(px(RADIUS))
            .shadow(overlay_shadow(&theme))
            .font_family(crate::UI_FONT)
            .text_size(px(TEXT_SIZE))
            .line_height(px(LINE))
            .opacity(opacity)
            .child(
                div()
                    .id("dialog-title")
                    .role(Role::Heading)
                    .aria_label(self.title.clone())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colour(Token::TextPrimary))
                    .child(self.title.clone())
                    .test_support(),
            )
            .child(
                div()
                    .id("dialog-body")
                    .role(Role::Label)
                    .aria_label(self.body.clone())
                    .mt(px(BODY_GAP))
                    .text_color(colour(Token::TextSecondary))
                    .child(self.body.clone())
                    .test_support(),
            )
            .child(
                div()
                    .mt(px(BUTTONS_GAP))
                    .flex()
                    .justify_end()
                    .gap(px(BUTTON_SPACING))
                    .child(button(
                        "dialog-cancel",
                        self.cancel_label.clone(),
                        ButtonKind::Secondary,
                        &self.focus.cancel,
                        self.ring,
                        &theme,
                        window,
                        cancel,
                    ))
                    .children(middle)
                    .child(button(
                        "dialog-primary",
                        self.primary_label.clone(),
                        ButtonKind::Primary,
                        &self.focus.primary,
                        self.ring,
                        &theme,
                        window,
                        primary,
                    )),
            )
            .test_support();
        Dialog::new(cx)
            .focus_handle(self.focus.host.clone())
            .accessibility_label(self.title.clone())
            .accessibility_description(self.body.clone())
            .close_on_backdrop_press(false)
            .backdrop(div().size_full().bg(colour(Token::BackdropDim)))
            .on_cancel(move |_, window, cx| {
                escape(window, cx);
                false
            })
            // Enter follows the button that has the focus.
            .on_ok(move |_, window, cx| {
                if cancel_focus.is_focused(window) {
                    enter_cancel(window, cx);
                } else if let Some(middle) = enter_middle
                    .as_ref()
                    .filter(|_| middle_focus.is_focused(window))
                {
                    middle(window, cx);
                } else {
                    enter_primary(window, cx);
                }
                false
            })
            .top(px(self.top))
            .h(px(height))
            .child(surface)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dialog_is_elevated_with_a_strong_border_and_its_primary_button_on_the_accent() {
        use crate::theme::ThemeName;
        assert_eq!(SURFACE, Token::BgElevated);
        assert_eq!(SURFACE_BORDER, Token::BorderStrong);
        assert_eq!(
            button_tokens(ButtonKind::Primary),
            (Token::AccentStrong, 1.0, Token::OnAccent)
        );
        assert_eq!(
            button_tokens(ButtonKind::Secondary),
            (Token::TextPrimary, SECONDARY_FILL, Token::TextPrimary)
        );
        for name in [
            ThemeName::SlateDark,
            ThemeName::WarmLight,
            ThemeName::SepiaDark,
        ] {
            let theme = Theme::new(name);
            assert_ne!(
                theme.color(Token::AccentStrong),
                theme.color(Token::OnAccent)
            );
            assert_ne!(theme.color(SURFACE), theme.color(SURFACE_BORDER));
        }
    }

    #[test]
    fn a_dialog_fades_in_place_over_120_ms_and_at_once_with_reduced_motion() {
        assert_eq!(dialog_opacity(Duration::ZERO, false), 0.0);
        let mid = dialog_opacity(Duration::from_millis(60), false);
        assert!(mid > 0.0 && mid < 1.0);
        assert_eq!(dialog_opacity(FADE_IN, false), 1.0);
        assert_eq!(dialog_opacity(Duration::ZERO, true), 1.0);
    }
}
