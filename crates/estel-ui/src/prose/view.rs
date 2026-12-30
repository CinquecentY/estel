//! The prose page of the window: scrolls the scenes of a folder as one
//! column of text, lays out what is near the screen and hands the rows to the
//! one canvas element that draws them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use estel_core::{Block, BlockId, BlockKind};
use estel_workspace::outline::Scope;
use estel_workspace::{
    DocId, MultibufferState, PageState, SceneSlot, SessionEvent, WorkspaceSession,
    estimate_scene_height, offset_in_scene, place_in_scene,
};
use gpui_kit::base::AutoScroll;
use gpui_kit::{
    AnyElement, App, Context, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Render, Role, ScrollDelta, ScrollEvent, StatefulInteractiveElement, Styled, Subscription,
    TestSupportExt, WindowTextSystem, div, font, px,
};
use gpui_kit::{Window, base::TestTextExt as _};

use super::accessibility::{push_runs, push_selection, rows_for, selection_ends};
use super::blink::Blink;
use super::cache::{LayoutCache, LayoutKey};
use super::caret::{Caret, first_place, pos_of};
use super::commands::Command;
use super::flow::{SceneLayout, layout_scene_with};
use super::frame::{FrameBuilder, FrameRows, RowGeometry};
use super::layout::{LayoutContext, VisualRow, layout_block_with, token_colour};
use super::look::ProseLook;
use super::motion::{PinMotions, Press};
use super::nav::{Pos, row_of};
use super::notes::{NoteCache, Notes};
use super::paint::{ProseCanvasElement, Ring};
use super::pins::EditingMarker;
use super::place::Selection;
use super::typography::{ParagraphStyle, Typography};
use crate::theme::{ActiveTheme, Theme, Token};
use crate::{
    CollapseMarker, CopySelection, CutSelection, DeleteBackward, DeleteForward, DeleteWordBackward,
    DeleteWordForward, IndentItem, InsertNewline, InsertSoftBreak, MoveCaret, OpenContextMenu,
    OutdentItem, Paste, PasteAsPlainText, Redo, SelectAll, StartChord, ToggleBold, ToggleItalic,
    ToggleMarkerNotes, ToggleStrike, Undo,
};
use crate::{InsertSceneBreak, SetBlockStyle, ToggleBulletList, ToggleNumberedList};

/// How far a column or a height may move before it counts as changed, in
/// logical pixels. Layout is in floating point and the same text lays out to
/// the same number, so this only absorbs rounding.
const SAME_COLUMN: f32 = 0.001;
const SAME_HEIGHT: f64 = 0.01;

/// The row the writer is reading, as the first one that is at least partly on
/// the screen: which block it is in, the byte of the block's text where it
/// starts, and how far its top is from the top of the pane (negative while
/// the row is partly above the edge). A new style or a new column sets the
/// text in other rows, and the row that now holds that byte is put at the
/// same distance.
struct RowPlace {
    slot: usize,
    block: usize,
    /// The byte the row is found again by, and the side of a wrap it is on.
    /// A caret at the end of a row that wraps is also at the start of the
    /// next one; the affinity says which of the two rows it is drawn on, so
    /// it is kept with the byte.
    byte: usize,
    upstream: bool,
    y: f32,
    /// How far the row's top is from the top of its scene, as the layout the
    /// place was found in had it.
    inside: f32,
}

/// The row of `rows` that holds `byte`, on the side of a wrap `upstream` says.
fn row_holding(rows: &[VisualRow], byte: usize, upstream: bool) -> usize {
    let ranges: Vec<_> = rows.iter().map(|row| row.range.clone()).collect();
    row_of(&ranges, byte, upstream)
}

/// The room the rows lift in a scene above the text line that holds `byte`
/// of block `block` (on the side of a wrap `upstream` says), that line's own
/// included.
pub(super) fn lift_through(scene: &SceneLayout, block: usize, byte: usize, upstream: bool) -> f32 {
    let above: f32 = scene.blocks[..block.min(scene.blocks.len())]
        .iter()
        .map(|placed| placed.layout.rows.iter().map(|row| row.lift).sum::<f32>())
        .sum();
    let Some(placed) = scene.blocks.get(block) else {
        return above;
    };
    let rows = &placed.layout.rows;
    let held = row_holding(rows, byte, upstream);
    above + rows.iter().take(held + 1).map(|row| row.lift).sum::<f32>()
}

/// Where the row of `block` that holds `byte` is in `scene`: how far its top is
/// from the scene's top, and how tall it is.
pub(super) fn row_inside(
    scene: &SceneLayout,
    block: usize,
    byte: usize,
    upstream: bool,
) -> Option<(f32, f32)> {
    let placed = scene.blocks.get(block)?;
    let row = placed
        .layout
        .rows
        .get(row_holding(&placed.layout.rows, byte, upstream))?;
    Some((placed.y + row.y, row.height))
}

impl RowPlace {
    /// The place of the first row of text that shows now, found in the scenes
    /// of the last frame at the page's scroll position as it is now, so that
    /// a scroll that came after that frame is taken into account. A scene's
    /// heading has no text to find again, so with the heading at the top of
    /// the screen the row under it is the one. `None` when a scene that shows
    /// was not laid out in the last frame.
    fn of(
        page: &MultibufferState,
        scenes: &HashMap<usize, SceneLayout>,
        caret: Option<Pos>,
        pane_height: f32,
    ) -> Option<Self> {
        let scroll_top = page.scroll_top() as f32;
        // The caret's row, when it is on the screen, is what the writer is
        // looking at: it is found again by the caret's own byte.
        if let Some(at) = caret
            && let Some(scene) = scenes.get(&at.scene)
            && let Some(placed) = scene.blocks.get(at.block)
        {
            let top = page.offset(at.scene) as f32 - scroll_top;
            let row = &placed.layout.rows[row_holding(&placed.layout.rows, at.byte, at.upstream)];
            let y = top + placed.y + row.y;
            if y + row.height > 0.0 && y < pane_height {
                return Some(Self {
                    slot: at.scene,
                    block: at.block,
                    byte: at.byte,
                    upstream: at.upstream,
                    y,
                    inside: placed.y + row.y,
                });
            }
        }
        for slot in page.visible_range() {
            let scene = scenes.get(&slot)?;
            let top = page.offset(slot) as f32 - scroll_top;
            for (block, placed) in scene.blocks.iter().enumerate() {
                for row in &placed.layout.rows {
                    let y = top + placed.y + row.y;
                    if y + row.height > 0.0 {
                        return Some(Self {
                            slot,
                            block,
                            byte: row.range.start,
                            upstream: false,
                            y,
                            inside: placed.y + row.y,
                        });
                    }
                }
            }
        }
        None
    }

    /// How far into `scene` the page has to be scrolled from the scene's top
    /// for the row that holds the byte to be where the anchor row was.
    fn distance_in(&self, scene: &SceneLayout) -> Option<f64> {
        let placed = scene.blocks.get(self.block)?;
        let rows = &placed.layout.rows;
        let row = rows.get(row_holding(rows, self.byte, self.upstream))?;
        Some(f64::from(placed.y + row.y - self.y))
    }
}

/// Whether `block` holds a marker that is a pin: the only blocks whose rows
/// are laid out differently while the page lifts its rows.
fn holds_pins(block: &Block) -> bool {
    block.markers().iter().any(|marker| !marker.escaped)
}

/// The scene at place `slot` laid out through `cache`.
#[allow(clippy::too_many_arguments)]
pub(super) fn lay_out_scene(
    cache: &mut LayoutCache,
    session: &WorkspaceSession,
    slots: &[SceneSlot],
    slot: usize,
    ctx: &LayoutContext,
    hash: u64,
    editing: Option<EditingMarker>,
    scope: Option<&Scope>,
) -> Option<SceneLayout> {
    let doc = slots.get(slot)?.doc;
    let open = session.store().get(doc)?;
    // A scene with no block is shown as one empty paragraph.
    let empty = [Block::new(
        BlockId::VIRTUAL,
        BlockKind::Paragraph,
        String::new(),
    )];
    let shown: &[Block] = if open.doc.blocks.is_empty() {
        &empty
    } else {
        &open.doc.blocks
    };
    let blocks = shown
        .iter()
        .map(|block| {
            let open = editing
                .filter(|marker| marker.doc == doc && marker.block == block.id)
                .map(|marker| marker.start);
            let key = LayoutKey {
                doc,
                block: block.id,
                rev: block.rev(),
                width: ctx.column.to_bits(),
                typography_hash: hash,
                markers_expanded: ctx.notes.lifted && holds_pins(block),
                editing: open,
            };
            let notes = ctx.notes.cache.filter(|_| holds_pins(block));
            let owner = (doc, block.id);
            if let Some(notes) = notes {
                // The notes of a block are kept while the block is laid out,
                // whether its layout is made now or taken from the cache.
                notes.borrow_mut().own(owner);
            }
            let laid = cache.get_or_layout(key, || {
                // A block laid out again keeps the notes its layout asks
                // for, and no others.
                if let Some(notes) = notes {
                    notes.borrow_mut().begin_layout(owner, ctx.notes.lifted);
                }
                let laid = layout_block_with(block, ctx, open);
                if let Some(notes) = notes {
                    notes.borrow_mut().end_layout();
                }
                laid
            });
            // While the lift slides, the places of the rows are those of the
            // fully lifted layout at the scale of the moment.
            let scale = cache.lift_scale();
            if key.markers_expanded && scale < super::cache::WHOLE_LIFT {
                std::rc::Rc::new(laid.slid(scale))
            } else {
                laid
            }
        })
        .collect();
    let openings_of = |slot: usize| match (scope, slots.get(slot)) {
        (Some(scope), Some(at)) => session.openings_above(scope, at.doc),
        _ => Vec::new(),
    };
    let here = openings_of(slot);
    // The space the next scene asks for above it: its first opening's, or
    // its divider's.
    let next_space = (slot + 1 < slots.len()).then(|| {
        super::opening::space_above(&openings_of(slot + 1))
            .unwrap_or(ctx.typography.divider_margin_above)
    });
    let first_on_page = slot == 0;
    let openings = (!here.is_empty()).then(|| {
        let story_title = session.title().unwrap_or_default().to_owned();
        let key = super::opening::OpeningsKey {
            openings: here.clone(),
            story_title: story_title.clone(),
            first_on_page,
            width: ctx.column.to_bits(),
            typography_hash: hash,
        };
        cache.get_or_lay_out_openings(key, || {
            super::opening::lay_out_openings(&here, &story_title, first_on_page, ctx)
        })
    });
    // A divider names the scene as its row in the tree does.
    let title = session.scene_label(doc).unwrap_or_else(|| open.title());
    Some(layout_scene_with(
        blocks,
        first_on_page,
        next_space,
        &title,
        openings,
        ctx,
    ))
}

/// How wide the text column is: the width of the characters per row the
/// design asks for, or all the room there is where that is more. A font that
/// cannot give the width of a character has no column of its own, so the text
/// takes the room.
pub(super) fn column_width(text: &WindowTextSystem, look: &ProseLook, pane_width: f32) -> f32 {
    let typography = &look.typography;
    let room = (pane_width - 2.0 * typography.pane_padding).max(typography.column_min);
    text.ch_advance(
        text.resolve_font(&font(look.family.clone())),
        px(typography.body_size),
    )
    .map_or(room, |advance| {
        (typography.column_chars * f32::from(advance)).min(room)
    })
}

/// The prose page of a window. It reads the scenes of the folder from the
/// session and owns everything about how they are shown: where the page is
/// scrolled to, how tall each scene was measured to be, the layouts kept for
/// the next frame and whether the focus ring shows. Two views of one folder
/// are two pages that scroll on their own.
///
/// The frame does its measuring inside [`Self::render`] and writes only to
/// the view's own fields, so a measured height or a scroll step never has to
/// notify anything: the next frame simply reads them back. The session is
/// only read.
pub struct ProseView {
    pub(super) session: Entity<WorkspaceSession>,
    pub(super) page: MultibufferState,
    look: ProseLook,
    pub(super) cache: LayoutCache,
    last_column: Option<f32>,
    last_look: Option<ProseLook>,
    /// The scenes of the last frame, to find the row being read by.
    pub(super) laid: HashMap<usize, SceneLayout>,
    frame: FrameRows,
    focus: FocusHandle,
    ring: bool,
    /// The focus last left the page while the window was active.
    left_while_active: bool,
    /// Where the caret is and what is selected.
    pub(super) caret: Caret,
    pub(super) blink: Blink,
    pub(super) auto_scroll: AutoScroll,
    /// What the last frame measured: the left edge of the column and its
    /// width from the left edge of the pane, and the pane's size.
    pub(super) column_left: f32,
    pub(super) column: f32,
    pub(super) pane: (f32, f32),
    /// Where the page is in the window and how big: left, top, width and
    /// height. `None` fills the window.
    pub(super) area: Option<(f32, f32, f32, f32)>,
    /// The text system of the window, kept for the keys and the pointer, which
    /// lay scenes out between frames.
    pub(super) text: Option<std::rc::Rc<WindowTextSystem>>,
    /// The text an input method is composing, if one is.
    pub(super) composition: Option<super::ime::Composition>,
    /// The result an input method may still send for text the page finished.
    pub(super) absorb: Option<super::ime::Absorb>,
    /// The page refuses text input for a frame or two, so the system ends the
    /// composition on its side.
    pub(super) committing: bool,
    pub(super) committing_frames: u8,
    /// Whether Smart Typography is on. One fact of the page, on by default;
    /// no setting, key or option changes it yet.
    pub(super) smart_typography: bool,
    /// The em dash the last keystroke made, while it is still the thing just
    /// before the caret.
    pub(super) dash: Option<estel_core::edit::DashFact>,
    /// The marker shown as its source because the writer is editing it. A
    /// fact of this page only: never saved, never a step of the history.
    pub(super) editing: Option<EditingMarker>,
    /// The pin the pointer is over.
    pub(super) hovered_pin: Option<super::pins::Hovered>,
    /// Where the pointer rests over the pane, so that the pin under it is
    /// found again when the page moves under it.
    pub(super) pointer: Option<(f32, f32)>,
    /// Where the pane stands in the window and at what scale, as the pointer
    /// last told: a pin's hit area follows the pin as it is drawn.
    pub(super) pin_pane: super::pins::Pane,
    /// Whether every pin on the page is open for its note. One fact of the
    /// page: only the key that toggles it changes it, it is never saved, and
    /// it is off when the program starts.
    pub(super) markers_expanded: bool,
    /// The motions of the pins, a key press waiting for the layout that has
    /// the pins to give them to, and whether the last frame asked for another.
    pub(super) motions: PinMotions,
    pub(super) press: Option<Press>,
    pub(super) animating: bool,
    /// The notes shaped so far.
    pub(super) notes: RefCell<NoteCache>,
    /// Whether the last frame laid its rows out lifted, and the moment it was
    /// drawn for.
    pub(super) lifted: bool,
    last_lifted: Option<bool>,
    /// The place of the caret as the last frame drew it, with the id of its
    /// block: the row the writer was reading when a key moved the caret or
    /// left a marker.
    last_caret: Option<(Pos, Option<BlockId>)>,
    /// Where the caret was when the window was last told, so it is told when
    /// it moves.
    reported_caret: Option<Selection<super::place::Place>>,
    /// What the page shows, which decides its openings: none for a page
    /// made of documents alone.
    pub(super) scope: Option<Scope>,
    /// The first row of text the last frame showed, with the document of its
    /// scene, and the outline that frame was laid out from: when the outline
    /// changes, the openings above a scene can change height, and that row
    /// stays where it was.
    last_top: Option<(DocId, RowPlace)>,
    last_outline: Option<u64>,
    /// Kept so they end with the view.
    _subscriptions: Vec<Subscription>,
}

impl ProseView {
    /// A page of every scene of `session`, in the order they were opened,
    /// scrolled to the top.
    pub fn new(
        cx: &mut Context<Self>,
        session: Entity<WorkspaceSession>,
        look: impl Into<ProseLook>,
    ) -> Self {
        let docs = session.read(cx).store().ids().to_vec();
        Self::of_docs(cx, session, &docs, look)
    }

    /// A page of the scenes `docs` of `session`, in that order, scrolled to
    /// the top: what one tab shows.
    pub fn of_docs(
        cx: &mut Context<Self>,
        session: Entity<WorkspaceSession>,
        docs: &[DocId],
        look: impl Into<ProseLook>,
    ) -> Self {
        let store = session.read(cx).store();
        let mut page = MultibufferState::new(docs.iter().filter_map(|&id| {
            let open = store.get(id)?;
            Some((id, estimate_scene_height(&open.doc)))
        }));
        let look: ProseLook = look.into();
        let pad = f64::from(Typography::STANDARD.pane_padding);
        page.set_padding(pad, pad);
        // The caret starts at the first place of the page.
        let caret = Caret {
            selection: first_place(session.read(cx), page.slots()).map(Selection::caret),
            ..Caret::default()
        };
        let watch = cx.subscribe(&session, |this, _, event: &SessionEvent, cx| {
            this.on_session_event(event, cx);
        });
        Self {
            session,
            page,
            smart_typography: look.smart_typography,
            look,
            cache: LayoutCache::default(),
            last_column: None,
            last_look: None,
            laid: HashMap::new(),
            frame: FrameRows::default(),
            focus: cx.focus_handle().tab_stop(true),
            ring: false,
            left_while_active: false,
            caret,
            blink: Blink::default(),
            auto_scroll: AutoScroll::default(),
            column_left: 0.0,
            column: 0.0,
            pane: (0.0, 0.0),
            area: None,
            text: None,
            composition: None,
            absorb: None,
            committing: false,
            committing_frames: 0,
            dash: None,
            editing: None,
            hovered_pin: None,
            pointer: None,
            pin_pane: super::pins::Pane::default(),
            markers_expanded: false,
            motions: PinMotions::default(),
            press: None,
            animating: false,
            notes: RefCell::new(NoteCache::default()),
            lifted: false,
            last_lifted: None,
            last_caret: None,
            reported_caret: None,
            scope: None,
            last_top: None,
            last_outline: None,
            _subscriptions: vec![watch],
        }
    }

    /// Makes the page notice when it gains or loses the keyboard focus and
    /// when the window is activated or deactivated: the caret blinks only
    /// while it has both, and a drag ends when the focus goes (a window that
    /// is deactivated loses the focus too, so that ends it as well).
    pub fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.focus.clone();
        self._subscriptions
            .push(cx.on_focus_in(&focus, window, |this, window, cx| {
                // Focus that arrives while the last input was the keyboard,
                // after it left while the window was active, came by
                // traversal. The window's own focus at opening, the focus
                // that comes back with the window, and a click are not that.
                if this.left_while_active
                    && window.is_window_active()
                    && window.last_input_was_keyboard()
                {
                    this.show_ring();
                }
                this.left_while_active = false;
                cx.notify();
            }));
        self._subscriptions
            .push(cx.on_focus_out(&focus, window, |this, _, window, cx| {
                this.left_while_active = window.is_window_active();
                // A page that loses the focus keeps no timer, also when it is
                // not drawn again (a tab that is hidden).
                this.blink.stop();
                this.end_drag();
                this.dash = None;
                this.finish_composition(cx);
                cx.notify();
            }));
        self._subscriptions
            .push(cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.dash = None;
                    this.finish_composition(cx);
                }
                cx.notify();
            }));
    }

    /// Says what the page shows, for its openings.
    pub fn set_scope(&mut self, scope: Scope) {
        self.scope = Some(scope);
    }

    /// Puts the page at `left`, `top` in the window, `width` by `height`.
    /// Until it is given a place the page fills the window.
    pub fn set_area(&mut self, left: f32, top: f32, width: f32, height: f32) {
        self.area = Some((left, top, width, height));
    }

    /// How often the caret has turned on or off since the page was made.
    #[cfg(feature = "driver")]
    pub fn blink_flips(&self) -> u64 {
        self.blink.flips()
    }

    /// Starts or stops the blink to match whether the page has the keyboard
    /// focus in an active window.
    fn sync_blink(&mut self, window: &Window, cx: &mut Context<Self>) {
        let active = self.focus.is_focused(window) && window.is_window_active();
        if active && !self.blink.running() {
            self.blink.start(self.blink_phase(), cx);
        } else if !active && self.blink.running() {
            self.blink.stop();
        }
    }

    pub(super) fn blink_phase(&self) -> std::time::Duration {
        std::time::Duration::from_millis(Typography::STANDARD.caret_phase_millis())
    }

    /// One tick of the blink timer.
    pub(super) fn flip_blink(&mut self) {
        self.blink.flip();
    }

    /// The caret shows solid at once and the blink starts over.
    pub(super) fn touch_caret(&mut self, cx: &mut Context<Self>) {
        let phase = self.blink_phase();
        self.blink.restart(phase, cx);
    }

    /// What is selected, as places of the page, or none when the page has no
    /// place at all.
    pub fn selection(&self) -> Option<Selection<super::place::Place>> {
        self.caret.selection
    }

    /// Puts the caret somewhere without laying anything out. For tests.
    #[doc(hidden)]
    pub fn set_selection(&mut self, selection: Option<Selection<super::place::Place>>) {
        self.caret.selection = selection;
    }

    /// Where the page is: the scene at the top of the view and how far below
    /// its top, and the selection when both its ends are in one scene.
    /// The document the caret (the selection's moving end) is in.
    pub fn caret_doc(&self) -> Option<estel_workspace::DocId> {
        self.caret.selection.map(|selection| selection.head.doc)
    }

    pub fn page_state(&self, cx: &App) -> PageState {
        let session = self.session.read(cx);
        let scroll = self
            .page
            .anchor()
            .and_then(|(slot, distance)| Some((self.page.slots().get(slot)?.doc, distance)));
        let offset = |place: &super::place::Place| {
            let doc = &session.store().get(place.doc)?.doc;
            let index = doc
                .blocks
                .iter()
                .position(|block| block.id == place.block)?;
            Some(offset_in_scene(doc, index, place.byte))
        };
        let caret = self.caret.selection.and_then(|selection| {
            if selection.anchor.doc != selection.head.doc {
                let head = offset(&selection.head)?;
                return Some((selection.head.doc, head, head));
            }
            Some((
                selection.head.doc,
                offset(&selection.anchor)?,
                offset(&selection.head)?,
            ))
        });
        PageState { scroll, caret }
    }

    /// Puts the page back where `state` says. A scene that is not on the
    /// page is skipped; an offset past a scene's end is its end.
    pub fn restore_page(&mut self, state: PageState, cx: &App) {
        if let Some((doc, distance)) = state.scroll
            && let Some(slot) = self.page.slots().iter().position(|slot| slot.doc == doc)
        {
            self.page.restore_anchor(slot, distance);
        }
        let Some((doc, anchor, head)) = state.caret else {
            return;
        };
        // A caret in a scene this page does not show stays at its start.
        if !self.page.slots().iter().any(|slot| slot.doc == doc) {
            return;
        }
        let session = self.session.read(cx);
        let Some(open) = session.store().get(doc) else {
            return;
        };
        let place = |offset| {
            let (index, byte) = place_in_scene(&open.doc, offset)?;
            Some(super::place::Place {
                doc,
                block: open.doc.blocks[index].id,
                byte,
                affinity: super::place::Affinity::Downstream,
            })
        };
        if let (Some(anchor), Some(head)) = (place(anchor), place(head)) {
            self.caret.selection = Some(Selection { anchor, head });
        }
    }

    /// The page now shows `docs`, in that order: a scene made since it was
    /// opened joins it. Every scene it showed keeps its height, the scene
    /// at the top stays at the top, and the caret stays where it was.
    pub fn set_docs(&mut self, docs: &[DocId], cx: &mut Context<Self>) {
        let same = self.page.slots().len() == docs.len()
            && self
                .page
                .slots()
                .iter()
                .zip(docs)
                .all(|(slot, doc)| slot.doc == *doc);
        if same {
            return;
        }
        let known: HashMap<DocId, (f64, bool)> = self
            .page
            .slots()
            .iter()
            .enumerate()
            .map(|(at, slot)| (slot.doc, (self.page.height(at), slot.measured)))
            .collect();
        let top = self
            .page
            .anchor()
            .and_then(|(slot, distance)| Some((self.page.slots().get(slot)?.doc, distance)));
        let session = self.session.read(cx);
        let store = session.store();
        let shown: Vec<(DocId, f64)> = docs
            .iter()
            .filter_map(|&doc| {
                let height = match known.get(&doc) {
                    Some((height, _)) => *height,
                    None => estimate_scene_height(&store.get(doc)?.doc),
                };
                Some((doc, height))
            })
            .collect();
        let mut page = MultibufferState::new(shown.iter().copied());
        let pad = f64::from(Typography::STANDARD.pane_padding);
        page.set_padding(pad, pad);
        for (at, (doc, height)) in shown.iter().enumerate() {
            if known.get(doc).is_some_and(|(_, measured)| *measured) {
                page.set_measured_height(at, *height);
            }
        }
        if let Some((doc, distance)) = top
            && let Some(slot) = page.slots().iter().position(|slot| slot.doc == doc)
        {
            page.restore_anchor(slot, distance);
        }
        if self.caret.selection.is_none() {
            self.caret.selection = first_place(session, page.slots()).map(Selection::caret);
        }
        self.page = page;
        cx.notify();
    }

    /// The column the caret keeps to for the next move up or down.
    pub fn goal_x(&self) -> Option<f32> {
        self.caret.goal_x
    }

    /// Whether the caret bar is drawn now: only while the page has the focus
    /// in an active window, in the shown half of the blink.
    pub fn caret_shown(&self) -> bool {
        self.blink.caret_shown()
    }

    /// The page: where it is scrolled to and how tall each scene is.
    pub fn page(&self) -> &MultibufferState {
        &self.page
    }

    pub fn style(&self) -> ParagraphStyle {
        self.look.style
    }

    /// How the page's prose is set.
    pub fn look(&self) -> &ProseLook {
        &self.look
    }

    /// Shows the page in another paragraph style from the next frame on.
    pub fn set_style(&mut self, style: ParagraphStyle) {
        self.look.style = style;
    }

    /// Sets the page's prose another way from the next frame on.
    pub fn set_look(&mut self, look: ProseLook) {
        self.smart_typography = look.smart_typography;
        self.look = look;
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// The rows of the last frame, in pane coordinates, top to bottom.
    pub fn rows(&self) -> &[RowGeometry] {
        self.frame.rows()
    }

    /// The openings of the last frame: where each stands and what a screen
    /// reader hears for it. For tests.
    #[doc(hidden)]
    pub fn opening_geometry(&self) -> &[super::frame::OpeningGeometry] {
        self.frame.openings()
    }

    /// The markers of the last frame: where each is and what it shows.
    /// For tests.
    #[doc(hidden)]
    pub fn pin_geometry(&self) -> &[super::frame::PinGeometry] {
        self.frame.pins()
    }

    /// What the last frame draws. For tests.
    #[doc(hidden)]
    pub fn paint_items(&self) -> &[super::frame::PaintItem] {
        self.frame.items()
    }

    /// The text of the rows of the last frame, one row to a line.
    pub fn rows_text(&self) -> String {
        self.frame.rows_text()
    }

    /// How many laid-out blocks are being kept. For tests.
    #[doc(hidden)]
    pub fn cached_blocks(&self) -> usize {
        self.cache.len()
    }

    /// How many block layouts were made since the page opened. For tests.
    #[doc(hidden)]
    pub fn layouts_made(&self) -> usize {
        self.cache.made()
    }

    /// The laid-out blocks being kept, so a test can tell a layout that was
    /// kept from one that was made again. For tests.
    #[doc(hidden)]
    pub fn cached_layouts(&self) -> Vec<std::rc::Rc<super::layout::BlockLayout>> {
        self.cache.layouts()
    }

    /// The layouts of the blocks as the last frame drew them, which differ
    /// from the kept ones while the lift slides. For tests.
    #[doc(hidden)]
    pub fn drawn_layouts(&self) -> Vec<std::rc::Rc<super::layout::BlockLayout>> {
        let mut slots: Vec<&usize> = self.laid.keys().collect();
        slots.sort();
        slots
            .into_iter()
            .flat_map(|slot| {
                self.laid[slot]
                    .blocks
                    .iter()
                    .map(|placed| placed.layout.clone())
            })
            .collect()
    }

    /// Whether the focus ring is asked for. It shows only while the page also
    /// has the focus.
    pub fn ring(&self) -> bool {
        self.ring
    }

    /// A Tab or Shift+Tab reached the page.
    pub fn show_ring(&mut self) {
        self.ring = true;
    }

    /// A pointer button was pressed.
    pub fn hide_ring(&mut self) {
        self.ring = false;
    }

    /// Scrolls by a wheel or trackpad step. Moving the wheel down moves the
    /// text up, so the page goes down.
    pub fn scroll(&mut self, delta: ScrollDelta) {
        let line = px(self.look.typography.body_line_height());
        let moved = f64::from(f32::from(delta.pixel_delta(line).y));
        self.page.scroll_by(-moved);
    }

    /// Lays out what is near the pane and collects the rows it shows. This is
    /// everything a frame needs besides drawing it: it reads the page's
    /// scroll position, makes the scenes within reach ready, feeds the
    /// heights it measured back to the page (which keeps what the writer is
    /// looking at where it is), and keeps only the layouts this frame used.
    fn prepare(
        &mut self,
        session: &WorkspaceSession,
        text: &WindowTextSystem,
        theme: &Theme,
        pane_width: f32,
        pane_height: f32,
        now: Instant,
    ) {
        let look = self.look.clone();
        let typography = look.typography;
        let column = column_width(text, &look, pane_width);
        // The rows are lifted while the pins are open, and while they close
        // until the notes are back.
        let lifted = self.markers_expanded
            || self.press.as_ref().is_some_and(|press| !press.opening)
            || self.motions.lifted(now)
            || self.motions.sliding(now);
        // The lifted rows have as much of their lift as the press has slid
        // them to: the layouts are the fully lifted ones, and only the places
        // of the rows change from frame to frame.
        self.cache.set_lift_scale(if lifted {
            self.motions.lift_scale(now)
        } else {
            super::cache::WHOLE_LIFT
        });
        let ctx = LayoutContext {
            text,
            typography: &typography,
            family: &look.family,
            style: look.style,
            theme,
            column,
            notes: Notes {
                cache: Some(&self.notes),
                lifted,
            },
        };
        let hash = look.hash(theme.name());
        // A marker is only open while its scene is on the page.
        if self
            .editing
            .is_some_and(|open| !self.page.slots().iter().any(|slot| slot.doc == open.doc))
        {
            self.editing = None;
        }

        let column_changed = self
            .last_column
            .is_some_and(|last| (last - column).abs() > SAME_COLUMN);
        let style_changed = self
            .last_look
            .as_ref()
            .is_some_and(|last| !last.same_layout(&look));
        let lift_changed = self.last_lifted.is_some_and(|last| last != lifted);
        // What the writer is reading is found again by its text: the row that
        // holds the byte the anchor row started at is put where the anchor
        // row was. Until that scene is laid out the page is kept at the same
        // distance into the same scene, and while heights are still
        // estimates the page may be too short to hold the place, so it is
        // put back after every pass below.
        let changed = column_changed || style_changed || lift_changed;
        let caret_at = self
            .caret
            .selection
            .and_then(|selection| pos_of(session, self.page.slots(), &selection.head));
        // The row to keep is the one the last frame drew the caret on: a key
        // can put the caret on a row of the old layout that the writer was
        // not reading (the end of a marker that closes is on its last row
        // when it was open, and on the row of the pin when it is not). Where
        // an edit merged or removed blocks, the block of that place is not
        // the block it was, and the new caret's place is the one to use.
        let block_of = |pos: Pos| {
            let doc = self.page.slots().get(pos.scene)?.doc;
            let open = session.store().get(doc)?;
            open.doc.blocks.get(pos.block).map(|block| block.id)
        };
        let drawn_caret = match self.last_caret {
            Some((pos, id)) if block_of(pos) == id => Some(pos),
            _ => caret_at,
        };
        self.last_caret = caret_at.map(|pos| (pos, block_of(pos)));
        // While rows are lifted, or were, a row that gains or loses its lift
        // moves the text under it: the row the writer is looking at is kept
        // for that too.
        let watch_lift = lifted || self.last_lifted == Some(true);
        let outline_changed = self
            .last_outline
            .is_some_and(|last| last != session.outline_stamp());
        let kept_row = if changed || watch_lift {
            RowPlace::of(&self.page, &self.laid, drawn_caret, pane_height)
        } else if outline_changed {
            // The page may have gained scenes since: the row is found by the
            // document of its scene.
            self.last_top.take().and_then(|(doc, mut row)| {
                row.slot = self.page.slots().iter().position(|slot| slot.doc == doc)?;
                Some(row)
            })
        } else {
            None
        };
        if changed {
            // The column a vertical move keeps is a column of the old rows.
            self.caret.goal_x = None;
        }
        let mut kept_place = if changed {
            let anchor = self.page.anchor();
            // Every measured height is stale: go back to estimates and
            // measure again right here.
            let estimates: Vec<f64> = self
                .page
                .slots()
                .iter()
                .map(|slot| {
                    session
                        .store()
                        .get(slot.doc)
                        .map_or(0.0, |open| estimate_scene_height(&open.doc))
                })
                .collect();
            self.page.reset_to_estimates(estimates);
            anchor
        } else {
            None
        };
        if let Some((slot, distance)) = kept_place {
            self.page.restore_anchor(slot, distance);
        }
        let scroll_top = self.page.scroll_top();
        self.page.set_viewport(scroll_top, f64::from(pane_height));

        let mut layouts: HashMap<usize, SceneLayout> = HashMap::new();
        // Measuring a scene above the window moves the scroll position, which
        // can bring another scene within reach; a few passes settle it.
        for _ in 0..4 {
            let reach = self.page.materialize_range();
            for slot in reach.clone() {
                if layouts.contains_key(&slot) {
                    continue;
                }
                let Some(scene) = lay_out_scene(
                    &mut self.cache,
                    session,
                    self.page.slots(),
                    slot,
                    &ctx,
                    hash,
                    self.editing,
                    self.scope.as_ref(),
                ) else {
                    continue;
                };
                let known = self.page.slots()[slot].measured;
                let height = f64::from(scene.height);
                if !known || (height - self.page.height(slot)).abs() > SAME_HEIGHT {
                    self.page.set_measured_height(slot, height);
                }
                if changed
                    && let Some(row) = &kept_row
                    && row.slot == slot
                    && let Some(distance) = row.distance_in(&scene)
                {
                    kept_place = Some((slot, distance));
                }
                layouts.insert(slot, scene);
            }
            if let Some((slot, distance)) = kept_place {
                self.page.restore_anchor(slot, distance);
            }
            if self.page.materialize_range() == reach {
                break;
            }
        }

        // A row moved inside its scene by something else than the key (a
        // marker opened for editing or put back, a note of other lines after
        // an edit, a line that wraps in another place): the text of the row
        // the writer is looking at stays where it was, as far as the page's
        // ends let it.
        if !changed
            && let Some(row) = &kept_row
            && let Some(scene) = layouts.get(&row.slot)
            && let Some(distance) = row.distance_in(scene)
            && (distance as f32 + row.y - row.inside).abs() > SAME_HEIGHT as f32
        {
            self.page.restore_anchor(row.slot, distance);
        }

        let visible: Vec<(usize, f32)> = self
            .page
            .visible_range()
            .map(|slot| {
                (
                    slot,
                    (self.page.offset(slot) - self.page.scroll_top()) as f32,
                )
            })
            .collect();
        for &(slot, _) in &visible {
            if !layouts.contains_key(&slot)
                && let Some(scene) = lay_out_scene(
                    &mut self.cache,
                    session,
                    self.page.slots(),
                    slot,
                    &ctx,
                    hash,
                    self.editing,
                    self.scope.as_ref(),
                )
            {
                layouts.insert(slot, scene);
            }
        }
        super::expand::start_motions(
            self.press.take(),
            &mut self.motions,
            &layouts,
            &visible,
            pane_height,
        );
        // The page may have moved under a pointer that did not: the pin under
        // it is the one of this frame.
        if let Some((x, y)) = self.pointer {
            let left = ((pane_width - column) / 2.0).max(0.0);
            let pins = super::marker_edit::pins_among(
                &layouts,
                &self.page,
                left,
                self.pin_pane,
                self.markers_expanded,
            );
            self.hovered_pin = super::marker_edit::pin_in(&pins, x, y);
        }
        // A pin open for editing has no motion.
        super::expand::end_editing_pins(&mut self.motions, &layouts);
        // What has run its course is over before the frame is drawn, so the
        // frame at that moment is the pins at rest.
        self.animating = self.motions.retire(now);
        let mut builder = FrameBuilder::new(&ctx, pane_width, pane_height);
        let slots = self.page.slots();
        let selection = self.caret.selection.and_then(|selection| {
            Some(Selection {
                anchor: pos_of(session, slots, &selection.anchor)?,
                head: pos_of(session, slots, &selection.head)?,
            })
        });
        builder.mark(
            selection,
            selection
                .map(|s| s.head)
                .filter(|_| self.blink.caret_shown()),
        );
        builder.mark_composition(self.composing_range(session));
        builder.hover(self.hovered_pin);
        builder.motion(&self.motions, now, self.markers_expanded);
        for (slot, top) in visible {
            if !layouts.contains_key(&slot)
                && let Some(scene) = lay_out_scene(
                    &mut self.cache,
                    session,
                    self.page.slots(),
                    slot,
                    &ctx,
                    hash,
                    self.editing,
                    self.scope.as_ref(),
                )
            {
                layouts.insert(slot, scene);
            }
            if let Some(scene) = layouts.get(&slot) {
                builder.add_scene(slot, top, scene);
            }
        }
        self.frame = builder.finish();
        self.last_top = RowPlace::of(&self.page, &layouts, None, pane_height)
            .and_then(|row| Some((self.page.slots().get(row.slot)?.doc, row)));
        self.last_outline = Some(session.outline_stamp());
        self.column = column;
        self.column_left = ((pane_width - column) / 2.0).max(0.0);
        self.pane = (pane_width, pane_height);
        self.laid = layouts;
        self.cache.finish_frame();
        self.notes.borrow_mut().finish_frame();
        self.last_column = Some(column);
        self.last_look = Some(self.look.clone());
        self.last_lifted = Some(lifted);
        self.lifted = lifted;
    }
}

/// One node for each marker, laid over its place: a button named for the
/// marker whose value is what it shows as. It takes no input of its own; the
/// canvas does. Only the driver looks for them, so only a build with the
/// driver makes them.
#[cfg(feature = "driver")]
fn pin_nodes(frame: &FrameRows) -> Vec<AnyElement> {
    frame
        .pins()
        .iter()
        .enumerate()
        .flat_map(|(index, pin)| {
            // An open pin reads as its note's words, and says how it stands
            // in the description; any other pin reads as its state.
            let (value, description) = if pin.open {
                (
                    pin.words.clone(),
                    Some(format!(
                        "{}; side {:?}; lines {}; lift {}; bar {:.2}; reveal {:.2}",
                        pin.state.word(),
                        pin.side,
                        pin.note_lines,
                        pin.lift,
                        pin.bar_height,
                        pin.reveal,
                    )),
                )
            } else {
                (pin.state.word().to_owned(), None)
            };
            let node = div()
                .id(("marker", index))
                .role(Role::Button)
                .aria_label(
                    estel_core::marker::REGISTERED
                        .get(pin.kind)
                        .copied()
                        .unwrap_or(""),
                )
                .aria_value(value);
            let node = match description {
                Some(description) => node.aria_description(description),
                None => node,
            };
            // While the pin is open the node is the bar as drawn at the
            // moment of the frame, and the note has a node of its own that is
            // as wide as the part of it that shows.
            let (top, height) = if pin.open {
                (pin.bar_top, pin.bar_height)
            } else {
                (pin.y, pin.height)
            };
            let bar = node
                .absolute()
                .left(px(pin.x))
                .top(px(top))
                .w(px(pin.width))
                .h(px(height))
                .test_support()
                .into_any_element();
            match pin.note_box {
                Some((left, top, width, height)) => vec![
                    bar,
                    div()
                        .id(("marker-note", index))
                        .role(Role::Label)
                        .aria_label(NOTE_LABEL)
                        .aria_value(pin.words.clone())
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .w(px(width))
                        .h(px(height))
                        .test_support()
                        .into_any_element(),
                ],
                None => vec![bar],
            }
        })
        .collect()
}

/// What the node of a note is called.
#[cfg(feature = "driver")]
const NOTE_LABEL: &str = "note";

#[cfg(not(feature = "driver"))]
fn pin_nodes(_: &FrameRows) -> Vec<AnyElement> {
    Vec::new()
}

/// One heading node for each opening that shows, laid over it, for a screen
/// reader: never part of the editor's text value.
fn opening_nodes(frame: &FrameRows) -> Vec<AnyElement> {
    frame
        .openings()
        .iter()
        .enumerate()
        .map(|(index, opening)| {
            div()
                .id(("opening", index))
                .role(Role::Heading)
                .aria_label(opening.heading.clone())
                .absolute()
                .left(px(opening.x))
                .top(px(opening.y))
                .w(px(opening.width))
                .h(px(opening.height))
                .test_support()
                .into_any_element()
        })
        .collect()
}

impl Render for ProseView {
    /// The page as an element: the editor node with its accessibility
    /// information around the one canvas that draws the rows.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<ActiveTheme>().0;
        let viewport = window.viewport_size();
        let (left, top, width, height) = self.area.unwrap_or((
            0.0,
            0.0,
            f32::from(viewport.width),
            f32::from(viewport.height),
        ));
        let text = window.text_system().clone();
        let session = self.session.clone();
        self.prepare(
            session.read(cx),
            &text,
            &theme,
            width.max(0.0),
            height.max(0.0),
            cx.background_executor().now(),
        );
        if self.animating {
            window.request_animation_frame();
        }

        self.text = Some(text.clone());
        self.count_frame();
        self.sync_blink(window, cx);
        if self.reported_caret != self.caret.selection {
            self.reported_caret = self.caret.selection;
            window.invalidate_character_coordinates();
        }
        let ends = self.caret.selection.and_then(|selection| {
            let slots = self.page.slots();
            let selection = Selection {
                anchor: pos_of(session.read(cx), slots, &selection.anchor)?,
                head: pos_of(session.read(cx), slots, &selection.head)?,
            };
            selection_ends(&self.frame, selection)
        });
        let value = self.frame.rows_text();
        let runs = rows_for(&self.frame, window.scale_factor(), (left, top));
        let pin_nodes = pin_nodes(&self.frame);
        let opening_nodes = opening_nodes(&self.frame);
        let ring = (self.ring && self.focus.is_focused(window)).then(|| Ring {
            width: Typography::STANDARD.focus_ring_width,
            color: token_colour(&theme, Token::AccentPrimary),
        });
        let canvas = ProseCanvasElement::new(self.frame.items().to_vec(), ring)
            .pointer(cx.entity())
            .input(self.focus.clone())
            .test_text(value.clone());
        div()
            .id("prose-editor")
            .role(Role::MultilineTextInput)
            .aria_label(session.read(cx).folder_name().unwrap_or_default())
            .aria_value(value)
            .a11y_synthetic_children(move |builder| {
                push_runs(&runs, builder);
                push_selection(ends, builder);
            })
            .key_context("ProseEditor")
            .cursor_text()
            .size_full()
            .bg(token_colour(&theme, Token::BgCanvas))
            .child(canvas)
            .children(opening_nodes)
            .children(pin_nodes)
            .test_support()
            .track_focus(&self.focus)
            .on_scroll(
                cx.listener(|this: &mut ProseView, event: &ScrollEvent, _, cx| {
                    this.scroll(event.delta);
                    cx.notify();
                }),
            )
            .on_any_mouse_down(cx.listener(|this: &mut ProseView, _, _, cx| {
                this.hide_ring();
                cx.notify();
            }))
            .on_action(
                cx.listener(|this: &mut ProseView, action: &MoveCaret, _, cx| {
                    this.move_caret(action.step, action.extend, cx);
                }),
            )
            .on_action(cx.listener(|this: &mut ProseView, _: &SelectAll, _, cx| {
                this.select_all(cx);
            }))
            .on_action(
                cx.listener(|this: &mut ProseView, _: &CopySelection, _, cx| {
                    this.copy_selection(cx);
                }),
            )
            .on_action(
                cx.listener(|this: &mut ProseView, _: &CutSelection, _, cx| {
                    this.cut_selection(cx);
                }),
            )
            .on_action(cx.listener(|this: &mut ProseView, _: &Paste, _, cx| {
                this.paste(cx);
            }))
            .on_action(
                cx.listener(|this: &mut ProseView, _: &PasteAsPlainText, _, cx| {
                    this.paste_as_plain_text(cx);
                }),
            )
            .on_action(
                cx.listener(|this: &mut ProseView, _: &InsertNewline, _, cx| {
                    this.insert_newline(cx);
                }),
            )
            .on_action(
                cx.listener(|this: &mut ProseView, _: &InsertSoftBreak, _, cx| {
                    this.insert_soft_break(cx);
                }),
            )
            .on_action(
                cx.listener(|this: &mut ProseView, _: &DeleteBackward, _, cx| {
                    this.delete_backward(cx);
                }),
            )
            .on_action(
                cx.listener(|this: &mut ProseView, _: &DeleteForward, _, cx| {
                    this.delete_forward(cx);
                }),
            )
            .on_action(
                cx.listener(|this: &mut ProseView, _: &DeleteWordBackward, _, cx| {
                    this.delete_word_backward(cx);
                }),
            )
            .on_action(
                cx.listener(|this: &mut ProseView, _: &DeleteWordForward, _, cx| {
                    this.delete_word_forward(cx);
                }),
            )
            .on_action(cx.listener(|this: &mut ProseView, _: &IndentItem, _, cx| {
                this.indent_item(cx);
            }))
            .on_action(cx.listener(|this: &mut ProseView, _: &OutdentItem, _, cx| {
                this.outdent_item(cx);
            }))
            .on_action(cx.listener(|this: &mut ProseView, _: &ToggleBold, _, cx| {
                this.run_command(Command::Bold, cx);
            }))
            .on_action(
                cx.listener(|this: &mut ProseView, _: &ToggleItalic, _, cx| {
                    this.run_command(Command::Italic, cx);
                }),
            )
            .on_action(
                cx.listener(|this: &mut ProseView, _: &ToggleStrike, _, cx| {
                    this.run_command(Command::Strike, cx);
                }),
            )
            .on_action(
                cx.listener(|this: &mut ProseView, action: &SetBlockStyle, _, cx| {
                    this.run_command(Command::Style(action.0), cx);
                }),
            )
            .on_action(
                cx.listener(|this: &mut ProseView, _: &ToggleBulletList, _, cx| {
                    this.run_command(Command::BulletList, cx);
                }),
            )
            .on_action(
                cx.listener(|this: &mut ProseView, _: &ToggleNumberedList, _, cx| {
                    this.run_command(Command::NumberedList, cx);
                }),
            )
            .on_action(
                cx.listener(|this: &mut ProseView, _: &InsertSceneBreak, _, cx| {
                    this.run_command(Command::SceneBreak, cx);
                }),
            )
            .on_action(
                cx.listener(|this: &mut ProseView, _: &CollapseMarker, _, cx| {
                    this.collapse_marker_key(cx);
                }),
            )
            .on_action(
                cx.listener(|this: &mut ProseView, _: &OpenContextMenu, _, cx| {
                    this.open_context_menu(cx);
                }),
            )
            // The first stroke of the chord: it only waits for the second.
            .on_action(cx.listener(|_: &mut ProseView, _: &StartChord, _, _| {}))
            .on_action(
                cx.listener(|this: &mut ProseView, _: &ToggleMarkerNotes, _, cx| {
                    this.toggle_marker_notes(cx);
                }),
            )
            .on_action(cx.listener(|this: &mut ProseView, _: &Undo, _, cx| {
                this.undo(cx);
            }))
            .on_action(cx.listener(|this: &mut ProseView, _: &Redo, _, cx| {
                this.redo(cx);
            }))
    }
}
