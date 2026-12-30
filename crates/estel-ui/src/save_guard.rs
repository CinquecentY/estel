//! What the window says about saving, and the one guard every way out of a
//! project goes through.
//!
//! The right of the status bar says `Saving…` while a write has taken more
//! than a second, `Couldn’t save · Retry` while any scene's last save
//! failed, `Crash recovery is off` while the journal cannot be written or
//! is far behind, and `Recovery pending · Review` while recovered text
//! waits.
//!
//! Closing the window, opening another project and making a new one first
//! save every changed scene. When a scene cannot be saved, a prompt asks:
//! `Retry Save` tries again and goes on once all is saved, `Close Anyway`
//! goes on with the unsaved text kept in the journal, `Cancel` stays. The
//! prompt says the text is in the journal only when all of it is.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use estel_assets::icons::{self, Weight};
use estel_workspace::overlay::Floating;
use gpui_kit::base::Placement;
use gpui_kit::{
    AnyElement, Context, FocusHandle, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, Task, TestSupportExt, Window, div, px, svg,
};

use crate::MainWindow;
use crate::kit::dialog::{AlertDialog, Press};
use crate::kit::tooltip::{self, TooltipText};
use crate::shown_text as shown;
use crate::theme::{ActiveTheme, Token};

/// How long a write runs before the status bar says `Saving…`.
pub const SAVING_AFTER: Duration = Duration::from_secs(1);
/// Between the parts of the save state.
pub const GAP: f32 = 6.0;
pub const ICON: f32 = 12.0;
pub const LINK_SIZE: f32 = 12.0;

/// What goes on once everything is saved, or the writer chose to go on
/// without it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AfterSave {
    /// The window closes.
    Close,
    /// The project in this folder opens in the window.
    Open(PathBuf),
    /// A new project is made, then opens.
    Create {
        parent: PathBuf,
        folder: String,
        title: String,
    },
}

/// The prompt while it shows.
pub struct SavePrompt {
    pub failed: usize,
    /// The journal holds the current text of every unsaved scene.
    pub kept: bool,
    pub then: AfterSave,
    give_back: Option<FocusHandle>,
    opened: Instant,
    reduced: bool,
}

impl MainWindow {
    /// Saves every changed scene before `then`. True when all is saved;
    /// otherwise the prompt shows and `then` waits for its answer.
    pub(crate) fn save_or_ask(
        &mut self,
        then: AfterSave,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.save_prompt.is_some() {
            return false;
        }
        if self.session.read(cx).folder().is_none() {
            return true;
        }
        self.settle_naming_on_close(cx);
        self.commit_chronology(cx);
        if self.save_changes(cx) {
            return true;
        }
        self.ask_about_unsaved(then, window, cx);
        false
    }

    /// Shows the prompt about the scenes that could not be saved; `then`
    /// waits for its answer.
    pub(crate) fn ask_about_unsaved(
        &mut self,
        then: AfterSave,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // One floating window at a time: the recovery window goes as `Esc`
        // would take it, every copy kept.
        if self.recovery.is_some() {
            self.decide_later(window, cx);
        }
        let kept = self.journal_takes_unsaved(cx);
        let failed = self.session.read(cx).save_state().failed.len().max(1);
        self.close_menu(cx);
        self.overlays.controller.open_floating(Floating::Dialog);
        gpui_kit::base::apply_system_reduce_motion(cx);
        // The ring shows once a key moves the focus, as everywhere.
        self.hide_ring(cx);
        self.save_prompt = Some(SavePrompt {
            failed,
            kept,
            then,
            give_back: window.focused(cx),
            opened: Instant::now(),
            reduced: cx.reduce_motion(),
        });
        window.focus(&self.overlays.dialog.primary, cx);
        cx.notify();
    }

    /// Sends the text of every unsaved scene to the journal and waits for
    /// it: whether the journal now holds all of it.
    fn journal_takes_unsaved(&mut self, cx: &mut Context<Self>) -> bool {
        self.session.update(cx, |session, _| {
            session.mirror_unsaved();
            session.wait_for_writes();
            session.journal_holds_unsaved()
        })
    }

    /// `Cancel`: the project stays open as it was.
    pub(crate) fn save_prompt_cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = self.save_prompt.take() else {
            return;
        };
        self.overlays.controller.close_floating();
        match prompt.give_back {
            Some(focus) => window.focus(&focus, cx),
            None => self.focus_page(window, cx),
        }
        cx.notify();
    }

    /// `Retry Save`: once all is saved, what waited goes on; otherwise the
    /// prompt stays with the new count.
    pub(crate) fn save_prompt_retry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.save_prompt.is_none() {
            return;
        }
        if self.save_changes(cx) {
            if let Some(prompt) = self.save_prompt.take() {
                self.overlays.controller.close_floating();
                self.go_on(prompt.then, window, cx);
            }
        } else {
            let kept = self.journal_takes_unsaved(cx);
            let failed = self.session.read(cx).save_state().failed.len().max(1);
            if let Some(prompt) = self.save_prompt.as_mut() {
                prompt.failed = failed;
                prompt.kept = kept;
            }
            cx.notify();
        }
    }

    /// `Close Anyway`: what waited goes on; the unsaved text stays in the
    /// journal.
    pub(crate) fn save_prompt_anyway(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(prompt) = self.save_prompt.take() {
            self.overlays.controller.close_floating();
            self.go_on(prompt.then, window, cx);
        }
    }

    fn go_on(&mut self, then: AfterSave, window: &mut Window, cx: &mut Context<Self>) {
        match then {
            AfterSave::Close => {
                self.close_project(cx);
                window.remove_window();
            }
            AfterSave::Open(folder) => self.open_folder_saved(folder, window, cx),
            AfterSave::Create {
                parent,
                folder,
                title,
            } => self.create_project_saved(&parent, &folder, &title, window, cx),
        }
    }

    /// The prompt, while it shows.
    pub(crate) fn save_prompt_surface(
        &self,
        top: f32,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let prompt = self.save_prompt.as_ref()?;
        let this = cx.entity().downgrade();
        let act = |act: fn(&mut MainWindow, &mut Window, &mut Context<MainWindow>)| {
            let this = this.clone();
            Rc::new(move |window: &mut Window, cx: &mut gpui_kit::App| {
                let _ = this.update(cx, |main, cx| act(main, window, cx));
            }) as Press
        };
        Some(AlertDialog {
            title: shown::couldnt_save_files(prompt.failed).into(),
            body: if prompt.kept {
                shown::KEPT_IN_JOURNAL
            } else {
                shown::NOT_IN_JOURNAL
            }
            .into(),
            cancel_label: shown::CANCEL.into(),
            middle: Some((shown::CLOSE_ANYWAY.into(), act(Self::save_prompt_anyway))),
            primary_label: shown::RETRY_SAVE.into(),
            focus: self.overlays.dialog.clone(),
            ring: self.keyboard_ring,
            top,
            opened: prompt.opened,
            reduced: prompt.reduced,
            on_cancel: act(Self::save_prompt_cancel),
            on_primary: act(Self::save_prompt_retry),
        })
    }

    /// Saves every changed scene without waiting for the writes: `Ctrl+S`
    /// and `Retry`. The writes go in order with autosave; only a close
    /// waits for them.
    pub(crate) fn save_in_background(&mut self, cx: &mut Context<Self>) {
        let pages: Vec<_> = self.panes.views().map(|(_, page)| page.clone()).collect();
        for page in pages {
            page.update(cx, |prose, cx| prose.settle_composition(cx));
        }
        self.session
            .update(cx, |session, cx| session.save_dirty_in_background(cx));
        cx.notify();
    }

    /// Draws the window again when a write that is under way reaches the
    /// second after which the status bar says so.
    pub(crate) fn watch_saving(&mut self, cx: &mut Context<Self>) {
        let Some(since) = self.session.read(cx).save_state().saving_since else {
            self.saving_tick = None;
            return;
        };
        let left = SAVING_AFTER.saturating_sub(since.elapsed());
        if left.is_zero() || self.saving_tick.is_some() {
            return;
        }
        self.saving_tick = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(left).await;
            let _ = this.update(cx, |main, cx| {
                main.saving_tick = None;
                cx.notify();
            });
        }));
    }

    /// The right of the status bar: the save state, then recovered text
    /// that waits. Nothing when there is nothing to say.
    pub(crate) fn save_state_items(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let session = self.session.read(cx);
        let state = session.save_state();
        let mut parts: Vec<AnyElement> = Vec::new();
        if !state.failed.is_empty() {
            let titles: Vec<String> = state
                .failed
                .iter()
                .filter_map(|doc| session.store().get(*doc).map(|open| open.title()))
                .collect();
            let tip = shown::couldnt_save_titles(&titles);
            let (layer, leave) = (self.tooltips.clone(), self.tooltips.clone());
            let bar = self.layout.status_bar;
            let this = cx.entity().downgrade();
            parts.push(
                div()
                    .id("status-save-failed")
                    .role(Role::Label)
                    .aria_label(SharedString::from(tip.clone()))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .text_color(colour(Token::DiagError))
                    .child(
                        svg()
                            .flex_none()
                            .path(icons::path("warning-circle", Weight::Regular))
                            .size(px(ICON))
                            .text_color(colour(Token::DiagError)),
                    )
                    .child(shown::COULDNT_SAVE)
                    .on_hover(move |hovered, window, cx| {
                        if *hovered {
                            tooltip::show(
                                &layer,
                                TooltipText::plain(tip.clone()),
                                tooltip::rect(bar.x + bar.width - 260.0, bar.y, 120.0, bar.height),
                                Placement::Top,
                                4.0,
                                window,
                                cx,
                            );
                        } else {
                            tooltip::leave(&leave, window, cx);
                        }
                    })
                    .test_support()
                    .into_any_element(),
            );
            parts.push(
                link("status-retry", shown::RETRY, colour(Token::DiagError))
                    .on_click(move |_, _, cx| {
                        let _ = this.update(cx, |main, cx| main.save_in_background(cx));
                    })
                    .test_support()
                    .into_any_element(),
            );
        } else if state
            .saving_since
            .is_some_and(|since| since.elapsed() >= SAVING_AFTER)
        {
            parts.push(
                div()
                    .id("status-saving")
                    .role(Role::Label)
                    .aria_label(shown::SAVING)
                    .text_color(colour(Token::TextMuted))
                    .child(shown::SAVING)
                    .test_support()
                    .into_any_element(),
            );
        }
        if session.recovery_off(Instant::now()) {
            if !parts.is_empty() {
                parts.push(dot(colour(Token::TextMuted)));
            }
            parts.push(self.recovery_off_item(colour(Token::DiagWarn)));
        }
        if !session.recovery().is_empty() && self.recovery.is_none() {
            if !parts.is_empty() {
                parts.push(dot(colour(Token::TextMuted)));
            }
            let this = cx.entity().downgrade();
            parts.push(
                div()
                    .id("status-recovery")
                    .role(Role::Label)
                    .aria_label(shown::RECOVERY_PENDING)
                    .text_color(colour(Token::TextSecondary))
                    .child(shown::RECOVERY_PENDING)
                    .test_support()
                    .into_any_element(),
            );
            parts.push(dot(colour(Token::TextMuted)));
            parts.push(
                link("status-review", shown::REVIEW, colour(Token::TextSecondary))
                    .on_click(move |_, window, cx| {
                        let _ = this.update(cx, |main, cx| main.open_recovery(window, cx));
                    })
                    .test_support()
                    .into_any_element(),
            );
        }
        if parts.is_empty() {
            return None;
        }
        Some(
            div()
                .id("status-save-state")
                .flex_none()
                .h_full()
                .flex()
                .items_center()
                .gap(px(GAP))
                .children(parts)
                .test_support()
                .into_any_element(),
        )
    }
}

impl MainWindow {
    /// `Crash recovery is off`, with the reason as its tooltip.
    fn recovery_off_item(&self, ink: gpui_kit::Rgba) -> AnyElement {
        let (layer, leave) = (self.tooltips.clone(), self.tooltips.clone());
        let bar = self.layout.status_bar;
        div()
            .id("status-recovery-off")
            .role(Role::Label)
            .aria_label(SharedString::from(format!(
                "{}. {}",
                shown::RECOVERY_OFF,
                shown::RECOVERY_OFF_TIP
            )))
            .flex()
            .items_center()
            .gap(px(4.0))
            .text_color(ink)
            .child(
                svg()
                    .flex_none()
                    .path(icons::path("warning-circle", Weight::Regular))
                    .size(px(ICON))
                    .text_color(ink),
            )
            .child(shown::RECOVERY_OFF)
            .on_hover(move |hovered, window, cx| {
                if *hovered {
                    tooltip::show(
                        &layer,
                        TooltipText::plain(shown::RECOVERY_OFF_TIP),
                        tooltip::rect(bar.x + bar.width - 300.0, bar.y, 160.0, bar.height),
                        Placement::Top,
                        4.0,
                        window,
                        cx,
                    );
                } else {
                    tooltip::leave(&leave, window, cx);
                }
            })
            .test_support()
            .into_any_element()
    }
}

/// An underlined word in Inter that does something when pressed.
fn link(
    id: &'static str,
    label: &'static str,
    ink: gpui_kit::Rgba,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .role(Role::Link)
        .aria_label(label)
        .font_family(crate::UI_FONT)
        .text_size(px(LINK_SIZE))
        .text_color(ink)
        .underline()
        .cursor_pointer()
        .child(label)
}

fn dot(ink: gpui_kit::Rgba) -> AnyElement {
    div()
        .text_color(ink)
        .child(shown::COUNT_DOT)
        .into_any_element()
}

/// Keeps a background task alive with the window; nothing else.
pub(crate) type Tick = Option<Task<()>>;
