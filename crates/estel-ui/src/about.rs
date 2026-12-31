//! The About window: the mark, the name and the version, the licences of
//! what is built into the program, folded at first, and the way to the log
//! folder. It floats as Settings does, over the same dim.

use std::time::{Duration, Instant};

use estel_assets::icons::{self, Weight};
use estel_workspace::overlay::Floating;
use gpui_kit::base::Dialog;
use gpui_kit::{
    AnyElement, Context, FocusHandle, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, TestSupportExt, Window,
    div, px, svg,
};

use crate::MainWindow;
use crate::kit::{menu::overlay_shadow, ring};
use crate::shown_text as shown;
use crate::theme::{ActiveTheme, Token};

/// Sizes as the design draws them.
pub const WIDTH: f32 = 380.0;
const RADIUS: f32 = 8.0;
pub const HEADER: f32 = 40.0;
const HEADER_LEFT: f32 = 16.0;
const HEADER_RIGHT: f32 = 8.0;
const CLOSE: f32 = 28.0;
const CLOSE_RADIUS: f32 = 4.0;
const CLOSE_ICON: f32 = 16.0;
const TEXT: f32 = 13.0;
/// The brand row: its padding (top, right, bottom, left), the room after
/// the mark, the mark, the name and the version.
const BRAND_PADDING: [f32; 4] = [14.0, 16.0, 26.0, 20.0];
const BRAND_GAP: f32 = 18.0;
pub const MARK: f32 = 64.0;
const NAME: f32 = 34.0;
const NAME_LINE: f32 = 38.0;
const VERSION: f32 = 11.5;
const VERSION_LINE: f32 = 18.0;
const VERSION_ABOVE: f32 = 2.0;
/// The rows of Licences and of the log folder.
pub const ROW: f32 = 40.0;
const ROW_X: f32 = 16.0;
const ROW_GAP: f32 = 8.0;
const ROW_ICON: f32 = 12.0;
/// The list of licences: its padding (right, bottom, left), its group
/// names, the names under them, the room after each group, and the link.
const LIST_PADDING: [f32; 3] = [16.0, 6.0, 36.0];
const GROUP: f32 = 12.0;
const GROUP_LINE: f32 = 18.0;
const NAMES_LINE: f32 = 20.0;
const GROUP_BELOW: f32 = 14.0;
const LINK: f32 = 12.0;
const LINK_LINE: f32 = 18.0;
const LINK_BELOW: f32 = 12.0;
/// How long Licences takes to open or close.
pub const FOLD: Duration = Duration::from_millis(160);

/// The licences built into the program: each licence and what it covers,
/// Estel's own first.
pub const LICENCES: [(&str, &str); 4] = [
    (shown::GPL_3_OR_LATER, shown::ESTEL),
    (shown::OFL_1_1, shown::FONT_NAMES),
    (shown::APACHE_2_0, shown::GPUI_NAMES),
    (shown::MIT_LICENSE, shown::PHOSPHOR_NAMES),
];

/// The window's controls, in the order `Tab` goes through them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Close,
    Licences,
    Link,
    LogFolder,
}

impl Stop {
    const ALL: [Stop; 4] = [Stop::Close, Stop::Licences, Stop::Link, Stop::LogFolder];

    fn index(self) -> usize {
        Self::ALL.iter().position(|stop| *stop == self).unwrap_or(0)
    }

    /// The element id of the control.
    pub fn id(self) -> &'static str {
        match self {
            Stop::Close => "about-close",
            Stop::Licences => "about-licences",
            Stop::Link => "about-licence-texts",
            Stop::LogFolder => "about-log-folder",
        }
    }
}

/// The open About window.
pub struct About {
    host: FocusHandle,
    stops: [FocusHandle; 4],
    /// Where the focus was, and whether the ring showed, before it opened.
    give_back: Option<FocusHandle>,
    ring_before: bool,
    /// Licences is open, or opening.
    open: bool,
    /// When the fold last began to move, and how far open it was then.
    moved: Option<(Instant, f32)>,
    reduced: bool,
}

impl About {
    /// How far open Licences is at `now`, from 0 to 1.
    pub fn fold(&self, now: Instant) -> f32 {
        let target = if self.open { 1.0 } else { 0.0 };
        match self.moved {
            Some((since, from)) if !self.reduced => {
                let t = (now.saturating_duration_since(since).as_secs_f32() / FOLD.as_secs_f32())
                    .min(1.0);
                from + (target - from) * crate::prose::motion::ease_out().sample(t)
            }
            _ => target,
        }
    }

    /// Whether Licences is open, or opening.
    pub fn licences_open(&self) -> bool {
        self.open
    }

    /// The control that has the focus.
    fn focused(&self, window: &Window) -> Option<Stop> {
        Stop::ALL
            .into_iter()
            .find(|stop| self.stops[stop.index()].is_focused(window))
    }
}

impl MainWindow {
    /// `About Estel`: opens the window with the focus on its close button;
    /// never over another floating window, the New Project dialog or the
    /// picker.
    pub(crate) fn open_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlays.title.about.is_some()
            || self.overlays.controller.floating().is_some()
            || self.new_project.is_some()
            || self.picker.is_some()
        {
            return;
        }
        self.close_menu(cx);
        self.overlays.controller.open_floating(Floating::About);
        self.overlays
            .toast
            .update(cx, |toast, _| toast.set_raised(true));
        gpui_kit::base::apply_system_reduce_motion(cx);
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let about = About {
            host: cx.focus_handle(),
            stops: [stop(cx), stop(cx), stop(cx), stop(cx)],
            give_back: window.focused(cx),
            ring_before: self.keyboard_ring,
            open: false,
            moved: None,
            reduced: cx.reduce_motion(),
        };
        window.focus(&about.stops[Stop::Close.index()], cx);
        self.overlays.title.about = Some(about);
        cx.notify();
    }

    /// Closes the About window, and gives the focus and the ring back as
    /// they were before it opened.
    pub(crate) fn close_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(about) = self.overlays.title.about.take() else {
            return;
        };
        self.overlays.controller.close_floating();
        self.overlays
            .toast
            .update(cx, |toast, _| toast.set_raised(false));
        self.keyboard_ring = about.ring_before;
        match about.give_back {
            Some(focus) => window.focus(&focus, cx),
            None => self.focus_page(window, cx),
        }
        cx.notify();
    }

    /// The About window, while it is open.
    pub fn about(&self) -> Option<&About> {
        self.overlays.title.about.as_ref()
    }

    /// Opens Licences when it is closed and closes it when it is open. The
    /// focus never stays on the link as it folds away: it goes to the
    /// Licences row.
    fn toggle_licences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(about) = self.overlays.title.about.as_mut() else {
            return;
        };
        let now = cx.background_executor().now();
        let from = about.fold(now);
        about.open = !about.open;
        about.moved = Some((now, from));
        if !about.open && about.focused(window) == Some(Stop::Link) {
            window.focus(&about.stops[Stop::Licences.index()], cx);
        }
        cx.notify();
    }

    /// Does what a press on `stop` does.
    fn press_about(&mut self, stop: Stop, window: &mut Window, cx: &mut Context<Self>) {
        match stop {
            Stop::Close => self.close_about(window, cx),
            Stop::Licences => self.toggle_licences(window, cx),
            Stop::Link => self.open_licence_texts(window, cx),
            Stop::LogFolder => self.open_log_folder(window, cx),
        }
    }

    /// One control of the window: its stop, its ring while the keyboard
    /// brought the focus, and a press that keeps the focus where it is.
    fn about_control(
        &self,
        about: &About,
        stop: Stop,
        radius: f32,
        reach: ring::Reach,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let theme = cx.global::<ActiveTheme>().0;
        let focus = &about.stops[stop.index()];
        let ringed = self.keyboard_ring && focus.is_focused(window);
        div()
            .id(stop.id())
            .relative()
            .track_focus(focus)
            .children(
                ringed.then(|| {
                    ring::found_at(reach, theme.color(Token::AccentPrimary).rgba(), radius)
                }),
            )
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |this, _, window, cx| this.press_about(stop, window, cx)))
    }

    /// A row of the window, full width under a hairline: Licences and Open
    /// Log Folder.
    fn about_row(
        &self,
        about: &About,
        stop: Stop,
        icon: &'static str,
        label: &'static str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        // The row fills the card's width; its ring stands inside its edge,
        // clear of the hairlines and of the card's frame.
        self.about_control(about, stop, 0.0, ring::Reach::Inside, window, cx)
            .role(Role::Button)
            .aria_label(label)
            .w_full()
            .h(px(ROW))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(ROW_GAP))
            .px(px(ROW_X))
            .border_t_1()
            .border_color(colour(Token::BorderSubtle))
            .text_color(colour(Token::TextPrimary))
            .hover(|style| style.bg(colour(Token::BgOverlayHover)))
            .child(
                svg()
                    .path(icons::path(icon, Weight::Regular))
                    .size(px(ROW_ICON))
                    .flex_none()
                    .text_color(colour(Token::TextSecondary)),
            )
            .child(label)
    }

    /// The list under Licences, and its link.
    fn licence_list(&self, about: &About, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let groups = LICENCES.iter().enumerate().map(|(at, (licence, names))| {
            div()
                .id(SharedString::from(format!("about-licence-{at}")))
                .pb(px(GROUP_BELOW))
                .child(
                    div()
                        .text_size(px(GROUP))
                        .line_height(px(GROUP_LINE))
                        .text_color(colour(Token::TextMuted))
                        .child(*licence),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("about-licence-names-{at}")))
                        .line_height(px(NAMES_LINE))
                        .child(*names)
                        .test_support(),
                )
                .test_support()
        });
        let link = self
            .about_control(about, Stop::Link, 2.0, ring::Reach::Outside, window, cx)
            .role(Role::Link)
            .aria_label(shown::OPEN_FULL_LICENCE_TEXTS)
            .mb(px(LINK_BELOW))
            .text_size(px(LINK))
            .line_height(px(LINK_LINE))
            .text_color(colour(Token::TextSecondary))
            .hover(|style| style.text_color(colour(Token::TextPrimary)))
            .underline()
            .cursor_pointer()
            .child(shown::OPEN_FULL_LICENCE_TEXTS)
            .test_support();
        let [right, bottom, left] = LIST_PADDING;
        div()
            .id("about-licence-list")
            .flex()
            .flex_col()
            .items_start()
            .pr(px(right))
            .pb(px(bottom))
            .pl(px(left))
            .children(groups)
            .child(link)
            .test_support()
            .into_any_element()
    }

    /// The About window over its dim, while it is open.
    pub(crate) fn about_surface(
        &mut self,
        top: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let about = self.overlays.title.about.as_ref()?;
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let fold = about.fold(cx.background_executor().now());
        if fold != if about.open { 1.0 } else { 0.0 } {
            window.request_animation_frame();
        }
        let close = self
            .about_control(
                about,
                Stop::Close,
                CLOSE_RADIUS,
                ring::Reach::Outside,
                window,
                cx,
            )
            .role(Role::Button)
            .aria_label(shown::CLOSE)
            .size(px(CLOSE))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(CLOSE_RADIUS))
            // On the card, as About's rows: the plain hover fill is the
            // card's own in the dark themes.
            .hover(|style| style.bg(colour(Token::BgOverlayHover)))
            .active(|style| style.bg(colour(Token::BgActive)))
            .child(
                svg()
                    .path(icons::path("x", Weight::Regular))
                    .size(px(CLOSE_ICON))
                    .text_color(colour(Token::TextSecondary)),
            )
            .test_support();
        let header = div()
            .id("about-header")
            .h(px(HEADER))
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .pl(px(HEADER_LEFT))
            .pr(px(HEADER_RIGHT))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(shown::ABOUT_ESTEL),
            )
            .child(close)
            .test_support();
        let [pad_top, pad_right, pad_bottom, pad_left] = BRAND_PADDING;
        let version = shown::VERSION.replace(shown::VERSION_NUMBER, env!("CARGO_PKG_VERSION"));
        let brand = div()
            .id("about-brand")
            .flex()
            .items_center()
            .gap(px(BRAND_GAP))
            .pt(px(pad_top))
            .pr(px(pad_right))
            .pb(px(pad_bottom))
            .pl(px(pad_left))
            .child(
                div()
                    .id("about-mark")
                    .flex_none()
                    .size(px(MARK))
                    .child(crate::mark::mark(MARK, &theme))
                    .test_support(),
            )
            .child(
                div()
                    .child(
                        div()
                            .id("about-name")
                            .font_family(crate::prose::typography::opening::DISPLAY_FONT)
                            .text_size(px(NAME))
                            .line_height(px(NAME_LINE))
                            .child(shown::WORDMARK)
                            .test_support(),
                    )
                    .child(
                        div()
                            .id("about-version")
                            .mt(px(VERSION_ABOVE))
                            .font_family(crate::launcher::MONO_FONT)
                            .text_size(px(VERSION))
                            .line_height(px(VERSION_LINE))
                            .text_color(colour(Token::TextSecondary))
                            .child(version)
                            .test_support(),
                    ),
            )
            .test_support();
        let caret = if about.open {
            "caret-down"
        } else {
            "caret-right"
        };
        let licences = self
            .about_row(about, Stop::Licences, caret, shown::LICENCES, window, cx)
            .aria_expanded(about.open)
            .test_support();
        let list = gpui_kit::base::Collapsible::new()
            .open(about.open)
            .reveal("about-fold", fold)
            .content(self.licence_list(about, window, cx));
        let log = self
            .about_row(
                about,
                Stop::LogFolder,
                "folder-open",
                shown::OPEN_LOG_FOLDER,
                window,
                cx,
            )
            .test_support();
        let card = div()
            .id("about")
            .role(Role::Dialog)
            .aria_label(shown::ABOUT_ESTEL)
            .w(px(WIDTH))
            .flex()
            .flex_col()
            .rounded(px(RADIUS))
            .bg(colour(Token::BgOverlay))
            .border_1()
            .border_color(colour(Token::BorderOverlay))
            .shadow(overlay_shadow(&theme))
            .overflow_hidden()
            .font_family(crate::UI_FONT)
            .text_size(px(TEXT))
            .text_color(colour(Token::TextPrimary))
            // A press on the window reaches neither the dim nor what lies
            // under it, so the window puts the ring out itself.
            .occlude()
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                if this.keyboard_ring {
                    this.keyboard_ring = false;
                    cx.notify();
                }
            }))
            .child(header)
            .child(brand)
            .child(licences)
            .child(list)
            .child(log)
            .test_support();
        let viewport = window.viewport_size();
        let height = (f32::from(viewport.height) - top).max(0.0);
        let this = cx.entity().downgrade();
        let (pressed, ok) = (this.clone(), this.clone());
        // The dim is the window's cover, as under Settings: a press on it
        // closes About as `Esc` does.
        let backdrop = crate::kit::cover::outside(
            "about-backdrop",
            gpui_kit::size(viewport.width, px(height)),
            move |window, cx| {
                let _ = pressed.update(cx, |main, cx| main.close_about(window, cx));
            },
        )
        .bg(colour(Token::BackdropDim));
        let host = about.host.clone();
        Some(
            Dialog::new(cx)
                .focus_handle(host)
                .accessibility_label(SharedString::from(shown::ABOUT_ESTEL))
                .backdrop(backdrop)
                .on_cancel(move |_, window, cx| {
                    let _ = this.update(cx, |main, cx| main.close_about(window, cx));
                    false
                })
                // Enter presses the control that has the focus; Space does
                // so as a click.
                .on_ok(move |_, window, cx| {
                    let _ = ok.update(cx, |main, cx| {
                        let stop = main.about().and_then(|about| about.focused(window));
                        if let Some(stop) = stop {
                            main.press_about(stop, window, cx);
                        }
                    });
                    false
                })
                .top(px(top))
                .h(px(height))
                .child(card)
                .into_any_element(),
        )
    }
}
