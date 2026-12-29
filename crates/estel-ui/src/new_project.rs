//! The New Project dialog: a name, the folder it goes in, and a live check
//! that the project's folder is free. Nothing is written until `Create
//! Project`; `Esc`, `Cancel` and the `×` close it and make nothing.

use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use estel_assets::icons::{self, Weight};
use estel_io::paths::safe_name;
use estel_io::scaffold::{self, FolderState};
use estel_workspace::overlay::Floating;
use gpui_kit::base::Dialog;
use gpui_kit::base::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, AppContext, Context, Entity, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, ParentElement, PathPromptOptions, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, TestSupportExt, Window, div, px, svg,
};

use crate::MainWindow;
use crate::kit::dialog::{self as kit_dialog, ButtonKind, Press, dialog_opacity};
use crate::kit::{field as kit_field, menu::overlay_shadow, ring};
use crate::launcher::MONO_FONT;
use crate::save_guard::AfterSave;
use crate::shown_text as shown;
use crate::theme::{ActiveTheme, Token, tinted};

/// Sizes as the design draws them.
pub const HEADER: f32 = 40.0;
pub const HEADER_LEFT: f32 = 16.0;
pub const HEADER_RIGHT: f32 = 8.0;
pub const CLOSE: f32 = 28.0;
pub const CLOSE_ICON: f32 = 16.0;
pub const BODY_TOP: f32 = 2.0;
pub const SECTION_GAP: f32 = 14.0;
pub const LABEL_TEXT: f32 = 12.0;
pub const LABEL_LINE: f32 = 16.0;
pub const LABEL_BELOW: f32 = 6.0;
pub const FIELD: f32 = 32.0;
pub const FIELD_PADDING_X: f32 = 10.0;
pub const FIELD_RADIUS: f32 = 4.0;
/// The glow round the focused name field: 3 px of the accent at 18 %.
pub const FIELD_GLOW: f32 = 3.0;
pub const FIELD_GLOW_SHARE: f32 = 0.18;
pub const FOLDER_ICON: f32 = 14.0;
pub const LOCATION_GAP: f32 = 8.0;
pub const CHOOSE_PADDING_X: f32 = 12.0;
pub const HELPER_LINE: f32 = 18.0;
pub const HELPER_MONO: f32 = 11.5;
pub const BUTTONS_ABOVE: f32 = 18.0;
/// How strong the button that cannot be pressed shows.
pub const DISABLED_OPACITY: f32 = 0.45;

/// The focus handles of the dialog: the host keeps the focus inside.
pub struct NewProjectFocus {
    pub host: FocusHandle,
    pub close: FocusHandle,
    pub choose: FocusHandle,
    pub cancel: FocusHandle,
    pub create: FocusHandle,
}

/// The open dialog.
pub struct NewProject {
    pub name: Entity<InputState>,
    /// The folder the project goes in; none until one is known.
    pub location: Option<PathBuf>,
    /// The last `Create Project` failed.
    pub failed: bool,
    pub focus: NewProjectFocus,
    /// What had the focus before the dialog opened.
    give_back: Option<FocusHandle>,
    opened: Instant,
    reduced: bool,
    _watch: Subscription,
}

/// What the dialog shows about the name and the place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    /// The project's folder name, from the typed name.
    pub folder: String,
    pub blank: bool,
    /// A folder of that name is there and is not empty.
    pub taken: bool,
}

impl Check {
    pub fn can_create(&self, location: Option<&Path>) -> bool {
        location.is_some() && !self.blank && !self.taken
    }
}

/// What the dialog's check finds for `name` under `location`.
pub fn check(name: &str, location: Option<&Path>) -> Check {
    let title = name.trim();
    let folder = safe_name(title);
    let taken = !title.is_empty()
        && location.is_some_and(|parent| {
            scaffold::folder_state(&parent.join(&folder)) == FolderState::Taken
        });
    Check {
        folder,
        blank: title.is_empty(),
        taken,
    }
}

/// The names of a folder's path, from the outside in: a drive's name, then
/// each folder's.
fn names(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|part| match part {
            Component::Prefix(prefix) => Some(prefix.as_os_str().to_string_lossy().into_owned()),
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect()
}

/// The place as the Location box shows it: the last two names of the
/// folder, or its only one.
pub fn breadcrumb(path: &Path) -> String {
    let names = names(path);
    let from = names.len().saturating_sub(2);
    names[from..].join(shown::PATH_SEPARATOR)
}

/// The folder as the helper line names it: the place's last name, then the
/// project's folder name.
pub fn helper_path(path: &Path, folder: &str) -> String {
    match names(path).last() {
        Some(parent) => format!("{parent}/{folder}"),
        None => folder.to_owned(),
    }
}

impl MainWindow {
    /// `New Project`: opens the dialog with the name focused, the place
    /// last used (or the system's Documents folder, when the program knows
    /// it) in Location.
    pub(crate) fn new_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.new_project.is_some() || self.overlays.controller.floating().is_some() {
            return;
        }
        let give_back = window.focused(cx);
        self.open_new_project(give_back, window, cx);
    }

    /// Opens the dialog; closing it gives the focus to `give_back`.
    pub(crate) fn open_new_project(
        &mut self,
        give_back: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_menu(cx);
        self.overlays.controller.open_floating(Floating::Dialog);
        let name = cx.new(|cx| InputState::new(window, cx));
        let watch = cx.subscribe_in(
            &name,
            window,
            |this: &mut MainWindow, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    if let Some(dialog) = this.new_project.as_mut() {
                        dialog.failed = false;
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.create_new_project(window, cx),
                InputEvent::Blur | InputEvent::Focus => {}
            },
        );
        let location = self
            .config
            .as_ref()
            .and_then(|config| config.last_parent_folder().map(Path::to_path_buf))
            .or_else(|| self.documents.clone());
        gpui_kit::base::apply_system_reduce_motion(cx);
        self.new_project = Some(NewProject {
            name: name.clone(),
            location,
            failed: false,
            focus: NewProjectFocus {
                host: cx.focus_handle(),
                close: cx.focus_handle().tab_stop(true),
                choose: cx.focus_handle().tab_stop(true),
                cancel: cx.focus_handle().tab_stop(true),
                create: cx.focus_handle().tab_stop(true),
            },
            give_back,
            opened: Instant::now(),
            reduced: cx.reduce_motion(),
            _watch: watch,
        });
        name.update(cx, |field, cx| field.focus(window, cx));
        cx.notify();
    }

    /// What the dialog's check finds now, while it is open.
    pub fn new_project_check(&self, cx: &gpui_kit::App) -> Option<Check> {
        let dialog = self.new_project.as_ref()?;
        Some(check(
            &dialog.name.read(cx).value(),
            dialog.location.as_deref(),
        ))
    }

    /// The open New Project dialog.
    pub fn new_project_dialog(&self) -> Option<&NewProject> {
        self.new_project.as_ref()
    }

    /// Closes the dialog; nothing is written. The focus goes back where it
    /// was before it opened.
    pub(crate) fn close_new_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.new_project.take() else {
            return;
        };
        self.overlays.controller.close_floating();
        match dialog.give_back {
            Some(focus) => window.focus(&focus, cx),
            None => self.focus_page(window, cx),
        }
        cx.notify();
    }

    /// `Choose…`: the system's folder dialog; a chosen folder becomes the
    /// Location.
    fn choose_location(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlays.choosing {
            return;
        }
        self.overlays.choosing = true;
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(shown::CHOOSE.into()),
        });
        let handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            let answer = chosen.await;
            let _ = this.update(cx, |main, _| main.overlays.choosing = false);
            let Ok(Ok(Some(paths))) = answer else {
                return;
            };
            let Some(folder) = paths.into_iter().next() else {
                return;
            };
            let _ = handle.update(cx, |_, _, cx| {
                let _ = this.update(cx, |main, cx| {
                    if let Some(dialog) = main.new_project.as_mut() {
                        dialog.location = Some(folder);
                        dialog.failed = false;
                        cx.notify();
                    }
                });
            });
        })
        .detach();
    }

    /// `Create Project`: saves the open project, makes the new one, then
    /// opens it in this window. When the save fails the dialog closes and
    /// the prompt asks; nothing is made before it is answered. A failed
    /// creation keeps the dialog open with its line under Location.
    pub(crate) fn create_new_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.new_project.as_ref() else {
            return;
        };
        let typed = dialog.name.read(cx).value().to_string();
        let found = check(&typed, dialog.location.as_deref());
        let Some(parent) = dialog
            .location
            .clone()
            .filter(|_| found.can_create(dialog.location.as_deref()))
        else {
            return;
        };
        let then = AfterSave::Create {
            parent,
            folder: found.folder,
            title: typed.trim().to_owned(),
        };
        if self.session.read(cx).folder().is_some() {
            self.settle_naming_on_close(cx);
            self.commit_chronology(cx);
            if !self.save_changes(cx) {
                self.close_new_project(window, cx);
                self.ask_about_unsaved(then, window, cx);
                return;
            }
        }
        if let AfterSave::Create {
            parent,
            folder,
            title,
        } = then
        {
            self.create_project_saved(&parent, &folder, &title, window, cx);
        }
    }

    /// Makes the project and opens it here, the open one being saved or
    /// let go of unsaved.
    pub(crate) fn create_project_saved(
        &mut self,
        parent: &Path,
        folder: &str,
        title: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match scaffold::create_project(parent, folder, title) {
            Ok(root) => {
                if let Some(config) = self.config.as_mut() {
                    config.set_last_parent_folder(parent);
                }
                if self.new_project.is_some() {
                    self.close_new_project(window, cx);
                }
                self.open_folder_saved(root, window, cx);
            }
            Err(error) => {
                eprintln!("estel: the project was not made: {error}");
                if let Some(dialog) = self.new_project.as_mut() {
                    dialog.failed = true;
                } else {
                    // The dialog went when the prompt asked: a toast says it.
                    let content = crate::kit::toast::ToastContent {
                        text: shown::CANNOT_CREATE.into(),
                        links: Vec::new(),
                        offers_undo: false,
                    };
                    self.overlays
                        .toast
                        .update(cx, |toast, cx| toast.show(content, window, cx));
                }
                cx.notify();
            }
        }
    }

    /// The dialog, while it is open.
    pub(crate) fn new_project_surface(
        &self,
        top: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let dialog = self.new_project.as_ref()?;
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let since = Instant::now().saturating_duration_since(dialog.opened);
        let opacity = dialog_opacity(since, dialog.reduced);
        if opacity < 1.0 {
            window.request_animation_frame();
        }
        let found = check(&dialog.name.read(cx).value(), dialog.location.as_deref());
        let can_create = found.can_create(dialog.location.as_deref());
        let this = cx.entity().downgrade();
        let press = |act: fn(&mut MainWindow, &mut Window, &mut Context<MainWindow>)| -> Press {
            let this = this.clone();
            Rc::new(move |window, cx| {
                let _ = this.update(cx, |main, cx| act(main, window, cx));
            })
        };
        let close = press(Self::close_new_project);
        let name_focused = dialog.name.focus_handle(cx).is_focused(window);
        let label = |text: &'static str| {
            div()
                .text_size(px(LABEL_TEXT))
                .line_height(px(LABEL_LINE))
                .text_color(colour(Token::TextSecondary))
                .mb(px(LABEL_BELOW))
                .child(text)
        };
        let text = kit_field::field("new-project-name-text", &dialog.name, &theme, cx);
        let border = if found.taken {
            colour(Token::DiagError)
        } else if name_focused {
            colour(Token::AccentPrimary)
        } else {
            colour(Token::BorderStrong)
        };
        let glow = (name_focused && !found.taken).then(|| {
            let out = -FIELD_GLOW;
            div()
                .absolute()
                .top(px(out))
                .left(px(out))
                .right(px(out))
                .bottom(px(out))
                .rounded(px(FIELD_RADIUS + FIELD_GLOW))
                .border(px(FIELD_GLOW))
                .border_color(tinted(
                    theme.color(Token::AccentPrimary).rgba().into(),
                    FIELD_GLOW_SHARE,
                ))
        });
        let name_field = div()
            .id("new-project-name")
            .role(Role::Group)
            .aria_label(shown::PROJECT_NAME)
            .relative()
            .h(px(FIELD))
            .px(px(FIELD_PADDING_X))
            .flex()
            .items_center()
            .rounded(px(FIELD_RADIUS))
            .bg(colour(Token::BgApp))
            .border_1()
            .border_color(border)
            .children(glow)
            .child(text)
            .test_support();
        let taken = found.taken.then(|| {
            div()
                .id("new-project-taken")
                .role(Role::Alert)
                .aria_label(shown::NAME_TAKEN)
                .mt(px(LABEL_BELOW))
                .text_size(px(LABEL_TEXT))
                .line_height(px(LABEL_LINE))
                .text_color(colour(Token::DiagError))
                .child(shown::NAME_TAKEN)
                .test_support()
        });
        let place: SharedString = dialog
            .location
            .as_deref()
            .map(breadcrumb)
            .unwrap_or_default()
            .into();
        let choose_focused = dialog.focus.choose.is_focused(window);
        let location = div()
            .flex()
            .gap(px(LOCATION_GAP))
            .child(
                div()
                    .id("new-project-location")
                    .role(Role::Label)
                    .aria_label(place.clone())
                    .flex_1()
                    .min_w_0()
                    .h(px(FIELD))
                    .px(px(FIELD_PADDING_X))
                    .flex()
                    .items_center()
                    .gap(px(LOCATION_GAP))
                    .rounded(px(FIELD_RADIUS))
                    .bg(colour(Token::BgApp))
                    .border_1()
                    .border_color(colour(Token::BorderStrong))
                    .text_color(colour(Token::TextPrimary))
                    .child(
                        svg()
                            .path(icons::path("folder", Weight::Regular))
                            .flex_none()
                            .size(px(FOLDER_ICON))
                            .text_color(colour(Token::TextSecondary)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(place),
                    )
                    .test_support(),
            )
            .child({
                let choose = press(Self::choose_location);
                let enter = choose.clone();
                div()
                    .id("new-project-choose")
                    .role(Role::Button)
                    .aria_label(shown::CHOOSE)
                    .relative()
                    .h(px(FIELD))
                    .px(px(CHOOSE_PADDING_X))
                    .flex()
                    .items_center()
                    .rounded(px(FIELD_RADIUS))
                    .bg(tinted(
                        theme.color(Token::TextPrimary).rgba().into(),
                        kit_dialog::SECONDARY_FILL,
                    ))
                    .active(|style| style.bg(theme.color(Token::BgActive).rgba()))
                    .text_color(colour(Token::TextPrimary))
                    .child(shown::CHOOSE)
                    .children(
                        choose_focused
                            .then(|| ring::outside(colour(Token::AccentPrimary), FIELD_RADIUS)),
                    )
                    .track_focus(&dialog.focus.choose)
                    .on_key_down(move |event, window, cx| {
                        if event.keystroke.key == "space" {
                            cx.stop_propagation();
                            enter(window, cx);
                        }
                    })
                    .on_click(move |_, window, cx| choose(window, cx))
                    .test_support()
            });
        let failed = dialog.failed.then(|| {
            div()
                .id("new-project-failed")
                .role(Role::Alert)
                .aria_label(shown::CANNOT_CREATE)
                .mt(px(LABEL_BELOW))
                .text_size(px(LABEL_TEXT))
                .line_height(px(LABEL_LINE))
                .text_color(colour(Token::DiagError))
                .child(shown::CANNOT_CREATE)
                .test_support()
        });
        let helper = dialog
            .location
            .as_deref()
            .filter(|_| !found.blank)
            .map(|parent| {
                let path = helper_path(parent, &found.folder);
                div()
                    .id("new-project-helper")
                    .role(Role::Label)
                    .aria_label(SharedString::from(format!("{} {path}", shown::CREATES_IN)))
                    .mt(px(SECTION_GAP))
                    .text_size(px(LABEL_TEXT))
                    .line_height(px(HELPER_LINE))
                    .text_color(colour(Token::TextSecondary))
                    .flex()
                    .gap(px(4.0))
                    .child(shown::CREATES_IN)
                    .child(
                        div()
                            .font_family(MONO_FONT)
                            .text_size(px(HELPER_MONO))
                            .text_color(colour(Token::TextPrimary))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(path),
                    )
                    .test_support()
            });
        let create = if can_create {
            press(Self::create_new_project)
        } else {
            Rc::new(|_: &mut Window, _: &mut gpui_kit::App| {})
        };
        let close_focused = dialog.focus.close.is_focused(window);
        let header = div()
            .h(px(HEADER))
            .flex()
            .items_center()
            .justify_between()
            .pl(px(HEADER_LEFT))
            .pr(px(HEADER_RIGHT))
            .border_b_1()
            .border_color(colour(Token::BorderSubtle))
            .child(
                div()
                    .id("new-project-title")
                    .role(Role::Heading)
                    .aria_label(shown::NEW_PROJECT)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colour(Token::TextPrimary))
                    .child(shown::NEW_PROJECT)
                    .test_support(),
            )
            .child({
                let close = close.clone();
                let enter = close.clone();
                div()
                    .id("new-project-close")
                    .role(Role::Button)
                    .aria_label(shown::CLOSE)
                    .relative()
                    .w(px(CLOSE))
                    .h(px(CLOSE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(FIELD_RADIUS))
                    .hover(|style| style.bg(theme.color(Token::BgHover).rgba()))
                    .child(
                        svg()
                            .path(icons::path("x", Weight::Regular))
                            .size(px(CLOSE_ICON))
                            .text_color(colour(Token::TextSecondary)),
                    )
                    .children(
                        close_focused
                            .then(|| ring::outside(colour(Token::AccentPrimary), FIELD_RADIUS)),
                    )
                    .track_focus(&dialog.focus.close)
                    .on_key_down(move |event, window, cx| {
                        if event.keystroke.key == "space" {
                            cx.stop_propagation();
                            enter(window, cx);
                        }
                    })
                    .on_click(move |_, window, cx| close(window, cx))
                    .test_support()
            });
        let mut create_wrap = div()
            .id("new-project-create-wrap")
            .when_off(!can_create)
            .child(kit_dialog::button(
                "new-project-create",
                shown::CREATE_PROJECT.into(),
                ButtonKind::Primary,
                &dialog.focus.create,
                true,
                &theme,
                window,
                create,
            ));
        if !can_create {
            // A button that cannot be pressed does not take the focus from
            // the name field either.
            create_wrap =
                create_wrap.capture_any_mouse_down(|_, window, _| window.prevent_default());
        }
        let buttons = div()
            .mt(px(BUTTONS_ABOVE))
            .flex()
            .justify_end()
            .gap(px(kit_dialog::BUTTON_SPACING))
            .child(kit_dialog::button(
                "new-project-cancel",
                shown::CANCEL.into(),
                ButtonKind::Secondary,
                &dialog.focus.cancel,
                true,
                &theme,
                window,
                close.clone(),
            ))
            .child(create_wrap);
        let body = div()
            .pt(px(BODY_TOP))
            .px(px(kit_dialog::PADDING_X))
            .pb(px(kit_dialog::PADDING_BOTTOM))
            .child(
                div()
                    .mt(px(SECTION_GAP))
                    .child(label(shown::PROJECT_NAME))
                    .child(name_field)
                    .children(taken),
            )
            .child(
                div()
                    .mt(px(SECTION_GAP))
                    .child(label(shown::LOCATION))
                    .child(location)
                    .children(failed),
            )
            .children(helper)
            .child(buttons);
        let surface = div()
            .id("new-project")
            .w(px(kit_dialog::WIDTH))
            .bg(colour(kit_dialog::SURFACE))
            .border(px(kit_dialog::BORDER))
            .border_color(colour(kit_dialog::SURFACE_BORDER))
            .rounded(px(kit_dialog::RADIUS))
            .shadow(overlay_shadow(&theme))
            .overflow_hidden()
            .font_family(crate::UI_FONT)
            .text_size(px(kit_dialog::TEXT_SIZE))
            .line_height(px(kit_dialog::LINE))
            .opacity(opacity)
            .child(header)
            .child(body)
            .test_support();
        let viewport = window.viewport_size();
        let height = (f32::from(viewport.height) - top).max(0.0);
        let escape = close.clone();
        let (cancel_focus, close_focus) = (dialog.focus.cancel.clone(), dialog.focus.close.clone());
        let (choose_focus, name_handle) =
            (dialog.focus.choose.clone(), dialog.name.focus_handle(cx));
        let this = cx.entity().downgrade();
        Some(
            Dialog::new(cx)
                .focus_handle(dialog.focus.host.clone())
                .accessibility_label(SharedString::from(shown::NEW_PROJECT))
                .close_on_backdrop_press(false)
                .backdrop(div().size_full().bg(colour(Token::BackdropDim)))
                .on_cancel(move |_, window, cx| {
                    escape(window, cx);
                    false
                })
                // Enter follows the control that has the focus; in the name
                // field the field's own Enter creates.
                .on_ok(move |_, window, cx| {
                    let _ = this.update(cx, |main, cx| {
                        if cancel_focus.is_focused(window) || close_focus.is_focused(window) {
                            main.close_new_project(window, cx);
                        } else if choose_focus.is_focused(window) {
                            main.choose_location(window, cx);
                        } else if !name_handle.is_focused(window) {
                            main.create_new_project(window, cx);
                        }
                    });
                    false
                })
                .top(px(top))
                .h(px(height))
                .child(surface)
                .into_any_element(),
        )
    }
}

trait Disabled: Styled + Sized {
    /// Shows a control that cannot be pressed at the design's strength.
    fn when_off(self, off: bool) -> Self {
        if off {
            self.opacity(DISABLED_OPACITY)
        } else {
            self
        }
    }
}

impl<T: Styled + Sized> Disabled for T {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_location_shows_the_last_two_names_or_the_only_one() {
        let path = PathBuf::from("stories").join("Writing").join("Iron");
        assert_eq!(breadcrumb(&path), "Writing › Iron");
        assert_eq!(breadcrumb(Path::new("Writing")), "Writing");
        #[cfg(windows)]
        assert_eq!(breadcrumb(Path::new("D:\\")), "D:");
        assert_eq!(
            helper_path(&PathBuf::from("Docs").join("Writing"), "Iron & Rust"),
            "Writing/Iron & Rust"
        );
    }

    #[test]
    fn a_blank_name_or_no_place_cannot_create_and_a_full_folder_is_taken() {
        let parent = tempfile::tempdir().unwrap();
        assert!(!check("  ", Some(parent.path())).can_create(Some(parent.path())));
        assert!(!check("Salt", None).can_create(None));
        let found = check("  Salt: Ledger ", Some(parent.path()));
        assert_eq!(found.folder, "Salt Ledger");
        assert!(found.can_create(Some(parent.path())));
        std::fs::create_dir(parent.path().join("Salt Ledger")).unwrap();
        assert!(!check("Salt: Ledger", Some(parent.path())).taken);
        std::fs::write(parent.path().join("Salt Ledger").join(".x"), "").unwrap();
        assert!(check("Salt: Ledger", Some(parent.path())).taken);
    }
}
