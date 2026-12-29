//! The `/` filter field under the dock's header.

use estel_assets::icons::{self, Weight};
use gpui_kit::base::input::{Input, InputEditorStyle, InputEvent, InputState};
use gpui_kit::{
    AnyElement, AppContext, Context, Focusable, InteractiveElement, IntoElement, ParentElement,
    Role, ScrollStrategy, StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px, svg,
};

use super::{
    FIELD, FIELD_BORDER, FIELD_ICON, FIELD_PADDING, FIELD_SIDE, FIELD_TOP, GLOW, GLOW_ALPHA,
    ROW_RADIUS, TEXT,
};
use crate::MainWindow;
use crate::kit::ring;
use crate::shown_text as shown;
use crate::theme::{ActiveTheme, Token};

impl MainWindow {
    /// `/`: opens the filter field under the header, or gives it the focus.
    pub(super) fn open_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tree.filter.is_none() {
            let field =
                cx.new(|cx| InputState::new(window, cx).placeholder(shown::FILTER_MANUSCRIPT));
            let watch = cx.subscribe(
                &field,
                |this: &mut MainWindow, field, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        let query = field.read(cx).value().to_string();
                        let session = this.session.read(cx);
                        this.tree
                            .model
                            .set_query(session.outline().items(), &query, |scope| {
                                session.row_label(scope)
                            });
                        this.tree_changed();
                        this.tree.scroll.scroll_to_item(0, ScrollStrategy::Top);
                        cx.notify();
                    }
                },
            );
            self.tree.focus_before_filter = self.tree.model.focus().cloned();
            self.tree.model.start_filter();
            self.tree_changed();
            self.tree.filter = Some(field);
            self.tree._filter_watch = Some(watch);
        }
        if let Some(field) = self.tree.filter.clone() {
            field.update(cx, |field, cx| field.focus(window, cx));
        }
        cx.notify();
    }

    /// `Esc`: clears the filter, puts the folds back, and gives the tree
    /// the focus.
    pub(super) fn close_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tree.model.clear_filter();
        self.tree.filter = None;
        self.tree._filter_watch = None;
        self.rebuild_tree(cx);
        // The focus row goes back to where it was before the filter, when
        // that row shows.
        if let Some(before) = self.tree.focus_before_filter.take()
            && self.tree.rows.iter().any(|row| row.scope == before)
        {
            self.tree.model.set_focus(Some(before));
        }
        self.tree.ring = true;
        window.focus(&self.dock_focus, cx);
        cx.notify();
    }

    /// Down or Enter in the field: the first matching row takes the focus,
    /// and the tree the keyboard.
    pub(super) fn leave_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.tree_rows(cx);
        let first = rows
            .iter()
            .find(|row| !row.is_pinned())
            .or(rows.first())
            .map(|row| row.scope.clone());
        self.tree.model.set_focus(first);
        self.tree.ring = true;
        window.focus(&self.dock_focus, cx);
        cx.notify();
    }

    /// The filter field, when it is open.
    pub(super) fn filter_field(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let field = self.tree.filter.clone()?;
        let focused = field.focus_handle(cx).is_focused(window);
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let style = InputEditorStyle {
            foreground: colour(Token::TextPrimary).into(),
            muted_foreground: colour(Token::TextMuted).into(),
            selection: colour(Token::SelectionBg).into(),
            caret: colour(Token::TextPrimary).into(),
            ..InputEditorStyle::default()
        };
        field.update(cx, |field, _| field.set_editor_style(style));
        Some(
            div()
                .id("tree-filter")
                .role(Role::Group)
                .aria_label(shown::FILTER_MANUSCRIPT)
                .flex()
                .flex_none()
                .items_center()
                .gap(px(FIELD_PADDING))
                .mt(px(FIELD_TOP))
                .mx(px(FIELD_SIDE))
                .h(px(FIELD))
                .px(px(FIELD_PADDING))
                .border(px(FIELD_BORDER))
                .border_color(colour(Token::BorderSubtle))
                .rounded(px(ROW_RADIUS))
                .bg(colour(Token::BgApp))
                .text_size(px(TEXT))
                .text_color(colour(Token::TextPrimary))
                .child(
                    svg()
                        .path(icons::path("magnifying-glass", Weight::Regular))
                        .size(px(FIELD_ICON))
                        .flex_none()
                        .text_color(colour(Token::TextMuted)),
                )
                .child(div().flex_1().min_w_0().child(Input::new(&field)))
                .relative()
                .children(
                    focused
                        .then(|| {
                            // The keyboard focus of an input: the ring outside the
                            // field and a soft band of the accent beyond it.
                            let out = ring::WIDTH + ring::GAP;
                            let accent = theme.color(Token::AccentPrimary).rgba();
                            [
                                div()
                                    .id("tree-filter-glow")
                                    .absolute()
                                    .top(px(-(FIELD_BORDER + out + GLOW)))
                                    .left(px(-(FIELD_BORDER + out + GLOW)))
                                    .right(px(-(FIELD_BORDER + out + GLOW)))
                                    .bottom(px(-(FIELD_BORDER + out + GLOW)))
                                    .rounded(px(ROW_RADIUS + out + GLOW))
                                    .border(px(GLOW))
                                    .border_color(accent)
                                    .opacity(GLOW_ALPHA)
                                    .test_support()
                                    .into_any_element(),
                                div()
                                    .id("tree-filter-ring")
                                    .absolute()
                                    .top(px(-(FIELD_BORDER + out)))
                                    .left(px(-(FIELD_BORDER + out)))
                                    .right(px(-(FIELD_BORDER + out)))
                                    .bottom(px(-(FIELD_BORDER + out)))
                                    .rounded(px(ROW_RADIUS + out))
                                    .border(px(ring::WIDTH))
                                    .border_color(accent)
                                    .test_support()
                                    .into_any_element(),
                            ]
                        })
                        .into_iter()
                        .flatten(),
                )
                .capture_key_down(cx.listener(
                    |this, event: &gpui_kit::KeyDownEvent, window, cx| {
                        let composing = this
                            .tree
                            .filter
                            .as_ref()
                            .is_some_and(|field| field.read(cx).is_composing());
                        if composing {
                            return;
                        }
                        match event.keystroke.key.as_str() {
                            "escape" => this.close_filter(window, cx),
                            "down" | "enter" => this.leave_filter(window, cx),
                            _ => return,
                        }
                        cx.stop_propagation();
                    },
                ))
                .test_support()
                .into_any_element(),
        )
    }
}
