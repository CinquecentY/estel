//! The window that offers unsaved text back after Estel stopped without
//! closing: the recovered files on the left, the selected one's changes
//! word by word on the right, and Restore or Discard for it. Nothing
//! changes until one of them is pressed; `Esc` and `×` decide later and
//! keep every copy.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use estel_core::diff::{self, Kind, WordDiff};
use estel_io::journal::{self, Offered, body_of};
use estel_workspace::overlay::Floating;
use gpui_kit::base::Dialog;
use gpui_kit::{
    AnyElement, App, Context, FocusHandle, FontWeight, HighlightStyle, InteractiveElement,
    IntoElement, ParentElement, Role, SharedString, StatefulInteractiveElement, StrikethroughStyle,
    Styled, StyledText, TestSupportExt, Window, div, px, svg,
};

use crate::kit::dialog::{ButtonKind, Press, button, dialog_opacity};
use crate::kit::menu::overlay_shadow;
use crate::kit::ring;
use crate::kit::toast::ToastContent;
use crate::kit::tooltip::{self, TooltipText};
use crate::prose::layout::MONO_FONT;
use crate::shown_text as shown;
use crate::theme::{ActiveTheme, Token};
use crate::{MainWindow, UI_FONT};
use estel_assets::icons::{self, Weight};
use gpui_kit::base::Placement;

pub const WIDTH: f32 = 900.0;
pub const HEIGHT: f32 = 580.0;
pub const RADIUS: f32 = 8.0;
pub const HEADER: f32 = 40.0;
pub const FOOTER: f32 = 28.0;
pub const NAV_WIDTH: f32 = 200.0;
pub const ROW_HEIGHT: f32 = 44.0;
pub const CLOSE_SIZE: f32 = 28.0;
pub const TEXT_SIZE: f32 = 13.0;
pub const SMALL: f32 = 12.0;
pub const HEADING: f32 = 15.0;
pub const META: f32 = 11.5;
pub const DIFF_SIZE: f32 = 14.0;
pub const DIFF_LINE: f32 = 1.7;

/// The window while it is open.
pub struct RecoveryWindow {
    pub selected: usize,
    pub focus: RecoveryFocus,
    give_back: Option<FocusHandle>,
    /// The changes of the selected copy, by its file.
    shown: Option<(PathBuf, Rc<WordDiff>)>,
    opened: Instant,
    reduced: bool,
}

/// The window's keyboard stops, in their `Tab` order.
#[derive(Clone)]
pub struct RecoveryFocus {
    pub host: FocusHandle,
    pub list: FocusHandle,
    pub restore: FocusHandle,
    pub discard: FocusHandle,
    pub close: FocusHandle,
}

impl RecoveryFocus {
    fn new(cx: &mut App) -> Self {
        Self {
            host: cx.focus_handle(),
            list: cx.focus_handle().tab_stop(true).tab_index(1),
            restore: cx.focus_handle().tab_stop(true).tab_index(2),
            discard: cx.focus_handle().tab_stop(true).tab_index(3),
            close: cx.focus_handle().tab_stop(true).tab_index(4),
        }
    }
}

impl MainWindow {
    /// The family the window sets the text it offers back in: the pages'
    /// own. Its size and line height are its own and never change.
    pub fn recovered_family(&self) -> SharedString {
        self.look.family.clone()
    }

    /// What a project that just opened left behind: the toast for journal
    /// files set aside, and the window when there is text to offer back.
    pub(crate) fn offer_recovery(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let damaged = self.session.update(cx, |session, _| session.take_damaged());
        if !damaged.is_empty() {
            let titles: Vec<Option<String>> = damaged
                .iter()
                .map(|file| self.title_of_scene(&file.name, cx))
                .collect();
            let content = ToastContent {
                text: shown::damaged_toast(&titles).into(),
                links: Vec::new(),
                offers_undo: false,
            };
            self.overlays
                .toast
                .update(cx, |toast, cx| toast.show(content, window, cx));
        }
        if !self.session.read(cx).recovery().is_empty() {
            self.open_recovery(window, cx);
        }
    }

    fn title_of_scene(&self, id: &str, cx: &App) -> Option<String> {
        self.session.read(cx).scene_title(id)
    }

    /// Opens the window with the first file selected and focused. Nothing
    /// opens while another dialog is up.
    pub(crate) fn open_recovery(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.recovery.is_some()
            || self.overlays.controller.floating().is_some()
            || self.session.read(cx).recovery().is_empty()
        {
            return;
        }
        self.close_menu(cx);
        self.overlays.controller.open_floating(Floating::Dialog);
        gpui_kit::base::apply_system_reduce_motion(cx);
        // The ring shows once a key moves the focus, as everywhere.
        self.hide_ring(cx);
        let focus = RecoveryFocus::new(cx);
        let give_back = window.focused(cx);
        window.focus(&focus.list, cx);
        self.recovery = Some(RecoveryWindow {
            selected: 0,
            focus,
            give_back,
            shown: None,
            opened: Instant::now(),
            reduced: cx.reduce_motion(),
        });
        cx.notify();
    }

    /// `Esc`, `×`: the window goes and every copy stays, for the next
    /// open or `Review`.
    pub(crate) fn decide_later(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.recovery.take() else {
            return;
        };
        self.overlays.controller.close_floating();
        match open.give_back {
            Some(focus) => window.focus(&focus, cx),
            None => self.focus_page(window, cx),
        }
        cx.notify();
    }

    /// `Restore Recovered Text` for the selected copy. A scene made for it
    /// shows in the tree and in every open page that holds it, as a new
    /// scene does. When it fails, the window stays with the copy listed.
    pub(crate) fn restore_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.recovery.as_ref().map(|open| open.selected) else {
            return;
        };
        let session = self.session.read(cx);
        let made_new = session
            .recovery()
            .get(index)
            .is_some_and(|offered| session.doc_of_entry(&offered.entry).is_none());
        let result = self
            .session
            .update(cx, |session, cx| session.restore(index, Instant::now(), cx));
        if made_new {
            self.tree_changed();
            self.pages_take_new_scene(cx);
        }
        match result {
            Ok(doc) => {
                self.tree_scene_changed(doc, cx);
                self.after_choice(window, cx);
            }
            Err(error) => {
                eprintln!("estel: {error}");
                if let Some(open) = self.recovery.as_mut() {
                    open.shown = None;
                    window.focus(&open.focus.list, cx);
                }
                cx.notify();
            }
        }
    }

    /// `Discard` for the selected copy: its file goes, the scene stays.
    pub(crate) fn discard_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.recovery.as_ref().map(|open| open.selected) else {
            return;
        };
        match self.session.update(cx, |session, _| session.discard(index)) {
            Ok(()) => self.after_choice(window, cx),
            Err(error) => eprintln!("estel: {error}"),
        }
    }

    /// The next copy is selected; with none left the window goes.
    fn after_choice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let left = self.session.read(cx).recovery().len();
        if left == 0 {
            self.decide_later(window, cx);
            return;
        }
        if let Some(open) = self.recovery.as_mut() {
            open.selected = open.selected.min(left - 1);
            open.shown = None;
            window.focus(&open.focus.list, cx);
        }
        cx.notify();
    }

    fn select_recovered(&mut self, index: usize, cx: &mut Context<Self>) {
        let count = self.session.read(cx).recovery().len();
        if let Some(open) = self.recovery.as_mut()
            && index < count
            && open.selected != index
        {
            open.selected = index;
            open.shown = None;
            cx.notify();
        }
    }

    /// The changes of the selected copy against the scene as it is.
    fn changes_shown(&mut self, cx: &mut Context<Self>) -> Option<(Offered, Rc<WordDiff>)> {
        let open = self.recovery.as_ref()?;
        let session = self.session.read(cx);
        let offered = session.recovery().get(open.selected)?.clone();
        if let Some((file, changes)) = &open.shown
            && *file == offered.file
        {
            return Some((offered, changes.clone()));
        }
        let before = session
            .doc_of_entry(&offered.entry)
            .and_then(|doc| session.body_now(doc))
            .unwrap_or_default();
        let changes = Rc::new(diff::words(&before, &body_of(&offered.entry.text)));
        if let Some(open) = self.recovery.as_mut() {
            open.shown = Some((offered.file.clone(), changes.clone()));
        }
        Some((offered, changes))
    }

    /// The name a copy is listed by: the tree's label of its scene, or the
    /// title its text names.
    fn recovered_name(&self, offered: &Offered, cx: &App) -> String {
        let session = self.session.read(cx);
        if let Some(label) = session
            .doc_of_entry(&offered.entry)
            .and_then(|doc| session.scene_label(doc))
        {
            return label;
        }
        estel_core::SceneDoc::parse(&offered.entry.text)
            .ok()
            .and_then(|doc| doc.frontmatter.and_then(|front| front.meta.title))
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| shown::UNTITLED_SCENE.to_owned())
    }

    /// The window, while it is open.
    pub(crate) fn recovery_surface(
        &mut self,
        top: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let changes = self.changes_shown(cx);
        let open = self.recovery.as_ref()?;
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let since = Instant::now().saturating_duration_since(open.opened);
        let opacity = dialog_opacity(since, open.reduced);
        if opacity < 1.0 {
            window.request_animation_frame();
        }
        let focus = open.focus.clone();
        let selected = open.selected;
        let this = cx.entity().downgrade();
        let press = |act: fn(&mut MainWindow, &mut Window, &mut Context<MainWindow>)| -> Press {
            let this = this.clone();
            Rc::new(move |window, cx| {
                let _ = this.update(cx, |main, cx| act(main, window, cx));
            })
        };
        let offered: Vec<Offered> = self.session.read(cx).recovery().to_vec();

        // The header: the icon, the title and `×`.
        let close = press(Self::decide_later);
        let ring_shows = self.keyboard_ring;
        let close_focused = ring_shows && focus.close.is_focused(window);
        let header = div()
            .h(px(HEADER))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.0))
            .pl(px(14.0))
            .pr(px(8.0))
            .border_b_1()
            .border_color(colour(Token::BorderSubtle))
            .child(
                svg()
                    .flex_none()
                    .path(icons::path("lifebuoy", Weight::Regular))
                    .size(px(16.0))
                    .text_color(colour(Token::TextSecondary)),
            )
            .child(
                div()
                    .id("recovery-title")
                    .role(Role::Heading)
                    .aria_label(shown::RECOVER_TITLE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colour(Token::TextPrimary))
                    .child(shown::RECOVER_TITLE)
                    .test_support(),
            )
            .child(div().flex_1())
            .child({
                let (close, space) = (close.clone(), close.clone());
                let (layer, leave) = (self.tooltips.clone(), self.tooltips.clone());
                let viewport = window.viewport_size();
                let left = (f32::from(viewport.width) - WIDTH) / 2.0;
                let surface_top = top + ((f32::from(viewport.height) - top) - HEIGHT) / 2.0;
                let place = tooltip::rect(
                    left + WIDTH - 8.0 - CLOSE_SIZE,
                    surface_top + (HEADER - CLOSE_SIZE) / 2.0,
                    CLOSE_SIZE,
                    CLOSE_SIZE,
                );
                div()
                    .id("recovery-close")
                    .role(Role::Button)
                    .aria_label(shown::DECIDE_LATER)
                    .on_hover(move |hovered, window, cx| {
                        if *hovered {
                            tooltip::show(
                                &layer,
                                TooltipText::plain(shown::DECIDE_LATER_HINT),
                                place,
                                Placement::Bottom,
                                4.0,
                                window,
                                cx,
                            );
                        } else {
                            tooltip::leave(&leave, window, cx);
                        }
                    })
                    .relative()
                    .w(px(CLOSE_SIZE))
                    .h(px(CLOSE_SIZE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.0))
                    .hover(|style| style.bg(colour(Token::BgHover)))
                    .child(
                        svg()
                            .path(icons::path("x", Weight::Regular))
                            .size(px(14.0))
                            .text_color(colour(Token::TextSecondary)),
                    )
                    .children(close_focused.then(|| ring::found(colour(Token::AccentPrimary), 4.0)))
                    .track_focus(&focus.close)
                    .on_key_down(move |event, window, cx| {
                        if event.keystroke.key == "space" {
                            cx.stop_propagation();
                            space(window, cx);
                        }
                    })
                    .on_click(move |_, window, cx| close(window, cx))
                    .test_support()
            });

        // The list of recovered files.
        let list_focused = ring_shows && focus.list.is_focused(window);
        let rows: Vec<AnyElement> = offered
            .iter()
            .enumerate()
            .map(|(index, copy)| {
                let several = offered
                    .iter()
                    .filter(|other| other.entry.doc_id == copy.entry.doc_id)
                    .count()
                    > 1;
                let time = several
                    .then(|| journal::written_clock(&copy.entry))
                    .flatten();
                let name = self.recovered_name(copy, cx);
                let chosen = index == selected;
                let this = this.clone();
                div()
                    .id(("recovery-row", index))
                    .role(Role::ListItem)
                    .aria_label(SharedString::from(name.clone()))
                    .aria_selected(chosen)
                    .relative()
                    .w_full()
                    .min_h(px(ROW_HEIGHT))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(4.0))
                    .text_color(colour(Token::TextPrimary))
                    .when_selected(chosen, colour(Token::BgActive))
                    .hover(|style| style.bg(colour(Token::BgHover)))
                    .child(
                        svg()
                            .flex_none()
                            .path(icons::path("file-text", Weight::Regular))
                            .size(px(16.0))
                            .text_color(colour(Token::TextSecondary)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .min_w_0()
                            .child(
                                div()
                                    .font_weight(if chosen {
                                        FontWeight::MEDIUM
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .truncate()
                                    .child(name),
                            )
                            .child(
                                div()
                                    .text_size(px(SMALL))
                                    .text_color(colour(Token::TextSecondary))
                                    .child(shown::edited_line(time.as_deref())),
                            ),
                    )
                    .children(
                        (chosen && list_focused)
                            .then(|| ring::found(colour(Token::AccentPrimary), 4.0)),
                    )
                    .on_click(move |_, window, cx| {
                        let _ = this.update(cx, |main, cx| {
                            main.select_recovered(index, cx);
                            if let Some(open) = &main.recovery {
                                window.focus(&open.focus.list, cx);
                            }
                        });
                    })
                    .test_support()
                    .into_any_element()
            })
            .collect();
        let keys = this.clone();
        let count = offered.len();
        let nav = div()
            .id("recovery-list")
            .role(Role::List)
            .aria_label(shown::RECOVERED_FILES)
            .w(px(NAV_WIDTH))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .px(px(8.0))
            .py(px(12.0))
            .border_r_1()
            .border_color(colour(Token::BorderSubtle))
            .bg(colour(Token::BgSidebar))
            .overflow_y_scroll()
            .track_focus(&focus.list)
            .on_key_down(move |event, _, cx| {
                let step: isize = match event.keystroke.key.as_str() {
                    "up" => -1,
                    "down" => 1,
                    _ => return,
                };
                cx.stop_propagation();
                let _ = keys.update(cx, |main, cx| {
                    // Taken here, the key reaches no other watcher: it
                    // moves the focus all the same.
                    main.keyboard_ring = true;
                    let at = main.recovery.as_ref().map_or(0, |open| open.selected);
                    let next = at.saturating_add_signed(step).min(count.saturating_sub(1));
                    main.select_recovered(next, cx);
                });
            })
            .child(
                div()
                    .id("recovery-files")
                    .role(Role::Heading)
                    .aria_label(SharedString::from(
                        shown::recovered_files(count).to_uppercase(),
                    ))
                    .test_support()
                    .px(px(8.0))
                    .pb(px(6.0))
                    .text_size(px(SMALL))
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(px(16.0))
                    .text_color(colour(Token::TextMuted))
                    .child(shown::recovered_files(count).to_uppercase()),
            )
            .children(rows)
            .test_support();

        // The selected copy: what changed, and the two choices.
        let mut content = div()
            .id("recovery-content")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .pt(px(18.0))
            .px(px(22.0))
            .pb(px(20.0))
            .child(
                div()
                    .id("recovery-heading")
                    .role(Role::Heading)
                    .aria_label(shown::CLOSED_UNEXPECTEDLY)
                    .test_support()
                    .text_size(px(HEADING))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colour(Token::TextPrimary))
                    .child(shown::CLOSED_UNEXPECTEDLY),
            )
            .child(
                div()
                    .id("recovery-sentence")
                    .role(Role::Label)
                    .aria_label(shown::NOTHING_CHANGES)
                    .test_support()
                    .mt(px(4.0))
                    .mb(px(16.0))
                    .text_size(px(SMALL))
                    .text_color(colour(Token::TextSecondary))
                    .child(shown::NOTHING_CHANGES),
            );
        if let Some((copy, changes)) = changes {
            let session = self.session.read(cx);
            let file = session
                .doc_of_entry(&copy.entry)
                .and_then(|doc| session.store().get(doc).map(|open| open.path.clone()));
            let saved = file
                .as_deref()
                .map(|file| journal::file_clock(file).unwrap_or_default());
            let recovered = journal::written_clock(&copy.entry).unwrap_or_default();
            let (added, removed) = shown::word_changes(changes.added, changes.removed);
            let meta = shown::recovered_line(&recovered, saved.as_deref());
            let spoken = format!("{meta}{added}{}{removed}", shown::WORDS_BETWEEN);
            content = content
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(10.0))
                        .mb(px(8.0))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colour(Token::TextPrimary))
                                .child(self.recovered_name(&copy, cx)),
                        )
                        .child(
                            div()
                                .id("recovery-meta")
                                .role(Role::Label)
                                .aria_label(SharedString::from(spoken))
                                .font_family(MONO_FONT)
                                .text_size(px(META))
                                .text_color(colour(Token::TextSecondary))
                                .child(meta)
                                .child(div().text_color(colour(Token::DiffAddText)).child(added))
                                .child(shown::WORDS_BETWEEN)
                                .child(div().text_color(colour(Token::DiffDelText)).child(removed))
                                .flex()
                                .test_support(),
                        ),
                )
                .child(diff_box(&changes, self.recovered_family(), &theme));
        }
        let restore = press(Self::restore_selected);
        let discard = press(Self::discard_selected);
        content = content
            .child(
                div()
                    .mt(px(14.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(button(
                        "recovery-restore",
                        shown::RESTORE_RECOVERED.into(),
                        ButtonKind::Primary,
                        &focus.restore,
                        ring_shows,
                        &theme,
                        window,
                        restore.clone(),
                    ))
                    .child(button(
                        "recovery-discard",
                        shown::DISCARD.into(),
                        ButtonKind::Secondary,
                        &focus.discard,
                        ring_shows,
                        &theme,
                        window,
                        discard.clone(),
                    )),
            )
            .child(
                div()
                    .id("recovery-hint")
                    .role(Role::Label)
                    .aria_label(shown::DISCARD_HINT)
                    .test_support()
                    .mt(px(12.0))
                    .text_size(px(SMALL))
                    .text_color(colour(Token::TextSecondary))
                    .child(shown::DISCARD_HINT),
            );

        let footer = div()
            .id("recovery-footer")
            .role(Role::Label)
            .aria_label(shown::ESC_TO_DECIDE_LATER)
            .test_support()
            .h(px(FOOTER))
            .flex_none()
            .flex()
            .items_center()
            .px(px(14.0))
            .border_t_1()
            .border_color(colour(Token::BorderSubtle))
            .text_size(px(SMALL))
            .text_color(colour(Token::TextMuted))
            .child(shown::ESC_TO_DECIDE_LATER);

        let surface = div()
            .id("recovery")
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(RADIUS))
            .bg(colour(Token::BgOverlay))
            .border_1()
            .border_color(colour(Token::BorderOverlay))
            .shadow(overlay_shadow(&theme))
            .font_family(UI_FONT)
            .text_size(px(TEXT_SIZE))
            .text_color(colour(Token::TextPrimary))
            .opacity(opacity)
            .child(header)
            .child(div().flex_1().min_h_0().flex().child(nav).child(content))
            .child(footer)
            .test_support();
        let viewport = window.viewport_size();
        let height = (f32::from(viewport.height) - top).max(0.0);
        let escape = close.clone();
        let enter = (restore, discard, close);
        Some(
            Dialog::new(cx)
                .focus_handle(focus.host.clone())
                .accessibility_label(SharedString::from(shown::RECOVER_TITLE))
                .close_on_backdrop_press(false)
                .backdrop(div().size_full().bg(colour(Token::BackdropDim)))
                .on_cancel(move |_, window, cx| {
                    escape(window, cx);
                    false
                })
                // Enter follows the button that has the focus; on the list
                // it does nothing.
                .on_ok(move |_, window, cx| {
                    if focus.restore.is_focused(window) {
                        (enter.0)(window, cx);
                    } else if focus.discard.is_focused(window) {
                        (enter.1)(window, cx);
                    } else if focus.close.is_focused(window) {
                        (enter.2)(window, cx);
                    }
                    false
                })
                .top(px(top))
                .h(px(height))
                .child(surface)
                .into_any_element(),
        )
    }
}

/// The changed paragraphs as plain body text, what went struck through on
/// its red, what came on its green.
fn diff_box(
    changes: &WordDiff,
    family: gpui_kit::SharedString,
    theme: &crate::theme::Theme,
) -> impl IntoElement {
    let colour = |token| theme.color(token).rgba();
    let paragraphs: Vec<AnyElement> = changes
        .paragraphs
        .iter()
        .enumerate()
        .map(|(index, pieces)| {
            let mut text = String::new();
            let mut marks = Vec::new();
            for piece in pieces {
                let start = text.len();
                // A paragraph is shown as one run of text: its line ends
                // are spaces, and nothing trails at its end.
                text.push_str(&piece.text.replace('\n', " "));
                let style = match piece.kind {
                    Kind::Same => continue,
                    Kind::Removed => HighlightStyle {
                        color: Some(colour(Token::DiffDelText).into()),
                        background_color: Some(colour(Token::DiffDelBg).into()),
                        strikethrough: Some(StrikethroughStyle {
                            thickness: px(1.0),
                            color: Some(colour(Token::DiffDelText).into()),
                        }),
                        ..HighlightStyle::default()
                    },
                    Kind::Added => HighlightStyle {
                        color: Some(colour(Token::DiffAddText).into()),
                        background_color: Some(colour(Token::DiffAddBg).into()),
                        ..HighlightStyle::default()
                    },
                };
                marks.push((start..text.len(), style));
            }
            let end = text.trim_end().len();
            text.truncate(end);
            for (range, _) in &mut marks {
                range.end = range.end.min(end);
                range.start = range.start.min(range.end);
            }
            marks.retain(|(range, _)| !range.is_empty());
            div()
                .id(("recovery-paragraph", index))
                .when_not_first(index, 0.8 * DIFF_SIZE)
                .child(StyledText::new(text).with_highlights(marks))
                .into_any_element()
        })
        .collect();
    div()
        .id("recovery-diff")
        .role(Role::Group)
        .aria_label(shown::RECOVERED_TEXT)
        .border_1()
        .border_color(colour(Token::BorderSubtle))
        .rounded(px(6.0))
        .bg(colour(Token::BgCanvas))
        .py(px(14.0))
        .px(px(18.0))
        .font_family(family)
        .text_size(px(DIFF_SIZE))
        .line_height(px(DIFF_SIZE * DIFF_LINE))
        .text_color(colour(Token::TextPrimary))
        .children(paragraphs)
        .test_support()
}

trait RecoveryStyle: Styled + Sized {
    fn when_selected(self, selected: bool, fill: gpui_kit::Rgba) -> Self {
        if selected { self.bg(fill) } else { self }
    }

    fn when_not_first(self, index: usize, gap: f32) -> Self {
        if index > 0 { self.mt(px(gap)) } else { self }
    }
}

impl<T: Styled + Sized> RecoveryStyle for T {}
