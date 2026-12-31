//! What floats over the main window: the pin's menu, the toast and the
//! dialog for a folder that did not open. The window's overlay controller
//! decides what may open; this module opens, closes and draws.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use estel_core::BlockId;
use estel_workspace::overlay::{Floating, OverlayController, Transient};
use estel_workspace::{DocId, SessionEvent, WorkspaceSession};
use gpui_kit::{AppContext, Context, Entity, FocusHandle, IntoElement, Subscription, Window};

use crate::MainWindow;
use crate::kit::dialog::{AlertDialog, DialogFocus};
use crate::kit::menu::{Area, MenuEntry, MenuEvent, MenuItem, MenuSpec, MenuView};
use crate::kit::toast::{ToastContent, ToastEvent, ToastLink, ToastSlot};
use crate::notice::Notice;
use crate::project_switch::Asker;
use crate::prose::pin_menu::PinTarget;
use crate::prose::view::ProseView;
use crate::shown_text as shown;

/// The pin menu's width, as the design draws it.
pub const PIN_MENU_WIDTH: f32 = 200.0;

/// An open menu and what its rows do.
pub struct OpenMenu {
    pub view: Entity<MenuView>,
    id: u64,
    _events: Subscription,
}

/// The window's floating things.
pub struct Overlays {
    pub controller: OverlayController,
    pub menu: Option<OpenMenu>,
    /// A menu that closed and still fades.
    pub fading: Option<OpenMenu>,
    pub toast: Entity<ToastSlot>,
    /// The toast showing is the one after a paste, made through this page.
    paste_toast: bool,
    pub(crate) paste_page: Option<gpui_kit::WeakEntity<ProseView>>,
    /// Where the focus was before `F6` gave it to the toast.
    pub(crate) toast_return: Option<FocusHandle>,
    /// The system's folder dialog is open for `Choose Another…`.
    pub(crate) choosing: bool,
    /// What had the focus before the dialog of a folder that did not open.
    pub(crate) notice_return: Option<FocusHandle>,
    /// Whether the ring showed before the dialog opened.
    pub(crate) ring_return: bool,
    pub dialog: DialogFocus,
    /// Quick Open or the Command Palette, while it is open.
    pub palette: Option<crate::palette::Palette>,
    /// The commands run from the palette in this window, newest first,
    /// once one ran; before that `config.yaml` holds them.
    pub(crate) recent: Option<Vec<String>>,
    dialog_opened: Instant,
    reduced: bool,
    _toast_events: Subscription,
    /// The title bar's menus and the About window.
    pub title: crate::title_menus::TitleState,
}

impl Overlays {
    pub fn new(window: &mut Window, cx: &mut Context<MainWindow>) -> Self {
        let toast = cx.new(ToastSlot::new);
        let toast_events = cx.subscribe_in(
            &toast,
            window,
            |this: &mut MainWindow, _, event, window, cx| match event {
                // The focus goes back to where it was before the toast took
                // it, while the toast still has it and that place is still
                // drawn; else to the page, with its caret.
                ToastEvent::LeaveFocus | ToastEvent::Followed => {
                    let had_focus = this.overlays.toast.read(cx).has_focus(window);
                    let regions = this.regions(cx);
                    let back = this
                        .overlays
                        .toast_return
                        .take()
                        .filter(|_| had_focus)
                        .filter(|focus| regions.iter().any(|(_, stop)| stop == focus));
                    match back {
                        Some(focus) => window.focus(&focus, cx),
                        None => this.focus_page(window, cx),
                    }
                }
            },
        );
        gpui_kit::base::apply_system_reduce_motion(cx);
        Self {
            controller: OverlayController::new(),
            menu: None,
            fading: None,
            toast,
            paste_toast: false,
            paste_page: None,
            toast_return: None,
            choosing: false,
            notice_return: None,
            ring_return: false,
            dialog: DialogFocus::new(cx),
            palette: None,
            recent: None,
            dialog_opened: Instant::now(),
            reduced: cx.reduce_motion(),
            _toast_events: toast_events,
            title: crate::title_menus::TitleState::new(cx),
        }
    }
}

impl MainWindow {
    /// Listens to the session of the window and to every page.
    pub(crate) fn watch_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let session = cx.subscribe(
            &self.session,
            |this: &mut MainWindow, _, event: &SessionEvent, cx| {
                this.keep_tab_of_edit(event);
                let SessionEvent::Changed { doc, .. } = event;
                this.tree_scene_changed(*doc, cx);
                this.scene_changed(cx);
            },
        );
        // Zen hides the status bar: a failed save shows as a toast there.
        let saving = cx.observe_in(
            &self.session,
            window,
            |this: &mut MainWindow, _, window, cx| this.cue_failed_save(false, window, cx),
        );
        self._page_watch = vec![session, saving];
        self.hook_quick_open(cx);
        self.hook_title_menus(cx);
        let views: Vec<_> = self
            .panes
            .views()
            .map(|(tab, view)| (*tab, view.clone()))
            .collect();
        for (tab, view) in views {
            self.watch_view(tab, &view, window, cx);
        }
    }

    /// A scene changed: the paste toast's links no longer speak of the last
    /// step, and a pin menu may no longer fit its marker.
    fn scene_changed(&mut self, cx: &mut Context<Self>) {
        self.dismiss_paste_toast(cx);
        self.close_menu(cx);
    }

    /// The paste toast goes, when it is up.
    pub(crate) fn dismiss_paste_toast(&mut self, cx: &mut Context<Self>) {
        if self.overlays.paste_toast {
            self.overlays.paste_toast = false;
            self.overlays.paste_page = None;
            self.overlays
                .toast
                .update(cx, |toast, cx| toast.dismiss(cx));
        }
    }

    /// Closes the open menu without a choice.
    pub(crate) fn close_menu(&mut self, cx: &mut Context<Self>) {
        if let Some(menu) = &self.overlays.menu {
            menu.view.update(cx, |menu, cx| menu.close(None, cx));
        }
    }

    /// Closes the open menu for a surface that opens in its place, and gives
    /// the focus back at once, so that the new surface returns it there and
    /// not to the menu that is gone.
    pub(crate) fn close_menu_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = &self.overlays.menu
            && let Some(focus) = self.overlays.controller.close_transient(menu.id)
        {
            window.focus(&focus, cx);
        }
        self.close_menu(cx);
    }

    pub(crate) fn open_pin_menu(
        &mut self,
        prose: Entity<ProseView>,
        target: PinTarget,
        anchor: Area,
        by_key: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let item =
            |icon: &'static str, label: &'static str, action: crate::kit::menu::MenuAction| {
                MenuEntry::Item(MenuItem {
                    icon: Some(icon),
                    label: label.into(),
                    shortcut: None,
                    hint: None,
                    action,
                    muted: false,
                })
            };
        let edit = {
            let (prose, target) = (prose.clone(), target.clone());
            Rc::new(move |window: &mut Window, cx: &mut gpui_kit::App| {
                prose.update(cx, |page, cx| page.edit_note(&target, window, cx));
            })
        };
        let keep = {
            let (prose, target) = (prose.clone(), target.clone());
            Rc::new(move |_: &mut Window, cx: &mut gpui_kit::App| {
                prose.update(cx, |page, cx| page.keep_as_text(&target, cx));
            })
        };
        let delete = {
            let (prose, target) = (prose.clone(), target.clone());
            Rc::new(move |_: &mut Window, cx: &mut gpui_kit::App| {
                prose.update(cx, |page, cx| page.delete_marker(&target, cx));
            })
        };
        let entries = vec![
            item("pencil-simple", shown::EDIT_NOTE, edit),
            item("brackets-square", shown::KEEP_AS_TEXT, keep),
            MenuEntry::Separator,
            item("trash", shown::DELETE_MARKER, delete),
        ];
        let menu = MenuSpec {
            name: shown::MARKER_MENU.into(),
            entries,
            width: PIN_MENU_WIDTH,
            icon: crate::kit::menu::ICON,
        };
        self.open_menu(menu, anchor, by_key, window, cx);
    }

    /// Opens `menu` at `anchor`, in place of a menu that is open; nothing
    /// from a floating surface. The focus comes back where it was.
    pub(crate) fn open_menu(
        &mut self,
        menu: MenuSpec,
        anchor: Area,
        by_key: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focused = window.focused(cx);
        // Whoever opens this menu says again whose it is.
        self.recents.menu_for = None;
        let from_floating = self.overlays.controller.floating().is_some();
        let Ok((id, replaced)) =
            self.overlays
                .controller
                .open_transient(Transient::Menu, from_floating, focused)
        else {
            return;
        };
        if replaced.is_some()
            && let Some(old) = self.overlays.menu.take()
        {
            // The old menu goes at once; the new one takes its place.
            drop(old);
        }
        // A menu that still fades out goes at once: one menu shows at a time.
        self.overlays.fading = None;
        gpui_kit::base::apply_system_reduce_motion(cx);
        let reduced = cx.reduce_motion();
        let view = cx.new(|cx| MenuView::new(menu, anchor, by_key, reduced, window, cx));
        let events = cx.subscribe_in(&view, window, move |this, menu, event, window, cx| {
            this.on_menu_event(id, menu.clone(), *event, window, cx);
        });
        view.update(cx, |menu, cx| menu.take_focus(window, cx));
        self.overlays.menu = Some(OpenMenu {
            view,
            id,
            _events: events,
        });
        cx.notify();
    }

    fn on_menu_event(
        &mut self,
        id: u64,
        menu: Entity<MenuView>,
        event: MenuEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            MenuEvent::Closed { chosen } => {
                let give_back = self.overlays.controller.close_transient(id);
                self.recents.menu_for = None;
                if self
                    .overlays
                    .menu
                    .as_ref()
                    .is_some_and(|open| open.id == id)
                {
                    self.overlays.fading = self.overlays.menu.take();
                }
                if let Some(focus) = give_back {
                    window.focus(&focus, cx);
                }
                let action = chosen.and_then(|index| match menu.read(cx).entries().get(index) {
                    Some(MenuEntry::Item(item)) => Some(item.action.clone()),
                    _ => None,
                });
                if let Some(action) = action {
                    action(window, cx);
                }
                self.title_menu_closed(&menu, chosen, window, cx);
                cx.notify();
            }
            MenuEvent::Gone => {
                if self
                    .overlays
                    .fading
                    .as_ref()
                    .is_some_and(|open| open.id == id)
                {
                    self.overlays.fading = None;
                }
                cx.notify();
            }
        }
    }

    pub(crate) fn show_paste_toast(
        &mut self,
        prose: Entity<ProseView>,
        doc: DocId,
        words: usize,
        breaks: Vec<BlockId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (line, make) = shown::paste_toast(words, breaks.len());
        // The links hold the page weakly: a page whose tab closed is gone,
        // and they then do nothing.
        let page = prose.downgrade();
        let convert = {
            let page = page.clone();
            Rc::new(move |_: &mut Window, cx: &mut gpui_kit::App| {
                if let Some(prose) = page.upgrade() {
                    prose.update(cx, |page, cx| page.make_scene_breaks(doc, &breaks, cx));
                }
            })
        };
        let undo = {
            let page = page.clone();
            Rc::new(move |_: &mut Window, cx: &mut gpui_kit::App| {
                if let Some(prose) = page.upgrade() {
                    prose.update(cx, |page, cx| page.undo_now(cx));
                }
            })
        };
        let content = ToastContent {
            text: line.into(),
            links: vec![
                ToastLink {
                    label: make.into(),
                    action: convert,
                },
                ToastLink {
                    label: shown::UNDO.into(),
                    action: undo,
                },
            ],
            offers_undo: true,
        };
        self.overlays
            .toast
            .update(cx, |toast, cx| toast.show(content, window, cx));
        self.overlays.paste_toast = true;
        self.overlays.paste_page = Some(page);
        cx.notify();
    }

    /// Puts the toast at the bottom right of a window `width` wide, above
    /// the status bar's place.
    pub(crate) fn place_toast(&mut self, width: f32, cx: &mut gpui_kit::App) {
        let status = self.layout.status_bar;
        self.overlays.toast.update(cx, |toast, _| {
            toast.set_corner(
                width - crate::kit::toast::RIGHT,
                status.y - crate::kit::toast::ABOVE_STATUS,
            );
        });
    }

    /// `root` with what floats over it, from the bottom up: the menu (and
    /// one that still fades), the toast, the dialogs, the palette.
    pub(crate) fn with_overlays(
        &mut self,
        root: gpui_kit::Div,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        use gpui_kit::ParentElement;
        let top = self.layout.title_bar.height;
        root.children(self.overlays.menu.as_ref().map(|menu| menu.view.clone()))
            .children(self.overlays.fading.as_ref().map(|menu| menu.view.clone()))
            .child(self.overlays.toast.clone())
            .children(self.dialog(top, cx))
            .children(self.new_project_surface(top, window, cx))
            .children(self.recovery_surface(top, window, cx))
            .children(self.settings_surface(top, window, cx))
            .children(self.about_surface(top, window, cx))
            .children(self.save_prompt_surface(top, cx))
            .children(self.palette_surface(window, cx))
    }

    /// The toast's first link, while a toast is up: one more stop of `F6`.
    pub(crate) fn toast_stop(&self, cx: &gpui_kit::App) -> Option<FocusHandle> {
        self.overlays.toast.read(cx).first_link()
    }

    /// The dialog for the folder that did not open, while there is one.
    pub(crate) fn dialog(&self, top: f32, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let notice = self.notice.clone()?;
        let this = cx.entity().downgrade();
        let act = |act: fn(&mut MainWindow, &mut Window, &mut Context<MainWindow>)| {
            let this = this.clone();
            Rc::new(move |window: &mut Window, cx: &mut gpui_kit::App| {
                let _ = this.update(cx, |main, cx| act(main, window, cx));
            }) as crate::kit::dialog::Press
        };
        Some(AlertDialog {
            title: notice.title.into(),
            body: notice.body.into(),
            cancel_label: shown::CANCEL.into(),
            middle: notice.offers_new_project.then(|| {
                (
                    shown::NEW_PROJECT_MORE.into(),
                    act(Self::new_project_from_notice),
                )
            }),
            primary_label: shown::CHOOSE_ANOTHER.into(),
            focus: self.overlays.dialog.clone(),
            ring: self.keyboard_ring,
            top,
            opened: self.overlays.dialog_opened,
            reduced: self.overlays.reduced,
            on_cancel: act(Self::close_notice),
            on_primary: act(Self::choose_another),
        })
    }

    /// Shows `notice` as the window's dialog and gives it the focus.
    pub(crate) fn show_dialog(
        &mut self,
        notice: Notice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.notice.is_none() {
            self.overlays.notice_return = window.focused(cx);
            self.overlays.ring_return = self.keyboard_ring;
        }
        self.overlays.controller.open_floating(Floating::Dialog);
        self.close_menu(cx);
        self.notice = Some(notice);
        gpui_kit::base::apply_system_reduce_motion(cx);
        self.overlays.reduced = cx.reduce_motion();
        self.overlays.dialog_opened = Instant::now();
        self.hide_ring(cx);
        window.focus(&self.overlays.dialog.primary, cx);
        cx.notify();
    }

    /// `Cancel`: the dialog goes; the window shows what it showed, and the
    /// focus goes back where it was.
    pub(crate) fn close_notice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlays.controller.close_floating();
        self.notice = None;
        match self.overlays.notice_return.take() {
            Some(focus) => window.focus(&focus, cx),
            None => self.focus_page(window, cx),
        }
        self.keyboard_ring = self.overlays.ring_return;
        cx.notify();
    }

    /// `New Project…`: the dialog goes and the New Project dialog opens in
    /// its place; closing that one gives the focus back to what had it
    /// before this dialog.
    fn new_project_from_notice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlays.controller.close_floating();
        self.notice = None;
        let give_back = self.overlays.notice_return.take();
        self.open_new_project(give_back, window, cx);
    }

    /// `Choose Another…`: the system's folder dialog. A chosen project opens
    /// in this window; a chosen folder that does not open shows its own
    /// texts; a cancelled choice leaves the dialog as it was.
    fn choose_another(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt_for_folder(shown::CHOOSE_ANOTHER, window, cx);
    }

    /// Opens the project in `folder` here, as a folder chosen in the
    /// system's dialog does.
    pub fn open_chosen(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.open_folder_here(folder, Asker::Window, window, cx);
    }

    /// The session of the window is replaced by `session`, as when the
    /// window opened with it.
    pub(crate) fn install(
        &mut self,
        session: WorkspaceSession,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A picker open over the old project writes its label first; the
        // Settings window closes before the project does.
        self.commit_chronology(cx);
        self.close_what_floats(window, cx);
        self.recents.backdrop = Default::default();
        let parts = crate::page_parts(session, &self.look.clone(), window, cx);
        // A new project gets a tree of its own, as a new window does.
        let folds = parts.session.read(cx).folds().to_vec();
        self.tree = crate::tree::TreeView::new(folds);
        self.session = parts.session;
        self.prose = parts.prose;
        self.panes = parts.panes;
        self.autosave = parts.autosave;
        self.shell = parts.shell;
        window.set_window_title(&crate::shown_text::window_title(parts.title.as_deref()));
        self.title_bar
            .update(cx, |bar, cx| bar.set_title(parts.title, cx));
        self.watch_page(window, cx);
        self.hide_ring(cx);
        self.focus_page(window, cx);
        self.settings_opened(window, cx);
        self.offer_recovery(window, cx);
        cx.notify();
    }
}
