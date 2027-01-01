//! How Quick Open and the Command Palette look: 620 px wide, 60 px below
//! the window's top edge, a 46 px input row over the list, Quick Open's
//! footer under it. Nothing under the surface takes a press, the pointer
//! or the wheel; a press outside closes it and presses nothing.

use estel_assets::icons::{self, Weight};
use estel_workspace::overlay::Layer;
use gpui_kit::base::input::{
    Backspace, Escape, IndentInline, MoveDown, MovePageDown, MovePageUp, MoveUp, OutdentInline,
};
use gpui_kit::base::v_virtual_list;
use gpui_kit::{
    AnyElement, Context, FontWeight, HighlightStyle, InteractiveElement, IntoElement,
    ParentElement, Role, StatefulInteractiveElement, Styled, StyledText, TestSupportExt, Window,
    anchored, deferred, div, point, prelude::FluentBuilder, px, svg,
};

use super::{Group, Mode, Row};
use crate::MainWindow;
use crate::commands::COMMANDS;
use crate::keymap::{Platform, shown_for};
use crate::kit::field;
use crate::kit::keycap::keycaps;
use crate::shown_text as shown;
use crate::theme::{ActiveTheme, Theme, Token};

pub const WIDTH: f32 = 620.0;
/// From the window's top edge, the title bar included.
pub const TOP: f32 = 60.0;
pub const RADIUS: f32 = 8.0;
pub const INPUT_ROW: f32 = 46.0;
pub const INPUT_PADDING_X: f32 = 14.0;
pub const INPUT_GAP: f32 = 10.0;
pub const ICON: f32 = 16.0;
pub const INPUT_TEXT: f32 = 14.0;
pub const SCENE_ROW: f32 = 40.0;
pub const COMMAND_ROW: f32 = 32.0;
/// A group label: 16 px line with 10 px above and 4 px below.
pub const LABEL_ROW: f32 = 30.0;
pub const LABEL_TEXT: f32 = 12.0;
pub const LABEL_PADDING_X: f32 = 18.0;
pub const ROW_GAP: f32 = 1.0;
pub const ROW_PADDING_X: f32 = 12.0;
pub const ROW_MARGIN_X: f32 = 6.0;
pub const ROW_RADIUS: f32 = 4.0;
pub const ROW_TEXT: f32 = 13.0;
pub const ROW_GAP_INSIDE: f32 = 10.0;
pub const SCENE_ICON_SLOT: f32 = 18.0;
pub const PATH_GAP: f32 = 8.0;
pub const PATH_TEXT: f32 = 12.0;
pub const KEYS_GAP: f32 = 16.0;
/// The lists' padding: Quick Open 6 px above and below; the Command Palette
/// 2 px above and 8 px below.
pub const SCENE_PADDING: (f32, f32) = (6.0, 6.0);
pub const COMMAND_PADDING: (f32, f32) = (2.0, 8.0);
pub const FOOTER: f32 = 30.0;
pub const FOOTER_TEXT: f32 = 12.0;
pub const FOOTER_KEY_TEXT: f32 = 11.5;
pub const FOOTER_GAP: f32 = 4.0;
/// The list is never taller than ten scene rows with their padding, the
/// taller of that and what the boards draw; less when the window is short.
pub const LIST_MAX: f32 = SCENE_PADDING.0 + 10.0 * SCENE_ROW + 9.0 * ROW_GAP + SCENE_PADDING.1;
/// The surface stops this far above the window's bottom edge.
pub const BOTTOM_ROOM: f32 = 16.0;
const MONO: &str = "JetBrains Mono";

/// The height of `row` in `mode`, without the gap under it.
pub fn row_height(row: &Row, mode: Mode) -> f32 {
    match row {
        Row::Scene { .. } => SCENE_ROW,
        Row::Label(_) => LABEL_ROW,
        Row::Command { .. } => COMMAND_ROW,
        Row::NoMatches => match mode {
            Mode::Scenes => SCENE_ROW,
            Mode::Commands => COMMAND_ROW,
        },
    }
}

/// `text` with its `letters` in the primary ink and semibold; the rest
/// keeps the ink of the element round it.
fn matched(text: &str, letters: &[std::ops::Range<usize>], theme: &Theme) -> StyledText {
    let strong = HighlightStyle {
        color: Some(theme.color(Token::TextPrimary).rgba().into()),
        font_weight: Some(FontWeight::SEMIBOLD),
        ..HighlightStyle::default()
    };
    StyledText::new(text.to_owned()).with_highlights(
        letters
            .iter()
            .filter(|range| range.end <= text.len())
            .map(|range| (range.clone(), strong)),
    )
}

impl MainWindow {
    /// The palette keys, wherever the focus is in the window.
    pub(crate) fn with_palette_keys(
        &self,
        root: gpui_kit::Div,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        root.on_action(cx.listener(|this, _: &crate::QuickOpen, window, cx| {
            this.palette_key(Mode::Scenes, window, cx);
        }))
        .on_action(cx.listener(|this, _: &crate::CommandPalette, window, cx| {
            this.palette_key(Mode::Commands, window, cx);
        }))
    }

    /// The open palette over the whole window, at the palette's layer.
    pub(crate) fn palette_surface(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let palette = self.overlays.palette.as_ref()?;
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let viewport = window.viewport_size();
        let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
        let mode = palette.mode;
        let (pad_top, pad_bottom) = match mode {
            Mode::Scenes => SCENE_PADDING,
            Mode::Commands => COMMAND_PADDING,
        };
        let content: f32 = palette
            .sizes
            .iter()
            .map(|size| f32::from(size.height))
            .sum();
        let footer = if mode == Mode::Scenes { FOOTER } else { 0.0 };
        let room = (height - TOP - BOTTOM_ROOM - INPUT_ROW - footer - 2.0).max(0.0);
        let list_height = (pad_top + content + pad_bottom).min(LIST_MAX).min(room);
        let inner = (list_height - pad_top - pad_bottom).max(0.0);
        let surface_width = WIDTH.min(width - 2.0 * BOTTOM_ROOM).max(0.0);
        let name = match mode {
            Mode::Scenes => shown::QUICK_OPEN,
            Mode::Commands => shown::COMMAND_PALETTE,
        };
        let icon = match mode {
            Mode::Scenes => "magnifying-glass",
            Mode::Commands => "terminal-window",
        };
        let input = palette.input.clone();
        let input_row = div()
            .id("palette-input-row")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(INPUT_GAP))
            .h(px(INPUT_ROW))
            .px(px(INPUT_PADDING_X))
            .border_b_1()
            .border_color(colour(Token::BorderSubtle))
            .text_size(px(INPUT_TEXT))
            .child(
                svg()
                    .path(icons::path(icon, Weight::Regular))
                    .size(px(ICON))
                    .flex_none()
                    .text_color(colour(Token::TextSecondary)),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .when(mode == Mode::Commands, |row| {
                        row.child(
                            div()
                                .id("palette-prompt")
                                .flex_none()
                                .font_family(MONO)
                                .text_color(colour(Token::TextSecondary))
                                .child(">")
                                .test_support(),
                        )
                    })
                    .child(field::field("palette-input", &input, &theme, cx)),
            )
            .test_support();
        let list = v_virtual_list(
            cx.entity(),
            "palette-list",
            palette.sizes.clone(),
            |this: &mut MainWindow, range: std::ops::Range<usize>, window, cx| {
                this.palette_rows(range, window, cx)
            },
        )
        .track_scroll(&palette.scroll)
        .h(px(inner))
        .w_full();
        let footer = (mode == Mode::Scenes).then(|| {
            div()
                .id("palette-footer")
                .flex()
                .flex_none()
                .items_center()
                .gap(px(FOOTER_GAP))
                .h(px(FOOTER))
                .px(px(INPUT_PADDING_X))
                .border_t_1()
                .border_color(colour(Token::BorderSubtle))
                .text_size(px(FOOTER_TEXT))
                .text_color(colour(Token::TextMuted))
                .child(shown::TYPE_BEFORE)
                .child(
                    div()
                        .font_family(MONO)
                        .text_size(px(FOOTER_KEY_TEXT))
                        .text_color(colour(Token::TextSecondary))
                        .child(">"),
                )
                .child(shown::FOR_COMMANDS)
                .test_support()
        });
        let surface = div()
            .id("palette")
            .role(Role::Dialog)
            .aria_label(name)
            .absolute()
            .top(px(TOP))
            .left(px(((width - surface_width) / 2.0).max(0.0)))
            .w(px(surface_width))
            .flex()
            .flex_col()
            .rounded(px(RADIUS))
            .bg(colour(Token::BgOverlay))
            .border_1()
            .border_color(colour(Token::BorderOverlay))
            .overflow_hidden()
            .font_family(crate::UI_FONT)
            .text_color(colour(Token::TextPrimary))
            // A press inside reaches the surface's own parts only.
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                this.step_palette(-1, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                this.step_palette(1, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &MovePageUp, _, cx| {
                this.step_palette(-10, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &MovePageDown, _, cx| {
                this.step_palette(10, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                this.close_palette(window, cx);
                cx.stop_propagation();
            }))
            // Tab and Shift+Tab stay in the field: the field is the
            // surface's only stop.
            .capture_action(cx.listener(|_, _: &IndentInline, _, cx| cx.stop_propagation()))
            .capture_action(cx.listener(|_, _: &OutdentInline, _, cx| cx.stop_propagation()))
            .on_action(cx.listener(|this, _: &Backspace, window, cx| {
                this.palette_backspace(window, cx);
            }))
            .child(input_row)
            .child(
                div()
                    .id("palette-list-box")
                    .pt(px(pad_top))
                    .pb(px(pad_bottom))
                    .child(list)
                    .test_support(),
            )
            .children(footer)
            .test_support();
        let this = cx.entity().downgrade();
        let host = crate::kit::cover::outside(
            "palette-cover",
            gpui_kit::size(px(width), px(height)),
            move |window, cx| {
                let _ = this.update(cx, |main, cx| main.close_palette(window, cx));
            },
        )
        .child(surface)
        .test_support();
        Some(
            deferred(anchored().position(point(px(0.0), px(0.0))).child(host))
                .with_priority(Layer::Palette.priority())
                .into_any_element(),
        )
    }

    /// The rows of the list in `range`.
    fn palette_rows(
        &mut self,
        range: std::ops::Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(palette) = self.overlays.palette.as_ref() else {
            return Vec::new();
        };
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let platform = Platform::of(cx);
        let mode = palette.mode;
        let count = palette.rows.len();
        range
            .filter_map(|index| {
                let row = palette.rows.get(index)?;
                let height = row_height(row, mode);
                let gap = if index + 1 < count { ROW_GAP } else { 0.0 };
                let highlighted = palette.highlighted == Some(index);
                let line = match row {
                    Row::Label(group) => div()
                        .id(("palette-label", index))
                        .role(Role::Heading)
                        .h(px(height))
                        .px(px(LABEL_PADDING_X))
                        .pt(px(10.0))
                        .text_size(px(LABEL_TEXT))
                        .line_height(px(16.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colour(Token::TextMuted))
                        .child(
                            match group {
                                Group::Recent => shown::RECENTLY_USED,
                                Group::All => shown::ALL_COMMANDS,
                            }
                            .to_uppercase(),
                        )
                        .aria_label(match group {
                            Group::Recent => shown::RECENTLY_USED,
                            Group::All => shown::ALL_COMMANDS,
                        })
                        .test_support()
                        .into_any_element(),
                    Row::NoMatches => div()
                        .id(("palette-no-matches", index))
                        .role(Role::Label)
                        .aria_label(shown::NO_MATCHES)
                        .h(px(height))
                        .mx(px(ROW_MARGIN_X))
                        .px(px(ROW_PADDING_X))
                        .flex()
                        .items_center()
                        .text_size(px(ROW_TEXT))
                        .text_color(colour(Token::TextMuted))
                        .child(shown::NO_MATCHES)
                        .test_support()
                        .into_any_element(),
                    Row::Scene {
                        title,
                        path,
                        letters,
                        ..
                    } => self
                        .palette_row(index, height, highlighted, title, &theme, cx)
                        .gap(px(ROW_GAP_INSIDE))
                        .child(
                            div()
                                .w(px(SCENE_ICON_SLOT))
                                .flex()
                                .flex_none()
                                .justify_center()
                                .child(
                                    svg()
                                        .path(icons::path("file-text", Weight::Regular))
                                        .size(px(ICON))
                                        .text_color(colour(Token::TextSecondary)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .min_w_0()
                                .items_baseline()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(
                                    div()
                                        .flex_none()
                                        .text_color(colour(Token::TextSecondary))
                                        .child(matched(title, letters, &theme)),
                                )
                                .when(!path.is_empty(), |line| {
                                    line.child(
                                        div()
                                            .ml(px(PATH_GAP))
                                            .min_w_0()
                                            .text_ellipsis()
                                            .text_size(px(PATH_TEXT))
                                            .text_color(colour(Token::TextMuted))
                                            .child(path.clone()),
                                    )
                                }),
                        )
                        .test_support()
                        .into_any_element(),
                    Row::Command {
                        index: command,
                        letters,
                    } => {
                        let command = &COMMANDS[*command];
                        let keys = command
                            .action()
                            .and_then(|action| shown_for(action.as_ref(), platform));
                        let label = match &keys {
                            Some(keys) => format!("{}, {}", command.name, keys.spoken),
                            None => command.name.to_owned(),
                        };
                        self.palette_row(index, height, highlighted, &label, &theme, cx)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_color(colour(Token::TextPrimary))
                                    .child(
                                        StyledText::new(command.name.to_owned()).with_highlights(
                                            letters.iter().map(|range| {
                                                (
                                                    range.clone(),
                                                    HighlightStyle {
                                                        font_weight: Some(FontWeight::SEMIBOLD),
                                                        ..HighlightStyle::default()
                                                    },
                                                )
                                            }),
                                        ),
                                    ),
                            )
                            .children(keys.map(|keys| {
                                div().pl(px(KEYS_GAP)).flex_none().child(keycaps(
                                    &format!("palette-keys-{index}"),
                                    &keys,
                                    &theme,
                                ))
                            }))
                            .test_support()
                            .into_any_element()
                    }
                };
                Some(div().pb(px(gap)).child(line).into_any_element())
            })
            .collect()
    }

    /// A row the keyboard and the pointer can stand on: the highlight, the
    /// pointer's hover and its press.
    fn palette_row(
        &self,
        index: usize,
        height: f32,
        highlighted: bool,
        label: &str,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let colour = |token| theme.color(token).rgba();
        div()
            .id(("palette-row", index))
            .role(Role::ListItem)
            .aria_label(label.to_owned())
            .aria_selected(highlighted)
            .h(px(height))
            .mx(px(ROW_MARGIN_X))
            .px(px(ROW_PADDING_X))
            .flex()
            .items_center()
            .rounded(px(ROW_RADIUS))
            .text_size(px(ROW_TEXT))
            .when(highlighted, |row| row.bg(colour(Token::BgActive)))
            .when(!highlighted, |row| {
                row.hover(|style| style.bg(colour(Token::BgOverlayHover)))
            })
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                this.highlight_palette_row(index, cx);
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.run_palette_row(index, window, cx);
            }))
    }
}
