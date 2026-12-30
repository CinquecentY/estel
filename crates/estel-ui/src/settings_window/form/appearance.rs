//! Appearance & Typography: the theme tiles, the prose fields, the font
//! list, the paragraph tiles and the preview.

use estel_assets::icons::{self, Weight};
use estel_io::settings::{Key, ParagraphKey, ThemeKey, Value};
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, TestSupportExt, Window,
    anchored, deferred, div, px, svg,
};

use super::*;

/// The border of a tile: the accent at 1.5 px when it is chosen.
fn chosen_border(tile: gpui_kit::Stateful<Div>, chosen: bool, ink: Ink) -> gpui_kit::Stateful<Div> {
    if chosen {
        tile.border(px(CHOSEN_BORDER))
            .border_color(ink.of(Token::AccentPrimary))
    } else {
        tile.border_1().border_color(ink.of(Token::BorderSubtle))
    }
}

impl MainWindow {
    pub(super) fn appearance(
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
    pub(super) fn labelled(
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
            .child(
                div()
                    .h(px(58.0))
                    .py(px(9.0))
                    .px(px(12.0))
                    .rounded(px(3.0))
                    .bg(ink.of(Token::BgApp))
                    .children(bars),
            )
            .child(div().text_size(px(12.0)).child(paragraph_label(style)))
            .children(check);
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
    pub(super) fn number_field(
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
                .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                    // Space on the open list chooses, as Enter does.
                    if event.is_keyboard() {
                        this.press_settings_stop(window, cx);
                        return;
                    }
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
        let cover = self.font_list_cover(window, cx);
        let list = open.then(|| self.font_list(ink, &chosen, cx));
        let control = div()
            .child(button.test_support())
            .children(cover)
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
            .occlude()
            .children(rows)
            .test_support();
        deferred(anchored().snap_to_window().child(surface))
            .with_priority(LIST_PRIORITY)
            .into_any_element()
    }

    /// While the font list is open it lies over the whole window: a press
    /// anywhere outside it closes it and reaches nothing under it.
    pub(super) fn font_list_cover(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.settings.panel.as_ref()?.font_list.as_ref()?;
        let viewport = window.viewport_size();
        let cover = div()
            .id("settings-font-list-cover")
            .w(viewport.width)
            .h(viewport.height)
            .occlude()
            .on_any_mouse_down(cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                window.prevent_default();
                if let Some(panel) = this.settings.panel.as_mut()
                    && panel.font_list.take().is_some()
                {
                    cx.notify();
                }
            }));
        Some(
            deferred(
                anchored()
                    .position(gpui_kit::point(px(0.0), px(0.0)))
                    .child(cover),
            )
            .with_priority(LIST_PRIORITY - 1)
            .into_any_element(),
        )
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
}
