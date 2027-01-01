//! The dots of a changed field: in the story's tab a button in the gutter
//! that resets it, with its card; in Global Defaults a mark after the label.

use estel_io::settings::Key;
use gpui_kit::base::Placement;
use gpui_kit::{
    AnyElement, Div, InteractiveElement, IntoElement, MouseButton, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};

use super::*;

impl MainWindow {
    /// `label` with the dot of `key` when the story changes it: in the
    /// story's tab in the gutter left of it, in Global Defaults after it.
    pub(super) fn with_dot(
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
    pub(super) fn story_dot(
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
        // from the dot to Reset without the card going; the card lies over
        // the row above, and a press on the box reaches nothing under it.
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
            .occlude()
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
}
