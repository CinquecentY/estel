//! The bars round a page: the breadcrumb above it, with the scene's day
//! label on the right, the formatting bar under that, and the window's
//! status bar with the word counts. Each bar keeps its height in every state,
//! so the text below never moves.

pub mod find_strip;
pub mod tools;

use std::sync::Arc;

use estel_assets::icons::{self, Weight};
use estel_core::edit::Style;
use estel_workspace::shell::Rect;
use gpui_kit::base::Placement;
use gpui_kit::{
    AnyElement, App, Context, Entity, FontFeatures, FontWeight, Hsla, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Role, StatefulInteractiveElement, Styled,
    TestSupportExt, Window, div, prelude::*, px, svg,
};

use crate::MainWindow;
use crate::keymap::{Platform, Shortcut, shown};
use crate::kit::menu::{Area, MenuEntry, MenuEvent, MenuItem, MenuSpec};
use crate::kit::tooltip::{self, TooltipText};
use crate::prose::commands::Command;
use crate::prose::layout::MONO_FONT;
use crate::prose::view::ProseView;
use crate::shown_text as shown;
use crate::tab_strip::numbered;
use crate::theme::{ActiveTheme, Token};

/// The heights of the breadcrumb and the formatting bar, each with its
/// hairline below.
pub const BREADCRUMB: f32 = 26.0;
pub const FORMAT_BAR: f32 = 30.0;

/// The breadcrumb: its side padding, its text, the caret between the parts
/// and the gaps round it.
const CRUMB_PADDING: f32 = 16.0;
const CRUMB_SIZE: f32 = 12.0;
const CRUMB_LINE: f32 = 16.0;
const CRUMB_CARET: f32 = 12.0;
const CRUMB_GAP: f32 = 6.0;
/// The day-label pill: its height, how wide it may grow, its padding, its
/// corners, its caret and the gap between its text and the caret.
pub const PILL: f32 = 20.0;
pub const PILL_MAX: f32 = 240.0;
const PILL_PADDING: f32 = 8.0;
const PILL_RADIUS: f32 = 4.0;
const PILL_CARET: f32 = 12.0;
const PILL_GAP: f32 = 4.0;
/// The ring round an open pill.
const RING: f32 = 1.0;

/// The formatting bar's controls: each button, its icon and corners; the
/// style control; the dividers between the groups.
pub const BUTTON_WIDTH: f32 = 28.0;
pub const BUTTON_HEIGHT: f32 = 24.0;
const BUTTON_ICON: f32 = 16.0;
const BUTTON_RADIUS: f32 = 4.0;
pub const STYLE_LEFT: f32 = 12.0;
const STYLE_WIDTH: f32 = 104.0;
const STYLE_HEIGHT: f32 = 22.0;
const STYLE_PADDING: f32 = 8.0;
const STYLE_SIZE: f32 = 12.0;
const STYLE_MENU_WIDTH: f32 = 160.0;
const DIVIDERS: [f32; 3] = [123.0, 224.0, 296.0];
const DIVIDER_HEIGHT: f32 = 16.0;

/// The status bar: its side padding, the size of its counts and their line.
const STATUS_PADDING: f32 = 12.0;
const STATUS_SIZE: f32 = 11.5;
const STATUS_LINE: f32 = 16.0;
/// The room on each side of the dot between the two counts.
const STATUS_GAP: f32 = 7.0;

/// One button of the formatting bar: where it stands from the bar's left
/// edge, what it runs, its icon, its name and its key.
pub struct Button {
    pub left: f32,
    pub command: Command,
    pub icon: &'static str,
    pub name: &'static str,
    pub key: Option<Shortcut>,
}

/// The buttons, left to right, in their groups. The lists and the scene
/// break are the block menu's own rows.
pub const BUTTONS: [Button; 6] = [
    Button {
        left: 131.0,
        command: Command::Bold,
        icon: "text-b",
        name: shown::BOLD,
        key: Some(Shortcut::Bold),
    },
    Button {
        left: 160.0,
        command: Command::Italic,
        icon: "text-italic",
        name: shown::ITALIC,
        key: Some(Shortcut::Italic),
    },
    Button {
        left: 189.0,
        command: Command::Strike,
        icon: "text-strikethrough",
        name: shown::STRIKETHROUGH,
        key: Some(Shortcut::Strikethrough),
    },
    Button {
        left: 232.0,
        command: tools::BLOCKS[4].command,
        icon: tools::BLOCKS[4].icon,
        name: tools::BLOCKS[4].name,
        key: None,
    },
    Button {
        left: 261.0,
        command: tools::BLOCKS[5].command,
        icon: tools::BLOCKS[5].icon,
        name: tools::BLOCKS[5].name,
        key: None,
    },
    Button {
        left: 304.0,
        command: tools::BLOCKS[6].command,
        icon: tools::BLOCKS[6].icon,
        name: tools::BLOCKS[6].name,
        key: None,
    },
];

/// The styles of the style control, in its menu's order.
pub const STYLES: [Style; 5] = [
    Style::Body,
    Style::Heading(1),
    Style::Heading(2),
    Style::Heading(3),
    Style::Quote,
];

/// The name a style shows by: a block's name, as the block menu shows it.
pub fn style_name(style: Style) -> &'static str {
    tools::BLOCKS
        .iter()
        .find(|block| block.command == Command::Style(style))
        .map_or(shown::BODY, |block| block.name)
}

/// How many of the path's parts, counted from the left, give way to an
/// ellipsis so that the breadcrumb fits `room`: `widths` are the parts' and
/// the scene's, `separator` is what each gap between two parts takes and
/// `ellipsis` the ellipsis's own width. The scene is never cut here; it is
/// cut at its end when it alone does not fit.
pub fn parts_cut(widths: &[f32], separator: f32, ellipsis: f32, room: f32) -> usize {
    let Some((_, path)) = widths.split_last() else {
        return 0;
    };
    let whole = |from: usize| {
        let kept: f32 = widths[from..].iter().sum();
        let gaps = (widths.len() - from).saturating_sub(1) as f32 * separator;
        let cut = if from > 0 { ellipsis + separator } else { 0.0 };
        kept + gaps + cut
    };
    (0..=path.len())
        .find(|&from| whole(from) <= room)
        .unwrap_or(path.len())
}

fn tabular() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// How wide `text` is in the interface font. The ink plays no part in the
/// width, so any colour of the theme does.
pub(crate) fn text_width(
    window: &Window,
    text: &str,
    size: f32,
    weight: FontWeight,
    ink: Hsla,
) -> f32 {
    let mut face = gpui_kit::font(crate::UI_FONT);
    face.weight = weight;
    let run = gpui_kit::TextRun {
        len: text.len(),
        font: face,
        color: ink,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text.to_owned().into(), px(size), &[run], None);
    f32::from(line.width)
}

impl MainWindow {
    /// The breadcrumb and the formatting bar of the page `view` in pane
    /// `pane` at `rect`.
    pub(crate) fn page_bars(
        &mut self,
        pane: usize,
        rect: Rect,
        view: &Entity<ProseView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let breadcrumb = self.breadcrumb(pane, rect, view, window, cx);
        // Peek draws its own strip where the bar stands.
        let bar = (tools::tools(self.settings.toolbar).bar && !self.peek_shows(pane))
            .then(|| self.format_bar(pane, rect, view, cx));
        let find = self.find_strip(pane, rect.width, window, cx);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .child(breadcrumb)
            .children(bar)
            .children(find)
            .into_any_element()
    }

    fn breadcrumb(
        &mut self,
        pane: usize,
        rect: Rect,
        view: &Entity<ProseView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let doc = view.read(cx).current_doc();
        let session = self.session.read(cx);
        let parts = doc.map(|doc| session.breadcrumb(doc)).unwrap_or_default();
        let label = doc.and_then(|doc| session.chronology(doc));
        let ink = Hsla::from(colour(Token::TextSecondary));
        let mut bar = div()
            .id(numbered("breadcrumb", pane))
            .role(Role::Group)
            .aria_label(shown::BREADCRUMB)
            .aria_value(parts.join(shown::PATH_SEPARATOR))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .h(px(BREADCRUMB))
            .px(px(CRUMB_PADDING))
            .gap(px(12.0))
            .bg(colour(Token::BgCanvas))
            .border_b_1()
            .border_color(colour(Token::BorderSubtle))
            .text_size(px(CRUMB_SIZE))
            .line_height(px(CRUMB_LINE))
            .overflow_hidden();
        let pill_width = doc.map(|_| {
            let text = label.as_deref().unwrap_or(shown::CHRONOLOGY);
            let inner = text_width(window, text, CRUMB_SIZE, FontWeight::NORMAL, ink);
            (inner + 2.0 * PILL_PADDING + PILL_GAP + PILL_CARET).min(PILL_MAX)
        });
        let room = rect.width - 2.0 * CRUMB_PADDING - pill_width.map_or(0.0, |w| w + 12.0);
        let widths: Vec<f32> = parts
            .iter()
            .enumerate()
            .map(|(index, part)| {
                let weight = if index + 1 == parts.len() {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                };
                text_width(window, part, CRUMB_SIZE, weight, ink)
            })
            .collect();
        let separator = CRUMB_CARET + 2.0 * CRUMB_GAP;
        let ellipsis = text_width(window, shown::PATH_CUT, CRUMB_SIZE, FontWeight::NORMAL, ink);
        let cut = parts_cut(&widths, separator, ellipsis, room.max(0.0));
        let caret = || {
            svg()
                .flex_none()
                .path(icons::path("caret-right", Weight::Regular))
                .size(px(CRUMB_CARET))
                .text_color(colour(Token::TextMuted))
        };
        let mut path = div()
            .id(numbered("breadcrumb-path", pane))
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(CRUMB_GAP))
            .overflow_hidden()
            .whitespace_nowrap();
        if cut > 0 {
            path = path
                .child(
                    div()
                        .flex_none()
                        .text_color(colour(Token::TextSecondary))
                        .child(shown::PATH_CUT),
                )
                .child(caret());
        }
        let last = parts.len().saturating_sub(1);
        for (index, part) in parts.iter().enumerate().skip(cut) {
            if index == last {
                path = path.child(
                    div()
                        .id(numbered("breadcrumb-scene", pane))
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colour(Token::TextPrimary))
                        .child(part.clone())
                        .test_support(),
                );
            } else {
                path = path
                    .child(
                        div()
                            .flex_none()
                            .text_color(colour(Token::TextSecondary))
                            .child(part.clone()),
                    )
                    .child(caret());
            }
        }
        bar = bar.child(path.test_support());
        if let (Some(doc), Some(width)) = (doc, pill_width) {
            bar = bar.child(self.pill(pane, rect, doc, label, width, view, cx));
        }
        bar.test_support().into_any_element()
    }

    /// The day-label pill for `doc`, `width` wide.
    #[allow(clippy::too_many_arguments)]
    fn pill(
        &mut self,
        pane: usize,
        rect: Rect,
        doc: estel_workspace::DocId,
        label: Option<String>,
        width: f32,
        view: &Entity<ProseView>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let open = self.picker_open_in(pane);
        let set = label.is_some();
        let text = label.unwrap_or_else(|| shown::CHRONOLOGY.to_owned());
        let spot = Rect::new(
            rect.right() - CRUMB_PADDING - width,
            rect.y + crate::panes::STRIP + (BREADCRUMB - 1.0 - PILL) / 2.0,
            width,
            PILL,
        );
        let page = view.clone();
        let background = if open {
            colour(Token::BgActive)
        } else {
            colour(Token::BgElevated)
        };
        div()
            .id(numbered("chronology-pill", pane))
            .role(Role::Button)
            .aria_label(shown::CHRONOLOGY)
            .aria_value(text.clone())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(PILL_GAP))
            .max_w(px(PILL_MAX))
            .h(px(PILL))
            .px(px(PILL_PADDING))
            .rounded(px(PILL_RADIUS))
            .bg(background)
            .when(!open, |pill| {
                pill.hover(|style| style.bg(colour(Token::BgHover)))
            })
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(colour(if set {
                        Token::TextSecondary
                    } else {
                        Token::TextMuted
                    }))
                    .child(text),
            )
            .child(
                svg()
                    .flex_none()
                    .path(icons::path("caret-down", Weight::Regular))
                    .size(px(PILL_CARET))
                    .text_color(colour(Token::TextMuted)),
            )
            .children(open.then(|| {
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(PILL_RADIUS))
                    .border(px(RING))
                    .border_color(colour(Token::AccentPrimary))
            }))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.picker_open_in(pane) {
                    this.end_chronology(true, true, window, cx);
                } else {
                    this.open_chronology(pane, doc, page.clone(), spot, window, cx);
                }
            }))
            .test_support()
            .into_any_element()
    }

    fn format_bar(
        &mut self,
        pane: usize,
        rect: Rect,
        view: &Entity<ProseView>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let state = view.read(cx).format_state(cx);
        let top = rect.y + crate::panes::STRIP + BREADCRUMB;
        let button_top = (FORMAT_BAR - 1.0 - BUTTON_HEIGHT) / 2.0;
        let mut bar = div()
            .id(numbered("format-bar", pane))
            .role(Role::Toolbar)
            .aria_label(shown::FORMATTING)
            .relative()
            .flex_none()
            .w_full()
            .h(px(FORMAT_BAR))
            .bg(colour(Token::BgCanvas))
            .border_b_1()
            .border_color(colour(Token::BorderSubtle))
            .overflow_hidden();
        for (at, left) in DIVIDERS.into_iter().enumerate() {
            bar = bar.child(
                div()
                    .id(numbered(&format!("format-divider-{at}"), pane))
                    .absolute()
                    .left(px(left))
                    .top(px((FORMAT_BAR - 1.0 - DIVIDER_HEIGHT) / 2.0))
                    .w(px(1.0))
                    .h(px(DIVIDER_HEIGHT))
                    .bg(colour(Token::BorderSubtle))
                    .test_support(),
            );
        }
        bar = bar.child(self.style_control(pane, rect, top, state.style, view, cx));
        for button in &BUTTONS {
            let pressed = state.pressed(button.command);
            let command = button.command;
            let page = view.clone();
            let spot = Rect::new(
                rect.x + button.left,
                top + button_top,
                BUTTON_WIDTH,
                BUTTON_HEIGHT,
            );
            let (layer, leave, press) = (
                self.tooltips.clone(),
                self.tooltips.clone(),
                self.tooltips.clone(),
            );
            let name = button.name;
            let key = button.key;
            bar = bar.child(
                div()
                    .id(numbered(&format!("format-{}", button.icon), pane))
                    .role(Role::Button)
                    .aria_label(button.name)
                    .aria_value(if pressed { shown::PRESSED } else { "" })
                    .absolute()
                    .left(px(button.left))
                    .top(px(button_top))
                    .w(px(BUTTON_WIDTH))
                    .h(px(BUTTON_HEIGHT))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(BUTTON_RADIUS))
                    .when(pressed, |button| button.bg(colour(Token::BgActive)))
                    .when(!pressed, |button| {
                        button.hover(|style| style.bg(colour(Token::BgHover)))
                    })
                    .group("format-button")
                    .child(
                        svg()
                            .path(icons::path(button.icon, Weight::Regular))
                            .size(px(BUTTON_ICON))
                            .text_color(colour(if pressed {
                                Token::TextPrimary
                            } else {
                                Token::TextSecondary
                            }))
                            .group_hover("format-button", |style| {
                                style.text_color(colour(Token::TextPrimary))
                            }),
                    )
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        // The page keeps the focus, its caret and its
                        // selection.
                        window.prevent_default();
                        tooltip::dismiss(&press, cx);
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        page.update(cx, |page, cx| page.run_command(command, cx));
                        this.focus_shown_page(pane, window, cx);
                    }))
                    .on_hover(move |hovered, window, cx| {
                        if *hovered {
                            let text = match key {
                                Some(key) => {
                                    TooltipText::plain(name).with_keys(shown(key, Platform::of(cx)))
                                }
                                None => TooltipText::plain(name),
                            };
                            tooltip::show(
                                &layer,
                                text,
                                tooltip::rect(spot.x, spot.y, spot.width, spot.height),
                                Placement::Bottom,
                                4.0,
                                window,
                                cx,
                            );
                        } else {
                            tooltip::leave(&leave, window, cx);
                        }
                    })
                    .test_support(),
            );
        }
        bar.test_support().into_any_element()
    }

    /// The style control, showing the style of the caret's block; a click
    /// opens the styles' menu.
    fn style_control(
        &mut self,
        pane: usize,
        rect: Rect,
        top: f32,
        style: Style,
        view: &Entity<ProseView>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let control_top = (FORMAT_BAR - 1.0 - STYLE_HEIGHT) / 2.0;
        let anchor = Area {
            x: rect.x + STYLE_LEFT,
            y: top + control_top,
            width: STYLE_WIDTH,
            height: STYLE_HEIGHT,
        };
        let page = view.clone();
        div()
            .id(numbered("format-style", pane))
            .role(Role::ComboBox)
            .aria_label(shown::PARAGRAPH_STYLE)
            .aria_value(style_name(style))
            .absolute()
            .left(px(STYLE_LEFT))
            .top(px(control_top))
            .w(px(STYLE_WIDTH))
            .h(px(STYLE_HEIGHT))
            .flex()
            .items_center()
            .justify_between()
            .px(px(STYLE_PADDING))
            .rounded(px(BUTTON_RADIUS))
            .border_1()
            .border_color(colour(Token::BorderSubtle))
            .text_size(px(STYLE_SIZE))
            .text_color(colour(Token::TextSecondary))
            .hover(|s| s.bg(colour(Token::BgHover)))
            .child(div().truncate().child(style_name(style)))
            .child(
                svg()
                    .flex_none()
                    .path(icons::path("caret-down", Weight::Regular))
                    .size(px(PILL_CARET))
                    .text_color(colour(Token::TextMuted)),
            )
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(
                cx.listener(move |this, event: &gpui_kit::ClickEvent, window, cx| {
                    this.open_style_menu(page.clone(), anchor, event.is_keyboard(), window, cx);
                }),
            )
            .test_support()
            .into_any_element()
    }

    fn open_style_menu(
        &mut self,
        page: Entity<ProseView>,
        anchor: Area,
        by_key: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The style the control shows is the one in force: choosing it again
        // changes nothing, so a list item stays a list item.
        let shown_style = page.read(cx).format_state(cx).style;
        let entries = STYLES
            .iter()
            .map(|&style| {
                let page = page.clone();
                MenuEntry::Item(MenuItem {
                    icon: None,
                    label: style_name(style).into(),
                    shortcut: None,
                    hint: None,
                    action: std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                        if style != shown_style {
                            page.update(cx, |page, cx| page.run_command(Command::Style(style), cx));
                        }
                    }),
                    muted: false,
                })
            })
            .collect();
        let menu = MenuSpec {
            name: shown::PARAGRAPH_STYLE.into(),
            entries,
            width: STYLE_MENU_WIDTH,
            icon: crate::kit::menu::ICON,
        };
        self.open_menu(menu, anchor, by_key, window, cx);
    }

    /// Opens the line format menu of the `+` on `page`'s caret line. The
    /// `+` keeps its open look until the menu closes.
    pub(crate) fn open_block_menu(
        &mut self,
        page: Entity<ProseView>,
        anchor: Area,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries = tools::BLOCKS
            .iter()
            .map(|block| {
                let page = page.clone();
                let command = block.command;
                MenuEntry::Item(MenuItem {
                    icon: Some(block.icon),
                    label: block.name.into(),
                    shortcut: None,
                    hint: Some(block.hint),
                    action: std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                        page.update(cx, |page, cx| page.run_command_by_pointer(command, cx));
                    }),
                    muted: false,
                })
            })
            .collect();
        let menu = MenuSpec {
            name: shown::LINE_FORMAT.into(),
            entries,
            width: tools::BLOCK_MENU_WIDTH,
            icon: tools::BLOCK_MENU_ICON,
        };
        self.open_menu(menu, anchor, false, window, cx);
        let Some(open) = &self.overlays.menu else {
            return;
        };
        let menu = open.view.downgrade();
        let watched = page.clone();
        let watch = cx.subscribe(&open.view, move |_, _, event, cx| {
            if let MenuEvent::Closed { .. } = event {
                watched.update(cx, |page, cx| {
                    page.set_block_menu(None);
                    cx.notify();
                });
            }
        });
        page.update(cx, |page, cx| {
            page.set_block_menu(Some((menu, watch)));
            cx.notify();
        });
    }

    /// The page shown in `pane` takes the focus.
    pub(crate) fn focus_shown_page(&mut self, pane: usize, window: &mut Window, cx: &mut App) {
        if let Some(page) = self.panes.shown(pane) {
            let focus = page.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
        }
    }

    /// The status bar along the bottom of the window: the counts on the
    /// left, and the count of the scene's container under the pointer.
    pub(crate) fn status_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let rect = self.layout.status_bar;
        let page = self.panes.shown(self.panes.workspace.active_pane());
        let (doc, selection) = page.map_or((None, None), |page| {
            let page = page.read(cx);
            (page.current_doc(), page.selection_words(cx))
        });
        let session = self.session.read(cx);
        let manuscript = session.manuscript_words();
        let scene = doc
            .and_then(|doc| session.store().get(doc))
            .map_or(0, |open| open.words);
        let holder = doc.and_then(|doc| {
            let (name, id) = session.holder(doc)?;
            Some(shown::container_count(&name, session.container_words(&id)))
        });
        let (first, second) = shown::status_counts(manuscript, selection, scene);
        let text = format!("{first} {} {second}", shown::COUNT_DOT);
        let (layer, leave) = (self.tooltips.clone(), self.tooltips.clone());
        let counts = div()
            .id("status-counts")
            .role(Role::Label)
            .aria_label(shown::STATUS_BAR)
            .aria_value(text.clone())
            .flex_none()
            .h_full()
            .flex()
            .items_center()
            .gap(px(STATUS_GAP))
            .child(div().id("status-first").child(first).test_support())
            .child(
                div()
                    .id("status-dot")
                    .text_color(colour(Token::TextMuted))
                    .child(shown::COUNT_DOT)
                    .test_support(),
            )
            .child(div().id("status-second").child(second).test_support())
            .on_hover(move |hovered, window, cx| match (&holder, *hovered) {
                (Some(holder), true) => tooltip::show(
                    &layer,
                    TooltipText::plain(holder.clone()),
                    tooltip::rect(rect.x + STATUS_PADDING, rect.y, 160.0, rect.height),
                    Placement::Top,
                    4.0,
                    window,
                    cx,
                ),
                _ => tooltip::leave(&leave, window, cx),
            })
            .test_support();
        div()
            .id("status-bar")
            .role(Role::Group)
            .absolute()
            .left(px(rect.x))
            .top(px(rect.y))
            .w(px(rect.width))
            .h(px(rect.height))
            .flex()
            .items_center()
            .px(px(STATUS_PADDING))
            .bg(colour(Token::BgApp))
            .border_t_1()
            .border_color(colour(Token::BorderSubtle))
            .font_family(MONO_FONT)
            .font_features(tabular())
            .text_size(px(STATUS_SIZE))
            .line_height(px(STATUS_LINE))
            .text_color(colour(Token::TextSecondary))
            // A project with no scene yet counts nothing.
            .when(!self.has_no_scene(cx), |bar| bar.child(counts))
            .child(div().flex_1())
            .children(self.save_state_items(cx))
            .test_support()
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_gives_way_from_the_left_and_the_scene_stays() {
        let widths = [40.0, 60.0, 100.0];
        assert_eq!(parts_cut(&widths, 20.0, 10.0, 240.0), 0);
        assert_eq!(parts_cut(&widths, 20.0, 10.0, 239.0), 1);
        // The ellipsis and its caret stand in for the arc.
        assert_eq!(parts_cut(&widths, 20.0, 10.0, 210.0), 1);
        assert_eq!(parts_cut(&widths, 20.0, 10.0, 209.0), 2);
        assert_eq!(parts_cut(&widths, 20.0, 10.0, 5.0), 2);
        assert_eq!(parts_cut(&[100.0], 20.0, 10.0, 5.0), 0);
        assert_eq!(parts_cut(&[], 20.0, 10.0, 5.0), 0);
    }

    #[test]
    fn the_buttons_keep_their_places_and_never_overlap() {
        let mut right = STYLE_LEFT + STYLE_WIDTH;
        for button in &BUTTONS {
            assert!(button.left >= right, "{}", button.name);
            right = button.left + BUTTON_WIDTH;
        }
        for divider in DIVIDERS {
            assert!(
                BUTTONS
                    .iter()
                    .all(|b| divider < b.left || divider >= b.left + BUTTON_WIDTH)
            );
        }
    }
}
