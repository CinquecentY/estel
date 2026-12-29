//! The day-label picker under the breadcrumb's pill: a field holding the
//! scene's label and, below it, the labels of the scenes nearby. `Enter` or
//! a click elsewhere writes the label, `Esc` puts the old one back, and an
//! empty field takes the label away.

use estel_assets::icons::{self, Weight};
use estel_workspace::DocId;
use estel_workspace::overlay::Transient;
use estel_workspace::shell::Rect;
use gpui_kit::base::input::{Input, InputEditorStyle, InputEvent, InputState};
use gpui_kit::{
    AnyElement, AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Role, StatefulInteractiveElement, Styled, Subscription,
    TestSupportExt, Window, div, prelude::*, px, svg,
};

use crate::MainWindow;
use crate::kit::menu::{self as kit_menu, overlay_shadow};
use crate::prose::view::ProseView;
use crate::shown_text as shown;
use crate::theme::{ActiveTheme, Theme, Token};

/// The panel: its width, its corners, the space inside it and the gap
/// between it and the pill.
pub const WIDTH: f32 = 260.0;
const RADIUS: f32 = 8.0;
const PADDING: f32 = 4.0;
const GAP: f32 = 6.0;
/// The field and each suggestion row.
const FIELD: f32 = 28.0;
const ROW: f32 = 28.0;
const ROW_PADDING: f32 = 8.0;
const CHECK: f32 = 14.0;
const TEXT_SIZE: f32 = 13.0;
const GLOW: f32 = 3.0;
const GLOW_ALPHA: f32 = 0.18;

/// The key context of the picker's field.
const CONTEXT: &str = "ChronologyPicker";

/// An open picker.
pub struct Picker {
    pub pane: usize,
    /// The scene it was opened for: what it writes to, wherever the caret
    /// goes meanwhile.
    pub doc: DocId,
    page: Entity<ProseView>,
    /// The label when it opened.
    pub before: Option<String>,
    pub field: Entity<InputState>,
    /// The labels of the scenes nearby, in reading order.
    pub nearby: Vec<String>,
    /// The writer typed into the field: the list holds only what matches.
    typed: bool,
    pub highlighted: Option<usize>,
    pill: Rect,
    transient: u64,
    _watch: Subscription,
    _left: Subscription,
}

impl Picker {
    /// The suggestions shown: every nearby label until the writer types,
    /// then those holding the typed text, whatever its case.
    pub fn shown(&self, cx: &gpui_kit::App) -> Vec<String> {
        filter(
            &self.nearby,
            self.typed.then(|| self.field.read(cx).value().to_string()),
        )
    }
}

/// `nearby` as the list shows it for `typed`.
pub fn filter(nearby: &[String], typed: Option<String>) -> Vec<String> {
    match typed {
        None => nearby.to_vec(),
        Some(typed) => {
            let wanted = typed.trim().to_lowercase();
            nearby
                .iter()
                .filter(|label| label.to_lowercase().contains(&wanted))
                .cloned()
                .collect()
        }
    }
}

/// Where the panel goes for a pill at `pill` in a window `window` big:
/// under it, its right edge on the pill's, kept inside the window.
pub fn place(pill: Rect, height: f32, window: (f32, f32)) -> (f32, f32) {
    let margin = kit_menu::WINDOW_MARGIN;
    let x = (pill.right() - WIDTH).clamp(margin, (window.0 - margin - WIDTH).max(margin));
    let below = pill.bottom() + GAP;
    let y = if below + height <= window.1 - margin {
        below
    } else {
        (pill.y - GAP - height).max(margin)
    };
    (x, y)
}

/// The field's inks: its text and caret in the primary ink, a selection in
/// the theme's selection fill.
pub fn field_style(theme: &Theme) -> InputEditorStyle {
    let colour = |token| theme.color(token).rgba();
    InputEditorStyle {
        foreground: colour(Token::TextPrimary).into(),
        muted_foreground: colour(Token::TextMuted).into(),
        selection: colour(Token::SelectionBg).into(),
        caret: colour(Token::TextPrimary).into(),
        ..InputEditorStyle::default()
    }
}

impl MainWindow {
    /// Whether the picker is open from pane `pane`'s pill.
    pub(crate) fn picker_open_in(&self, pane: usize) -> bool {
        self.picker
            .as_ref()
            .is_some_and(|picker| picker.pane == pane)
    }

    /// Opens the picker for `doc` under the pill at `pill`.
    pub(crate) fn open_chronology(
        &mut self,
        pane: usize,
        doc: DocId,
        page: Entity<ProseView>,
        pill: Rect,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.end_chronology(true, false, window, cx);
        let focused = window.focused(cx);
        let from_floating = self.overlays.controller.floating().is_some();
        let Ok((transient, _)) =
            self.overlays
                .controller
                .open_transient(Transient::Popover, from_floating, focused)
        else {
            return;
        };
        // One surface at a time: an open menu goes.
        if let Some(menu) = self.overlays.menu.take() {
            drop(menu);
        }
        let session = self.session.read(cx);
        let before = session.chronology(doc);
        let nearby = session.nearby_chronology(doc);
        let field = cx.new(|cx| {
            let mut field = InputState::new(window, cx);
            field.set_value(before.clone().unwrap_or_default(), window, cx);
            field
        });
        let watch = cx.subscribe_in(
            &field,
            window,
            |this: &mut MainWindow, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    if let Some(picker) = this.picker.as_mut() {
                        picker.typed = true;
                        picker.highlighted = None;
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.end_chronology(true, true, window, cx),
                InputEvent::Blur | InputEvent::Focus => {}
            },
        );
        // Anything else in the window taking the focus writes the label;
        // another program taking the window's focus does not.
        let handle = field.focus_handle(cx);
        let left = cx.on_focus_out(&handle, window, |this: &mut MainWindow, _, window, cx| {
            if window.is_window_active() {
                this.end_chronology(true, false, window, cx);
            }
        });
        field.update(cx, |field, cx| {
            field.select_all(window, cx);
            field.focus(window, cx);
        });
        self.picker = Some(Picker {
            pane,
            doc,
            page,
            before,
            field,
            nearby,
            typed: false,
            highlighted: None,
            pill,
            transient,
            _watch: watch,
            _left: left,
        });
        cx.notify();
    }

    /// Closes the picker: with `commit` the highlighted row's label or the
    /// typed text is written to the scene it was opened for. With `refocus`
    /// the focus goes back where it was before the picker opened.
    pub(crate) fn end_chronology(
        &mut self,
        commit: bool,
        refocus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((picker, give_back)) = self.settle_chronology(commit, cx) else {
            return;
        };
        if refocus {
            match give_back {
                Some(focus) => window.focus(&focus, cx),
                None => {
                    let focus = picker.page.read(cx).focus_handle().clone();
                    window.focus(&focus, cx);
                }
            }
        }
        cx.notify();
    }

    /// Closes the picker without moving the focus, as a closing tab, window
    /// or program does: what the field holds is written.
    pub(crate) fn commit_chronology(&mut self, cx: &mut Context<Self>) {
        if self.settle_chronology(true, cx).is_some() {
            cx.notify();
        }
    }

    /// Takes the picker away, writing its label with `commit`; gives back
    /// the picker and where the focus was before it opened.
    fn settle_chronology(
        &mut self,
        commit: bool,
        cx: &mut Context<Self>,
    ) -> Option<(Picker, Option<gpui_kit::FocusHandle>)> {
        let picker = self.picker.take()?;
        let give_back = self.overlays.controller.close_transient(picker.transient);
        if commit {
            let rows = picker.shown(cx);
            let chosen = picker
                .highlighted
                .and_then(|index| rows.get(index).cloned())
                .unwrap_or_else(|| picker.field.read(cx).value().to_string());
            let label = estel_io::chronology::tidy(&chosen);
            if label != picker.before {
                let written = self.session.update(cx, |session, _| {
                    session.set_chronology(picker.doc, label.as_deref())
                });
                if let Err(error) = written {
                    eprintln!("estel: the day label was not written: {error}");
                }
            }
        }
        Some((picker, give_back))
    }

    fn step_chronology(&mut self, back: bool, cx: &mut Context<Self>) {
        let Some(picker) = self.picker.as_mut() else {
            return;
        };
        let count = filter(
            &picker.nearby,
            picker
                .typed
                .then(|| picker.field.read(cx).value().to_string()),
        )
        .len();
        // The shared menus' rule.
        picker.highlighted = kit_menu::step_in(count, picker.highlighted, back);
        cx.notify();
    }

    /// The open picker's panel.
    pub(crate) fn chronology_panel(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let picker = self.picker.as_ref()?;
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let style = field_style(&theme);
        // The field draws its text in the ink of the element round it.
        let ink = style.foreground;
        picker
            .field
            .update(cx, |field, _| field.set_editor_style(style));
        let rows = picker.shown(cx);
        let height = 2.0 * PADDING
            + FIELD
            + if rows.is_empty() {
                0.0
            } else {
                PADDING + rows.len() as f32 * ROW
            };
        let viewport = window.viewport_size();
        let (x, y) = place(
            picker.pill,
            height,
            (f32::from(viewport.width), f32::from(viewport.height)),
        );
        let accent = colour(Token::AccentPrimary);
        let field = div()
            .id("chronology-field")
            .relative()
            .h(px(FIELD))
            .flex()
            .items_center()
            .px(px(ROW_PADDING))
            .rounded(px(4.0))
            .bg(colour(Token::BgApp))
            .border_1()
            .border_color(accent)
            .child(
                div()
                    .absolute()
                    .top(px(-(1.0 + GLOW)))
                    .left(px(-(1.0 + GLOW)))
                    .right(px(-(1.0 + GLOW)))
                    .bottom(px(-(1.0 + GLOW)))
                    .rounded(px(4.0 + GLOW))
                    .border(px(GLOW))
                    .border_color(accent)
                    .opacity(GLOW_ALPHA),
            )
            .child(
                div()
                    .id("chronology-text")
                    .flex_1()
                    .min_w_0()
                    .text_color(ink)
                    .child(Input::new(&picker.field))
                    .test_support(),
            );
        let current = picker.before.clone();
        let list = rows.into_iter().enumerate().map(|(index, label)| {
            let lit = picker.highlighted == Some(index);
            let checked = current.as_deref() == Some(label.as_str());
            let (background, _) = kit_menu::row_tokens(lit);
            div()
                .id(("chronology-row", index))
                .role(Role::ListBoxOption)
                .aria_label(label.clone())
                .h(px(ROW))
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(ROW_PADDING))
                .rounded(px(kit_menu::ROW_RADIUS))
                .when_some(background, |row, token| row.bg(colour(token)))
                .hover(|style| style.bg(colour(Token::BgOverlayHover)))
                .text_color(colour(Token::TextPrimary))
                .child(div().flex_1().min_w_0().truncate().child(label))
                .children(checked.then(|| {
                    svg()
                        .flex_none()
                        .path(icons::path("check", Weight::Regular))
                        .size(px(CHECK))
                        .text_color(colour(Token::AccentPrimary))
                }))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(picker) = this.picker.as_mut() {
                        picker.highlighted = Some(index);
                    }
                    this.end_chronology(true, true, window, cx);
                }))
                .test_support()
        });
        Some(
            div()
                .id("chronology-picker")
                .role(Role::Dialog)
                .aria_label(shown::CHRONOLOGY)
                .key_context(CONTEXT)
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(WIDTH))
                .p(px(PADDING))
                .flex()
                .flex_col()
                .gap(px(PADDING))
                .rounded(px(RADIUS))
                .bg(colour(Token::BgOverlay))
                .border_1()
                .border_color(colour(Token::BorderOverlay))
                .shadow(overlay_shadow(&theme))
                .text_size(px(TEXT_SIZE))
                .occlude()
                .capture_key_down(cx.listener(
                    |this, event: &gpui_kit::KeyDownEvent, window, cx| {
                        let composing = this
                            .picker
                            .as_ref()
                            .is_some_and(|picker| picker.field.read(cx).is_composing());
                        if composing {
                            return;
                        }
                        match event.keystroke.key.as_str() {
                            "escape" => this.end_chronology(false, true, window, cx),
                            "down" => this.step_chronology(false, cx),
                            "up" => this.step_chronology(true, cx),
                            _ => return,
                        }
                        cx.stop_propagation();
                    },
                ))
                .child(field)
                .children(list)
                .test_support()
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(all: &[&str]) -> Vec<String> {
        all.iter().map(|label| (*label).to_owned()).collect()
    }

    #[test]
    fn the_list_is_whole_until_typing_then_holds_what_matches() {
        let nearby = labels(&["Day 13", "Day 14 — Dusk", "Night 2"]);
        assert_eq!(filter(&nearby, None), nearby);
        assert_eq!(
            filter(&nearby, Some("day".into())),
            labels(&["Day 13", "Day 14 — Dusk"])
        );
        assert_eq!(
            filter(&nearby, Some(" DUSK ".into())),
            labels(&["Day 14 — Dusk"])
        );
        assert!(filter(&nearby, Some("Week".into())).is_empty());
    }

    #[test]
    fn the_field_s_text_and_caret_are_the_primary_ink_in_every_theme() {
        use crate::theme::ThemeName;
        for name in ThemeName::ALL {
            let theme = Theme::new(name);
            let colour = |token| gpui_kit::Hsla::from(theme.color(token).rgba());
            let style = field_style(&theme);
            assert_eq!(style.foreground, colour(Token::TextPrimary), "{name:?}");
            assert_eq!(style.caret, colour(Token::TextPrimary), "{name:?}");
            assert_eq!(style.selection, colour(Token::SelectionBg), "{name:?}");
        }
    }

    #[test]
    fn the_panel_hangs_under_the_pill_and_stays_in_the_window() {
        let pill = Rect::new(900.0, 80.0, 120.0, 20.0);
        assert_eq!(place(pill, 100.0, (1200.0, 800.0)), (760.0, 106.0));
        // Too close to the left edge: kept inside.
        let left = Rect::new(10.0, 80.0, 60.0, 20.0);
        assert_eq!(
            place(left, 100.0, (1200.0, 800.0)).0,
            kit_menu::WINDOW_MARGIN
        );
        // No room below: above the pill.
        let low = Rect::new(900.0, 300.0, 120.0, 20.0);
        assert_eq!(place(low, 100.0, (1200.0, 400.0)).1, 300.0 - GAP - 100.0);
    }
}
