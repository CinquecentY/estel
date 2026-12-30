//! Editor & Safety: Smart typography and the pause before an autosave.

use estel_io::settings::{Key, Value};
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Role,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};

use super::*;

impl MainWindow {
    pub(super) fn editor_safety(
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
                .border_b_1()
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
