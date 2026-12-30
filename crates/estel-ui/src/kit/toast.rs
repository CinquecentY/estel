//! The window's one toast: a short line at the bottom right with up to two
//! underlined links. It rises 8 px into place over 160 ms, stays 3.5 s (5 s
//! when it offers Undo) and fades out over 120 ms; with reduced motion it
//! appears and goes at once. A new toast takes the place of the one showing
//! at once. Its clock stops while the pointer is over it or one of its links
//! has the keyboard focus. It never takes the focus by itself; `F6` brings
//! the focus to it, Tab goes between its links, Enter or Space follows one,
//! `Esc` gives the focus back.
//!
//! Its lifecycle is the toolkit's toast manager with one fixed id, so the
//! slot never holds two.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::base::{ToastManager, ToastMotion, ToastOptions, ToastTransitionStatus};
use gpui_kit::{
    Anchor, App, Context, EventEmitter, FocusHandle, InteractiveElement, IntoElement, KeyBinding,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Task,
    TestSupportExt, Window, deferred, div, point, px,
};

use estel_workspace::overlay::Layer;

use super::menu::overlay_shadow;
use crate::prose::motion::ease_out;
use crate::theme::{ActiveTheme, Token};

/// The key context of a toast that has the focus.
pub const CONTEXT: &str = "EstelToast";

pub const HEIGHT: f32 = 32.0;
pub const RADIUS: f32 = 6.0;
pub const PADDING_X: f32 = 12.0;
pub const GAP: f32 = 10.0;
pub const TEXT_SIZE: f32 = 12.0;
pub const BORDER: f32 = 1.0;
/// How far from the window's right edge, and above the status bar.
pub const RIGHT: f32 = 20.0;
pub const ABOVE_STATUS: f32 = 12.0;
/// How far it rises into place.
pub const RISE: f32 = 8.0;
pub const RISE_TIME: Duration = Duration::from_millis(160);
pub const FADE_TIME: Duration = Duration::from_millis(120);
pub const STAY: Duration = Duration::from_millis(3500);
pub const STAY_WITH_UNDO: Duration = Duration::from_millis(5000);
/// At most this many links.
pub const MAX_LINKS: usize = 2;
/// How often the clock is read while a toast is up.
const TICK: Duration = Duration::from_millis(16);
/// The slot's one id.
const SLOT: u8 = 0;

/// What following a link does.
pub type LinkAction = Rc<dyn Fn(&mut Window, &mut App)>;

/// One underlined link.
#[derive(Clone)]
pub struct ToastLink {
    pub label: SharedString,
    pub action: LinkAction,
}

/// What a toast says.
#[derive(Clone)]
pub struct ToastContent {
    pub text: SharedString,
    pub links: Vec<ToastLink>,
    /// It offers Undo, so it stays 5 s.
    pub offers_undo: bool,
}

/// What the slot tells the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastEvent {
    /// `Esc` in the toast: the focus goes back.
    LeaveFocus,
    /// A link was followed: the focus goes back.
    Followed,
}

/// How the toast looks at a moment: opacity and how far below its place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToastPose {
    pub opacity: f32,
    pub dy: f32,
}

/// The pose of a toast in `status`, `since` that status began.
pub fn toast_pose(status: ToastTransitionStatus, since: Duration, reduced: bool) -> ToastPose {
    let rest = ToastPose {
        opacity: 1.0,
        dy: 0.0,
    };
    if reduced {
        return match status {
            ToastTransitionStatus::Ending => ToastPose {
                opacity: 0.0,
                dy: 0.0,
            },
            _ => rest,
        };
    }
    let curve = ease_out();
    match status {
        ToastTransitionStatus::Starting => {
            let t = curve.sample((since.as_secs_f32() / RISE_TIME.as_secs_f32()).min(1.0));
            ToastPose {
                opacity: t,
                dy: (1.0 - t) * RISE,
            }
        }
        ToastTransitionStatus::Present => rest,
        ToastTransitionStatus::Ending => {
            let t = curve.sample((since.as_secs_f32() / FADE_TIME.as_secs_f32()).min(1.0));
            ToastPose {
                opacity: 1.0 - t,
                dy: 0.0,
            }
        }
    }
}

struct Shown {
    content: ToastContent,
    /// Counts the toasts shown, so each one's nodes are its own.
    serial: u64,
}

/// The slot's lifecycle without a window: what shows, its phase and since
/// when.
pub struct ToastState {
    manager: ToastManager<u8, Shown>,
    status: Option<ToastTransitionStatus>,
    since: Instant,
    serial: u64,
    reduced: bool,
}

/// The window's toast slot.
pub struct ToastSlot {
    state: ToastState,
    hovered: bool,
    links: [FocusHandle; MAX_LINKS],
    ticker: Option<Task<()>>,
    /// Where its bottom right corner stands in the window.
    corner: (f32, f32),
    /// Drawn above the floating window that is open.
    raised: bool,
}

/// The paint order of a raised toast: above the toolkit's dialogs, whose
/// first layer starts at a thousand.
const RAISED: usize = 5_000;

impl EventEmitter<ToastEvent> for ToastSlot {}

fn motion(reduced: bool) -> ToastMotion {
    let (duration, exit_duration) = if reduced {
        (Duration::ZERO, Duration::ZERO)
    } else {
        (RISE_TIME, FADE_TIME)
    };
    ToastMotion {
        duration,
        exit_duration,
        ..ToastMotion::default()
    }
}

/// The toast's keys, in its own key context.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("enter", ToastFollow, Some(CONTEXT)),
        KeyBinding::new("space", ToastFollow, Some(CONTEXT)),
        KeyBinding::new("escape", ToastLeave, Some(CONTEXT)),
        KeyBinding::new("tab", ToastNextLink, Some(CONTEXT)),
        KeyBinding::new("shift-tab", ToastNextLink, Some(CONTEXT)),
    ]);
}

gpui_kit::actions!(estel_toast, [ToastFollow, ToastLeave, ToastNextLink]);

impl Default for ToastState {
    fn default() -> Self {
        Self {
            manager: ToastManager::new(motion(false)),
            status: None,
            since: Instant::now(),
            serial: 0,
            reduced: false,
        }
    }
}

impl ToastState {
    /// Shows `content` at `now`, in place of any toast showing.
    pub fn show_at(&mut self, content: ToastContent, reduced: bool, now: Instant) {
        self.reduced = reduced;
        self.manager = ToastManager::new(motion(reduced));
        self.serial += 1;
        let stay = if content.offers_undo {
            STAY_WITH_UNDO
        } else {
            STAY
        };
        self.manager.push(
            SLOT,
            Shown {
                content,
                serial: self.serial,
            },
            ToastOptions {
                timeout: Some(stay),
            },
            now,
        );
        self.status = Some(ToastTransitionStatus::Starting);
        self.since = now;
        // With reduced motion it is present at once.
        self.advance_at(now, false);
    }

    /// Starts the fade of the toast showing, if one is.
    pub fn dismiss_at(&mut self, now: Instant) {
        if self.manager.dismiss(&SLOT, now) {
            self.status = Some(ToastTransitionStatus::Ending);
            self.since = now;
            self.advance_at(now, false);
        }
    }

    /// Moves the toast's clock to `now`; it does not run while `paused`.
    /// True when its phase changed.
    pub fn advance_at(&mut self, now: Instant, paused: bool) -> bool {
        let before = self.status;
        let _ = self.manager.advance(now, paused);
        self.status = self.manager.iter().next().map(|(_, _, status)| status);
        if self.status != before {
            self.since = now;
            return true;
        }
        false
    }

    /// The toast's phase, `None` when the slot is empty.
    pub fn status(&self) -> Option<ToastTransitionStatus> {
        self.status
    }

    /// What the toast showing says.
    pub fn content(&self) -> Option<&ToastContent> {
        self.manager
            .iter()
            .next()
            .map(|(_, shown, _)| &shown.content)
    }

    /// The whole line as it reads, links included.
    pub fn text(&self) -> Option<String> {
        self.content().map(|content| {
            let mut parts = vec![content.text.to_string()];
            parts.extend(content.links.iter().map(|link| link.label.to_string()));
            parts.join(" · ")
        })
    }

    pub fn pose_at(&self, now: Instant) -> Option<ToastPose> {
        self.status.map(|status| {
            toast_pose(
                status,
                now.saturating_duration_since(self.since),
                self.reduced,
            )
        })
    }

    /// Whether a toast is up (rising or shown).
    pub fn is_up(&self) -> bool {
        matches!(
            self.status,
            Some(ToastTransitionStatus::Starting | ToastTransitionStatus::Present)
        )
    }

    fn serial(&self) -> u64 {
        self.manager
            .iter()
            .next()
            .map_or(0, |(_, shown, _)| shown.serial)
    }
}

impl ToastSlot {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            state: ToastState::default(),
            hovered: false,
            links: [cx.focus_handle(), cx.focus_handle()],
            ticker: None,
            corner: (0.0, 0.0),
            raised: false,
        }
    }

    /// The toast draws above a floating window while one is open that a
    /// toast must not hide behind.
    pub fn set_raised(&mut self, raised: bool) {
        self.raised = raised;
    }

    pub fn state(&self) -> &ToastState {
        &self.state
    }

    /// Where the toast's bottom right corner stands when it is at rest.
    pub fn corner(&self) -> (f32, f32) {
        self.corner
    }

    /// Puts the toast's bottom right corner at `x`, `y` of the window.
    pub fn set_corner(&mut self, x: f32, y: f32) {
        self.corner = (x, y);
    }

    /// Shows `content` now and keeps its clock running.
    pub fn show(&mut self, content: ToastContent, window: &mut Window, cx: &mut Context<Self>) {
        gpui_kit::base::apply_system_reduce_motion(cx);
        let reduced = cx.reduce_motion();
        self.state.show_at(content, reduced, Instant::now());
        self.hovered = false;
        self.tick(window, cx);
        cx.notify();
    }

    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.state.dismiss_at(Instant::now());
        cx.notify();
    }

    /// Where the focus goes when `F6` reaches the toast: its first link.
    pub fn first_link(&self) -> Option<FocusHandle> {
        let count = self
            .state
            .content()
            .map_or(0, |content| content.links.len());
        (self.state.is_up() && count > 0).then(|| self.links[0].clone())
    }

    /// Whether one of its links has the focus.
    pub fn has_focus(&self, window: &Window) -> bool {
        self.links.iter().any(|link| link.is_focused(window))
    }

    fn paused(&self, window: &Window) -> bool {
        self.hovered || self.has_focus(window)
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let handle = window.window_handle();
        self.ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let going = handle.update(cx, |_, window, cx| {
                    this.update(cx, |slot, cx| {
                        let paused = slot.paused(window);
                        let changed = slot.state.advance_at(Instant::now(), paused);
                        let moving = matches!(
                            slot.state.status,
                            Some(ToastTransitionStatus::Starting | ToastTransitionStatus::Ending)
                        );
                        if changed || moving {
                            cx.notify();
                        }
                        slot.state.status.is_some()
                    })
                });
                match going {
                    Ok(Ok(true)) => {}
                    _ => break,
                }
            }
        }));
    }

    fn follow(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(link) = self
            .state
            .content()
            .and_then(|content| content.links.get(index))
            .cloned()
        else {
            return;
        };
        if !self.state.is_up() {
            return;
        }
        // The link acts first; the toast goes only once it has.
        (link.action)(window, cx);
        self.dismiss(cx);
        cx.emit(ToastEvent::Followed);
    }

    fn focused_link(&self, window: &Window) -> Option<usize> {
        self.links.iter().position(|link| link.is_focused(window))
    }
}

impl Render for ToastSlot {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(pose) = self.state.pose_at(Instant::now()) else {
            return div().into_any_element();
        };
        let Some(content) = self.state.content().cloned() else {
            return div().into_any_element();
        };
        let serial = self.state.serial();
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let separator = || {
            div()
                .text_color(colour(Token::TextMuted))
                .child("·")
                .into_any_element()
        };
        let mut parts = vec![div().child(content.text.clone()).into_any_element()];
        for (index, link) in content.links.iter().take(MAX_LINKS).enumerate() {
            parts.push(separator());
            let focused = self.links[index].is_focused(window);
            parts.push(
                div()
                    .id(("toast-link", index))
                    .role(Role::Link)
                    .aria_label(link.label.clone())
                    .text_color(colour(Token::AccentPrimary))
                    .hover(|style| style.text_color(colour(Token::AccentHover)))
                    .underline()
                    .cursor_pointer()
                    .relative()
                    .child(link.label.clone())
                    .children(
                        focused.then(|| super::ring::outside(colour(Token::AccentPrimary), 2.0)),
                    )
                    .on_mouse_down(gpui_kit::MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.follow(index, window, cx);
                    }))
                    .test_support()
                    .track_focus(&self.links[index])
                    .into_any_element(),
            );
        }
        let surface = div()
            .id(("toast", serial))
            .role(Role::Alert)
            .aria_label(self.state.text().unwrap_or_default())
            .key_context(CONTEXT)
            .h(px(HEIGHT))
            .px(px(PADDING_X))
            .flex()
            .items_center()
            .gap(px(GAP))
            .whitespace_nowrap()
            .bg(colour(Token::BgOverlay))
            .border(px(BORDER))
            .border_color(colour(Token::BorderOverlay))
            .rounded(px(RADIUS))
            .shadow(overlay_shadow(&theme))
            .font_family(crate::UI_FONT)
            .text_size(px(TEXT_SIZE))
            .text_color(colour(Token::TextPrimary))
            .opacity(pose.opacity)
            .children(parts)
            // A press on the text stays on the toast, off the page under it.
            .occlude()
            .on_mouse_down(gpui_kit::MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_hover(cx.listener(|this, hovered: &bool, _, _| this.hovered = *hovered))
            .on_action(cx.listener(|this, _: &ToastFollow, window, cx| {
                if let Some(index) = this.focused_link(window) {
                    this.follow(index, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToastNextLink, window, cx| {
                let count = this
                    .state
                    .content()
                    .map_or(0, |content| content.links.len());
                if count > 1 {
                    let next = this.focused_link(window).map_or(0, |at| (at + 1) % count);
                    window.focus(&this.links[next], cx);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|_, _: &ToastLeave, _, cx| {
                cx.emit(ToastEvent::LeaveFocus);
            }))
            .test_support();
        deferred(
            gpui_kit::base::Positioner::corner(
                Anchor::BottomRight,
                point(px(self.corner.0), px(self.corner.1 + pose.dy)),
            )
            .child(surface),
        )
        .with_priority(if self.raised {
            RAISED
        } else {
            Layer::Toast.priority()
        })
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content(links: usize, undo: bool) -> ToastContent {
        ToastContent {
            text: "Pasted 12 words".into(),
            links: (0..links)
                .map(|n| ToastLink {
                    label: format!("Link {n}").into(),
                    action: Rc::new(|_, _| {}),
                })
                .collect(),
            offers_undo: undo,
        }
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_toast_rises_8_px_over_160_ms_and_fades_over_120_ms() {
        let start = toast_pose(ToastTransitionStatus::Starting, Duration::ZERO, false);
        assert_eq!(
            start,
            ToastPose {
                opacity: 0.0,
                dy: RISE
            }
        );
        let mid = toast_pose(ToastTransitionStatus::Starting, ms(80), false);
        assert!(mid.opacity > 0.5 && mid.dy > 0.0 && mid.dy < RISE);
        let up = toast_pose(ToastTransitionStatus::Starting, ms(160), false);
        assert_eq!(
            up,
            ToastPose {
                opacity: 1.0,
                dy: 0.0
            }
        );
        let fading = toast_pose(ToastTransitionStatus::Ending, ms(60), false);
        assert!(fading.opacity > 0.0 && fading.opacity < 1.0 && fading.dy == 0.0);
        let gone = toast_pose(ToastTransitionStatus::Ending, ms(120), false);
        assert_eq!(gone.opacity, 0.0);
        // Reduced motion: no motion at all.
        let start = toast_pose(ToastTransitionStatus::Starting, Duration::ZERO, true);
        assert_eq!(
            start,
            ToastPose {
                opacity: 1.0,
                dy: 0.0
            }
        );
    }

    fn lifetime(undo: bool) -> (Duration, Duration) {
        let mut slot = ToastState::default();
        let t0 = Instant::now();
        slot.show_at(content(2, undo), false, t0);
        let mut present = None;
        let mut gone = None;
        for step in 1..=7000u64 {
            let now = t0 + ms(step);
            slot.advance_at(now, false);
            if present.is_none() && slot.status() == Some(ToastTransitionStatus::Present) {
                present = Some(ms(step));
            }
            if slot.status().is_none() {
                gone = Some(ms(step));
                break;
            }
        }
        (present.unwrap(), gone.unwrap())
    }

    #[test]
    fn a_toast_stays_3_5_s_or_5_s_with_undo_between_its_rise_and_its_fade() {
        let (present, gone) = lifetime(false);
        assert_eq!(present, RISE_TIME);
        assert_eq!(gone, RISE_TIME + STAY + FADE_TIME);
        let (present, gone) = lifetime(true);
        assert_eq!(present, RISE_TIME);
        assert_eq!(gone, RISE_TIME + STAY_WITH_UNDO + FADE_TIME);
    }

    #[test]
    fn a_new_toast_takes_the_place_of_the_one_showing_and_a_paused_clock_stops() {
        let mut slot = ToastState::default();
        let t0 = Instant::now();
        slot.show_at(content(1, false), false, t0);
        slot.advance_at(t0 + ms(1000), false);
        let mut second = content(0, false);
        second.text = "Second".into();
        slot.show_at(second, false, t0 + ms(1000));
        assert_eq!(slot.manager.len(), 1);
        assert_eq!(slot.text().as_deref(), Some("Second"));
        assert_eq!(slot.status(), Some(ToastTransitionStatus::Starting));
        // Paused for 10 s while present: still there.
        slot.advance_at(t0 + ms(1200), false);
        slot.advance_at(t0 + ms(11_200), true);
        assert_eq!(slot.status(), Some(ToastTransitionStatus::Present));
        slot.dismiss_at(t0 + ms(11_300));
        assert_eq!(slot.status(), Some(ToastTransitionStatus::Ending));
        slot.advance_at(t0 + ms(11_420), false);
        assert_eq!(slot.status(), None);
    }

    #[test]
    fn with_reduced_motion_a_toast_is_present_at_once_and_gone_at_once() {
        let mut slot = ToastState::default();
        let t0 = Instant::now();
        slot.show_at(content(0, false), true, t0);
        assert_eq!(slot.status(), Some(ToastTransitionStatus::Present));
        slot.dismiss_at(t0 + ms(10));
        assert_eq!(slot.status(), None);
    }
}
