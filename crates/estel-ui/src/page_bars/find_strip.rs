//! The Find strip under a page: the field, the count, the steps, the three
//! toggles, Scene only and the close button. At most one per pane; it stays
//! when the pane shows another tab and searches that page instead. Nothing
//! of it is kept when the window closes.

use estel_assets::icons::{self, Weight};
use estel_core::find::Query;
use estel_workspace::shell::Rect;
use estel_workspace::tabs::TabId;
use gpui_kit::base::Placement;
use gpui_kit::base::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Role, StatefulInteractiveElement, Styled, Subscription,
    TestSupportExt, Window, div, prelude::*, px, svg,
};

use crate::MainWindow;
use crate::kit::ring;
use crate::kit::tooltip::{self, TooltipText};
use crate::prose::find::FindStatus;
use crate::prose::layout::MONO_FONT;
use crate::shown_text as shown;
use crate::tab_strip::numbered;
use crate::theme::{ActiveTheme, Theme, Token};

/// The strip: its height with its hairline, its side padding and the gap
/// between its controls.
pub const FIND_STRIP: f32 = 32.0;
const PADDING: f32 = 16.0;
const GAP: f32 = 6.0;
const LABEL_SIZE: f32 = 12.0;
/// The field and the count inside it.
pub const FIELD_WIDTH: f32 = 380.0;
const FIELD_HEIGHT: f32 = 24.0;
const FIELD_PADDING: f32 = 8.0;
const FIELD_TEXT: f32 = 13.0;
const COUNT_SIZE: f32 = 11.5;
/// The step buttons and the close button, and their icons.
const BUTTON: f32 = 24.0;
const ICON: f32 = 14.0;
const RADIUS: f32 = 4.0;
/// The toggles: their height, least width, padding, the gap between them
/// and the room before the first.
const TOGGLE_HEIGHT: f32 = 22.0;
const TOGGLE_MIN: f32 = 24.0;
const TOGGLE_PADDING: f32 = 5.0;
pub const TOGGLE_GAP: f32 = 2.0;
const TOGGLES_LEFT: f32 = 4.0;
/// Scene only: the room before it, its box and the gap to its words.
const SCENE_LEFT: f32 = 8.0;
const BOX: f32 = 14.0;
const BOX_BORDER: f32 = 1.5;
const BOX_GAP: f32 = 8.0;
/// The toggles stand 2 px apart in their group, closer than a ring outside
/// reaches, so each takes its ring inside its own edge. The other stops stand
/// on their own, at least 6 px apart, and take it outside.
pub const TOGGLE_RING: ring::Reach = ring::Reach::Inside;
pub const STOP_RING: ring::Reach = ring::Reach::Outside;
/// How far a tooltip stands from the strip's outer edge.
const TIP_OFFSET: f32 = tooltip::CLEAR;

/// The four switches of the strip, one set for the window; they start off
/// and are never written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FindToggles {
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub scene_only: bool,
}

/// A stop of the strip after the field, in the order Tab takes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Previous,
    Next,
    MatchCase,
    WholeWord,
    Regex,
    SceneOnly,
    Close,
}

pub const STOPS: [Stop; 7] = [
    Stop::Previous,
    Stop::Next,
    Stop::MatchCase,
    Stop::WholeWord,
    Stop::Regex,
    Stop::SceneOnly,
    Stop::Close,
];

/// The Find strip of one pane.
pub struct FindStrip {
    pub field: Entity<InputState>,
    /// The strip shows; a closed strip keeps its text for the next time.
    pub open: bool,
    /// The tab whose page it searches.
    pub tab: Option<TabId>,
    /// The focus of each stop of [`STOPS`].
    pub stops: [FocusHandle; 7],
    /// Where the strip was drawn last, for its tooltips.
    seen: tooltip::Seen,
    _watch: Subscription,
}

impl FindStrip {
    pub fn focus(&self, stop: Stop) -> &FocusHandle {
        &self.stops[STOPS.iter().position(|s| *s == stop).unwrap_or(0)]
    }
}

/// The count inside the field: `current/total`, `0/0` with no match, and
/// nothing with an empty or broken pattern or while the first search runs.
pub fn count_text(status: FindStatus) -> Option<String> {
    match status {
        FindStatus::Counted { current, total } => Some(format!("{}/{total}", current.unwrap_or(0))),
        FindStatus::Empty | FindStatus::Invalid | FindStatus::Searching => None,
    }
}

/// The least width of the field in a narrow pane.
const FIELD_MIN: f32 = 120.0;

/// How wide the field is in a strip `width` wide, with the label and the
/// words of Scene only as wide as given: as the design draws it, or
/// narrower so that every control still shows.
pub fn field_width(width: f32, label: f32, scene_only: f32) -> f32 {
    let toggles = TOGGLES_LEFT + 3.0 * TOGGLE_MIN + 2.0 * TOGGLE_GAP;
    let scene = SCENE_LEFT + BOX + BOX_GAP + scene_only;
    let rest = 2.0 * PADDING + label + 3.0 * BUTTON + toggles + scene + 6.0 * GAP;
    (width - rest).clamp(FIELD_MIN, FIELD_WIDTH)
}

/// Whether the step buttons have anything to step to.
pub fn can_step(status: FindStatus) -> bool {
    matches!(status, FindStatus::Counted { total, .. } if total > 0)
}

impl MainWindow {
    /// `Ctrl+F`: closes Peek in the active pane, opens its strip under the
    /// page with a one-line selection as its text, or the last text, all of
    /// it selected, and gives the field the focus.
    pub(crate) fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.panes.workspace.active_pane();
        self.close_peek_of(pane, false, window, cx);
        let Some(page) = self.panes.shown(pane).cloned() else {
            return;
        };
        let tab = self.active_tab_of(pane);
        let prefill = page.read(cx).find_prefill(cx);
        if self.panes.find[pane].is_none() {
            self.panes.find[pane] = Some(self.new_find_strip(pane, window, cx));
        }
        let Some(strip) = self.panes.find[pane].as_mut() else {
            return;
        };
        let reopened = !strip.open || strip.tab != tab;
        strip.open = true;
        strip.tab = tab;
        let field = strip.field.clone();
        field.update(cx, |field, cx| {
            if let Some(text) = &prefill {
                field.set_value(text.clone(), window, cx);
            }
            field.focus(window, cx);
            field.select_all(window, cx);
        });
        if reopened || prefill.is_some() {
            self.find_search(pane, true, cx);
        }
        cx.notify();
    }

    fn new_find_strip(
        &mut self,
        pane: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> FindStrip {
        let field = cx.new(|cx| InputState::new(window, cx));
        let watch = cx.subscribe_in(
            &field,
            window,
            move |this: &mut MainWindow, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.find_search(pane, true, cx);
                    this.show_invalid_tip(pane, window, cx);
                }
                // Enter is the field's own key: see `capture_key_down`.
                InputEvent::PressEnter { .. } => {}
                InputEvent::Focus => this.show_invalid_tip(pane, window, cx),
                InputEvent::Blur => tooltip::leave(&this.tooltips, window, cx),
            },
        );
        FindStrip {
            field,
            open: false,
            tab: None,
            stops: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            seen: tooltip::Seen::default(),
            _watch: watch,
        }
    }

    fn active_tab_of(&self, pane: usize) -> Option<TabId> {
        let p = self.panes.workspace.panes().get(pane)?;
        p.active().map(|index| p.tabs()[index].id)
    }

    /// The query of the strip of `pane`, with the window's toggles.
    fn find_query(&self, pane: usize, cx: &App) -> Option<Query> {
        let strip = self.panes.find[pane].as_ref().filter(|strip| strip.open)?;
        let toggles = self.panes.find_toggles;
        Some(Query {
            text: strip.field.read(cx).value().to_string(),
            match_case: toggles.match_case,
            whole_word: toggles.whole_word,
            regex: toggles.regex,
        })
    }

    /// Searches the page of `pane` again for the strip's query; `select`
    /// for a search the writer started from the strip.
    fn find_search(&mut self, pane: usize, select: bool, cx: &mut Context<Self>) {
        let Some(query) = self.find_query(pane, cx) else {
            return;
        };
        let scene_only = self.panes.find_toggles.scene_only;
        if let Some(page) = self.panes.shown(pane).cloned() {
            page.update(cx, |page, cx| {
                page.set_find(Some(&query), scene_only, select, cx)
            });
        }
        cx.notify();
    }

    fn find_step(&mut self, pane: usize, back: bool, cx: &mut Context<Self>) {
        if let Some(page) = self.panes.shown(pane).cloned() {
            page.update(cx, |page, cx| page.find_step(back, cx));
        }
        cx.notify();
    }

    /// Esc in the field, or ×: the strip closes and the focus goes back to
    /// the page, its selection the current match or as before `Ctrl+F`.
    pub(crate) fn close_find(&mut self, pane: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(strip) = self.panes.find[pane].as_mut().filter(|strip| strip.open) else {
            return;
        };
        strip.open = false;
        strip.tab = None;
        tooltip::leave(&self.tooltips, window, cx);
        if let Some(page) = self.panes.shown(pane).cloned() {
            page.update(cx, |page, cx| page.close_find(cx));
            window.focus(&page.read(cx).focus_handle().clone(), cx);
        }
        cx.notify();
    }

    /// `Esc` in the page `page` closed its pane's strip.
    pub(crate) fn close_find_of(
        &mut self,
        page: &Entity<crate::prose::view::ProseView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pane = (0..self.panes.find.len())
            .find(|&pane| self.panes.shown(pane).is_some_and(|shown| shown == page));
        if let Some(pane) = pane {
            self.close_find(pane, window, cx);
        }
    }

    /// Whether the strip of `pane` shows.
    pub fn find_shows(&self, pane: usize) -> bool {
        self.panes
            .find
            .get(pane)
            .is_some_and(|strip| strip.as_ref().is_some_and(|strip| strip.open))
    }

    /// After the tabs changed: a strip follows its pane to the tab it shows
    /// now and searches that page; it closes with the tab it searched.
    pub(crate) fn keep_find_with_tabs(&mut self, cx: &mut Context<Self>) {
        for pane in 0..self.panes.find.len() {
            let active = self.active_tab_of(pane);
            let Some((open, searched)) = self.panes.find[pane]
                .as_ref()
                .map(|strip| (strip.open, strip.tab))
            else {
                continue;
            };
            if active.is_none() {
                self.panes.find[pane] = None;
                continue;
            }
            if !open || searched == active {
                continue;
            }
            let old = searched.and_then(|tab| self.panes.view(tab).cloned());
            let Some(strip) = self.panes.find[pane].as_mut() else {
                continue;
            };
            match old {
                Some(old) => {
                    strip.tab = active;
                    old.update(cx, |page, cx| page.close_find(cx));
                    self.find_search(pane, false, cx);
                }
                // The tab it searched closed.
                None => {
                    strip.open = false;
                    strip.tab = None;
                }
            }
        }
    }

    fn toggle_find(&mut self, pane: usize, stop: Stop, cx: &mut Context<Self>) {
        let toggles = &mut self.panes.find_toggles;
        match stop {
            Stop::MatchCase => toggles.match_case = !toggles.match_case,
            Stop::WholeWord => toggles.whole_word = !toggles.whole_word,
            Stop::Regex => toggles.regex = !toggles.regex,
            Stop::SceneOnly => toggles.scene_only = !toggles.scene_only,
            Stop::Previous | Stop::Next | Stop::Close => return,
        }
        self.find_search(pane, true, cx);
    }

    fn press_stop(&mut self, pane: usize, stop: Stop, window: &mut Window, cx: &mut Context<Self>) {
        match stop {
            Stop::Previous => self.find_step(pane, true, cx),
            Stop::Next => self.find_step(pane, false, cx),
            Stop::Close => self.close_find(pane, window, cx),
            _ => self.toggle_find(pane, stop, cx),
        }
    }

    /// Where the strip of `pane` stands in the window.
    fn find_strip_rect(&self, rect: Rect) -> Rect {
        let top = crate::page_bars::tools::page_top(crate::page_bars::tools::Bars {
            mode: self.settings.toolbar,
            find: false,
            peek: false,
        });
        Rect::new(rect.x, rect.y + top, rect.width, FIND_STRIP)
    }

    /// Where the strip of `pane` was drawn last, or `computed` before its
    /// first frame.
    fn drawn_strip(&self, pane: usize, computed: Rect) -> Rect {
        self.panes.find[pane]
            .as_ref()
            .and_then(|strip| strip.seen.get())
            .map_or(computed, |drawn| {
                Rect::new(
                    drawn.origin.x.into(),
                    drawn.origin.y.into(),
                    drawn.size.width.into(),
                    drawn.size.height.into(),
                )
            })
    }

    /// The tooltip for a pattern that does not compile, while the field has
    /// the focus.
    fn show_invalid_tip(&mut self, pane: usize, window: &mut Window, cx: &mut Context<Self>) {
        let invalid = self
            .panes
            .shown(pane)
            .is_some_and(|page| page.read(cx).find_status() == FindStatus::Invalid);
        let focused = self.panes.find[pane]
            .as_ref()
            .is_some_and(|strip| strip.field.focus_handle(cx).is_focused(window));
        if !(invalid && focused) {
            tooltip::leave(&self.tooltips, window, cx);
            return;
        }
        let rect = self.layout.panes.get(pane).copied().unwrap_or_default();
        let strip = self.drawn_strip(pane, self.find_strip_rect(rect));
        let left = strip.x + PADDING + self.panes.find_label_width + GAP;
        tooltip::show(
            &self.tooltips,
            TooltipText::plain(shown::INVALID_REGEX),
            tooltip::rect(left, strip.y, self.panes.find_field_width, strip.height),
            Placement::Top,
            TIP_OFFSET,
            window,
            cx,
        );
    }

    /// The strip of `pane` when it shows, under the page's bars at `rect`.
    pub(crate) fn find_strip(
        &mut self,
        pane: usize,
        rect: Rect,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let strip = self.panes.find.get(pane)?.as_ref().filter(|s| s.open)?;
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let status = self
            .panes
            .shown(pane)
            .map_or(FindStatus::Empty, |page| page.read(cx).find_status());
        let field_focused = strip.field.focus_handle(cx).is_focused(window);
        let label_width = super::text_width(
            window,
            shown::FIND_LABEL,
            LABEL_SIZE,
            gpui_kit::FontWeight::NORMAL,
            colour(Token::TextSecondary).into(),
        );
        let scene_width = super::text_width(
            window,
            shown::SCENE_ONLY,
            LABEL_SIZE,
            gpui_kit::FontWeight::NORMAL,
            colour(Token::TextPrimary).into(),
        );
        self.panes.find_label_width = label_width;
        self.panes.find_scene_width = scene_width;
        self.panes.find_field_width = field_width(rect.width, label_width, scene_width);
        let strip_rect = self.find_strip_rect(rect);
        let strip = self.panes.find[pane].as_ref()?;
        let field = strip.field.clone();
        let invalid = status == FindStatus::Invalid;
        let border = if invalid {
            Token::DiagError
        } else if field_focused {
            Token::AccentPrimary
        } else {
            Token::BorderStrong
        };
        let text = crate::kit::field::field("find-field-text", &field, &theme, cx);
        let count = count_text(status);
        let field_el = div()
            .id(numbered("find-field", pane))
            .role(Role::Group)
            .aria_label(shown::FIND)
            .aria_value(count.clone().unwrap_or_default())
            .when(invalid, |el| el.aria_description(shown::INVALID_REGEX))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(GAP))
            .w(px(self.panes.find_field_width))
            .h(px(FIELD_HEIGHT))
            .px(px(FIELD_PADDING))
            .border_1()
            .border_color(colour(border))
            .rounded(px(RADIUS))
            .bg(colour(Token::BgApp))
            .text_size(px(FIELD_TEXT))
            .child(text)
            .children(count.map(|count| {
                div()
                    .id(numbered("find-count", pane))
                    .flex_none()
                    .font_family(MONO_FONT)
                    .text_size(px(COUNT_SIZE))
                    .text_color(colour(Token::TextSecondary))
                    .child(count)
                    .test_support()
            }))
            .capture_key_down(cx.listener(
                move |this, event: &gpui_kit::KeyDownEvent, window, cx| {
                    let composing = this.panes.find[pane]
                        .as_ref()
                        .is_some_and(|strip| strip.field.read(cx).is_composing());
                    if composing {
                        return;
                    }
                    match event.keystroke.key.as_str() {
                        "escape" => {
                            cx.stop_propagation();
                            this.close_find(pane, window, cx);
                        }
                        "enter" => {
                            cx.stop_propagation();
                            this.find_step(pane, event.keystroke.modifiers.shift, cx);
                        }
                        _ => {}
                    }
                },
            ))
            .test_support();
        let steps = can_step(status);
        let toggles = self.panes.find_toggles;
        let mut row = div()
            .id(numbered("find-strip", pane))
            .role(Role::Search)
            .aria_label(shown::FIND)
            .relative()
            .child(tooltip::seen_by(&strip.seen))
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .h(px(FIND_STRIP))
            .px(px(PADDING))
            .gap(px(GAP))
            .bg(colour(Token::BgSidebar))
            .border_b_1()
            .border_color(colour(Token::BorderSubtle))
            .child(
                div()
                    .flex_none()
                    .text_size(px(LABEL_SIZE))
                    .text_color(colour(Token::TextSecondary))
                    .child(shown::FIND_LABEL),
            )
            .child(field_el);
        for (stop, icon, name) in [
            (Stop::Previous, "arrow-up", shown::PREVIOUS_MATCH),
            (Stop::Next, "arrow-down", shown::NEXT_MATCH),
        ] {
            row = row.child(self.icon_stop(pane, stop, icon, name, steps, strip_rect, window, cx));
        }
        let mut group = div()
            .flex()
            .flex_none()
            .gap(px(TOGGLE_GAP))
            .ml(px(TOGGLES_LEFT));
        for (stop, word, name, on) in [
            (Stop::MatchCase, "Aa", shown::MATCH_CASE, toggles.match_case),
            (Stop::WholeWord, "W", shown::WHOLE_WORD, toggles.whole_word),
            (Stop::Regex, ".*", shown::REGEX, toggles.regex),
        ] {
            group =
                group.child(self.toggle_stop(pane, stop, word, name, on, strip_rect, window, cx));
        }
        row = row
            .child(group)
            .child(self.scene_only_stop(pane, toggles.scene_only, &theme, window, cx))
            .child(self.icon_stop(
                pane,
                Stop::Close,
                "x",
                shown::CLOSE_FIND,
                true,
                strip_rect,
                window,
                cx,
            ));
        Some(row.test_support().into_any_element())
    }

    /// A stop that runs on a click, on Enter and on Space.
    fn stop_base(
        &self,
        pane: usize,
        stop: Stop,
        name: &'static str,
        enabled: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> (gpui_kit::Stateful<gpui_kit::Div>, bool) {
        let strip = self.panes.find[pane].as_ref();
        let focus = strip.map(|strip| strip.focus(stop).clone());
        let focused = enabled && focus.as_ref().is_some_and(|focus| focus.is_focused(window));
        let id = numbered(&format!("find-{stop:?}").to_lowercase(), pane);
        let mut el = div()
            .id(id)
            .role(Role::Button)
            .aria_label(name)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center();
        if enabled {
            if let Some(focus) = &focus {
                el = el.track_focus(focus);
            }
            el = el
                .on_key_down(cx.listener(
                    move |this, event: &gpui_kit::KeyDownEvent, window, cx| {
                        if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                            cx.stop_propagation();
                            this.press_stop(pane, stop, window, cx);
                        }
                    },
                ))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.press_stop(pane, stop, window, cx);
                }));
        }
        (el, focused)
    }

    /// A tooltip above the strip for a control at `x`, `width` wide.
    fn hover_tip(
        &self,
        name: &'static str,
        x: f32,
        width: f32,
        pane: usize,
        strip: Rect,
    ) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
        let layer = self.tooltips.clone();
        let seen = self.panes.find[pane]
            .as_ref()
            .map(|strip| strip.seen.clone());
        move |hovered, window, cx| {
            if *hovered {
                // Clear of the strip as drawn, not as summed.
                let (y, height) = seen
                    .as_ref()
                    .and_then(|seen| seen.get())
                    .map_or((strip.y, FIND_STRIP), |drawn| {
                        (drawn.origin.y.into(), drawn.size.height.into())
                    });
                tooltip::show(
                    &layer,
                    TooltipText::plain(name),
                    tooltip::rect(x, y, width, height),
                    Placement::Top,
                    TIP_OFFSET,
                    window,
                    cx,
                );
            } else {
                tooltip::leave(&layer, window, cx);
            }
        }
    }

    /// Where stop `stop` stands from the strip's left edge.
    fn stop_left(&self, stop: Stop, strip: Rect) -> f32 {
        let field_end =
            strip.x + PADDING + self.panes.find_label_width + GAP + self.panes.find_field_width;
        let toggles = field_end + GAP + 2.0 * (BUTTON + GAP) + TOGGLES_LEFT;
        match stop {
            Stop::Previous => field_end + GAP,
            Stop::Next => field_end + GAP + BUTTON + GAP,
            Stop::MatchCase => toggles,
            Stop::WholeWord => toggles + TOGGLE_MIN + TOGGLE_GAP,
            Stop::Regex => toggles + 2.0 * (TOGGLE_MIN + TOGGLE_GAP),
            Stop::SceneOnly => toggles + 3.0 * TOGGLE_MIN + 2.0 * TOGGLE_GAP + GAP + SCENE_LEFT,
            Stop::Close => {
                let scene = toggles + 3.0 * TOGGLE_MIN + 2.0 * TOGGLE_GAP + GAP + SCENE_LEFT;
                scene + BOX + BOX_GAP + self.panes.find_scene_width + GAP
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn icon_stop(
        &self,
        pane: usize,
        stop: Stop,
        icon: &'static str,
        name: &'static str,
        enabled: bool,
        strip: Rect,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let (el, focused) = self.stop_base(pane, stop, name, enabled, window, cx);
        let press = self.tooltips.clone();
        let ink = if enabled {
            Token::TextSecondary
        } else {
            Token::TextMuted
        };
        el.size(px(BUTTON))
            .rounded(px(RADIUS))
            .when(enabled, |el| {
                el.hover(|style| style.bg(colour(Token::BgHover)))
                    .active(|style| style.bg(colour(Token::BgActive)))
            })
            .child(
                svg()
                    .path(icons::path(icon, Weight::Regular))
                    .size(px(ICON))
                    .text_color(colour(ink)),
            )
            .children(
                focused.then(|| ring::found_at(STOP_RING, colour(Token::AccentPrimary), RADIUS)),
            )
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                tooltip::dismiss(&press, cx)
            })
            .on_hover(self.hover_tip(name, self.stop_left(stop, strip), BUTTON, pane, strip))
            .test_support()
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn toggle_stop(
        &self,
        pane: usize,
        stop: Stop,
        word: &'static str,
        name: &'static str,
        on: bool,
        strip: Rect,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let (el, focused) = self.stop_base(pane, stop, name, true, window, cx);
        let press = self.tooltips.clone();
        el.aria_value(if on { shown::PRESSED } else { "" })
            .h(px(TOGGLE_HEIGHT))
            .min_w(px(TOGGLE_MIN))
            .px(px(TOGGLE_PADDING))
            .rounded(px(RADIUS))
            .font_family(MONO_FONT)
            .text_size(px(COUNT_SIZE))
            .text_color(colour(if on {
                Token::TextPrimary
            } else {
                Token::TextSecondary
            }))
            .when(on, |el| el.bg(colour(Token::BgActive)))
            .when(!on, |el| {
                el.hover(|style| style.bg(colour(Token::BgHover)))
                    .active(|style| style.bg(colour(Token::BgActive)))
            })
            .child(word)
            .children(
                focused.then(|| ring::found_at(TOGGLE_RING, colour(Token::AccentPrimary), RADIUS)),
            )
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                tooltip::dismiss(&press, cx)
            })
            .on_hover(self.hover_tip(name, self.stop_left(stop, strip), TOGGLE_MIN, pane, strip))
            .test_support()
            .into_any_element()
    }

    fn scene_only_stop(
        &self,
        pane: usize,
        on: bool,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colour = |token| theme.color(token).rgba();
        let (el, focused) =
            self.stop_base(pane, Stop::SceneOnly, shown::SCENE_ONLY, true, window, cx);
        let check = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(BOX))
            .rounded(px(RADIUS))
            .when(on, |el| el.bg(colour(Token::AccentPrimary)))
            .when(!on, |el| {
                el.border(px(BOX_BORDER))
                    .border_color(colour(Token::TextMuted))
            })
            .children(on.then(|| {
                svg()
                    .path(icons::path("check", Weight::Regular))
                    .size(px(BOX - 4.0))
                    .text_color(colour(Token::OnAccent))
            }));
        el.role(Role::CheckBox)
            .aria_value(if on { shown::PRESSED } else { "" })
            .ml(px(SCENE_LEFT))
            .gap(px(BOX_GAP))
            .rounded(px(RADIUS))
            .text_size(px(LABEL_SIZE))
            .text_color(colour(Token::TextPrimary))
            .child(check)
            .child(shown::SCENE_ONLY)
            .children(
                focused.then(|| ring::found_at(STOP_RING, colour(Token::AccentPrimary), RADIUS)),
            )
            .test_support()
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_field_keeps_its_width_until_the_strip_runs_short_and_never_drops_under_its_least() {
        // Padding 32, label 30, three buttons 72, toggles 80, Scene only
        // 82, gaps 36: 332 px besides the field.
        let table = [
            (1200.0, 380.0),
            (712.0, 380.0),
            (711.0, 379.0),
            (600.0, 268.0),
            (452.0, 120.0),
            (300.0, 120.0),
        ];
        for (width, field) in table {
            assert_eq!(field_width(width, 30.0, 52.0), field, "{width}");
        }
    }

    #[test]
    fn the_count_shows_only_for_a_finished_search_and_the_steps_only_with_a_match() {
        let table = [
            (FindStatus::Empty, None, false),
            (FindStatus::Invalid, None, false),
            (FindStatus::Searching, None, false),
            (
                FindStatus::Counted {
                    current: None,
                    total: 0,
                },
                Some("0/0"),
                false,
            ),
            (
                FindStatus::Counted {
                    current: Some(1),
                    total: 3,
                },
                Some("1/3"),
                true,
            ),
            (
                FindStatus::Counted {
                    current: None,
                    total: 2,
                },
                Some("0/2"),
                true,
            ),
        ];
        for (status, count, step) in table {
            assert_eq!(count_text(status).as_deref(), count, "{status:?}");
            assert_eq!(can_step(status), step, "{status:?}");
        }
    }
}
