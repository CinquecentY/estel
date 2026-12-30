//! How the Settings window draws: the header with its scope switch, the
//! sidebar of categories, and the form of the category shown.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use estel_assets::icons::{self, Weight};
use estel_io::settings::{Key, ParagraphKey, SettingsMap, ThemeKey};
use gpui_kit::base::{Dialog, Placement};
use gpui_kit::{
    AnyElement, Bounds, Context, Div, Focusable, FontWeight, Hsla, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Pixels, Role, SharedString, StatefulInteractiveElement, Styled,
    TestSupportExt, Window, canvas, div, px, svg,
};

mod appearance;
mod dots;
mod editor;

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
const SEGMENT_RADIUS: f32 = 3.0;
const SEGMENT_TEXT: f32 = 12.0;
/// The longest story title the switch shows before it ends in an ellipsis.
pub const TITLE_MAX: f32 = 200.0;
const PILL: f32 = 16.0;
/// The sidebar: rows 200 px wide inside its padding.
pub const SIDEBAR: f32 = 216.0;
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
        Stop::Toolbar(toolbar) => format!("settings-toolbar-{}", toolbar.slug()).into(),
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
        Self::of_theme(&self.0, token)
    }

    fn of_theme(theme: &Theme, token: Token) -> Colour {
        theme.color(token).rgba().into()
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
        // The list belongs to the font field: it goes when the focus does.
        if panel.font_list.is_some()
            && panel.focused_stop(window) != Some(Stop::Font)
            && let Some(panel) = self.settings.panel.as_mut()
        {
            panel.font_list = None;
        }
        let panel = self.settings.panel.as_ref()?;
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
            // A press on the window reaches neither the backdrop nor what
            // lies under it.
            .occlude()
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
        let pressed = this.clone();
        // The dimmed backdrop is the window's cover: under it nothing takes
        // a press, the pointer or the wheel, and a press on it closes
        // Settings as `Esc` does.
        let backdrop = crate::kit::cover::outside(
            "settings-backdrop",
            gpui_kit::size(viewport.width, px(height)),
            move |window, cx| {
                let _ = pressed.update(cx, |main, cx| main.close_settings(window, cx));
            },
        )
        .bg(ink.of(Token::BackdropDim));
        let mut dialog = Dialog::new(cx)
            .focus_handle(host)
            .accessibility_label(SharedString::from(shown::SETTINGS))
            .backdrop(backdrop)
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

    /// One segment of a segmented control, the scope switch's or a
    /// setting's: its stop, its size and its inks in each state.
    fn segment(
        &self,
        stop: Stop,
        chosen: bool,
        editable: bool,
        ink: Ink,
        window: &Window,
    ) -> gpui_kit::Stateful<Div> {
        let inks = segment_inks(chosen, editable, &ink.0);
        let segment = self
            .settings_control(stop, SEGMENT_RADIUS, ink, window)
            .aria_selected(chosen)
            .h(px(SEGMENT))
            .px(px(SEGMENT_PADDING_X))
            .flex()
            .items_center()
            .rounded(px(SEGMENT_RADIUS))
            .text_size(px(SEGMENT_TEXT))
            .text_color(inks.label)
            .font_weight(inks.weight)
            .opacity(inks.opacity)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default());
        match inks.fill {
            Some(fill) => segment.bg(fill),
            None => segment,
        }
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
            self.segment(stop, chosen, true, ink, window)
                .role(Role::Tab)
                .gap(px(6.0))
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
                // The full title shows only where the switch cuts it short.
                .on_hover(move |hovered, window, cx| match (*hovered, seen.get()) {
                    (true, Some(bounds)) if f32::from(bounds.size.width) >= TITLE_MAX - 0.5 => {
                        tooltip::show(
                            &layer,
                            TooltipText::plain(full.clone()),
                            bounds,
                            Placement::Bottom,
                            8.0,
                            window,
                            cx,
                        );
                    }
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
                segments_frame("settings-scope", ink)
                    .role(Role::TabList)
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
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.choose_category(category, window, cx)
                    }))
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

/// How a segment looks: its fill, its label's ink and weight, and how
/// strongly it is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
struct SegmentInks {
    pub fill: Option<Colour>,
    pub label: Colour,
    pub weight: FontWeight,
    pub opacity: f32,
}

/// The one rule for a segment: the chosen one on the active fill in the
/// primary ink and medium weight, the others plain in the secondary ink,
/// all of them dimmed where the field takes no change. No hover fill.
fn segment_inks(chosen: bool, editable: bool, theme: &Theme) -> SegmentInks {
    let ink = |token| Ink::of_theme(theme, token);
    SegmentInks {
        fill: chosen.then(|| ink(Token::BgActive)),
        label: ink(if chosen {
            Token::TextPrimary
        } else {
            Token::TextSecondary
        }),
        weight: if chosen {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        },
        opacity: if editable { 1.0 } else { DISABLED },
    }
}

/// The frame round the segments of a control.
fn segments_frame(id: &'static str, ink: Ink) -> gpui_kit::Stateful<Div> {
    div()
        .id(id)
        .flex()
        .p(px(2.0))
        .gap(px(2.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(ink.of(Token::BorderSubtle))
        .bg(ink.of(Token::BgApp))
}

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
    fn a_segment_shows_chosen_by_fill_ink_and_weight_and_dims_when_it_takes_no_change() {
        use crate::theme::ThemeName;
        for name in ThemeName::ALL {
            let theme = Theme::new(name);
            let ink = |token| Ink::of_theme(&theme, token);
            for (chosen, editable) in [(true, true), (false, true), (true, false), (false, false)] {
                let inks = segment_inks(chosen, editable, &theme);
                let expected = SegmentInks {
                    fill: chosen.then(|| ink(Token::BgActive)),
                    label: ink(if chosen {
                        Token::TextPrimary
                    } else {
                        Token::TextSecondary
                    }),
                    weight: if chosen {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    },
                    opacity: if editable { 1.0 } else { DISABLED },
                };
                assert_eq!(
                    inks, expected,
                    "{name:?} chosen={chosen} editable={editable}"
                );
            }
        }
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
        stops.extend(estel_io::settings::Toolbar::ALL.map(Stop::Toolbar));
        stops.extend(Key::SHOWN.map(Stop::Dot));
        let ids: std::collections::HashSet<_> = stops.iter().map(|stop| stop_id(*stop)).collect();
        assert_eq!(ids.len(), stops.len());
    }
}
