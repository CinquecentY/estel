//! The caret of the page: where it is, the page as the rules of movement see
//! it, and how far a key may scroll to keep it in view.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use estel_core::{BlockId, BlockKind, MarkFlags, grapheme_before};
use estel_io::clipboard::ClipboardContent;
use estel_workspace::{DocId, MultibufferState, SceneSlot, WorkspaceSession};
use gpui_kit::{App, Context};

use super::cache::LayoutCache;
use super::copy::selected_text;
use super::flow::SceneLayout;
use super::geometry::RowPoints;
use super::layout::{LayoutContext, RowKind};
use super::nav::{self, Page, Pos, Step};
use super::pins::EditingMarker;
use super::place::{Affinity, Granularity, Place, Selection};
use super::scene_break;
use super::view::{ProseView, column_width, lay_out_scene};
use crate::ClipboardGlobal;
use crate::theme::ActiveTheme;

/// Where the caret is and what the next key or drag starts from.
#[derive(Default)]
pub struct Caret {
    /// What is selected, or none when no scene has a block to put the caret
    /// in.
    pub selection: Option<Selection<Place>>,
    /// How far from the left edge of the column the caret keeps to for the
    /// next move up or down, so a short row does not move it sideways for
    /// good.
    pub goal_x: Option<f32>,
    /// What a drag that is going on grows the selection by.
    pub granularity: Granularity,
    /// What the double or triple press that started a drag selected.
    pub base: Option<Selection<Pos>>,
    /// Whether a drag is going on.
    pub dragging: bool,
    /// A format that was toggled with no selection: the next text typed at the
    /// place it was toggled at carries it. Any caret move, click or edit
    /// elsewhere ends it.
    pub pending: Option<Pending>,
    /// A key that moves the caret or edits keeps its row in the middle of
    /// the pane: typewriter centring in Zen Mode.
    pub centre: bool,
    /// What runs now was started with the pointer, which never centres.
    pub pointer: bool,
}

/// A format toggled at a caret, waiting for text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pending {
    pub place: Place,
    pub flags: MarkFlags,
}

/// The id and text of block `index` of a scene. A scene with no block has one
/// empty paragraph for the page's purposes, with the reserved id; it is never
/// stored, and the first thing typed in it makes a real block.
fn block_at(session: &WorkspaceSession, doc: DocId, index: usize) -> Option<(BlockId, &str)> {
    let blocks = &session.store().get(doc)?.doc.blocks;
    match blocks.get(index) {
        Some(block) => Some((block.id, block.text())),
        None if blocks.is_empty() && index == 0 => Some((BlockId::VIRTUAL, "")),
        None => None,
    }
}

/// The place that `pos` names in the scene documents, if the scene and block
/// exist.
pub fn place_of(session: &WorkspaceSession, slots: &[SceneSlot], pos: Pos) -> Option<Place> {
    let doc = slots.get(pos.scene)?.doc;
    let (block, _) = block_at(session, doc, pos.block)?;
    Some(Place {
        doc,
        block,
        byte: pos.byte,
        affinity: if pos.upstream {
            Affinity::Upstream
        } else {
            Affinity::Downstream
        },
    })
}

/// Where `place` is on the page. A place that no longer exists (its scene or
/// block is gone) is not found; one whose byte is not on a grapheme boundary
/// of the block's text is moved back to the start of its grapheme.
pub fn pos_of(session: &WorkspaceSession, slots: &[SceneSlot], place: &Place) -> Option<Pos> {
    let scene = slots.iter().position(|slot| slot.doc == place.doc)?;
    let blocks = &session.store().get(place.doc)?.doc.blocks;
    let block = if blocks.is_empty() && place.block == BlockId::VIRTUAL {
        0
    } else {
        blocks.iter().position(|block| block.id == place.block)?
    };
    let text = block_at(session, place.doc, block)?.1;
    let mut byte = place.byte.min(text.len());
    if byte < text.len()
        && (!text.is_char_boundary(byte) || grapheme_before(text, byte + 1) != byte)
    {
        byte = grapheme_before(text, byte);
    }
    Some(Pos {
        scene,
        block,
        byte,
        upstream: place.affinity == Affinity::Upstream,
    })
}

/// The first place of the page: the start of the first block of the first
/// scene. A scene with no block has its one empty paragraph to put it in.
pub fn first_place(session: &WorkspaceSession, slots: &[SceneSlot]) -> Option<Place> {
    place_of(session, slots, Pos::at(0, 0, 0))
}

/// The page as the rules of movement see it, from the scenes laid out for the
/// column the last frame had. Scenes are laid out when a rule asks for them
/// (through the same cache the frames use) and kept for as long as this
/// lives.
pub struct LivePage<'a> {
    session: &'a WorkspaceSession,
    slots: &'a [SceneSlot],
    ctx: LayoutContext<'a>,
    hash: u64,
    cache: RefCell<&'a mut LayoutCache>,
    scenes: RefCell<HashMap<usize, Rc<SceneLayout>>>,
    editing: Option<EditingMarker>,
    scope: Option<&'a estel_workspace::outline::Scope>,
}

impl<'a> LivePage<'a> {
    pub fn new(
        session: &'a WorkspaceSession,
        slots: &'a [SceneSlot],
        ctx: LayoutContext<'a>,
        hash: u64,
        cache: &'a mut LayoutCache,
    ) -> Self {
        Self {
            session,
            slots,
            ctx,
            hash,
            cache: RefCell::new(cache),
            scenes: RefCell::new(HashMap::new()),
            editing: None,
            scope: None,
        }
    }

    /// The page as a page of `scope`, with its openings.
    pub fn with_scope(mut self, scope: Option<&'a estel_workspace::outline::Scope>) -> Self {
        self.scope = scope;
        self
    }

    /// The page with the marker that is being edited shown as its source.
    pub fn with_editing(mut self, editing: Option<EditingMarker>) -> Self {
        self.editing = editing;
        self
    }

    /// The scene laid out.
    pub fn scene(&self, scene: usize) -> Rc<SceneLayout> {
        if let Some(found) = self.scenes.borrow().get(&scene) {
            return found.clone();
        }
        let laid = lay_out_scene(
            &mut self.cache.borrow_mut(),
            self.session,
            self.slots,
            scene,
            &self.ctx,
            self.hash,
            self.editing,
            self.scope,
        )
        .unwrap_or_else(|| SceneLayout {
            blocks: Vec::new(),
            divider: None,
            height: 0.0,
            title: String::new(),
            openings: None,
        });
        let laid = Rc::new(laid);
        self.scenes.borrow_mut().insert(scene, laid.clone());
        laid
    }

    /// The place `pos` names, and where a place is.
    pub fn place_of(&self, pos: Pos) -> Option<Place> {
        place_of(self.session, self.slots, pos)
    }

    pub fn pos_of(&self, place: &Place) -> Option<Pos> {
        pos_of(self.session, self.slots, place)
    }

    /// Where the caret bar is drawn at `byte` of a row: its left from the
    /// column's edge, its top from the top of the pane, its width and height.
    /// `scene_top` is where the row's scene starts in the pane.
    pub fn caret_rect(
        &self,
        scene: usize,
        block: usize,
        row: usize,
        byte: usize,
        scene_top: f32,
    ) -> (f32, f32, f32, f32) {
        let laid = self.scene(scene);
        let placed = &laid.blocks[block];
        let visual = &placed.layout.rows[row];
        super::frame::caret_rect(
            &self.ctx.look.typography,
            visual,
            byte,
            scene_top + placed.y + visual.y,
            self.ctx.column,
            placed.layout.kind == RowKind::SceneBreak,
        )
    }

    fn row_points(&self, scene: usize, block: usize, row: usize) -> (RowPoints, bool) {
        let laid = self.scene(scene);
        let layout = &laid.blocks[block].layout;
        (
            RowPoints::new(&layout.rows[row]),
            layout.kind == RowKind::SceneBreak,
        )
    }
}

impl Page for LivePage<'_> {
    fn scene_count(&self) -> usize {
        self.slots.len()
    }

    fn block_count(&self, scene: usize) -> usize {
        self.session
            .store()
            .get(self.slots[scene].doc)
            .map_or(0, |open| open.doc.blocks.len().max(1))
    }

    fn text(&self, scene: usize, block: usize) -> &str {
        self.session
            .store()
            .get(self.slots[scene].doc)
            .and_then(|open| open.doc.blocks.get(block))
            .map_or("", |block| block.text())
    }

    fn rows(&self, scene: usize, block: usize) -> Vec<Range<usize>> {
        self.scene(scene).blocks[block]
            .layout
            .rows
            .iter()
            .map(|row| row.range.clone())
            .collect()
    }

    fn caret_x(&self, scene: usize, block: usize, row: usize, byte: usize) -> f32 {
        let (points, is_break) = self.row_points(scene, block, row);
        if is_break {
            return scene_break::place_x(&self.scene(scene).blocks[block].layout.rows[row]);
        }
        points.caret_x(byte, self.ctx.column)
    }

    fn byte_at(&self, scene: usize, block: usize, row: usize, x: f32) -> usize {
        let (points, is_break) = self.row_points(scene, block, row);
        if is_break {
            return 0;
        }
        points.byte_at(x, self.ctx.column)
    }

    fn row_top(&self, scene: usize, block: usize, row: usize) -> f32 {
        let laid = self.scene(scene);
        let placed = &laid.blocks[block];
        placed.y + placed.layout.rows[row].y
    }

    fn row_height(&self, scene: usize, block: usize, row: usize) -> f32 {
        self.scene(scene).blocks[block].layout.rows[row].height
    }

    fn scene_height(&self, scene: usize) -> f32 {
        self.scene(scene).height
    }

    fn atoms(&self, scene: usize, block: usize) -> Vec<Range<usize>> {
        // The markers the page draws as pins, from the text alone: no layout
        // is needed to know where a pin is.
        let doc = self.slots[scene].doc;
        let Some(block) = self
            .session
            .store()
            .get(doc)
            .and_then(|open| open.doc.blocks.get(block))
        else {
            return Vec::new();
        };
        block
            .markers()
            .into_iter()
            .filter(|marker| !marker.escaped)
            .filter(|marker| {
                self.editing.is_none_or(|open| {
                    !(open.doc == doc
                        && open.block == block.id
                        && open.start == marker.found.range.start)
                })
            })
            .map(|marker| marker.found.range)
            .collect()
    }

    fn is_break(&self, scene: usize, block: usize) -> bool {
        self.session
            .store()
            .get(self.slots[scene].doc)
            .and_then(|open| open.doc.blocks.get(block))
            .is_some_and(|block| block.kind() == BlockKind::SceneDivider)
    }
}

/// Whether the step is the plain arrow that opens a collapsed marker it
/// goes into.
fn step_into_marker(step: Step, extend: bool) -> bool {
    !extend && matches!(step, Step::Left | Step::Right)
}

/// What decides how far a key scrolls the page to keep the caret in view, in
/// logical pixels from the top of the page.
#[derive(Debug, Clone, Copy)]
pub struct Reach {
    pub scroll_top: f64,
    pub pane_height: f64,
    /// The room left between the caret's row and the edge of the pane.
    pub margin: f64,
    /// Whether the caret's scene is among those laid out for the frame, so
    /// that its place on the page is known; a scene far away is only
    /// estimated, and the caret is put in the middle of the pane instead.
    pub near: bool,
    /// The row goes to the middle of the pane wherever it is.
    pub centre: bool,
}

/// Where the page has to be scrolled to for a row to be in view, or none
/// when it is. `scene_top` is where the row's scene starts on the page,
/// `row_top` how far the row is into its scene.
pub fn scroll_to_show(scene_top: f64, row_top: f64, row_height: f64, reach: Reach) -> Option<f64> {
    let top = scene_top + row_top;
    let bottom = top + row_height;
    if !reach.near || reach.centre {
        return Some(top - (reach.pane_height - row_height) / 2.0);
    }
    if top < reach.scroll_top + reach.margin {
        Some(top - reach.margin)
    } else if bottom > reach.scroll_top + reach.pane_height - reach.margin {
        Some(bottom + reach.margin - reach.pane_height)
    } else {
        None
    }
}

impl ProseView {
    /// The column the caret keeps to for the next move up or down.
    pub fn goal_x(&self) -> Option<f32> {
        self.caret.goal_x
    }

    /// Whether the caret bar is drawn now: only while the page has the focus
    /// in an active window, in the shown half of the blink.
    pub fn caret_shown(&self) -> bool {
        self.blink.caret_shown()
    }

    /// Runs `body` on the page as the rules see it, laid out for the column,
    /// style and theme of the last frame, and on the page's own state. What it
    /// lays out goes through the layout cache the frames use.
    pub(super) fn with_page<R>(
        &mut self,
        cx: &App,
        body: impl FnOnce(&LivePage<'_>, &MultibufferState) -> R,
    ) -> Option<R> {
        let text = self.text.clone()?;
        let theme = cx.global::<ActiveTheme>().0;
        let look = self.look().clone();
        let column = column_width(&text, &look, self.pane.0);
        let ctx = LayoutContext {
            text: &text,
            look: &look,
            theme: &theme,
            column,
            notes: super::notes::Notes {
                cache: Some(&self.notes),
                lifted: self.lifted,
            },
        };
        let hash = look.hash(theme.name());
        let session = self.session.read(cx);
        let live = LivePage::new(session, self.page.slots(), ctx, hash, &mut self.cache)
            .with_editing(self.editing)
            .with_scope(self.scope.as_ref());
        Some(body(&live, &self.page))
    }

    /// A caret key: moves the head by `step`, or the whole selection, as the
    /// rules say, and brings the head into view.
    pub fn move_caret(&mut self, step: Step, extend: bool, cx: &mut Context<Self>) {
        self.begin_action(cx);
        self.touch_caret(cx);
        let Some(selection) = self.caret.selection else {
            return;
        };
        let goal = self.caret.goal_x;
        let page_height = self.pane.1 - self.look().typography.body_line_height();
        let moved = self
            .with_page(cx, |live, _| {
                let from = Selection {
                    anchor: live.pos_of(&selection.anchor)?,
                    head: live.pos_of(&selection.head)?,
                };
                let moved = nav::apply(live, from, goal, step, extend, page_height)?;
                Some((
                    Selection {
                        anchor: live.place_of(moved.selection.anchor)?,
                        head: live.place_of(moved.selection.head)?,
                    },
                    moved.goal_x,
                    moved.travelled,
                ))
            })
            .flatten();
        let Some((selection, goal, travelled)) = moved else {
            // A key that has nowhere to go still ends the state of a marker
            // that a typed closing bracket left open.
            if self.editing.is_some() {
                self.settle_marker(cx);
                cx.notify();
            }
            // `Ctrl+Home` and `Ctrl+End` with the caret already at the edge
            // still bring it back into view.
            if matches!(step, Step::SceneOrPageStart | Step::SceneOrPageEnd) {
                self.show_head(cx);
                cx.notify();
            }
            return;
        };
        self.caret.selection = Some(selection);
        self.caret.goal_x = goal;
        self.caret_moved(cx);
        if step_into_marker(step, extend) {
            self.open_marker_under_caret(cx);
        }
        self.settle_marker(cx);
        if travelled != 0.0 {
            // A page key moves the page as far as the caret went, so the
            // caret stays where it was on the screen.
            self.page.scroll_by(f64::from(travelled));
        }
        self.show_head(cx);
        cx.notify();
    }

    /// Scrolls the page, if it has to be, so that the row of the caret has
    /// the margin of one body line between it and the edge of the pane.
    pub(super) fn show_head(&mut self, cx: &App) {
        if let Some(selection) = self.caret.selection {
            self.show_place(&selection.head, cx);
        }
    }

    /// Scrolls the page, if it has to be, so that the row of `place` has the
    /// margin of one body line between it and the edge of the pane.
    ///
    /// The page answers a change of the room rows lift above the caret's row
    /// once, by holding the row's text where it was when the frame is laid
    /// out. So the row is looked at here where that will put it: the room it
    /// gained or lost since the last frame is not counted a second time.
    pub(super) fn show_place(&mut self, place: &Place, cx: &App) {
        let pane_height = f64::from(self.pane.1);
        let margin = f64::from(self.look().typography.caret_margin());
        let centre = self.caret.centre && !self.caret.pointer;
        // The scenes of the last frame, to see what the lifts were.
        let drawn = if self.lifted {
            std::mem::take(&mut self.laid)
        } else {
            HashMap::new()
        };
        let target = self
            .with_page(cx, |live, page| {
                let head = live.pos_of(place)?;
                let rows = live.rows(head.scene, head.block);
                let row = nav::row_of(&rows, head.byte, head.upstream);
                // The page holds the row the last frame drew on the screen
                // where it was, whatever else changed above it, such as a
                // marker that closed. Where a row stands otherwise is guessed
                // from the room it gained. The page is moved only when the
                // row needs it by the guess and where it is held.
                let was = drawn.get(&head.scene);
                let held = was.and_then(|was| {
                    let (inside, height) =
                        super::geometry::row_inside(was, head.block, head.byte, head.upstream)?;
                    let y = page.offset(head.scene) - page.scroll_top() + f64::from(inside);
                    (y + f64::from(height) > 0.0 && y < pane_height).then_some(inside)
                });
                let regained = was.map_or(0.0, |was| {
                    let lift = |scene: &SceneLayout| {
                        super::geometry::lift_through(scene, head.block, head.byte, head.upstream)
                    };
                    lift(&live.scene(head.scene)) - lift(was)
                });
                let reach = Reach {
                    scroll_top: page.scroll_top(),
                    pane_height,
                    margin,
                    near: page.materialize_range().contains(&head.scene),
                    centre,
                };
                let row_height = live.row_height(head.scene, head.block, row);
                // The first row of a scene under openings is shown with them,
                // as they are read before it; on the first scene, with the
                // top of the page.
                let under_openings =
                    head.block == 0 && row == 0 && live.scene(head.scene).openings.is_some();
                let above = if head.scene == 0 {
                    page.offset(0) as f32
                } else {
                    0.0
                };
                let show = |top: f32| {
                    let (top, height) = if under_openings {
                        (-above, top + above + row_height)
                    } else {
                        (top, row_height)
                    };
                    scroll_to_show(
                        page.offset(head.scene),
                        f64::from(top),
                        f64::from(height),
                        reach,
                    )
                };
                let guessed = show(live.row_top(head.scene, head.block, row) - regained);
                let Some(held) = held.filter(|_| !reach.centre) else {
                    return guessed;
                };
                let held = show(held);
                let way = |to: Option<f64>| to.map(|to| to > reach.scroll_top);
                if way(guessed) == way(held) {
                    guessed
                } else {
                    None
                }
            })
            .flatten();
        if !drawn.is_empty() {
            self.laid = drawn;
        }
        if let Some(scroll_top) = target {
            self.page.set_viewport(scroll_top, pane_height);
        }
    }

    /// `Ctrl+A`: the scene that holds the caret, or the whole page when that
    /// is selected already.
    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.begin_action(cx);
        self.touch_caret(cx);
        let Some(selection) = self.caret.selection else {
            return;
        };
        let made = self
            .with_page(cx, |live, _| {
                let from = Selection {
                    anchor: live.pos_of(&selection.anchor)?,
                    head: live.pos_of(&selection.head)?,
                };
                let all = nav::select_all(live, from)?;
                Some(Selection {
                    anchor: live.place_of(all.anchor)?,
                    head: live.place_of(all.head)?,
                })
            })
            .flatten();
        if let Some(all) = made {
            self.caret.selection = Some(all);
            self.caret.goal_x = None;
            self.caret_moved(cx);
            self.settle_marker(cx);
            cx.notify();
        }
    }

    /// `Ctrl+C`: the selected text as plain text on the clipboard the program
    /// set. With none set, or nothing selected, nothing happens.
    pub fn copy_selection(&mut self, cx: &mut Context<Self>) {
        self.touch_caret(cx);
        let Some(selection) = self.caret.selection else {
            return;
        };
        let text = self
            .with_page(cx, |live, _| {
                let from = live.pos_of(&selection.anchor)?;
                let to = live.pos_of(&selection.head)?;
                let (start, end) = if from.order() <= to.order() {
                    (from, to)
                } else {
                    (to, from)
                };
                Some(selected_text(live, start, end))
            })
            .flatten()
            .unwrap_or_default();
        if text.is_empty() {
            return;
        }
        if let Some(clipboard) = cx.try_global::<ClipboardGlobal>()
            && let Err(error) = clipboard.0.write(&ClipboardContent::plain(text))
        {
            eprintln!("estel: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row near the top, in the middle and near the bottom of an 800 px
    /// pane scrolled to 1000: off, it keeps one line of room from the edges
    /// and a row in view stays; on, every row goes to the middle; a scene
    /// that is only estimated goes to the middle either way.
    #[test]
    fn centring_sends_the_row_to_the_middle_and_otherwise_keeps_a_line_of_room() {
        let reach = |centre, near| Reach {
            scroll_top: 1000.0,
            pane_height: 800.0,
            margin: 30.0,
            near,
            centre,
        };
        // (row top on the page, centring, near) → where the page goes.
        let table: [(f64, bool, bool, Option<f64>); 8] = [
            (1010.0, false, true, Some(980.0)),
            (1385.0, false, true, None),
            (1760.0, false, true, Some(1020.0)),
            (1010.0, true, true, Some(625.0)),
            (1385.0, true, true, Some(1000.0)),
            (1760.0, true, true, Some(1375.0)),
            (1385.0, false, false, Some(1000.0)),
            (5000.0, false, false, Some(4615.0)),
        ];
        for (top, centre, near, expected) in table {
            assert_eq!(
                scroll_to_show(0.0, top, 30.0, reach(centre, near)),
                expected,
                "row at {top}, centring {centre}, near {near}"
            );
        }
    }
}
