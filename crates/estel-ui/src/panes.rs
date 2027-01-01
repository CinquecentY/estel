//! The window's panes and their tabs: one page view for every tab, the tab
//! operations as the window does them, and where each page stands. The rules
//! of tabs and panes are `estel_workspace::tabs`; this module only keeps the
//! views in step with them.
//!
//! Every tab has its own view, so each keeps its own scroll place and caret.
//! Only the active tab of each pane is drawn, so at most two views lay out and
//! paint; a view that is not drawn has no focus, so its caret blinks on no
//! timer and it asks for no frame.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use estel_workspace::outline::Scope;
use estel_workspace::shell::Rect;
use estel_workspace::tabs::{Moved, Opening, TabId, Workspace};
use estel_workspace::{PageState, SessionEvent, WorkspaceSession};
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, InteractiveElement, ScrollHandle, Subscription,
    WeakEntity, Window,
};

use crate::actions::{ClosePeek, Find, RawMarkdownPeek};
use crate::page_bars::find_strip::{FindStrip, FindToggles};
use crate::page_bars::tools::Bars;
use crate::peek::Peek;
use crate::prose::look::ProseLook;
use crate::prose::pin_menu::PageEvent;
use crate::prose::view::ProseView;
use crate::zen;
use crate::{
    CloseTab, FocusFirstPane, FocusSecondPane, MainWindow, NextRecentTab, NextTab,
    PreviousRecentTab, PreviousTab, SplitPane,
};

/// The tab strip's height.
pub const STRIP: f32 = 34.0;

/// The pages of the window's tabs.
pub struct Panes {
    pub workspace: Workspace,
    views: HashMap<TabId, Entity<ProseView>>,
    watches: HashMap<TabId, Subscription>,
    /// The keyboard focus of each tab in the strip.
    tab_focus: HashMap<TabId, FocusHandle>,
    /// The strip of each pane, which holds the tabs' focus.
    pub strip_focus: [FocusHandle; 2],
    /// The `Split Pane` button of each pane.
    pub split_focus: [FocusHandle; 2],
    /// The `···` button of each pane, and the pane whose Editor menu is open.
    pub more_focus: [FocusHandle; 2],
    pub editor_menu: Option<(usize, WeakEntity<crate::kit::menu::MenuView>)>,
    /// Pane 1 with no tab: one stop of the focus; on the page of a project
    /// with no scene, its `+ New Scene` row.
    pub empty_focus: FocusHandle,
    /// The `Command Palette` row of the page of a project with no scene.
    pub palette_row_focus: FocusHandle,
    pub scroll: [ScrollHandle; 2],
    /// The Find strip of each pane and the window's toggles.
    pub find: [Option<FindStrip>; 2],
    pub find_toggles: FindToggles,
    /// Raw Markdown Peek of each pane, when it shows.
    pub peek: [Option<Peek>; 2],
    /// The active tab of each pane and the pane's width as last brought
    /// into view, and how many frames still bring it.
    pub in_view: [(Option<TabId>, f32, u8); 2],
    /// Every page, for what asks all of them (the autosave's wait for a
    /// composition).
    pub pages: Rc<RefCell<Vec<WeakEntity<ProseView>>>>,
}

impl Panes {
    /// The panes of `workspace`, each tab with a page of its scope at the
    /// place `pages` gives it.
    pub fn new(
        workspace: Workspace,
        pages: &HashMap<TabId, PageState>,
        session: &Entity<WorkspaceSession>,
        look: &ProseLook,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let mut panes = Self {
            workspace,
            views: HashMap::new(),
            watches: HashMap::new(),
            tab_focus: HashMap::new(),
            strip_focus: [cx.focus_handle(), cx.focus_handle()],
            more_focus: [cx.focus_handle(), cx.focus_handle()],
            editor_menu: None,
            find: [None, None],
            find_toggles: FindToggles::default(),
            peek: [None, None],
            split_focus: [cx.focus_handle(), cx.focus_handle()],
            empty_focus: cx.focus_handle().tab_stop(true),
            palette_row_focus: cx.focus_handle().tab_stop(true),
            scroll: [ScrollHandle::new(), ScrollHandle::new()],
            in_view: [(None, 0.0, 0); 2],
            pages: Rc::default(),
        };
        for pane in panes.workspace.panes().to_vec() {
            for tab in pane.tabs() {
                let view = make_page(session, &tab.scope, look, window, cx);
                if let Some(state) = pages.get(&tab.id) {
                    view.update(cx, |page, cx| page.restore_page(*state, cx));
                }
                panes.insert(tab.id, view, cx);
            }
        }
        panes
    }

    fn insert(&mut self, tab: TabId, view: Entity<ProseView>, cx: &mut App) {
        self.pages.borrow_mut().push(view.downgrade());
        self.tab_focus.insert(tab, cx.focus_handle());
        self.views.insert(tab, view);
    }

    /// The page of `tab`.
    pub fn view(&self, tab: TabId) -> Option<&Entity<ProseView>> {
        self.views.get(&tab)
    }

    pub fn views(&self) -> impl Iterator<Item = (&TabId, &Entity<ProseView>)> {
        self.views.iter()
    }

    pub fn tab_focus(&self, tab: TabId) -> Option<&FocusHandle> {
        self.tab_focus.get(&tab)
    }

    /// The page drawn in `pane`: its active tab's.
    pub fn shown(&self, pane: usize) -> Option<&Entity<ProseView>> {
        let tab = self.workspace.panes().get(pane)?.active_tab()?;
        self.views.get(&tab.id)
    }

    /// The tab whose page is `view`.
    pub fn tab_of_view(&self, view: gpui_kit::EntityId) -> Option<TabId> {
        self.views
            .iter()
            .find(|(_, page)| page.entity_id() == view)
            .map(|(tab, _)| *tab)
    }

    /// Lets go of the pages of tabs that are closed.
    fn forget_closed(&mut self) {
        let open = self.workspace.tab_ids();
        self.views.retain(|tab, _| open.contains(tab));
        self.watches.retain(|tab, _| open.contains(tab));
        self.tab_focus.retain(|tab, _| open.contains(tab));
        self.pages
            .borrow_mut()
            .retain(|page| page.upgrade().is_some());
    }
}

/// The rectangle of the page of a pane at `pane`: below its strip and the
/// bars `bars` says show, and left of the story timeline while `timeline`
/// shows it, where the window draws it at `scale`.
pub fn page_rect(pane: Rect, timeline: bool, bars: Bars, scale: f32) -> Rect {
    let cut = |length| as_drawn(length, scale);
    let above = crate::page_bars::tools::page_top(bars, scale);
    let rail = if timeline {
        cut(crate::prose::timeline::TIMELINE)
    } else {
        0.0
    };
    Rect::new(
        cut(pane.x),
        cut(pane.y) + above,
        (cut(pane.width) - rail).max(0.0),
        (cut(pane.height) - above).max(0.0),
    )
}

/// A length as the window draws it at `scale`: cut down to whole device
/// pixels. A length already on whole device pixels stays as it is.
pub fn as_drawn(length: f32, scale: f32) -> f32 {
    (length * scale + 1e-3).floor() / scale
}

/// A page of the scenes `scope` shows.
fn make_page(
    session: &Entity<WorkspaceSession>,
    scope: &Scope,
    look: &ProseLook,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ProseView> {
    let docs = session.read(cx).docs_of(scope);
    let view = cx.new(|cx| ProseView::of_docs(cx, session.clone(), &docs, look.clone()));
    view.update(cx, |page, cx| {
        page.set_scope(scope.clone());
        page.attach(window, cx);
    });
    view
}

/// What a tab operation does to the focus afterwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Then {
    /// The active pane's page (or the empty pane) takes the focus.
    FocusPage,
    /// The focus stays where it is.
    Stay,
}

impl MainWindow {
    /// Listens to a page's own events: its pin menu and its paste toast.
    pub(crate) fn watch_view(
        &mut self,
        tab: TabId,
        view: &Entity<ProseView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.give_toolbar(view, cx);
        let watch = cx.subscribe_in(
            view,
            window,
            |this: &mut MainWindow, page, event: &PageEvent, window, cx| match event.clone() {
                PageEvent::PinMenu {
                    target,
                    anchor,
                    by_key,
                } => this.open_pin_menu(page.clone(), target, anchor, by_key, window, cx),
                PageEvent::BlockMenu { anchor } => {
                    this.open_block_menu(page.clone(), anchor, window, cx)
                }
                PageEvent::Pasted { doc, words, breaks } => {
                    this.show_paste_toast(page.clone(), doc, words, breaks, window, cx)
                }
                PageEvent::FindCounted => cx.notify(),
                PageEvent::CloseFind => this.close_find_of(page, window, cx),
            },
        );
        self.panes.watches.insert(tab, watch);
    }

    /// A change of a scene: a preview tab whose own page made it stays.
    pub(crate) fn keep_tab_of_edit(&mut self, event: &SessionEvent) {
        let SessionEvent::Changed {
            origin: Some(origin),
            ..
        } = event
        else {
            return;
        };
        if let Some(tab) = self.panes.tab_of_view(*origin) {
            self.panes.workspace.keep_open(tab);
        }
    }

    /// Makes the pages of new tabs, lets go of closed ones, and puts the
    /// active page in front.
    pub(crate) fn sync_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tabs: Vec<_> = self
            .panes
            .workspace
            .panes()
            .iter()
            .flat_map(|pane| pane.tabs().to_vec())
            .collect();
        for tab in tabs {
            if self.panes.view(tab.id).is_none() {
                let view = make_page(&self.session, &tab.scope, &self.look, window, cx);
                self.panes.insert(tab.id, view.clone(), cx);
                self.watch_view(tab.id, &view, window, cx);
            }
        }
        self.panes.forget_closed();
        // The paste toast speaks of one page: it goes when that page's tab
        // closed.
        let paste_page_open = self.overlays.paste_page.as_ref().is_some_and(|page| {
            self.panes
                .views()
                .any(|(_, view)| view.entity_id() == page.entity_id())
        });
        if !paste_page_open {
            self.dismiss_paste_toast(cx);
        }
        let active = self.panes.workspace.active_pane();
        if let Some(view) = self.panes.shown(active) {
            self.prose = view.clone();
        }
        self.shell.split = self.panes.workspace.panes().len() == 2;
        self.keep_find_with_tabs(cx);
        self.keep_peek_with_tabs(window, cx);
        self.end_zen_if_no_page(cx);
    }

    /// What stands above the page of `pane`.
    pub(crate) fn bars(&self, pane: usize) -> Bars {
        Bars {
            mode: self.settings.toolbar,
            find: self.find_shows(pane),
            peek: self.peek_shows(pane),
        }
    }

    /// Runs a tab operation, then brings the pages in step and moves the
    /// focus as `then` says.
    pub(crate) fn change_tabs<R>(
        &mut self,
        then: Then,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Workspace) -> R,
    ) -> R {
        // An open picker writes its label before its tab can go.
        self.commit_chronology(cx);
        let result = change(&mut self.panes.workspace);
        self.sync_pages(window, cx);
        if then == Then::FocusPage {
            self.focus_page(window, cx);
        }
        cx.notify();
        result
    }

    /// Shows every tab's page, and every page made later, in `look`: the
    /// window's look is the one source.
    pub(crate) fn set_look(&mut self, look: ProseLook, cx: &mut Context<Self>) {
        self.look = look;
        let pages: Vec<_> = self.panes.views().map(|(_, page)| page.clone()).collect();
        for page in pages.into_iter().chain([self.prose.clone()]) {
            let look = self.look.clone();
            page.update(cx, |page, cx| {
                page.set_look(look);
                cx.notify();
            });
        }
        cx.notify();
    }

    /// Whether a menu, a dialog, Settings or the palette is open, or a new
    /// row is being named: the window's own shortcuts then do nothing.
    pub(crate) fn something_floats(&self) -> bool {
        !self.key_acts(crate::floating_keys::WindowKey::Other)
    }

    /// `Split Pane`.
    pub(crate) fn split_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change_tabs(Then::FocusPage, window, cx, |w| w.split());
    }

    /// Closes the tab at `index` of `pane`, and first whatever floats. Its
    /// text stays in the shared document and is saved as before.
    pub fn close_tab(
        &mut self,
        pane: usize,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_what_floats(window, cx);
        let focus_was_there = self.pane_has_focus(pane, window, cx);
        let then = if focus_was_there {
            Then::FocusPage
        } else {
            Then::Stay
        };
        self.change_tabs(then, window, cx, |w| w.close(pane, index));
    }

    /// `Ctrl+W`: closes the active tab of the active pane.
    pub(crate) fn close_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_what_floats(window, cx);
        let pane = self.panes.workspace.active_pane();
        if let Some(index) = self.panes.workspace.panes()[pane].active() {
            self.change_tabs(Then::FocusPage, window, cx, |w| w.close(pane, index));
        }
    }

    /// Activates the tab at `index` of `pane` and gives its page the focus.
    pub(crate) fn activate_tab(
        &mut self,
        pane: usize,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_tabs(Then::FocusPage, window, cx, |w| w.activate(pane, index));
    }

    /// `Ctrl+Tab` and `Ctrl+Shift+Tab`: one step of the walk.
    pub(crate) fn walk_tabs(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.panes.workspace.walk(back).is_some() {
            self.sync_pages(window, cx);
            self.focus_page(window, cx);
            cx.notify();
        }
    }

    /// The walk ends.
    pub(crate) fn end_tab_walk(&mut self, cx: &mut Context<Self>) {
        if self.panes.workspace.walking() {
            self.panes.workspace.end_walk();
            cx.notify();
        }
    }

    /// `Ctrl+PageDown` / `Ctrl+PageUp`.
    pub(crate) fn step_tabs(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.panes.workspace.active_tab().is_some() {
            self.change_tabs(Then::FocusPage, window, cx, |w| w.step(forward));
        }
    }

    /// `Ctrl+1` / `Ctrl+2`.
    pub(crate) fn focus_pane_number(
        &mut self,
        pane: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.panes.workspace.focus_pane(pane) {
            self.sync_pages(window, cx);
            self.focus_page(window, cx);
            cx.notify();
        }
    }

    /// `Open in Other Pane`.
    pub(crate) fn open_in_other_pane(
        &mut self,
        pane: usize,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_tabs(Then::FocusPage, window, cx, |w| {
            w.open_in_other(pane, index)
        });
    }

    /// `Move to Other Pane`: the tab keeps its page, its place and caret.
    pub(crate) fn move_to_other_pane(
        &mut self,
        pane: usize,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Moved> {
        self.change_tabs(Then::FocusPage, window, cx, |w| {
            w.move_to_other(pane, index)
        })
    }

    /// Opens `scope` in the active pane, as a preview or for good.
    pub fn open_scope(
        &mut self,
        scope: Scope,
        opening: Opening,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> TabId {
        let pane = self.panes.workspace.active_pane();
        self.change_tabs(Then::FocusPage, window, cx, |w| {
            w.open(pane, scope, opening)
        })
    }

    /// Whether the focus is in `pane`: its strip, its page or the empty pane.
    pub(crate) fn pane_has_focus(&self, pane: usize, window: &Window, cx: &App) -> bool {
        if self.panes.strip_focus[pane.min(1)].contains_focused(window, cx) {
            return true;
        }
        if pane == 0 && self.panes.empty_focus.contains_focused(window, cx) {
            return true;
        }
        self.panes
            .shown(pane)
            .is_some_and(|view| view.read(cx).focus_handle().contains_focused(window, cx))
    }

    /// Where each pane's page stands: below its strip.
    pub(crate) fn place_pages(&mut self, panes: &[Rect], scale: f32, cx: &mut App) {
        for (index, rect) in panes.iter().enumerate() {
            if let Some(view) = self.panes.shown(index).cloned() {
                let timeline = !self.shell.timeline_collapsed;
                let page = page_rect(*rect, timeline, self.bars(index), scale);
                let lifted = self.zen_lifts(index, cx);
                let grown = lifted && self.zen_grown(cx);
                let centring = lifted && self.centring();
                let window_height = self.layout.status_bar.bottom();
                let (page, above, below) = zen::room(page, window_height, grown, centring);
                view.update(cx, |view, _| {
                    view.set_area(page.x, page.y, page.width, page.height);
                    view.set_room(above, below);
                });
            }
        }
    }

    /// The session file of the window's tabs, each with its page's place.
    pub(crate) fn write_tabs(&mut self, cx: &mut Context<Self>) {
        let folds = self.tree.model.folds();
        self.session
            .update(cx, |session, _| session.set_folds(folds));
        let pages: HashMap<TabId, PageState> = self
            .panes
            .views()
            .map(|(tab, view)| (*tab, view.read(cx).page_state(cx)))
            .collect();
        let written = self.session.read(cx).write_workspace(
            &self.panes.workspace,
            |tab| pages.get(&tab).copied().unwrap_or_default(),
            &self.shell,
        );
        if let Err(error) = written {
            eprintln!("estel: {error}");
        }
    }
}

/// The place all panes take together.
pub(crate) fn panes_area(panes: &[Rect]) -> Rect {
    let Some(first) = panes.first().copied() else {
        return Rect::default();
    };
    panes.iter().skip(1).fold(first, |area, rect| {
        let (x, y) = (area.x.min(rect.x), area.y.min(rect.y));
        let right = (area.x + area.width).max(rect.x + rect.width);
        let bottom = (area.y + area.height).max(rect.y + rect.height);
        Rect {
            x,
            y,
            width: right - x,
            height: bottom - y,
        }
    })
}

impl MainWindow {
    /// The keys of tabs and panes, wherever the focus is in the window.
    pub(crate) fn with_pane_keys(
        &self,
        root: gpui_kit::Div,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        root.on_action(cx.listener(|this, _: &CloseTab, window, cx| {
            if !this.something_floats() {
                this.close_active_tab(window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &NextRecentTab, window, cx| {
            if !this.something_floats() {
                this.walk_tabs(false, window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &PreviousRecentTab, window, cx| {
            if !this.something_floats() {
                this.walk_tabs(true, window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &NextTab, window, cx| {
            if !this.something_floats() {
                this.step_tabs(true, window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &PreviousTab, window, cx| {
            if !this.something_floats() {
                this.step_tabs(false, window, cx);
            }
        }))
        .on_action(cx.listener(|this, action: &FocusFirstPane, window, cx| {
            if !this.something_floats() && this.chrome_key_acts(action) {
                this.focus_pane_number(0, window, cx);
            }
        }))
        .on_action(cx.listener(|this, action: &FocusSecondPane, window, cx| {
            if !this.something_floats() && this.chrome_key_acts(action) {
                this.focus_pane_number(1, window, cx);
            }
        }))
        .on_action(cx.listener(|this, action: &SplitPane, window, cx| {
            if !this.something_floats() && this.chrome_key_acts(action) {
                this.split_pane(window, cx);
            }
        }))
        .on_action(cx.listener(|this, action: &Find, window, cx| {
            if !this.something_floats() && this.chrome_key_acts(action) {
                this.open_find(window, cx);
            }
        }))
        .on_action(cx.listener(|this, action: &RawMarkdownPeek, window, cx| {
            if !this.something_floats() && this.chrome_key_acts(action) {
                this.open_peek(window, cx);
            }
        }))
        .on_action(cx.listener(|this, action: &ClosePeek, window, cx| {
            if this.chrome_key_acts(action) {
                this.close_peek(window, cx);
            }
        }))
    }
}
