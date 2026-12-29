//! The Manuscript tree in the left dock: the rows `estel_workspace::tree`
//! gives, drawn on the toolkit's virtual list so that only the rows on
//! screen are built, the filter field under the dock's header, and what a
//! click or a key on a row does. Nothing here writes a file.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use estel_assets::icons::{self, Weight};
use estel_workspace::outline::Scope;
use estel_workspace::tabs::Opening;
use estel_workspace::tree::{ManuscriptTree, Moved, Row, scene_bar};

mod naming;
use gpui_kit::base::input::{Input, InputEditorStyle, InputEvent, InputState};
use gpui_kit::base::{VirtualListScrollHandle, v_virtual_list};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    KeyBinding, MouseButton, ParentElement, Role, ScrollStrategy, SharedString,
    StatefulInteractiveElement, Styled, Subscription, TestSupportExt, Window, div, px, size, svg,
};
use gpui_kit::{Focusable, Pixels, Size, prelude::FluentBuilder};
pub use naming::{NAME_FIELD, NEW_MENU_WIDTH, Naming, first_words};

use crate::MainWindow;
use crate::kit::ring;
use crate::panes::Then;
use crate::shown_text as shown;
use crate::theme::{ActiveTheme, Token};

/// The key context of the tree, in which its keys are bound.
pub const TREE_CONTEXT: &str = "ManuscriptTree";

/// A row, the space between two rows, and the space above the first and
/// below the last.
pub const ROW: f32 = 26.0;
pub const ROW_GAP: f32 = 1.0;
const LIST_PADDING: f32 = 4.0;
/// The hairline under the pinned row and the space around it.
const HAIRLINE_MARGIN: f32 = 4.0;
const HAIRLINE_INSET: f32 = 14.0;
/// A row's highlight: the space either side of it, its corners, the space
/// before its slot and after its text, and how far each level goes in.
const ROW_MARGIN: f32 = 6.0;
const ROW_RADIUS: f32 = 4.0;
const ROW_LEFT: f32 = 8.0;
const ROW_RIGHT: f32 = 8.0;
pub const INDENT: f32 = 14.0;
/// The slot before a row's text (the caret of a container, the bar of a
/// scene), the space after it, and the pinned row's icon.
pub const SLOT: f32 = 12.0;
const SLOT_GAP: f32 = 6.0;
const PINNED_ICON: f32 = 14.0;
const BAR_WIDTH: f32 = 3.0;
const TEXT: f32 = 13.0;
/// The focus ring drawn on a row's shape.
const RING: f32 = 2.0;
/// The filter field: its space from the header and the dock's sides, its
/// height, the space inside it and its icon.
const FIELD_TOP: f32 = 8.0;
const FIELD_SIDE: f32 = 10.0;
pub const FIELD: f32 = 28.0;
const FIELD_PADDING: f32 = 8.0;
const FIELD_ICON: f32 = 14.0;
/// The field's border, inside which what it holds is placed.
const FIELD_BORDER: f32 = 1.0;
/// The glow round a focused field: its width and how strong its accent is.
const GLOW: f32 = 3.0;
const GLOW_ALPHA: f32 = 0.18;

gpui_kit::actions!(
    estel,
    [
        TreeUp,
        TreeDown,
        TreeHome,
        TreeEnd,
        TreePageUp,
        TreePageDown,
        TreeRight,
        TreeLeft,
        TreeOpen,
        TreeFilter,
        TreeEscape,
    ]
);

/// Binds the tree's keys.
pub fn bind_keys(cx: &mut App) {
    let tree = Some(TREE_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("up", TreeUp, tree),
        KeyBinding::new("down", TreeDown, tree),
        KeyBinding::new("home", TreeHome, tree),
        KeyBinding::new("end", TreeEnd, tree),
        KeyBinding::new("pageup", TreePageUp, tree),
        KeyBinding::new("pagedown", TreePageDown, tree),
        KeyBinding::new("right", TreeRight, tree),
        KeyBinding::new("left", TreeLeft, tree),
        KeyBinding::new("enter", TreeOpen, tree),
        KeyBinding::new("/", TreeFilter, tree),
        KeyBinding::new("escape", TreeEscape, tree),
        KeyBinding::new("shift-f10", crate::OpenContextMenu, tree),
        KeyBinding::new("menu", crate::OpenContextMenu, tree),
    ]);
}

/// One entry of the virtual list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entry {
    Row(usize),
    Hairline,
    NoMatches,
}

/// The tree's state in the window.
pub struct TreeView {
    pub model: ManuscriptTree,
    pub scroll: VirtualListScrollHandle,
    /// The filter field while it is open.
    filter: Option<Entity<InputState>>,
    _filter_watch: Option<Subscription>,
    /// The rows, the list's entries and their heights, kept between
    /// frames and built again only when what they show changes.
    rows: Rc<Vec<Row>>,
    entries: Rc<Vec<Entry>>,
    sizes: Rc<Vec<Size<Pixels>>>,
    /// The row of each scene that has one, for telling whether a change
    /// renamed it.
    scene_rows: HashMap<String, usize>,
    /// What the rows must show now, and what they were built for: a key
    /// taken afresh whenever the session, the reading order, the folds or
    /// the filter change, never the same twice.
    revision: u64,
    built: Option<u64>,
    /// The keyboard moved the focus row last, so its ring shows; a press
    /// of the pointer hides it.
    ring: bool,
    /// The focus row when the filter opened, given back when it closes.
    focus_before_filter: Option<Scope>,
    /// The active row changed and is still to be brought into view.
    reveal: bool,
    /// What showed as active when last drawn: the pinned row, and the scene
    /// holding the caret.
    active: Option<(bool, Option<String>)>,
    /// The new row being named.
    naming: Option<Naming>,
    /// The menu `+` opened, and the menu of a container row with the row,
    /// while they may still be open.
    plus_menu: Option<gpui_kit::EntityId>,
    row_menu: Option<(gpui_kit::EntityId, String)>,
    /// Each scene's word count as last counted, and the height of each
    /// scene row's bar as last built, at `scale` device pixels to a pixel.
    words: HashMap<String, usize>,
    bars: HashMap<String, f32>,
    scale: f32,
}

impl TreeView {
    /// A tree with `collapsed` folded.
    pub fn new(collapsed: Vec<String>) -> Self {
        Self {
            model: ManuscriptTree::new(collapsed),
            scroll: VirtualListScrollHandle::new(),
            filter: None,
            _filter_watch: None,
            rows: Rc::default(),
            entries: Rc::default(),
            sizes: Rc::default(),
            scene_rows: HashMap::new(),
            revision: next_revision(),
            built: None,
            ring: false,
            focus_before_filter: None,
            reveal: false,
            active: None,
            naming: None,
            plus_menu: None,
            row_menu: None,
            words: HashMap::new(),
            bars: HashMap::new(),
            scale: 1.0,
        }
    }

    /// The rows as last drawn.
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// The rows as kept between frames; the same list until something
    /// they show changes.
    pub fn built_rows(&self) -> Rc<Vec<Row>> {
        self.rows.clone()
    }

    /// The height of the bar of scene `id`'s row as last built, when it has
    /// one.
    pub fn bar_of(&self, id: &str) -> Option<f32> {
        self.bars.get(id).copied()
    }

    /// The filter field, while it is open.
    pub fn filter(&self) -> Option<&Entity<InputState>> {
        self.filter.as_ref()
    }

    /// The list entry of the row at `index`.
    fn entry_of(&self, index: usize) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| *entry == Entry::Row(index))
    }
}

/// A key no earlier call gave.
fn next_revision() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The element id of a row.
pub fn row_id(scope: &Scope) -> SharedString {
    match scope {
        Scope::Manuscript => "tree-row:manuscript".into(),
        Scope::Container(id) | Scope::Scene(id) => format!("tree-row:{id}").into(),
    }
}

/// The element id of a container row's caret.
pub fn caret_id(container: &str) -> SharedString {
    format!("tree-caret:{container}").into()
}

impl MainWindow {
    /// The rows of the tree now; while a new row is named, of the reading
    /// order as it will be, the new row with no label of its own.
    fn tree_rows(&self, cx: &App) -> Vec<Row> {
        let session = self.session.read(cx);
        match &self.tree.naming {
            None => self
                .tree
                .model
                .rows(session.outline().items(), |scope| session.row_label(scope)),
            Some(naming) => {
                let outline = &naming.preview.outline;
                self.tree.model.rows(outline.items(), |scope| match scope {
                    Scope::Scene(id) if *id == naming.preview.id => Some(String::new()),
                    Scope::Scene(id) => session
                        .scene_title(id)
                        .map(|title| outline.label(scope, Some(&title))),
                    _ => Some(outline.label(scope, None)),
                })
            }
        }
    }

    /// The word count of the open scene `id`, counted when not yet known.
    fn words_of(&mut self, id: &str, cx: &App) -> usize {
        if let Some(words) = self.tree.words.get(id) {
            return *words;
        }
        let words = self.session.read(cx).scene_words(id).unwrap_or(0);
        self.tree.words.insert(id.to_owned(), words);
        words
    }

    /// The bar of each scene in `group`: its length against the longest of
    /// the group.
    fn bars_of(&mut self, group: &[String], cx: &App) -> Vec<(String, Option<f32>)> {
        let counts: Vec<(String, usize)> = group
            .iter()
            .map(|id| (id.clone(), self.words_of(id, cx)))
            .collect();
        let most = counts.iter().map(|(_, words)| *words).max().unwrap_or(0);
        counts
            .into_iter()
            .map(|(id, words)| (id, scene_bar(words, most, self.tree.scale)))
            .collect()
    }

    /// What shows as active: the pinned row while the manuscript's tab is
    /// active, and the scene the caret of the active pane is in.
    fn tree_active(&self, cx: &App) -> (bool, Option<String>) {
        let pane = self.panes.workspace.active_pane();
        let Some(tab) = self.panes.workspace.active_tab() else {
            return (false, None);
        };
        let session = self.session.read(cx);
        let scene = self
            .panes
            .shown(pane)
            .and_then(|page| page.read(cx).caret_doc())
            .and_then(|doc| session.store().get(doc)?.scene_id.clone());
        (tab.scope == Scope::Manuscript, scene)
    }

    /// Builds the rows, the list's entries and their heights again.
    fn rebuild_tree(&mut self, cx: &App) {
        let rows = self.tree_rows(cx);
        self.tree.model.keep_focus(&self.tree.rows, &rows);
        let mut entries = Vec::with_capacity(rows.len() + 2);
        for index in 0..rows.len() {
            entries.push(Entry::Row(index));
            if index == 0 {
                entries.push(Entry::Hairline);
            }
        }
        if !rows.is_empty() && self.tree.model.no_matches(&rows) {
            entries.push(Entry::NoMatches);
        }
        let count = entries.len();
        let sizes = entries
            .iter()
            .enumerate()
            .map(|(at, entry)| {
                let mut height = match entry {
                    Entry::Row(_) | Entry::NoMatches => ROW + ROW_GAP,
                    Entry::Hairline => 2.0 * HAIRLINE_MARGIN + 1.0 + ROW_GAP,
                };
                if at == 0 {
                    height += LIST_PADDING;
                }
                if at + 1 == count {
                    height += LIST_PADDING - ROW_GAP;
                }
                size(px(0.0), px(height))
            })
            .collect();
        let groups: Vec<Vec<String>> = {
            let session = self.session.read(cx);
            let outline = match &self.tree.naming {
                Some(naming) => &naming.preview.outline,
                None => session.outline(),
            };
            rows.iter()
                .filter_map(|row| match &row.scope {
                    Scope::Scene(id) => Some(outline.group_of(id).to_vec()),
                    _ => None,
                })
                .collect()
        };
        self.tree.bars.clear();
        for group in groups {
            for (id, bar) in self.bars_of(&group, cx) {
                if let Some(bar) = bar {
                    self.tree.bars.insert(id, bar);
                }
            }
        }
        self.tree.scene_rows = rows
            .iter()
            .enumerate()
            .filter_map(|(at, row)| match &row.scope {
                Scope::Scene(id) => Some((id.clone(), at)),
                _ => None,
            })
            .collect();
        self.tree.rows = Rc::new(rows);
        self.tree.entries = Rc::new(entries);
        self.tree.sizes = Rc::new(sizes);
        self.tree.built = Some(self.tree.revision);
    }

    /// The keyboard brought the focus into the tree: its focus row shows
    /// its ring.
    pub(crate) fn tree_by_keyboard(&mut self) {
        self.tree.ring = true;
    }

    /// The rows show something that changed: they are built again before
    /// the next frame.
    pub(crate) fn tree_changed(&mut self) {
        self.tree.revision = next_revision();
    }

    /// A scene changed: when its label is no longer the one its row shows,
    /// or a bar of its container no longer has its height, the rows are
    /// built again. Typing changes neither on most keys.
    pub(crate) fn tree_scene_changed(&mut self, doc: estel_workspace::DocId, cx: &App) {
        let session = self.session.read(cx);
        let Some(id) = session
            .store()
            .get(doc)
            .and_then(|open| open.scene_id.clone())
        else {
            return;
        };
        let Some(&at) = self.tree.scene_rows.get(&id) else {
            return;
        };
        let label = session.row_label(&Scope::Scene(id.clone()));
        if self.tree.naming.is_none()
            && self.tree.rows.get(at).map(|row| &row.label) != label.as_ref()
        {
            self.tree_changed();
        }
        let words = session.scene_words(&id).unwrap_or(0);
        if self.tree.words.get(&id) == Some(&words) {
            return;
        }
        self.tree.words.insert(id.clone(), words);
        let group = session.outline().group_of(&id).to_vec();
        let moved = self
            .bars_of(&group, cx)
            .into_iter()
            .any(|(scene, bar)| self.tree.bars.get(&scene).copied() != bar);
        if moved {
            self.tree_changed();
        }
    }

    /// Brings the rows up to date before they are drawn: built again when
    /// what they show changed, the focus row of rows that went, and the
    /// active row into view when it changed.
    fn refresh_tree(&mut self, window: &Window, cx: &App) {
        let scale = window.scale_factor();
        if scale != self.tree.scale {
            self.tree.scale = scale;
            self.tree_changed();
        }
        if self.tree.built != Some(self.tree.revision) {
            self.rebuild_tree(cx);
        }
        if self.dock_focus.is_focused(window) && self.tree.model.focus().is_none() {
            let active = self.tree_active(cx);
            let start = self
                .tree
                .rows
                .iter()
                .find(|row| match (&row.scope, &active) {
                    (Scope::Manuscript, (true, _)) => true,
                    (Scope::Scene(id), (false, Some(scene))) => id == scene,
                    _ => false,
                })
                .or(self.tree.rows.first())
                .map(|row| row.scope.clone());
            self.tree.model.set_focus(start);
        }
        let active = self.tree_active(cx);
        if self.tree.active.as_ref() != Some(&active) {
            self.tree.active = Some(active);
            self.tree.reveal = true;
        }
        // The list knows its height only once it was drawn; until then the
        // active row waits to be brought into view.
        let shown = self.tree.scroll.bounds().size.height >= px(ROW);
        if self.tree.reveal && shown {
            self.tree.reveal = false;
            let active = self.tree.active.clone().unwrap_or_default();
            let target = self.tree.rows.iter().position(|row| match &row.scope {
                Scope::Manuscript => active.0,
                Scope::Scene(id) => !active.0 && active.1.as_deref() == Some(id),
                Scope::Container(_) => false,
            });
            if let Some(entry) = target.and_then(|index| self.tree.entry_of(index)) {
                self.tree
                    .scroll
                    .scroll_to_item(entry, ScrollStrategy::Nearest);
            }
        }
    }

    /// The dock's body: the filter field when it is open, and the rows.
    pub(crate) fn tree_body(&mut self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.refresh_tree(window, cx);
        let mut parts = Vec::new();
        if let Some(field) = self.filter_field(window, cx) {
            parts.push(field);
        }
        let list = v_virtual_list(
            cx.entity(),
            "manuscript-tree",
            self.tree.sizes.clone(),
            |this: &mut MainWindow, range: Range<usize>, window, cx| {
                this.tree_entries(range, window, cx)
            },
        )
        .track_scroll(&self.tree.scroll)
        .size_full();
        parts.push(
            div()
                .id("dock-body")
                .role(Role::Tree)
                .aria_label(shown::MANUSCRIPT)
                // While a new row is named its field has every key: the
                // tree's keys are not bound.
                .when(self.tree.naming.is_none(), |body| {
                    body.key_context(TREE_CONTEXT)
                })
                .track_focus(&self.dock_focus)
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        // A press anywhere in the tree hides the ring.
                        if this.tree.ring {
                            this.tree.ring = false;
                            cx.notify();
                        }
                    }),
                )
                .on_action(cx.listener(|this, _: &TreeUp, window, cx| {
                    this.tree_key(window, cx, |tree, rows, _| tree.step(rows, -1))
                }))
                .on_action(cx.listener(|this, _: &TreeDown, window, cx| {
                    this.tree_key(window, cx, |tree, rows, _| tree.step(rows, 1))
                }))
                .on_action(cx.listener(|this, _: &TreeHome, window, cx| {
                    this.tree_key(window, cx, |tree, rows, _| tree.to_end(rows, false))
                }))
                .on_action(cx.listener(|this, _: &TreeEnd, window, cx| {
                    this.tree_key(window, cx, |tree, rows, _| tree.to_end(rows, true))
                }))
                .on_action(cx.listener(|this, _: &TreePageUp, window, cx| {
                    this.tree_key(window, cx, |tree, rows, page| tree.step(rows, -page))
                }))
                .on_action(cx.listener(|this, _: &TreePageDown, window, cx| {
                    this.tree_key(window, cx, |tree, rows, page| tree.step(rows, page))
                }))
                .on_action(cx.listener(|this, _: &TreeRight, window, cx| {
                    this.tree_key(window, cx, |tree, rows, _| tree.right(rows))
                }))
                .on_action(cx.listener(|this, _: &TreeLeft, window, cx| {
                    this.tree_key(window, cx, |tree, rows, _| tree.left(rows))
                }))
                .on_action(cx.listener(|this, _: &TreeOpen, window, cx| {
                    if let Some(scope) = this.tree.model.focus().cloned() {
                        this.open_from_tree(scope, Opening::Preview, Then::FocusPage, window, cx);
                    }
                }))
                .on_action(cx.listener(|this, _: &TreeFilter, window, cx| {
                    this.open_filter(window, cx);
                }))
                .on_action(cx.listener(|this, _: &crate::OpenContextMenu, window, cx| {
                    if let Some(Scope::Container(id)) = this.tree.model.focus().cloned() {
                        let anchor = this.row_area(&Scope::Container(id.clone()));
                        this.open_new_menu(Some(id), anchor, true, window, cx);
                    }
                }))
                .on_action(cx.listener(|this, _: &TreeEscape, window, cx| {
                    if this.tree.model.filtering() {
                        this.close_filter(window, cx);
                    } else {
                        cx.propagate();
                    }
                }))
                .child(list)
                .test_support()
                .into_any_element(),
        );
        parts
    }

    /// Where the row of `scope` is in the window, about: for a menu opened
    /// by a key, under the row.
    fn row_area(&self, scope: &Scope) -> crate::kit::menu::Area {
        let dock = self.layout.left_dock.unwrap_or_default();
        let top = dock.y
            + crate::shell::HEADER
            + if self.tree.filter.is_some() {
                FIELD_TOP + FIELD
            } else {
                0.0
            };
        let entry = self
            .tree
            .rows
            .iter()
            .position(|row| &row.scope == scope)
            .and_then(|index| self.tree.entry_of(index))
            .unwrap_or(0);
        let above: f32 = self.tree.sizes[..entry.min(self.tree.sizes.len())]
            .iter()
            .map(|size| f32::from(size.height))
            .sum();
        let scrolled = f32::from(self.tree.scroll.base_handle().offset().y);
        let first = if entry == 0 { LIST_PADDING } else { 0.0 };
        crate::kit::menu::Area {
            x: dock.x + ROW_MARGIN,
            y: top + above + first + scrolled,
            width: dock.width - 2.0 * ROW_MARGIN,
            height: ROW,
        }
    }

    /// How many rows a page of the tree is: the rows that fit its body.
    fn tree_page(&self) -> isize {
        let body = self.layout.left_dock.map_or(0.0, |dock| dock.height)
            - crate::shell::HEADER
            - if self.tree.filter.is_some() {
                FIELD_TOP + FIELD
            } else {
                0.0
            };
        ((body / (ROW + ROW_GAP)).floor() as isize - 1).max(1)
    }

    /// A key of the tree: `step` moves on the rows; the focus row is kept
    /// in view.
    fn tree_key(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        step: impl FnOnce(&mut ManuscriptTree, &[Row], isize) -> Moved,
    ) {
        self.refresh_tree(window, cx);
        let rows = self.tree.rows.clone();
        let page = self.tree_page();
        let moved = step(&mut self.tree.model, &rows, page);
        if !self.tree.ring {
            self.tree.ring = true;
            cx.notify();
        }
        if moved == Moved::Fold {
            self.tree_changed();
        }
        if moved != Moved::Nothing {
            self.refresh_tree(window, cx);
            if let Some(entry) = self
                .tree
                .model
                .focus_index(&self.tree.rows)
                .and_then(|index| self.tree.entry_of(index))
            {
                self.tree
                    .scroll
                    .scroll_to_item(entry, ScrollStrategy::Nearest);
            }
            cx.notify();
        }
    }

    /// Opens `scope` from the tree in the active pane.
    fn open_from_tree(
        &mut self,
        scope: Scope,
        opening: Opening,
        then: Then,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pane = self.panes.workspace.active_pane();
        self.change_tabs(then, window, cx, |w| w.open(pane, scope, opening));
    }

    /// `/`: opens the filter field under the header, or gives it the focus.
    fn open_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
    fn close_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
    fn leave_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
    fn filter_field(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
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

    /// The entries of the list in `range`.
    fn tree_entries(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let entries = self.tree.entries.clone();
        let rows = self.tree.rows.clone();
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let count = entries.len();
        let focused = self.dock_focus.is_focused(window) && self.tree.ring;
        let active = self.tree.active.clone().unwrap_or_default();
        range
            .filter_map(|at| {
                let entry = *entries.get(at)?;
                let top = if at == 0 { LIST_PADDING } else { 0.0 };
                let bottom = if at + 1 == count {
                    LIST_PADDING - ROW_GAP
                } else {
                    0.0
                };
                Some(match entry {
                    Entry::Hairline => div()
                        .id("tree-hairline")
                        .w_full()
                        .pt(px(HAIRLINE_MARGIN))
                        .pb(px(HAIRLINE_MARGIN + ROW_GAP + bottom))
                        .px(px(HAIRLINE_INSET))
                        .child(div().h(px(1.0)).w_full().bg(colour(Token::BorderSubtle)))
                        .test_support()
                        .into_any_element(),
                    Entry::NoMatches => div()
                        .id("tree-no-matches")
                        .role(Role::Label)
                        .aria_label(shown::NO_MATCHES)
                        .w_full()
                        .pb(px(ROW_GAP + bottom))
                        .px(px(ROW_MARGIN + ROW_LEFT))
                        .child(
                            div()
                                .h(px(ROW))
                                .flex()
                                .items_center()
                                .text_size(px(TEXT))
                                .text_color(colour(Token::TextMuted))
                                .child(shown::NO_MATCHES),
                        )
                        .test_support()
                        .into_any_element(),
                    Entry::Row(index) => {
                        let row = &rows[index];
                        let is_focus = focused && self.tree.model.focus() == Some(&row.scope);
                        self.tree_row(row, top, bottom, is_focus, &active, cx)
                    }
                })
            })
            .collect()
    }

    /// One row, with `top` and `bottom` extra space for the list's ends.
    fn tree_row(
        &self,
        row: &Row,
        top: f32,
        bottom: f32,
        is_focus: bool,
        active: &(bool, Option<String>),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let caret_scene = matches!(&row.scope, Scope::Scene(id) if active.1.as_deref() == Some(id));
        let highlighted = match &row.scope {
            Scope::Manuscript => active.0,
            Scope::Scene(_) => caret_scene && !active.0,
            Scope::Container(_) => false,
        };
        let slot = match &row.scope {
            Scope::Manuscript => svg()
                .path(icons::path("scroll", Weight::Regular))
                .size(px(PINNED_ICON))
                .flex_none()
                .text_color(colour(if highlighted {
                    Token::AccentPrimary
                } else {
                    Token::TextSecondary
                }))
                .into_any_element(),
            Scope::Container(id) => {
                let icon = if row.open == Some(true) {
                    "caret-down"
                } else {
                    "caret-right"
                };
                let container = id.clone();
                div()
                    .id(caret_id(id))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(SLOT))
                    .h(px(ROW))
                    .child(
                        svg()
                            .path(icons::path(icon, Weight::Regular))
                            .size(px(SLOT))
                            .text_color(colour(Token::TextMuted)),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                            this.tree.model.toggle(&container);
                            this.tree_changed();
                            this.tree.ring = false;
                            this.tree
                                .model
                                .set_focus(Some(Scope::Container(container.clone())));
                            window.focus(&this.dock_focus, cx);
                            cx.notify();
                        }),
                    )
                    .test_support()
                    .into_any_element()
            }
            Scope::Scene(id) => {
                let bar = self.tree.bars.get(id).copied().map(|height| {
                    let (ink, alpha) = if caret_scene {
                        (Token::AccentPrimary, 0.8)
                    } else {
                        (Token::TextMuted, 0.5)
                    };
                    div()
                        .w(px(BAR_WIDTH))
                        .h(px(height))
                        .rounded(px(1.0))
                        .bg(colour(ink))
                        .opacity(alpha)
                });
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(SLOT))
                    .h(px(ROW))
                    .children(bar)
                    .into_any_element()
            }
        };
        let left = match row.scope {
            // The pinned row's icon stands where a slot and its gap would.
            Scope::Manuscript => ROW_LEFT + SLOT_GAP,
            _ => ROW_LEFT + INDENT * row.depth as f32,
        };
        let scope = row.scope.clone();
        let naming = self.is_naming(&row.scope);
        let text = match naming.then(|| self.name_field(cx)).flatten() {
            Some(field) => field,
            None => div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(row.label.clone())
                .into_any_element(),
        };
        let mut shape = div()
            .relative()
            .flex()
            .items_center()
            .gap(px(SLOT_GAP))
            .h(px(ROW))
            .pl(px(left))
            .pr(px(ROW_RIGHT))
            .rounded(px(ROW_RADIUS))
            .text_size(px(TEXT))
            .text_color(colour(Token::TextPrimary))
            .font_weight(if highlighted {
                FontWeight::MEDIUM
            } else {
                FontWeight::NORMAL
            })
            .child(slot)
            .child(text);
        shape = if naming {
            shape
        } else if highlighted {
            shape.bg(colour(Token::BgActive))
        } else if self.menu_open_on(&row.scope) {
            // The row whose menu is open keeps its hover look.
            shape.bg(colour(Token::BgHover))
        } else {
            shape.hover(|style| style.bg(colour(Token::BgHover)))
        };
        if is_focus {
            shape = shape.child(
                div()
                    .id("tree-ring")
                    .absolute()
                    .inset_0()
                    .rounded(px(ROW_RADIUS))
                    .border(px(RING))
                    .border_color(colour(Token::AccentPrimary))
                    .test_support(),
            );
        }
        let menu_scope = row.scope.clone();
        let mut element = div()
            .id(row_id(&row.scope))
            .role(Role::TreeItem)
            .aria_label(SharedString::from(row.label.clone()))
            .aria_level(row.depth + 1)
            .aria_selected(highlighted)
            .w_full()
            .pt(px(top))
            .pb(px(ROW_GAP + bottom))
            .px(px(ROW_MARGIN))
            .child(shape);
        if naming {
            return element.test_support().into_any_element();
        }
        if let Scope::Container(id) = &menu_scope {
            let id = id.clone();
            element = element.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &gpui_kit::MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.tree.ring = false;
                    this.tree
                        .model
                        .set_focus(Some(Scope::Container(id.clone())));
                    window.focus(&this.dock_focus, cx);
                    let anchor = crate::kit::menu::Area {
                        x: f32::from(event.position.x),
                        y: f32::from(event.position.y),
                        width: 0.0,
                        height: 0.0,
                    };
                    this.open_new_menu(Some(id.clone()), anchor, false, window, cx);
                }),
            );
        }
        element = element.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &gpui_kit::MouseDownEvent, window, cx| {
                window.prevent_default();
                this.tree.ring = false;
                this.tree.model.set_focus(Some(scope.clone()));
                if event.click_count >= 2 {
                    this.open_from_tree(
                        scope.clone(),
                        Opening::Permanent,
                        Then::FocusPage,
                        window,
                        cx,
                    );
                } else {
                    window.focus(&this.dock_focus, cx);
                    this.open_from_tree(scope.clone(), Opening::Preview, Then::Stay, window, cx);
                }
            }),
        );
        if let Some(open) = row.open {
            element = element.aria_expanded(open);
        }
        element.test_support().into_any_element()
    }
}

#[cfg(test)]
mod tests;
