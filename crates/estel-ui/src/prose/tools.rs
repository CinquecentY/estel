//! The formatting tools a page draws itself under the Bubble choice: the
//! bubble over a selection and the `+` of the empty line that holds the
//! caret. Both are laid out from the frame the page has just made, so they
//! move with the text in the same frame. The rules of when they show are in
//! `page_bars::tools`.

use estel_assets::icons::{self, Weight};
use estel_core::{BlockId, BlockKind};
use estel_io::settings::Toolbar;
use gpui_kit::base::{Placement, TooltipOverlay};
use gpui_kit::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement, Role,
    StatefulInteractiveElement, Styled, Subscription, TestSupportExt, WeakEntity, Window, div,
    prelude::*, px, svg,
};

use super::caret::pos_of;
use super::frame::PaintItem;
use super::pin_menu::PageEvent;
use super::place::{Place, Selection};
use super::view::ProseView;
use crate::keymap::{Platform, shown as keys_shown};
use crate::kit::menu::{Area, MenuView};
use crate::kit::tooltip::{self, TooltipText};
use crate::page_bars::tools::{self as rules, BubbleFacts, Fill};
use crate::page_bars::{BUTTONS, Button};
use crate::shown_text as shown;
use crate::theme::{ActiveTheme, Token};

/// What a page knows about its formatting tools.
#[derive(Default)]
pub struct PageTools {
    mode: Toolbar,
    /// The selection `Esc` hid the bubble for.
    dismissed: Option<Selection<Place>>,
    /// Whether the last frame showed the bubble.
    shown: bool,
    /// The block menu of this page's `+`, with the window's watch of it
    /// for its close. A menu another one replaced is gone without a close.
    menu: Option<(WeakEntity<MenuView>, Subscription)>,
    tooltips: Option<Entity<TooltipOverlay>>,
}

impl ProseView {
    /// The writer's choice of toolbar, and the window's tooltips for the
    /// bubble's buttons.
    pub fn set_toolbar(&mut self, mode: Toolbar, tooltips: Entity<TooltipOverlay>) {
        self.tools.mode = mode;
        self.tools.tooltips = Some(tooltips);
    }

    pub fn toolbar(&self) -> Toolbar {
        self.tools.mode
    }

    /// The block menu of this page's `+` opened, with the window's watch of
    /// it, or closed.
    pub fn set_block_menu(&mut self, menu: Option<(WeakEntity<MenuView>, Subscription)>) {
        self.tools.menu = menu;
    }

    fn block_menu_open(&self) -> bool {
        self.tools
            .menu
            .as_ref()
            .is_some_and(|(menu, _)| menu.upgrade().is_some())
    }

    /// `Esc` while the bubble shows hides it and keeps the selection.
    pub(super) fn dismiss_bubble(&mut self) -> bool {
        if !self.tools.shown {
            return false;
        }
        self.tools.dismissed = self.caret.selection;
        self.tools.shown = false;
        true
    }

    /// The bubble and the `+`, as the frame just made places them.
    pub(super) fn tool_elements(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let tools = rules::tools(self.tools.mode);
        let mut elements = Vec::new();
        self.tools.shown = false;
        if !tools.bubble && !tools.plus {
            return elements;
        }
        let focused = self.focus_handle().is_focused(window);
        let Some(selection) = self.caret.selection else {
            return elements;
        };
        let fills: Vec<Fill> = self
            .paint_items()
            .iter()
            .filter_map(|item| match item {
                PaintItem::Fill {
                    left,
                    top,
                    right,
                    bottom,
                    ..
                } => Some((*left, *top, *right, *bottom)),
                _ => None,
            })
            .collect();
        let facts = BubbleFacts {
            mode: self.tools.mode,
            focused,
            selection_empty: selection.is_empty(),
            one_scene: selection.anchor.doc == selection.head.doc,
            in_marker_source: self.editing(cx).is_some(),
            dragging: self.caret.dragging,
            dismissed: self.tools.dismissed == Some(selection),
            drawn: !fills.is_empty(),
        };
        if rules::bubble_shows(&facts)
            && let Some(at) = rules::bubble_place(&fills, self.pane)
        {
            self.tools.shown = true;
            elements.push(self.bubble(at, cx));
        }
        let line = selection
            .is_empty()
            .then(|| self.empty_line(&selection.head, cx))
            .flatten();
        let open = self.block_menu_open();
        if let Some((top, height)) = line
            && rules::plus_shows(self.tools.mode, focused, true, open)
        {
            elements.push(self.plus(top, height, open, cx));
        }
        elements
    }

    /// The top and height of the line box of `head` when it is an empty
    /// line: an empty paragraph, or the one line of an empty scene.
    fn empty_line(&self, head: &Place, cx: &Context<Self>) -> Option<(f32, f32)> {
        let session = self.session.read(cx);
        let pos = pos_of(session, self.page.slots(), head)?;
        let blocks = &session.store().get(head.doc)?.doc.blocks;
        let empty = match blocks.get(pos.block) {
            None => head.block == BlockId::VIRTUAL,
            Some(block) => block.kind() == BlockKind::Paragraph && block.text().is_empty(),
        };
        if !empty {
            return None;
        }
        self.rows()
            .iter()
            .find(|row| row.scene == pos.scene && row.block == Some(pos.block))
            .map(|row| (row.y, row.height))
    }

    /// Where the page's top left corner is in the window.
    fn window_origin(&self) -> (f32, f32) {
        self.area
            .map_or((0.0, 0.0), |(left, top, _, _)| (left, top))
    }

    fn bubble(&self, (x, y): (f32, f32), cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let state = self.format_state(cx);
        let (left, top) = self.window_origin();
        let mut bubble = div()
            .id("format-bubble")
            .role(Role::Toolbar)
            .aria_label(shown::FORMATTING)
            .absolute()
            .left(px(x))
            .top(px(y))
            .flex()
            .items_center()
            .gap(px(rules::BUBBLE_GAP))
            .p(px(rules::BUBBLE_PADDING))
            .bg(colour(Token::BgOverlay))
            .border(px(rules::BUBBLE_BORDER))
            .border_color(colour(Token::BorderOverlay))
            .rounded(px(rules::BUBBLE_RADIUS))
            .cursor_default()
            // The page under the bubble takes none of its presses.
            .occlude();
        for (index, button) in BUTTONS[..rules::BUBBLE_BUTTONS].iter().enumerate() {
            let spot = tooltip::rect(
                left + x
                    + rules::BUBBLE_PADDING
                    + rules::BUBBLE_BORDER
                    + index as f32 * (rules::BUBBLE_BUTTON_WIDTH + rules::BUBBLE_GAP),
                top + y + rules::BUBBLE_PADDING + rules::BUBBLE_BORDER,
                rules::BUBBLE_BUTTON_WIDTH,
                rules::BUBBLE_BUTTON_HEIGHT,
            );
            bubble = bubble.child(self.bubble_button(
                index,
                button,
                state.pressed(button.command),
                spot,
                cx,
            ));
        }
        bubble.test_support().into_any_element()
    }

    fn bubble_button(
        &self,
        index: usize,
        button: &Button,
        pressed: bool,
        spot: gpui_kit::Bounds<gpui_kit::Pixels>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let command = button.command;
        let (name, key) = (button.name, button.key);
        let layer = self.tools.tooltips.clone();
        let press = layer.clone();
        div()
            .id(("bubble", index))
            .role(Role::Button)
            .aria_label(button.name)
            .aria_value(if pressed { shown::PRESSED } else { "" })
            .w(px(rules::BUBBLE_BUTTON_WIDTH))
            .h(px(rules::BUBBLE_BUTTON_HEIGHT))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(rules::BUBBLE_BUTTON_RADIUS))
            .when(pressed, |button| button.bg(colour(Token::BgActive)))
            .when(!pressed, |button| {
                button.hover(|style| style.bg(colour(Token::BgOverlayHover)))
            })
            .group("bubble-button")
            .child(
                svg()
                    .path(icons::path(button.icon, Weight::Regular))
                    .size(px(rules::BUBBLE_ICON))
                    .text_color(colour(if pressed {
                        Token::TextPrimary
                    } else {
                        Token::TextSecondary
                    }))
                    .group_hover("bubble-button", |style| {
                        style.text_color(colour(Token::TextPrimary))
                    }),
            )
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                // The page keeps the focus, its caret and its selection.
                window.prevent_default();
                if let Some(layer) = &press {
                    tooltip::dismiss(layer, cx);
                }
            })
            .on_click(cx.listener(move |this, _, _, cx| this.run_command(command, cx)))
            .on_hover(move |hovered, window, cx| {
                let Some(layer) = &layer else { return };
                if *hovered {
                    let text = match key {
                        Some(key) => {
                            TooltipText::plain(name).with_keys(keys_shown(key, Platform::of(cx)))
                        }
                        None => TooltipText::plain(name),
                    };
                    tooltip::show(
                        layer,
                        text,
                        spot,
                        Placement::Top,
                        rules::BUBBLE_TOOLTIP_GAP,
                        window,
                        cx,
                    );
                } else {
                    tooltip::leave(layer, window, cx);
                }
            })
            .test_support()
            .into_any_element()
    }

    fn plus(&self, top: f32, height: f32, open: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let (x, y) = rules::plus_place(self.column_left, top, height);
        let (left, page_top) = self.window_origin();
        let anchor = Area {
            x: left + x,
            y: page_top + top + height,
            width: rules::PLUS,
            height: rules::BLOCK_MENU_GAP,
        };
        div()
            .id("format-plus")
            .role(Role::Button)
            .aria_label(shown::LINE_FORMAT)
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(rules::PLUS))
            .h(px(rules::PLUS))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(rules::PLUS_RADIUS))
            .cursor_default()
            .occlude()
            .when(open, |plus| plus.bg(colour(Token::BgActive)))
            .when(!open, |plus| {
                plus.hover(|style| style.bg(colour(Token::BgHover)))
            })
            .group("format-plus")
            .child(
                svg()
                    .path(icons::path("plus", Weight::Regular))
                    .size(px(rules::PLUS_ICON))
                    .text_color(colour(if open {
                        Token::TextPrimary
                    } else {
                        Token::TextMuted
                    }))
                    .group_hover("format-plus", |style| {
                        style.text_color(colour(Token::TextPrimary))
                    }),
            )
            // The caret stays on its line and the page keeps the focus.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.block_menu_open() {
                    cx.emit(PageEvent::BlockMenu { anchor });
                }
            }))
            .test_support()
            .into_any_element()
    }
}
