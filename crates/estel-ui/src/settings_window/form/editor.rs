//! Editor & Safety: the Formatting toolbar, Smart typography, typewriter
//! centring in Zen Mode and the pause before an autosave.

use estel_io::settings::{Key, Toolbar, Value};
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Rgba, Role,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};

use super::*;

/// The track and the knob of a switch, `on` or off: the knob is white in
/// every theme and either state.
fn switch_inks(on: bool, theme: &Theme) -> (Rgba, Rgba) {
    let track = if on {
        Token::AccentPrimary
    } else {
        Token::BorderStrong
    };
    (theme.color(track).rgba(), crate::theme::SWITCH_KNOB.rgba())
}

impl MainWindow {
    pub(super) fn editor_safety(
        &mut self,
        ink: Ink,
        shown_now: &Shown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let editable = shown_now.editable;
        let chosen = shown_now.values.formatting_toolbar;
        let toolbar = Toolbar::ALL.map(|toolbar| {
            let label = match toolbar {
                Toolbar::Bar => shown::TOOLBAR_BAR,
                Toolbar::Bubble => shown::TOOLBAR_BUBBLE,
                Toolbar::Off => shown::TOOLBAR_OFF,
            };
            let segment = self
                .segment(
                    Stop::Toolbar(toolbar),
                    toolbar == chosen,
                    editable,
                    ink,
                    window,
                )
                .role(Role::RadioButton)
                .aria_label(label)
                .child(label);
            let segment = if editable {
                segment.on_click(cx.listener(move |this, _, window, cx| {
                    this.set_from_form(Key::FormattingToolbar, Value::Toolbar(toolbar), window, cx);
                }))
            } else {
                segment
            };
            segment.test_support().into_any_element()
        });
        let toolbar = segments_frame("settings-toolbar", ink)
            .role(Role::RadioGroup)
            .aria_label(shown::FORMATTING_TOOLBAR)
            .children(toolbar)
            .test_support()
            .into_any_element();
        let smart = self.switch(
            Stop::Smart,
            Key::SmartTypography,
            shown::SMART_TYPOGRAPHY,
            shown_now.values.smart_typography,
            editable,
            ink,
            window,
            cx,
        );
        let typewriter = self.switch(
            Stop::Typewriter,
            Key::TypewriterCentering,
            shown::TYPEWRITER_CENTRING,
            shown_now.values.typewriter_centering,
            editable,
            ink,
            window,
            cx,
        );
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
                shown::FORMATTING_TOOLBAR,
                Some(shown::FORMATTING_TOOLBAR_NOTE),
                Key::FormattingToolbar,
                toolbar,
            ))
            .child(row(
                self,
                shown::SMART_TYPOGRAPHY,
                Some(shown::SMART_TYPOGRAPHY_NOTE),
                Key::SmartTypography,
                smart,
            ))
            .child(row(
                self,
                shown::TYPEWRITER_CENTRING,
                Some(shown::TYPEWRITER_CENTRING_NOTE),
                Key::TypewriterCentering,
                typewriter,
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

    /// A switch that turns `key` on or off.
    #[allow(clippy::too_many_arguments)]
    fn switch(
        &self,
        stop: Stop,
        key: Key,
        label: &'static str,
        on: bool,
        editable: bool,
        ink: Ink,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (track, knob) = switch_inks(on, &ink.0);
        let switch = self
            .settings_control(stop, SWITCH_HEIGHT / 2.0, ink, window)
            .role(Role::Switch)
            .aria_label(label)
            .aria_toggled(on.into())
            .w(px(SWITCH_WIDTH))
            .h(px(SWITCH_HEIGHT))
            .rounded(px(SWITCH_HEIGHT / 2.0))
            .bg(track)
            .child(
                div()
                    .absolute()
                    .top(px(2.0))
                    .left(px(if on { SWITCH_WIDTH - KNOB - 2.0 } else { 2.0 }))
                    .w(px(KNOB))
                    .h(px(KNOB))
                    .rounded(px(KNOB / 2.0))
                    .bg(knob),
            );
        let switch = if editable {
            switch
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_from_form(key, Value::Flag(!on), window, cx);
                }))
        } else {
            switch.opacity(DISABLED)
        };
        switch.test_support().into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeName;

    /// Off on the strong border, on on the accent, a white knob in both,
    /// in each of the three themes.
    #[test]
    fn the_knob_is_white_on_and_off_in_every_theme() {
        for name in ThemeName::ALL {
            let theme = Theme::new(name);
            for (on, track) in [(false, Token::BorderStrong), (true, Token::AccentPrimary)] {
                let (shown_track, knob) = switch_inks(on, &theme);
                assert_eq!(
                    (knob.r, knob.g, knob.b, knob.a),
                    (1.0, 1.0, 1.0, 1.0),
                    "{name:?} on={on}"
                );
                assert_eq!(shown_track, theme.color(track).rgba(), "{name:?} on={on}");
            }
        }
    }
}
