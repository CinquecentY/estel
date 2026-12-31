//! Zen Mode: everything but the prose column of the active page fades away,
//! and the page then grows to the window's height without moving a line. A
//! hint at the bottom says how to leave and fades after a few seconds.
//! Nothing of it is kept when the window closes.

use std::rc::Rc;
use std::time::{Duration, Instant};

use estel_workspace::shell::Rect;
use gpui_kit::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Task, TestSupportExt, Window, div, px,
};

use crate::MainWindow;
use crate::actions::ToggleZenMode;
use crate::commands::{When, command_of};
use crate::keymap::{Platform, Shortcut, shown};
use crate::prose::motion::ease_out;
use crate::shown_text;
use crate::theme::{ActiveTheme, Token};

/// The chrome fades out over 240 ms when Zen Mode starts and back in over
/// 160 ms when it ends.
pub const FADE_OUT: Duration = Duration::from_millis(240);
pub const FADE_IN: Duration = Duration::from_millis(160);
/// The hint stays 3 s, then fades over 600 ms.
pub const HINT_STAYS: Duration = Duration::from_secs(3);
pub const HINT_FADE: Duration = Duration::from_millis(600);
/// The hint: its distance from the window's bottom edge, its text size and
/// the room between its parts.
pub const HINT_BOTTOM: f32 = 28.0;
pub const HINT_TEXT: f32 = 12.0;
pub const HINT_GAP: f32 = 8.0;

/// Zen Mode as one window holds it.
#[derive(Default)]
pub struct ZenState {
    /// When Zen Mode started, while it is on.
    on: Option<Instant>,
    /// When it ended, while the chrome fades back in.
    back: Option<Instant>,
    /// How strong the chrome was drawn when the fade under way began: a
    /// fade that starts while the other one runs goes on from there.
    from: f32,
    reduced: bool,
    /// How many panes the window had when Zen Mode started: when the
    /// active pane closes with its last tab, Zen Mode ends.
    panes: usize,
    /// Draws the window again when the hint starts to fade.
    _hint: Option<Task<()>>,
    /// The count of failed saves the cue last looked at.
    failures: u64,
}

/// Whether Zen, which hides the status bar, shows a failed save's cue:
/// while a save has failed, once as Zen begins and once for each failure
/// that begins while it is on; never for another try of the same one.
fn save_cue(zen: bool, standing: bool, entering: bool, seen: u64, now: u64) -> bool {
    zen && standing && (entering || now != seen)
}

/// How strong the chrome is drawn: `since_on` since Zen Mode started while
/// it is on, `since_back` since it ended while the chrome comes back, each
/// fade going on from `from`, the strength it began at.
pub fn chrome_opacity(
    since_on: Option<Duration>,
    since_back: Option<Duration>,
    from: f32,
    reduced: bool,
) -> f32 {
    let part = |since: Duration, of: Duration| {
        if reduced {
            1.0
        } else {
            ease_out().sample((since.as_secs_f32() / of.as_secs_f32()).min(1.0))
        }
    };
    match (since_on, since_back) {
        (Some(since), _) => from * (1.0 - part(since, FADE_OUT)),
        (None, Some(since)) => from + (1.0 - from) * part(since, FADE_IN),
        (None, None) => 1.0,
    }
}

/// Whether a fade of the chrome is under way, from its first frame to its
/// last: the window asks for every frame between.
pub fn fading(since_on: Option<Duration>, since_back: Option<Duration>, reduced: bool) -> bool {
    !reduced
        && match (since_on, since_back) {
            (Some(since), _) => since < FADE_OUT,
            (None, Some(since)) => since < FADE_IN,
            (None, None) => false,
        }
}

/// Whether the page has grown to the window's height: once the chrome has
/// faded away.
pub fn grown(since_on: Option<Duration>, reduced: bool) -> bool {
    since_on.is_some_and(|since| reduced || since >= FADE_OUT)
}

/// How strong the hint is drawn `since` Zen Mode started.
pub fn hint_opacity(since: Duration, reduced: bool) -> f32 {
    let Some(fading) = since.checked_sub(HINT_STAYS) else {
        return 1.0;
    };
    if reduced {
        return 0.0;
    }
    1.0 - ease_out().sample((fading.as_secs_f32() / HINT_FADE.as_secs_f32()).min(1.0))
}

/// Where the page of the active pane stands in Zen Mode and how much empty
/// room lies above and below its text. Grown, it reaches from the window's
/// top to its bottom, with room above as high as its normal top so that no
/// line moves; with centring, half its height more room lies below the
/// last line, so that the last line can reach the middle.
pub fn room(normal: Rect, window_height: f32, grown: bool, centring: bool) -> (Rect, f32, f32) {
    let (rect, above, below) = if grown {
        (
            Rect::new(normal.x, 0.0, normal.width, window_height),
            normal.y,
            (window_height - normal.bottom()).max(0.0),
        )
    } else {
        (normal, 0.0, 0.0)
    };
    let centring_room = if centring { rect.height / 2.0 } else { 0.0 };
    (rect, above, below + centring_room)
}

impl MainWindow {
    /// Whether Zen Mode is on.
    pub fn zen_on(&self) -> bool {
        self.zen.on.is_some()
    }

    fn since(at: Option<Instant>, cx: &App) -> Option<Duration> {
        at.map(|at| cx.background_executor().now().saturating_duration_since(at))
    }

    /// How strong the chrome is drawn now.
    pub fn chrome_opacity(&self, cx: &App) -> f32 {
        let (on, back) = (Self::since(self.zen.on, cx), Self::since(self.zen.back, cx));
        chrome_opacity(on, back, self.zen.from, self.zen.reduced)
    }

    /// Whether the active page stands apart from the chrome: while Zen
    /// Mode is on and while the chrome comes back.
    pub(crate) fn zen_lifts(&self, pane: usize, cx: &App) -> bool {
        let coming_back = Self::since(self.zen.back, cx).is_some_and(|since| since < FADE_IN);
        (self.zen_on() || coming_back) && pane == self.panes.workspace.active_pane()
    }

    /// The active pane's page grows to the window's height.
    pub(crate) fn zen_grown(&self, cx: &App) -> bool {
        grown(Self::since(self.zen.on, cx), self.zen.reduced)
    }

    /// Typewriter centring acts: Zen Mode is on and the writer chose it.
    pub(crate) fn centring(&self) -> bool {
        self.zen_on() && self.settings.typewriter
    }

    /// Whether a key or command that needs a part Zen Mode hides may act:
    /// read from the command table's mark.
    pub(crate) fn chrome_key_acts(&self, action: &dyn gpui_kit::Action) -> bool {
        !self.zen_on()
            || !command_of(action).is_some_and(|command| matches!(command.when, When::NotZen(_)))
    }

    /// Whether Zen Mode can start: the active pane shows a page to write
    /// in, and nothing floats.
    fn may_enter_zen(&self, cx: &App) -> bool {
        let pane = self.panes.workspace.active_pane();
        !self.something_floats()
            && self.has_page(cx)
            && self.panes.shown(pane).is_some()
            && !self.peek_shows(pane)
    }

    /// `Ctrl+K Z`, `F11`, the Editor menu's row and the command: Zen Mode
    /// on or off, the same way for each.
    pub(crate) fn toggle_zen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.zen_on() {
            if !self.something_floats() {
                self.leave_zen(cx);
            }
        } else if self.may_enter_zen(cx) {
            self.enter_zen(window, cx);
        }
    }

    fn enter_zen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        gpui_kit::base::apply_system_reduce_motion(cx);
        let now = cx.background_executor().now();
        let pane = self.panes.workspace.active_pane();
        if let Some(page) = self.panes.shown(pane).cloned() {
            let focus = page.read(cx).focus_handle().clone();
            if !focus.contains_focused(window, cx) {
                window.focus(&focus, cx);
            }
        }
        let timer = cx.background_executor().timer(HINT_STAYS);
        self.zen = ZenState {
            on: Some(now),
            back: None,
            from: self.chrome_opacity(cx),
            reduced: cx.reduce_motion(),
            panes: self.panes.workspace.panes().len(),
            _hint: Some(cx.spawn(async move |this, cx| {
                timer.await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })),
            failures: 0,
        };
        self.give_pages_settings(cx);
        self.cue_failed_save(true, window, cx);
        cx.notify();
    }

    /// Shows the status bar's words about a failed save as a toast, with
    /// its Retry, when [`save_cue`] says Zen hides them now.
    pub(crate) fn cue_failed_save(
        &mut self,
        entering: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = self.session.read(cx).save_state();
        let standing = !state.failed.is_empty();
        let shows = save_cue(
            self.zen_on(),
            standing,
            entering,
            self.zen.failures,
            state.failures,
        );
        self.zen.failures = state.failures;
        if !shows {
            return;
        }
        let this = cx.entity().downgrade();
        let retry: crate::kit::toast::LinkAction = Rc::new(move |_, cx| {
            let _ = this.update(cx, |main, cx| main.save_in_background(cx));
        });
        let content = crate::kit::toast::ToastContent {
            text: shown_text::COULDNT_SAVE.into(),
            links: vec![crate::kit::toast::ToastLink {
                label: shown_text::RETRY.into(),
                action: retry,
            }],
            offers_undo: false,
        };
        self.overlays
            .toast
            .update(cx, |toast, cx| toast.show(content, window, cx));
    }

    fn leave_zen(&mut self, cx: &mut Context<Self>) {
        let reduced = self.zen.reduced;
        let back = (!reduced).then(|| cx.background_executor().now());
        self.zen = ZenState {
            back,
            from: self.chrome_opacity(cx),
            reduced,
            ..ZenState::default()
        };
        self.give_pages_settings(cx);
        cx.notify();
    }

    /// Zen Mode ends at once, without a fade, with the project it was
    /// started in.
    pub(crate) fn end_zen(&mut self) {
        self.zen = ZenState::default();
    }

    /// Zen Mode ends at once, without a fade: the active pane has no page
    /// to show any more, or closed with its last tab.
    pub(crate) fn end_zen_if_no_page(&mut self, cx: &mut Context<Self>) {
        let pane = self.panes.workspace.active_pane();
        let gone = !self.has_page(cx)
            || self.panes.shown(pane).is_none()
            || self.panes.workspace.panes().len() != self.zen.panes;
        if self.zen_on() && gone {
            self.zen = ZenState::default();
            self.give_pages_settings(cx);
        }
    }

    /// The window's keys for Zen Mode.
    pub(crate) fn with_zen_keys(&self, root: Div, cx: &mut Context<Self>) -> Div {
        root.on_action(cx.listener(|this, _: &ToggleZenMode, window, cx| {
            this.toggle_zen(window, cx);
        }))
    }

    /// Lays out what Zen Mode draws over `chrome`, the window's usual parts
    /// without the active page: the chrome as strong as it is now (nothing
    /// once it has faded), a cover that keeps every press, hover and wheel
    /// from it while Zen Mode is on, the active page where the window put
    /// it, and the hint. Without Zen Mode the chrome is drawn as it is.
    pub(crate) fn zen_layers(
        &mut self,
        root: Div,
        chrome: Vec<AnyElement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let pane = self.panes.workspace.active_pane();
        let lifted = self
            .panes
            .shown(pane)
            .filter(|_| self.zen_lifts(pane, cx))
            .cloned();
        let Some(page) = lifted else {
            return root.children(chrome);
        };
        let (since_on, since_back) = (Self::since(self.zen.on, cx), Self::since(self.zen.back, cx));
        let opacity = self.chrome_opacity(cx);
        let hint = since_on.map(|since| hint_opacity(since, self.zen.reduced));
        let hint_fading = since_on.is_some_and(|since| since >= HINT_STAYS) && hint > Some(0.0);
        let growing = since_on.is_some() && !self.zen_grown(cx);
        if fading(since_on, since_back, self.zen.reduced) || hint_fading || growing {
            window.request_animation_frame();
        }
        let mut root = root;
        if opacity > 0.0 {
            root = root.child(
                div()
                    .id("zen-chrome")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .flex_col()
                    .opacity(opacity)
                    .children(chrome),
            );
        }
        // While Zen Mode is on, a press or a wheel beside the page meets
        // the cover: the faded chrome takes nothing, and the page keeps the
        // focus.
        if self.zen_on() {
            root = root.child(crate::kit::cover::outside(
                "zen-cover",
                window.viewport_size(),
                |_, _| {},
            ));
        }
        let (left, top, width, height) = page.read(cx).area().unwrap_or_default();
        root = root.child(
            div()
                .id("zen-page")
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(width))
                .h(px(height))
                .child(page)
                .test_support(),
        );
        if let Some(hint) = hint.filter(|hint| *hint > 0.0) {
            root = root.child(self.zen_hint(hint, cx));
        }
        root
    }

    /// "Zen Mode · Ctrl K › Z to leave" at the bottom of the window.
    fn zen_hint(&self, opacity: f32, cx: &App) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let keys = shown(Shortcut::ZenMode, Platform::of(cx));
        let spoken = format!(
            "{}, {} {}",
            shown_text::ZEN_MODE,
            keys.spoken,
            shown_text::TO_LEAVE
        );
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(HINT_BOTTOM))
            .flex()
            .justify_center()
            .child(
                div()
                    .id("zen-hint")
                    .role(Role::Label)
                    .aria_label(spoken)
                    .test_support()
                    .flex()
                    .items_center()
                    .gap(px(HINT_GAP))
                    .opacity(opacity)
                    .text_size(px(HINT_TEXT))
                    .text_color(theme.color(Token::TextMuted).rgba())
                    .child(shown_text::ZEN_MODE)
                    .child(shown_text::COUNT_DOT)
                    .child(crate::kit::keycap::keycaps("zen-hint-keys", &keys, &theme))
                    .child(shown_text::TO_LEAVE),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests;
