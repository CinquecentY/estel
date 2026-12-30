//! How the Settings window draws: the header with its scope switch, the
//! sidebar of categories, and the form of the category shown.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use estel_assets::icons::{self, Weight};
use estel_io::settings::{Key, ParagraphKey, SettingsMap, ThemeKey, Value};
use gpui_kit::base::{Dialog, Placement};
use gpui_kit::{
    AnyElement, App, Bounds, Context, Div, Focusable, FontWeight, Hsla, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Pixels, Role, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, anchored, canvas, deferred, div,
    px, svg,
};

use super::{Category, Shown, Stop};
use crate::MainWindow;
use crate::kit::tooltip::{self, TooltipText};
use crate::kit::{field as kit_field, menu::overlay_shadow, ring};
use crate::launcher::MONO_FONT;
use crate::settings_state::{self, Scope};
use crate::shown_text as shown;
use crate::theme::{ActiveTheme, Theme, Token, tinted};

/// Sizes as the design draws them.
pub const WIDTH: f32 = 900.0;
pub const HEIGHT: f32 = 580.0;
pub const RADIUS: f32 = 8.0;
pub const HEADER: f32 = 40.0;
const HEADER_LEFT: f32 = 14.0;
const HEADER_RIGHT: f32 = 8.0;
const HEADER_GAP: f32 = 10.0;
const ICON: f32 = 16.0;
const CLOSE: f32 = 28.0;
const CLOSE_ICON: f32 = 14.0;
const SEGMENT: f32 = 22.0;
const SEGMENT_PADDING_X: f32 = 10.0;
/// The longest story title the switch shows before it ends in an ellipsis.
pub const TITLE_MAX: f32 = 200.0;
const PILL: f32 = 16.0;
pub const SIDEBAR: f32 = 200.0;
const CATEGORY_ROW: f32 = 30.0;
const FORM_TOP: f32 = 18.0;
const FORM_X: f32 = 24.0;
const SECTION_TEXT: f32 = 12.0;
const SECTION_LINE: f32 = 16.0;
const SECTION_ABOVE: f32 = 20.0;
const SECTION_BELOW: f32 = 10.0;
pub const THEME_TILE: f32 = 190.0;
const TILE_GAP: f32 = 10.0;
const CHOSEN_BORDER: f32 = 1.5;
const LABEL_TEXT: f32 = 12.0;
const LABEL_LINE: f32 = 16.0;
const LABEL_BELOW: f32 = 6.0;
const FIELD: f32 = 28.0;
const FIELD_X: f32 = 8.0;
const FIELD_RADIUS: f32 = 4.0;
const FONT_FIELD: f32 = 150.0;
const FONT_LIST: f32 = 220.0;
const FONT_LIST_MAX: f32 = 240.0;
const FONT_ROW: f32 = 28.0;
pub const PARAGRAPH_TILE: f32 = 150.0;
const PREVIEW_TEXT: f32 = 14.0;
/// The dot of a changed field: its size, and how far left of the label it
/// stands in a story's tab or after the label in Global Defaults.
pub const DOT: f32 = 6.0;
pub const DOT_LEFT: f32 = 12.0;
pub const DOT_AFTER: f32 = 6.0;
const SWITCH_WIDTH: f32 = 32.0;
const SWITCH_HEIGHT: f32 = 18.0;
const KNOB: f32 = 14.0;
const AUTOSAVE_FIELD: f32 = 44.0;
const ROW_LINE: f32 = 20.0;
/// How strong a field shows that cannot be changed.
const DISABLED: f32 = 0.45;
/// The bars of a paragraph tile: how wide each line is, whether it opens a
/// paragraph with an indent, and the room after it.
const WEB_LINES: [(f32, bool, f32); 7] = [
    (0.92, false, 3.0),
    (0.96, false, 3.0),
    (0.60, false, 6.0),
    (0.94, false, 3.0),
    (0.90, false, 3.0),
    (0.45, false, 6.0),
    (0.96, false, 3.0),
];
const BOOK_LINES: [(f32, bool, f32); 7] = [
    (0.88, true, 3.0),
    (0.96, false, 3.0),
    (0.98, false, 3.0),
    (0.60, true, 3.0),
    (0.86, false, 3.0),
    (0.97, false, 3.0),
    (0.50, true, 3.0),
];
/// The paint order of the font list: above the window it opens in.
const LIST_PRIORITY: usize = 2_000;

/// The element id of a control of the window.
pub fn stop_id(stop: Stop) -> SharedString {
    match stop {
        Stop::Close => "settings-close".into(),
        Stop::Scope(Scope::Global) => "settings-scope-global".into(),
        Stop::Scope(Scope::Story) => "settings-scope-story".into(),
        Stop::Category(Category::Appearance) => "settings-category-appearance".into(),
        Stop::Category(Category::EditorSafety) => "settings-category-editor".into(),
        Stop::Theme(theme) => format!("settings-theme-{}", theme.slug()).into(),
        Stop::Font => "settings-font".into(),
        Stop::Paragraph(style) => format!("settings-paragraph-{}", style.slug()).into(),
        Stop::Smart => "settings-smart".into(),
        Stop::Dot(key) => format!("settings-dot-{}", key.name()).into(),
    }
}

/// The element id of a key's number field.
pub fn field_id(key: Key) -> &'static str {
    match key {
        Key::FontSize => "settings-field-font_size",
        Key::LineHeight => "settings-field-line_height",
        Key::ColumnWidth => "settings-field-column_width",
        _ => "settings-field-autosave_delay",
    }
}

/// The name a theme's tile shows.
pub fn theme_label(theme: ThemeKey) -> &'static str {
    match theme {
        ThemeKey::SlateDark => shown::SLATE_DARK,
        ThemeKey::WarmLight => shown::WARM_LIGHT,
        ThemeKey::SepiaDark => shown::SEPIA_DARK,
    }
}

pub fn paragraph_label(style: ParagraphKey) -> &'static str {
    match style {
        ParagraphKey::WebSerialBlock => shown::WEB_SERIAL_BLOCK,
        ParagraphKey::BookIndent => shown::BOOK_INDENT,
    }
}

/// The first two paragraphs of the text shown behind a first start.
pub fn preview_paragraphs() -> Vec<String> {
    let mut paragraphs: Vec<String> = Vec::new();
    let mut open = false;
    for line in estel_assets::BACKDROP_DEFAULT.lines() {
        let line = line.trim();
        if line.is_empty() {
            open = false;
        } else if open {
            if let Some(last) = paragraphs.last_mut() {
                last.push(' ');
                last.push_str(line);
            }
        } else {
            paragraphs.push(line.to_owned());
            open = true;
        }
    }
    paragraphs.truncate(2);
    paragraphs
}

/// Where an element was drawn last, for a tooltip to stand next to.
type Seen = Rc<Cell<Option<Bounds<Pixels>>>>;

fn seen_by(seen: &Seen) -> AnyElement {
    let seen = seen.clone();
    canvas(move |bounds, _, _| seen.set(Some(bounds)), |_, _, _, _| {})
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .into_any_element()
}

/// The inks of the window, in the theme that runs.
#[derive(Clone, Copy)]
struct Ink(Theme);

/// A colour of the theme, as the toolkit takes it.
type Colour = Hsla;

impl Ink {
    fn of(&self, token: Token) -> Colour {
        self.0.color(token).rgba().into()
    }
}

impl MainWindow {
    /// The Settings window, while it is open or fading out.
    pub(crate) fn settings_surface(
        &mut self,
        top: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let panel = self.settings.panel.as_ref()?;
        let opacity = panel.opacity(Instant::now());
        if panel.is_closing() && opacity <= 0.0 {
            self.settings.panel = None;
            return None;
        }
        if opacity < 1.0 {
            window.request_animation_frame();
        }
        let closing = panel.is_closing();
        let host = panel.host.clone();
        let ink = Ink(cx.global::<ActiveTheme>().0);
        let shown_now = self.settings_shown(cx);
        let header = self.settings_header(ink, &shown_now, window, cx);
        let sidebar = self.settings_sidebar(ink, window, cx);
        let form = self.settings_form(ink, &shown_now, window, cx);
        let viewport = window.viewport_size();
        let room_w = f32::from(viewport.width) - 32.0;
        let room_h = f32::from(viewport.height) - top - 32.0;
        let surface = div()
            .id("settings")
            .role(Role::Dialog)
            .aria_label(shown::SETTINGS)
            .w(px(WIDTH.min(room_w).max(0.0)))
            .h(px(HEIGHT.min(room_h).max(0.0)))
            .flex()
            .flex_col()
            .rounded(px(RADIUS))
            .bg(ink.of(Token::BgOverlay))
            .border_1()
            .border_color(ink.of(Token::BorderOverlay))
            .shadow(overlay_shadow(&ink.0))
            .overflow_hidden()
            .font_family(crate::UI_FONT)
            .text_size(px(13.0))
            .text_color(ink.of(Token::TextPrimary))
            .opacity(opacity)
            .on_key_down(
                cx.listener(|this, event: &gpui_kit::KeyDownEvent, window, cx| {
                    let key = event.keystroke.key.as_str();
                    let plain = !event.keystroke.modifiers.modified();
                    let in_field = this.settings.panel.as_ref().is_some_and(|panel| {
                        panel
                            .fields
                            .iter()
                            .any(|(_, field)| field.focus_handle(cx).is_focused(window))
                    });
                    if !plain || in_field {
                        return;
                    }
                    // Space presses the control that has the focus as a click
                    // does; Enter goes through the window's confirm.
                    let handled = match key {
                        "down" | "right" => this.arrow_in_settings(true, window, cx),
                        "up" | "left" => this.arrow_in_settings(false, window, cx),
                        _ => false,
                    };
                    if handled {
                        cx.stop_propagation();
                    }
                }),
            )
            .child(header)
            .child(div().flex_1().min_h_0().flex().child(sidebar).child(form))
            .test_support();
        let height = (f32::from(viewport.height) - top).max(0.0);
        let this = cx.entity().downgrade();
        let ok = this.clone();
        let mut dialog = Dialog::new(cx)
            .focus_handle(host)
            .accessibility_label(SharedString::from(shown::SETTINGS))
            .close_on_backdrop_press(false)
            .backdrop(div().size_full().bg(ink.of(Token::BackdropDim)))
            .on_cancel(move |_, window, cx| {
                let _ = this.update(cx, |main, cx| main.close_settings(window, cx));
                false
            })
            .on_ok(move |_, window, cx| {
                let _ = ok.update(cx, |main, cx| {
                    let in_field = main.settings.panel.as_ref().is_some_and(|panel| {
                        panel
                            .fields
                            .iter()
                            .any(|(_, field)| field.focus_handle(cx).is_focused(window))
                    });
                    if !in_field {
                        main.press_settings_stop(window, cx);
                    }
                });
                false
            })
            .top(px(top))
            .h(px(height))
            .child(surface);
        if closing {
            // A window that fades out takes no more presses.
            dialog = dialog.close_on_escape(false);
        }
        Some(dialog.into_any_element())
    }

    /// A control that takes the focus and the pointer: its ring, and Enter
    /// and Space through the window's own keys.
    fn settings_control(
        &self,
        stop: Stop,
        radius: f32,
        ink: Ink,
        window: &Window,
    ) -> gpui_kit::Stateful<Div> {
        let panel = self.settings.panel.as_ref();
        let focus = panel.and_then(|panel| panel.stop(stop)).cloned();
        let focused = focus.as_ref().is_some_and(|focus| focus.is_focused(window));
        let mut control = div().id(stop_id(stop)).relative();
        if let Some(focus) = focus.as_ref() {
            control = control.track_focus(focus);
        }
        control.children(
            (focused && self.keyboard_ring)
                .then(|| ring::outside(ink.0.color(Token::AccentPrimary).rgba(), radius)),
        )
    }

    fn settings_header(
        &self,
        ink: Ink,
        shown_now: &Shown,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scope = self.settings_scope(cx);
        let segment = |label: AnyElement, chosen: bool, stop: Stop, cx: &mut Context<Self>| {
            self.settings_control(stop, 3.0, ink, window)
                .role(Role::Tab)
                .aria_selected(chosen)
                .h(px(SEGMENT))
                .px(px(SEGMENT_PADDING_X))
                .flex()
                .items_center()
                .gap(px(6.0))
                .rounded(px(3.0))
                .text_size(px(12.0))
                .text_color(ink.of(if chosen {
                    Token::TextPrimary
                } else {
                    Token::TextSecondary
                }))
                .when_chosen(chosen, ink.of(Token::BgActive))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Stop::Scope(scope) = stop {
                        this.choose_scope(scope, window, cx);
                    }
                }))
                .child(label)
                .test_support()
                .into_any_element()
        };
        let global = segment(
            div().child(shown::GLOBAL_DEFAULTS).into_any_element(),
            scope == Scope::Global,
            Stop::Scope(Scope::Global),
            cx,
        );
        let mut segments = vec![global];
        let title = self
            .session
            .read(cx)
            .title()
            .map(|title| SharedString::from(title.to_owned()));
        if let (true, Some(title)) = (self.has_project(cx), title) {
            let count = shown_now
                .own
                .as_ref()
                .or(shown_now.elsewhere.as_ref())
                .map_or(0, SettingsMap::shown_count);
            let readable = self.story_settings(cx).overrides().is_some();
            let pill = (readable && count > 0).then(|| {
                div()
                    .id("settings-pill")
                    .role(Role::Status)
                    .aria_label(shown::changes(count))
                    .min_w(px(PILL))
                    .h(px(PILL))
                    .px(px(4.0))
                    .rounded(px(PILL / 2.0))
                    .bg(ink.of(Token::AccentSubtle))
                    .text_color(ink.of(Token::AccentPrimary))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(px(PILL))
                    .flex()
                    .justify_center()
                    .child(count.to_string())
                    .test_support()
            });
            let seen: Seen = Rc::default();
            let layer = self.tooltips.clone();
            let leave = self.tooltips.clone();
            let full = title.clone();
            let name = div()
                .id("settings-story-title")
                .relative()
                .max_w(px(TITLE_MAX))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(seen_by(&seen))
                .child(title.clone())
                .on_hover(move |hovered, window, cx| match (*hovered, seen.get()) {
                    (true, Some(bounds)) => tooltip::show(
                        &layer,
                        TooltipText::plain(full.clone()),
                        bounds,
                        Placement::Bottom,
                        8.0,
                        window,
                        cx,
                    ),
                    _ => tooltip::leave(&leave, window, cx),
                })
                .test_support();
            let label = div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(name)
                .children(pill)
                .into_any_element();
            segments.push(segment(
                label,
                scope == Scope::Story,
                Stop::Scope(Scope::Story),
                cx,
            ));
        }
        let switch = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("settings-scope")
                    .role(Role::TabList)
                    .flex()
                    .p(px(2.0))
                    .gap(px(2.0))
                    .rounded(px(4.0))
                    .border_1()
                    .border_color(ink.of(Token::BorderSubtle))
                    .bg(ink.of(Token::BgApp))
                    .children(segments)
                    .test_support(),
            );
        let close = self
            .settings_control(Stop::Close, 4.0, ink, window)
            .role(Role::Button)
            .aria_label(shown::CLOSE)
            .w(px(CLOSE))
            .h(px(CLOSE))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.0))
            .hover(|style| style.bg(ink.of(Token::BgHover)))
            .child(
                svg()
                    .path(icons::path("x", Weight::Regular))
                    .size(px(CLOSE_ICON))
                    .text_color(ink.of(Token::TextSecondary)),
            )
            .on_click(cx.listener(|this, _, window, cx| this.close_settings(window, cx)))
            .test_support();
        div()
            .relative()
            .h(px(HEADER))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(HEADER_GAP))
            .pl(px(HEADER_LEFT))
            .pr(px(HEADER_RIGHT))
            .border_b_1()
            .border_color(ink.of(Token::BorderSubtle))
            .child(
                svg()
                    .path(icons::path("gear-six", Weight::Regular))
                    .flex_none()
                    .size(px(ICON))
                    .text_color(ink.of(Token::TextSecondary)),
            )
            .child(
                div()
                    .id("settings-title")
                    .role(Role::Heading)
                    .aria_label(shown::SETTINGS)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(shown::SETTINGS)
                    .test_support(),
            )
            .child(switch)
            .child(div().flex_1())
            .child(close)
            .into_any_element()
    }

    fn settings_sidebar(&self, ink: Ink, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let current = self.settings.category;
        let rows: Vec<AnyElement> = Category::ALL
            .into_iter()
            .map(|category| {
                let chosen = category == current;
                let (icon, label) = match category {
                    Category::Appearance => ("palette", shown::APPEARANCE),
                    Category::EditorSafety => ("pencil-simple", shown::EDITOR_SAFETY),
                };
                self.settings_control(Stop::Category(category), 4.0, ink, window)
                    .role(Role::Tab)
                    .aria_label(label)
                    .aria_selected(chosen)
                    .h(px(CATEGORY_ROW))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(6.0))
                    .rounded(px(4.0))
                    .whitespace_nowrap()
                    .text_color(ink.of(Token::TextPrimary))
                    .when_chosen(chosen, ink.of(Token::BgActive))
                    .when_some_weight(chosen)
                    .hover(move |style| {
                        if chosen {
                            style
                        } else {
                            style.bg(ink.of(Token::BgHover))
                        }
                    })
                    .child(
                        svg()
                            .path(icons::path(icon, Weight::Regular))
                            .flex_none()
                            .size(px(ICON))
                            .text_color(ink.of(if chosen {
                                Token::TextPrimary
                            } else {
                                Token::TextSecondary
                            })),
                    )
                    .child(label)
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .on_click(cx.listener(move |this, _, _, cx| this.choose_category(category, cx)))
                    .test_support()
                    .into_any_element()
            })
            .collect();
        div()
            .id("settings-categories")
            .role(Role::TabList)
            .w(px(SIDEBAR))
            .flex_none()
            .py(px(12.0))
            .px(px(8.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .border_r_1()
            .border_color(ink.of(Token::BorderSubtle))
            .bg(ink.of(Token::BgSidebar))
            .children(rows)
            .test_support()
            .into_any_element()
    }

    fn settings_form(
        &mut self,
        ink: Ink,
        shown_now: &Shown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let category = self.settings.category;
        let title = match category {
            Category::Appearance => shown::APPEARANCE,
            Category::EditorSafety => shown::EDITOR_SAFETY,
        };
        let damaged = (self.settings_scope(cx) == Scope::Story && !shown_now.editable).then(|| {
            div()
                .id("settings-damaged")
                .role(Role::Note)
                .aria_label(shown::STORY_SETTINGS_UNREADABLE_NOTE)
                .mt(px(12.0))
                .p(px(10.0))
                .rounded(px(4.0))
                .border_1()
                .border_color(ink.of(Token::BorderSubtle))
                .bg(ink.of(Token::BgCanvas))
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(ink.of(Token::TextSecondary))
                .child(shown::STORY_SETTINGS_UNREADABLE_NOTE)
                .test_support()
        });
        let body = match category {
            Category::Appearance => self.appearance(ink, shown_now, window, cx),
            Category::EditorSafety => self.editor_safety(ink, shown_now, window, cx),
        };
        let scroll = self
            .settings
            .panel
            .as_ref()
            .map(|panel| panel.form_scroll.clone())
            .unwrap_or_default();
        div()
            .id("settings-form")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .pt(px(FORM_TOP))
            .px(px(FORM_X))
            .pb(px(FORM_X))
            .child(
                div()
                    .id("settings-heading")
                    .role(Role::Heading)
                    .aria_label(title)
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title)
                    .test_support(),
            )
            .child(
                div()
                    .mt(px(12.0))
                    .border_b_1()
                    .border_color(ink.of(Token::BorderSubtle)),
            )
            .children(damaged)
            .child(body)
            .test_support()
            .into_any_element()
    }

    /// The small caps title of a part of the form, with the dot of `key`.
    fn section(
        &self,
        text: &'static str,
        key: Option<Key>,
        ink: Ink,
        shown_now: &Shown,
        window: &Window,
    ) -> Div {
        div()
            .mt(px(SECTION_ABOVE))
            .mb(px(SECTION_BELOW))
            .flex()
            .child(
                self.with_dot(
                    div()
                        .text_size(px(SECTION_TEXT))
                        .line_height(px(SECTION_LINE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ink.of(Token::TextMuted))
                        .child(text.to_uppercase()),
                    key,
                    SECTION_LINE,
                    ink,
                    shown_now,
                    window,
                ),
            )
    }

    /// `label` with the dot of `key` when the story changes it: in the
    /// story's tab in the gutter left of it, in Global Defaults after it.
    fn with_dot(
        &self,
        label: Div,
        key: Option<Key>,
        line: f32,
        ink: Ink,
        shown_now: &Shown,
        window: &Window,
    ) -> AnyElement {
        let Some(key) = key else {
            return label.into_any_element();
        };
        let accent = ink.of(Token::AccentPrimary);
        let dot = || {
            div()
                .w(px(DOT))
                .h(px(DOT))
                .rounded(px(DOT / 2.0))
                .bg(accent)
        };
        if shown_now.own.as_ref().is_some_and(|own| own.holds(key)) {
            let label = label.relative();
            return match self.story_dot(key, line, ink, dot(), window) {
                Some(gutter) => label.child(gutter).into_any_element(),
                None => label.into_any_element(),
            };
        }
        if shown_now
            .elsewhere
            .as_ref()
            .is_some_and(|map| map.holds(key))
        {
            let text = shown::overridden_in(&shown_now.title);
            let seen: Seen = Rc::default();
            let layer = self.tooltips.clone();
            let leave = self.tooltips.clone();
            let tip = text.clone();
            let marker = div()
                .id(SharedString::from(format!(
                    "settings-overridden-{}",
                    key.name()
                )))
                .role(Role::Image)
                .aria_label(text)
                .relative()
                .ml(px(DOT_AFTER))
                .child(dot())
                .child(seen_by(&seen))
                .on_hover(move |hovered, window, cx| match (*hovered, seen.get()) {
                    (true, Some(bounds)) => tooltip::show(
                        &layer,
                        TooltipText::plain(tip.clone()),
                        bounds,
                        Placement::Top,
                        6.0,
                        window,
                        cx,
                    ),
                    _ => tooltip::leave(&leave, window, cx),
                })
                .test_support();
            return label.flex().items_center().child(marker).into_any_element();
        }
        label.into_any_element()
    }

    /// The dot in the gutter of a field the story changes: a button that
    /// resets it, with its card while the pointer is on it.
    fn story_dot(
        &self,
        key: Key,
        line: f32,
        ink: Ink,
        dot: Div,
        window: &Window,
    ) -> Option<AnyElement> {
        let panel = self.settings.panel.as_ref()?;
        let stop = Stop::Dot(key);
        let focus = panel.stop(stop)?.clone();
        let hovered = panel.hover_dot == Some(key);
        let focused = focus.is_focused(window);
        let this = panel.me.clone();
        let reset = this.clone();
        let hover = this.clone();
        let button = div()
            .id(stop_id(stop))
            .role(Role::Button)
            .aria_label(shown::CHANGED_FOR_STORY_RESET)
            .relative()
            .w(px(DOT + 4.0))
            .h(px(DOT + 4.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .track_focus(&focus)
            .child(dot)
            .children(
                (focused && self.keyboard_ring)
                    .then(|| ring::outside(ink.0.color(Token::AccentPrimary).rgba(), DOT)),
            )
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(move |_, window, cx| {
                let _ = reset.update(cx, |main, cx| main.reset_from_form(key, window, cx));
            })
            .test_support();
        let card = hovered.then(|| {
            let link = this.clone();
            div()
                .id(SharedString::from(format!("settings-card-{}", key.name())))
                .role(Role::Tooltip)
                .aria_label(shown::CHANGED_FOR_STORY_RESET)
                .mb(px(4.0))
                .py(px(6.0))
                .px(px(10.0))
                .rounded(px(8.0))
                .bg(ink.of(Token::BgOverlay))
                .border_1()
                .border_color(ink.of(Token::BorderOverlay))
                .shadow(overlay_shadow(&ink.0))
                .text_size(px(12.0))
                .whitespace_nowrap()
                .flex()
                .child(
                    div()
                        .text_color(ink.of(Token::TextPrimary))
                        .child(format!("{} · ", shown::CHANGED_FOR_STORY)),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("settings-reset-{}", key.name())))
                        .role(Role::Link)
                        .aria_label(shown::RESET)
                        .text_color(ink.of(Token::AccentPrimary))
                        .cursor_pointer()
                        .hover(|style| style.underline())
                        .child(shown::RESET)
                        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                        .on_click(move |_, window, cx| {
                            let _ =
                                link.update(cx, |main, cx| main.reset_from_form(key, window, cx));
                        })
                        .test_support(),
                )
                .test_support()
        });
        // The button and its card stand in one box, so the pointer can go
        // from the dot to Reset without the card going.
        let half = (DOT + 4.0) / 2.0;
        let gutter = div()
            .id(SharedString::from(format!(
                "settings-gutter-{}",
                key.name()
            )))
            .absolute()
            .left(px(-DOT_LEFT - half + DOT / 2.0))
            .bottom(px(line / 2.0 - half))
            .flex()
            .flex_col()
            .items_start()
            .children(card)
            .child(button)
            .on_hover(move |entered, _, cx| {
                let entered = *entered;
                let _ = hover.update(cx, |main, cx| {
                    if let Some(panel) = main.settings.panel.as_mut() {
                        let now = entered.then_some(key);
                        if panel.hover_dot != now && (entered || panel.hover_dot == Some(key)) {
                            panel.hover_dot = now;
                            cx.notify();
                        }
                    }
                });
            });
        Some(gutter.into_any_element())
    }

    fn appearance(
        &mut self,
        ink: Ink,
        shown_now: &Shown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let values = &shown_now.values;
        let editable = shown_now.editable;
        let tiles: Vec<AnyElement> = ThemeKey::ALL
            .into_iter()
            .map(|theme| self.theme_tile(theme, values.theme == theme, editable, ink, window, cx))
            .collect();
        let themes = div()
            .id("settings-themes")
            .role(Role::RadioGroup)
            .aria_label(shown::THEME)
            .flex()
            .gap(px(TILE_GAP))
            .children(tiles)
            .test_support();
        let font = self.font_field(ink, shown_now, window, cx);
        let number = |this: &mut Self,
                      key: Key,
                      width: f32,
                      unit: Option<&'static str>,
                      window: &mut Window,
                      cx: &mut Context<Self>| {
            let label = match key {
                Key::FontSize => shown::FONT_SIZE,
                Key::LineHeight => shown::LINE_HEIGHT,
                _ => shown::COLUMN_WIDTH,
            };
            let field = this.number_field(key, width, unit, editable, ink, window, cx);
            this.labelled(label, Some(key), field, ink, shown_now, window)
        };
        let size = number(self, Key::FontSize, 76.0, Some(shown::UNIT_PX), window, cx);
        let line = number(self, Key::LineHeight, 66.0, None, window, cx);
        let column = number(
            self,
            Key::ColumnWidth,
            76.0,
            Some(shown::UNIT_CH),
            window,
            cx,
        );
        let paragraph_tiles: Vec<AnyElement> = ParagraphKey::ALL
            .into_iter()
            .map(|style| {
                self.paragraph_tile(
                    style,
                    values.paragraph_style == style,
                    editable,
                    ink,
                    window,
                    cx,
                )
            })
            .collect();
        let paragraphs = div()
            .id("settings-paragraphs")
            .role(Role::RadioGroup)
            .aria_label(shown::PARAGRAPH_STYLE)
            .flex()
            .gap(px(TILE_GAP))
            .children(paragraph_tiles)
            .test_support()
            .into_any_element();
        let paragraph = self.labelled(
            shown::PARAGRAPH_STYLE_LABEL,
            Some(Key::ParagraphStyle),
            paragraphs,
            ink,
            shown_now,
            window,
        );
        let row = div()
            .flex()
            .flex_wrap()
            .gap(px(12.0))
            .items_end()
            .child(font)
            .child(size)
            .child(line)
            .child(column)
            .child(paragraph);
        div()
            .child(self.section(shown::THEME, Some(Key::Theme), ink, shown_now, window))
            .child(themes)
            .child(self.section(shown::PROSE_TYPOGRAPHY, None, ink, shown_now, window))
            .child(row)
            .child(self.preview(ink, shown_now, cx))
            .into_any_element()
    }

    /// A field's label above it, with its dot.
    fn labelled(
        &self,
        label: &'static str,
        key: Option<Key>,
        control: AnyElement,
        ink: Ink,
        shown_now: &Shown,
        window: &Window,
    ) -> AnyElement {
        let name = key.map_or("", Key::name);
        let text = div()
            .text_size(px(LABEL_TEXT))
            .line_height(px(LABEL_LINE))
            .text_color(ink.of(Token::TextSecondary))
            .child(
                div()
                    .id(SharedString::from(format!("settings-label-{name}")))
                    .child(label)
                    .test_support(),
            );
        div()
            .flex()
            .flex_col()
            .gap(px(LABEL_BELOW))
            .child(
                div()
                    .flex()
                    .child(self.with_dot(text, key, LABEL_LINE, ink, shown_now, window)),
            )
            .child(control)
            .into_any_element()
    }

    fn theme_tile(
        &self,
        theme: ThemeKey,
        chosen: bool,
        editable: bool,
        ink: Ink,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let own = Theme::new(settings_state::theme_name(theme));
        let own_ink = |token: Token| Hsla::from(own.color(token).rgba());
        let bar = |width: f32, height: f32, colour: Hsla| {
            div()
                .w(gpui_kit::relative(width))
                .h(px(height))
                .rounded(px(2.0))
                .bg(colour)
        };
        let check = chosen.then(|| {
            div()
                .w(px(16.0))
                .h(px(16.0))
                .rounded(px(8.0))
                .bg(ink.of(Token::AccentStrong))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(icons::path("check", Weight::Regular))
                        .size(px(10.0))
                        .text_color(ink.of(Token::OnAccent)),
                )
        });
        let mut tile = self
            .settings_control(Stop::Theme(theme), 6.0, ink, window)
            .role(Role::RadioButton)
            .aria_label(theme_label(theme))
            .aria_toggled(chosen.into())
            .w(px(THEME_TILE))
            .pt(px(8.0))
            .px(px(10.0))
            .pb(px(10.0))
            .rounded(px(6.0))
            .bg(ink.of(Token::BgApp))
            .child(
                div()
                    .h(px(18.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(13.0))
                    .child(theme_label(theme))
                    .children(check),
            )
            .child(
                div()
                    .mt(px(8.0))
                    .h(px(60.0))
                    .rounded(px(4.0))
                    .bg(own_ink(Token::BgApp))
                    .p(px(6.0))
                    .child(
                        div()
                            .size_full()
                            .rounded(px(3.0))
                            .bg(own_ink(Token::BgCanvas))
                            .p(px(10.0))
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(bar(0.36, 4.0, own_ink(Token::AccentPrimary)))
                            .child(bar(0.86, 3.0, own_ink(Token::BorderStrong)))
                            .child(bar(0.72, 3.0, own_ink(Token::BorderStrong))),
                    ),
            );
        tile = chosen_border(tile, chosen, ink);
        if editable {
            tile = tile
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_from_form(Key::Theme, Value::Theme(theme), window, cx);
                }));
        } else {
            tile = tile.opacity(DISABLED);
        }
        tile.test_support().into_any_element()
    }

    fn paragraph_tile(
        &self,
        style: ParagraphKey,
        chosen: bool,
        editable: bool,
        ink: Ink,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let lines = match style {
            ParagraphKey::WebSerialBlock => WEB_LINES,
            ParagraphKey::BookIndent => BOOK_LINES,
        };
        let bar_ink = tinted(ink.of(Token::TextMuted), 0.45);
        let bars = lines.map(|(width, indent, below)| {
            div()
                .h(px(3.0))
                .w(gpui_kit::relative(width))
                .ml(gpui_kit::relative(if indent { 0.10 } else { 0.0 }))
                .mb(px(below))
                .rounded(px(2.0))
                .bg(bar_ink)
        });
        let check = chosen.then(|| {
            div().absolute().right(px(6.0)).top(px(6.0)).child(
                svg()
                    .path(icons::path("check-circle", Weight::Regular))
                    .size(px(14.0))
                    .text_color(ink.of(Token::AccentPrimary)),
            )
        });
        let mut tile = self
            .settings_control(Stop::Paragraph(style), 6.0, ink, window)
            .role(Role::RadioButton)
            .aria_label(paragraph_label(style))
            .aria_toggled(chosen.into())
            .w(px(PARAGRAPH_TILE))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .p(px(7.0))
            .rounded(px(6.0))
            .bg(ink.of(Token::BgCanvas))
            .children(check)
            .child(
                div()
                    .h(px(58.0))
                    .py(px(9.0))
                    .px(px(12.0))
                    .rounded(px(3.0))
                    .bg(ink.of(Token::BgApp))
                    .children(bars),
            )
            .child(div().text_size(px(12.0)).child(paragraph_label(style)));
        tile = chosen_border(tile, chosen, ink);
        if editable {
            tile = tile
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_from_form(Key::ParagraphStyle, Value::Paragraph(style), window, cx);
                }));
        } else {
            tile = tile.opacity(DISABLED);
        }
        tile.test_support().into_any_element()
    }

    /// A field for the number of `key`, with its unit after the number.
    #[allow(clippy::too_many_arguments)]
    fn number_field(
        &self,
        key: Key,
        width: f32,
        unit: Option<&'static str>,
        editable: bool,
        ink: Ink,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(state) = self
            .settings
            .panel
            .as_ref()
            .and_then(|panel| panel.field(key).cloned())
        else {
            return div().into_any_element();
        };
        let focused = state.focus_handle(cx).is_focused(window);
        let mono = key == Key::AutosaveDelay;
        let text = kit_field::field(field_id(key), &state, &ink.0, cx);
        let mut field = div()
            .id(SharedString::from(format!(
                "settings-number-{}",
                key.name()
            )))
            .role(Role::Group)
            .w(px(width))
            .h(px(if mono { 26.0 } else { FIELD }))
            .px(px(FIELD_X))
            .flex()
            .items_center()
            .gap(px(4.0))
            .rounded(px(FIELD_RADIUS))
            .bg(ink.of(Token::BgApp))
            .border_1()
            .border_color(ink.of(if focused {
                Token::AccentPrimary
            } else {
                Token::BorderStrong
            }))
            .child(text)
            .children(unit.filter(|_| !mono).map(|unit| {
                div()
                    .flex_none()
                    .text_size(px(12.0))
                    .text_color(ink.of(Token::TextMuted))
                    .child(unit)
            }));
        if mono {
            field = field.font_family(MONO_FONT).text_size(px(11.5));
        }
        if !editable {
            field = field.opacity(DISABLED);
        }
        field.test_support().into_any_element()
    }

    fn font_field(
        &mut self,
        ink: Ink,
        shown_now: &Shown,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let editable = shown_now.editable;
        let chosen = shown_now.values.prose_font.trim().to_owned();
        let open = self
            .settings
            .panel
            .as_ref()
            .is_some_and(|panel| panel.font_list.is_some());
        let mut button = self
            .settings_control(Stop::Font, FIELD_RADIUS, ink, window)
            .role(Role::ComboBox)
            .aria_label(shown::PROSE_FONT)
            .aria_value(SharedString::from(chosen.clone()))
            .aria_expanded(open)
            .w(px(FONT_FIELD))
            .h(px(FIELD))
            .px(px(FIELD_X))
            .flex()
            .items_center()
            .rounded(px(FIELD_RADIUS))
            .bg(ink.of(Token::BgApp))
            .border_1()
            .border_color(ink.of(Token::BorderStrong))
            .child(
                div()
                    .min_w_0()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(chosen.clone()),
            )
            .child(
                div().ml_auto().flex_none().child(
                    svg()
                        .path(icons::path("caret-down", Weight::Regular))
                        .size(px(10.0))
                        .text_color(ink.of(Token::TextSecondary)),
                ),
            );
        if editable {
            button = button
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .on_click(cx.listener(|this, _, window, cx| {
                    if let Some(focus) = this
                        .settings
                        .panel
                        .as_ref()
                        .and_then(|panel| panel.stop(Stop::Font).cloned())
                    {
                        window.focus(&focus, cx);
                    }
                    this.toggle_font_list(cx);
                }));
        } else {
            button = button.opacity(DISABLED);
        }
        let list = open.then(|| self.font_list(ink, &chosen, cx));
        let control = div()
            .child(button.test_support())
            .children(list)
            .into_any_element();
        self.labelled(
            shown::PROSE_FONT,
            Some(Key::ProseFont),
            control,
            ink,
            shown_now,
            window,
        )
    }

    /// The list of fonts under the field: drawn inside the window, above
    /// the form.
    fn font_list(&mut self, ink: Ink, chosen: &str, cx: &mut Context<Self>) -> AnyElement {
        let fonts = self.settings.fonts(cx);
        let Some(list) = self
            .settings
            .panel
            .as_ref()
            .and_then(|panel| panel.font_list.as_ref())
        else {
            return div().into_any_element();
        };
        let highlighted = list.highlighted;
        let scroll = list.scroll.clone();
        let rows: Vec<AnyElement> = fonts
            .iter()
            .enumerate()
            .map(|(index, font)| {
                let is_chosen = font.as_ref() == chosen;
                div()
                    .id(("settings-font-row", index))
                    .role(Role::ListBoxOption)
                    .aria_label(font.clone())
                    .aria_selected(is_chosen)
                    .h(px(FONT_ROW))
                    .flex_none()
                    .px(px(FIELD_X))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .rounded(px(4.0))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .when_chosen(index == highlighted, ink.of(Token::BgHover))
                    .hover(|style| style.bg(ink.of(Token::BgHover)))
                    .cursor_pointer()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(font.clone()),
                    )
                    .children(is_chosen.then(|| {
                        svg()
                            .path(icons::path("check", Weight::Regular))
                            .flex_none()
                            .size(px(12.0))
                            .text_color(ink.of(Token::AccentPrimary))
                    }))
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.choose_font(index, window, cx);
                    }))
                    .test_support()
                    .into_any_element()
            })
            .collect();
        let surface = div()
            .id("settings-font-list")
            .role(Role::ListBox)
            .aria_label(shown::PROSE_FONT)
            .mt(px(4.0))
            .w(px(FONT_LIST))
            .max_h(px(FONT_LIST_MAX))
            .p(px(4.0))
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .rounded(px(6.0))
            .bg(ink.of(Token::BgOverlay))
            .border_1()
            .border_color(ink.of(Token::BorderOverlay))
            .shadow(overlay_shadow(&ink.0))
            .font_family(crate::UI_FONT)
            .text_size(px(13.0))
            .text_color(ink.of(Token::TextPrimary))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if let Some(panel) = this.settings.panel.as_mut()
                    && panel.font_list.take().is_some()
                {
                    cx.notify();
                }
            }))
            .children(rows)
            .test_support();
        deferred(anchored().snap_to_window().child(surface))
            .with_priority(LIST_PRIORITY)
            .into_any_element()
    }

    /// The text of the first start in the font, line height and paragraph
    /// style in effect, at a fixed size.
    fn preview(&self, ink: Ink, shown_now: &Shown, cx: &App) -> AnyElement {
        let values = &shown_now.values;
        let _ = cx;
        let family = self.look.family.clone();
        let family = if values.prose_font.trim() == family.as_ref() {
            family
        } else {
            crate::prose::look::prose_family(&values.prose_font, |name| {
                self.settings
                    .cached_fonts()
                    .is_some_and(|fonts| fonts.iter().any(|font| font.as_ref() == name))
            })
        };
        let book = values.paragraph_style == ParagraphKey::BookIndent;
        let paragraphs: Vec<AnyElement> = preview_paragraphs()
            .into_iter()
            .enumerate()
            .map(|(index, text)| {
                let text = if book && index > 0 {
                    format!("\u{2003}{text}")
                } else {
                    text
                };
                let gap = if !book && index > 0 {
                    PREVIEW_TEXT
                } else {
                    0.0
                };
                div().mt(px(gap)).child(text).into_any_element()
            })
            .collect();
        div()
            .id("settings-preview")
            .role(Role::Group)
            .mt(px(12.0))
            .py(px(12.0))
            .px(px(14.0))
            .rounded(px(4.0))
            .border_1()
            .border_color(ink.of(Token::BorderSubtle))
            .bg(ink.of(Token::BgCanvas))
            .font_family(family)
            .text_size(px(PREVIEW_TEXT))
            .line_height(gpui_kit::relative(values.line_height as f32))
            .text_color(ink.of(Token::TextPrimary))
            .children(paragraphs)
            .test_support()
            .into_any_element()
    }

    fn editor_safety(
        &mut self,
        ink: Ink,
        shown_now: &Shown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let editable = shown_now.editable;
        let on = shown_now.values.smart_typography;
        let mut switch = self
            .settings_control(Stop::Smart, SWITCH_HEIGHT / 2.0, ink, window)
            .role(Role::Switch)
            .aria_label(shown::SMART_TYPOGRAPHY)
            .aria_toggled(on.into())
            .w(px(SWITCH_WIDTH))
            .h(px(SWITCH_HEIGHT))
            .rounded(px(SWITCH_HEIGHT / 2.0))
            .bg(ink.of(if on {
                Token::AccentPrimary
            } else {
                Token::BorderStrong
            }))
            .child(
                div()
                    .absolute()
                    .top(px(2.0))
                    .left(px(if on { SWITCH_WIDTH - KNOB - 2.0 } else { 2.0 }))
                    .w(px(KNOB))
                    .h(px(KNOB))
                    .rounded(px(KNOB / 2.0))
                    .bg(ink.of(Token::OnAccent)),
            );
        if editable {
            switch = switch
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_from_form(Key::SmartTypography, Value::Flag(!on), window, cx);
                }));
        } else {
            switch = switch.opacity(DISABLED);
        }
        let autosave = self.number_field(
            Key::AutosaveDelay,
            AUTOSAVE_FIELD,
            None,
            editable,
            ink,
            window,
            cx,
        );
        let autosave = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(autosave)
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(ink.of(Token::TextSecondary))
                    .child(shown::UNIT_S),
            )
            .into_any_element();
        let row = |this: &Self,
                   label: &'static str,
                   note: Option<&'static str>,
                   key: Key,
                   control: AnyElement| {
            let text = div().line_height(px(ROW_LINE)).child(label);
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap(px(16.0))
                .py(px(8.0))
                .border_t_1()
                .border_color(ink.of(Token::BorderSubtle))
                .child(
                    div()
                        .min_w_0()
                        .child(div().flex().child(this.with_dot(
                            text,
                            Some(key),
                            ROW_LINE,
                            ink,
                            shown_now,
                            window,
                        )))
                        .children(note.map(|note| {
                            div()
                                .mt(px(2.0))
                                .text_size(px(12.0))
                                .line_height(gpui_kit::relative(1.5))
                                .text_color(ink.of(Token::TextSecondary))
                                .child(note)
                        })),
                )
                .child(div().flex_none().mt(px(1.0)).child(control))
        };
        div()
            .mt(px(12.0))
            .child(row(
                self,
                shown::SMART_TYPOGRAPHY,
                Some(shown::SMART_TYPOGRAPHY_NOTE),
                Key::SmartTypography,
                switch.test_support().into_any_element(),
            ))
            .child(row(
                self,
                shown::AUTOSAVE,
                None,
                Key::AutosaveDelay,
                autosave,
            ))
            .into_any_element()
    }
}

/// The border of a tile: the accent at 1.5 px when it is chosen.
fn chosen_border(tile: gpui_kit::Stateful<Div>, chosen: bool, ink: Ink) -> gpui_kit::Stateful<Div> {
    if chosen {
        tile.border(px(CHOSEN_BORDER))
            .border_color(ink.of(Token::AccentPrimary))
    } else {
        tile.border_1().border_color(ink.of(Token::BorderSubtle))
    }
}

trait Chosen: Styled + Sized {
    /// The fill of the chosen item of a group.
    fn when_chosen(self, chosen: bool, fill: Hsla) -> Self {
        if chosen { self.bg(fill) } else { self }
    }

    /// The weight of the chosen item's label.
    fn when_some_weight(self, chosen: bool) -> Self {
        if chosen {
            self.font_weight(FontWeight::MEDIUM)
        } else {
            self
        }
    }
}

impl<T: Styled + Sized> Chosen for T {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preview_shows_the_first_two_paragraphs_of_the_first_start_text() {
        let paragraphs = preview_paragraphs();
        assert_eq!(paragraphs.len(), 2);
        assert!(paragraphs[0].starts_with("It is a truth universally acknowledged"));
        assert!(paragraphs[1].starts_with("“My dear Mr. Bennet,”"));
    }

    #[test]
    fn every_control_has_an_id_of_its_own() {
        let mut stops = vec![
            Stop::Close,
            Stop::Scope(Scope::Global),
            Stop::Scope(Scope::Story),
            Stop::Font,
            Stop::Smart,
        ];
        stops.extend(Category::ALL.map(Stop::Category));
        stops.extend(ThemeKey::ALL.map(Stop::Theme));
        stops.extend(ParagraphKey::ALL.map(Stop::Paragraph));
        stops.extend(Key::SHOWN.map(Stop::Dot));
        let ids: std::collections::HashSet<_> = stops.iter().map(|stop| stop_id(*stop)).collect();
        assert_eq!(ids.len(), stops.len());
    }
}
