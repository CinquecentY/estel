//! Editing a marker on the page: a collapsed marker is a pin; the arrow keys,
//! the deleting keys and a click on it open it as source; the caret leaving
//! it, `Esc` or the key after its closing bracket collapse it again.
//!
//! Which marker is open is a fact of this page only. It is never saved, it is
//! not a step of the history, and the history's own undo and redo clear it.

use std::ops::Range;
use std::time::Instant;

use estel_core::edit::{Change, Cursor, Point, Selection as Core, collapse_edit, map_cursor};
use estel_core::{Block, BlockId, word_end_after, word_start_before};
use estel_workspace::{DocId, DocSelection, Intent, Stamp};
use gpui_kit::{App, Context};

use super::edit::{cursor_of, point_of};
use super::layout::PinPlace;
use super::nav::Page;
use super::pins::{
    EditingMarker, Hovered, Pane, area_holds, corner_height, hit_area, open_hit_area,
};
use super::place::{Affinity, Place, Selection};
use super::view::ProseView;

/// The marker of `block` that starts at `start`, unless it is escaped.
fn marker_in(block: &Block, start: usize) -> Option<Range<usize>> {
    block
        .markers()
        .into_iter()
        .find(|marker| marker.found.range.start == start && !marker.escaped)
        .map(|marker| marker.found.range)
}

/// The edit range of `Ctrl+Backspace` at a caret that stops at the nearest
/// collapsed marker before it instead of deleting it. `None` when no marker is
/// in the way and the rules of the text go on as they are.
pub(super) fn stopped_word_back(
    blocks: &[Block],
    selection: Core,
    pins: &[Range<usize>],
) -> Option<Core> {
    if !selection.is_caret() || pins.is_empty() {
        return None;
    }
    let at = selection.head;
    let text = blocks.get(at.index)?.text();
    let byte = at.byte.min(text.len());
    if byte == 0 {
        return None;
    }
    let natural = word_start_before(text, byte);
    let from = pins
        .iter()
        .filter(|pin| pin.end <= byte && pin.end > natural)
        .map(|pin| pin.end)
        .max()?;
    Some(Core {
        anchor: Point {
            index: at.index,
            byte: from,
        },
        head: Point {
            index: at.index,
            byte,
        },
    })
}

/// The edit range of `Ctrl+Delete` at a caret that stops at the nearest
/// collapsed marker after it.
pub(super) fn stopped_word_forward(
    blocks: &[Block],
    selection: Core,
    pins: &[Range<usize>],
) -> Option<Core> {
    if !selection.is_caret() || pins.is_empty() {
        return None;
    }
    let at = selection.head;
    let text = blocks.get(at.index)?.text();
    let byte = at.byte.min(text.len());
    if byte >= text.len() {
        return None;
    }
    let natural = word_end_after(text, byte);
    let to = pins
        .iter()
        .filter(|pin| pin.start >= byte && pin.start < natural)
        .map(|pin| pin.start)
        .min()?;
    Some(Core {
        anchor: Point {
            index: at.index,
            byte,
        },
        head: Point {
            index: at.index,
            byte: to,
        },
    })
}

/// The marker that is being edited, followed through the changes of one
/// edit: where its start is carried to and what its bytes were.
pub(super) struct Carried {
    open: EditingMarker,
    source: String,
    start: Cursor,
}

impl Carried {
    /// Carries the start of the marker through the next change.
    pub(super) fn through(&mut self, change: &Change) {
        self.start = map_cursor(change, self.start).unwrap_or(self.start);
    }
}

fn place(doc: DocId, block: BlockId, byte: usize) -> Place {
    Place {
        doc,
        block,
        byte,
        affinity: Affinity::Downstream,
    }
}

/// The collapsed pins of the laid-out scenes, with the pane's place of each
/// pin's hit area.
pub(super) fn pins_among(
    laid: &std::collections::HashMap<usize, super::flow::SceneLayout>,
    page: &estel_workspace::MultibufferState,
    column_left: f32,
    pane: Pane,
    open: bool,
) -> Vec<(Hovered, f32, f32, f32, f32)> {
    let scroll_top = page.scroll_top() as f32;
    let mut found = Vec::new();
    for (&scene, scene_layout) in laid {
        let top = page.offset(scene) as f32 - scroll_top;
        for (block, placed) in scene_layout.blocks.iter().enumerate() {
            for row in &placed.layout.rows {
                let row_top = top + placed.y + row.y;
                for pin in row.pins.iter().filter(|pin: &&PinPlace| pin.collapsed) {
                    // While the page has its pins open the whole drawn bar and
                    // head take the pointer, and the note takes none.
                    let (left, up, right, down) = if open && pin.note.is_some() {
                        let corner = corner_height(row.height, row.size, row.full_lift);
                        open_hit_area(
                            column_left + pin.x,
                            row_top,
                            row.height,
                            row.size,
                            corner,
                            pane,
                        )
                    } else {
                        hit_area(column_left + pin.x, row_top, row.height, row.size, pane)
                    };
                    found.push((
                        Hovered {
                            scene,
                            block,
                            start: pin.range.start,
                        },
                        left,
                        up,
                        right,
                        down,
                    ));
                }
            }
        }
    }
    found
}

/// The pin of `pins` whose hit area holds `x`, `y`; the edges are in it.
pub(super) fn pin_in(pins: &[(Hovered, f32, f32, f32, f32)], x: f32, y: f32) -> Option<Hovered> {
    pins.iter()
        .find(|(_, left, up, right, down)| area_holds((*left, *up, *right, *down), x, y))
        .map(|(pin, ..)| *pin)
}

impl ProseView {
    /// The bytes of the marker that is being edited, or none when it is not
    /// a marker any more (the page then shows its text as text).
    fn editing_range(&self, editing: EditingMarker, cx: &App) -> Option<Range<usize>> {
        let open = self.session.read(cx).store().get(editing.doc)?;
        let block = open
            .doc
            .blocks
            .iter()
            .find(|block| block.id == editing.block)?;
        marker_in(block, editing.start)
    }

    /// The marker that is being edited, with what is needed to find it again
    /// after an edit.
    pub(super) fn carry_editing(&self, cx: &App) -> Option<Carried> {
        let (open, range) = self.editing(cx)?;
        let doc = self.session.read(cx).store().get(open.doc)?;
        let block = doc.doc.blocks.iter().find(|block| block.id == open.block)?;
        Some(Carried {
            open,
            source: block.text().get(range)?.to_owned(),
            start: Cursor {
                block: open.block,
                byte: open.start,
            },
        })
    }

    /// An edit changed the text: the marker that was being edited is the one
    /// that now starts where the edit carried its start, or else the one of
    /// the same bytes nearest to there, and none when it is not a marker any
    /// more. It is closed or kept open by `settle_marker`, as for any caret.
    pub(super) fn follow_marker(&mut self, carried: Option<Carried>, cx: &App) {
        let Some(carried) = carried else { return };
        let found = self
            .session
            .read(cx)
            .store()
            .get(carried.open.doc)
            .and_then(|open| {
                let block = open
                    .doc
                    .blocks
                    .iter()
                    .find(|block| block.id == carried.start.block)?;
                let markers: Vec<Range<usize>> = block
                    .markers()
                    .into_iter()
                    .filter(|marker| !marker.escaped)
                    .map(|marker| marker.found.range)
                    .collect();
                let near = carried.start.byte;
                markers
                    .iter()
                    .find(|range| range.start == near)
                    .or_else(|| {
                        markers
                            .iter()
                            .filter(|range| {
                                block.text().get((*range).clone()) == Some(&carried.source)
                            })
                            .min_by_key(|range| range.start.abs_diff(near))
                    })
                    .map(|range| EditingMarker {
                        doc: carried.open.doc,
                        block: block.id,
                        start: range.start,
                    })
            });
        self.editing = found;
    }

    /// The marker that is being edited, when it still is one, and where it is.
    pub fn editing(&self, cx: &App) -> Option<(EditingMarker, Range<usize>)> {
        let editing = self.editing?;
        self.editing_range(editing, cx)
            .map(|range| (editing, range))
    }

    /// The pins of the laid-out rows, with the pane's place of each pin's hit
    /// area.
    pub(super) fn pins_in_pane(&self) -> Vec<(Hovered, f32, f32, f32, f32)> {
        pins_among(
            &self.laid,
            &self.page,
            self.column_left,
            self.pin_pane,
            self.markers_expanded,
        )
    }

    /// The pin at `x`, `y` of the pane, if one is. The edges of the hit area
    /// are part of it, the left one and the right one alike.
    pub fn pin_at(&self, x: f32, y: f32) -> Option<Hovered> {
        pin_in(&self.pins_in_pane(), x, y)
    }

    /// Where the pane stands in the window and at what scale. The pointer
    /// says so with each press and move, so the hit area of a pin is the
    /// pin as the painter draws it at that scale and place.
    pub fn set_pane(&mut self, origin: (f32, f32), scale: f32) {
        self.pin_pane = Pane { origin, scale };
    }

    /// The pane was painted at `origin` and `scale`. When either is not what
    /// the last pointer event said (the window was resized, or moved to
    /// another display), the pointer that did not move is on the same spot of
    /// the window, so it is put in the pane's new coordinates and checked
    /// against the pin as it is drawn now.
    pub fn refresh_pane(&mut self, origin: (f32, f32), scale: f32, cx: &mut Context<Self>) {
        let pane = Pane { origin, scale };
        if self.pin_pane == pane {
            return;
        }
        let before = self.pin_pane.origin;
        self.pin_pane = pane;
        let Some((x, y)) = self.pointer else { return };
        let (x, y) = (x + before.0 - origin.0, y + before.1 - origin.1);
        self.pointer = Some((x, y));
        let over = self.pin_at(x, y);
        if over != self.hovered_pin {
            self.hovered_pin = over;
            cx.notify();
        }
    }

    /// The pointer moved over the pane without a button: a pin under it is
    /// drawn brighter.
    pub fn hover_at(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        self.pointer = Some((x, y));
        let over = self.pin_at(x, y);
        if over != self.hovered_pin {
            self.hovered_pin = over;
            cx.notify();
        }
    }

    /// The pointer left the pane.
    pub fn hover_off(&mut self, cx: &mut Context<Self>) {
        self.pointer = None;
        if self.hovered_pin.take().is_some() {
            cx.notify();
        }
    }

    /// The marker of the pin `pin`, as the page knows it.
    fn pin_marker(&self, pin: Hovered, cx: &App) -> Option<(EditingMarker, Range<usize>)> {
        let doc = self.page.slots().get(pin.scene)?.doc;
        let open = self.session.read(cx).store().get(doc)?;
        let block = open.doc.blocks.get(pin.block)?;
        let range = marker_in(block, pin.start)?;
        Some((
            EditingMarker {
                doc,
                block: block.id,
                start: pin.start,
            },
            range,
        ))
    }

    /// Opens the marker of `pin` with the caret at `inside` bytes from its
    /// start. The caret is put on the page and the marker is shown as source.
    pub(super) fn open_pin(&mut self, pin: Hovered, at_end: bool, cx: &mut Context<Self>) -> bool {
        let Some((editing, range)) = self.pin_marker(pin, cx) else {
            return false;
        };
        // Before `]` when it is opened from the right, after `[` from the
        // left.
        let byte = if at_end {
            range.end - 1
        } else {
            range.start + 1
        };
        self.editing = Some(editing);
        self.caret.selection = Some(Selection::caret(place(editing.doc, editing.block, byte)));
        self.caret.goal_x = None;
        self.caret.pending = None;
        self.caret_moved(cx);
        self.show_head(cx);
        self.touch_caret(cx);
        cx.notify();
        true
    }

    /// The pin the caret touches: the one that ends at the caret when `after`,
    /// else the one that starts there. Only for a caret, never a selection.
    pub(super) fn pin_at_caret(&mut self, after: bool, cx: &App) -> Option<Hovered> {
        let selection = self
            .caret
            .selection
            .filter(|selection| selection.is_empty())?;
        if self.editing.is_some() {
            return None;
        }
        let head = selection.head;
        self.with_page(cx, |live, _| {
            let at = live.pos_of(&head)?;
            live.atoms(at.scene, at.block)
                .into_iter()
                .find(|atom| {
                    if after {
                        atom.end == at.byte
                    } else {
                        atom.start == at.byte
                    }
                })
                .map(|atom| Hovered {
                    scene: at.scene,
                    block: at.block,
                    start: atom.start,
                })
        })
        .flatten()
    }

    /// The collapsed markers of the block the caret is in.
    pub(super) fn pins_at_caret_block(&mut self, cx: &App) -> Vec<Range<usize>> {
        let Some(head) = self.caret.selection.map(|selection| selection.head) else {
            return Vec::new();
        };
        self.with_page(cx, |live, _| {
            let at = live.pos_of(&head)?;
            Some(live.atoms(at.scene, at.block))
        })
        .flatten()
        .unwrap_or_default()
    }

    /// A caret key that went into a collapsed marker opens it. The caret is
    /// strictly inside one of the page's pins.
    pub(super) fn open_marker_under_caret(&mut self, cx: &mut Context<Self>) {
        let Some(selection) = self
            .caret
            .selection
            .filter(|selection| selection.is_empty())
        else {
            return;
        };
        let head = selection.head;
        let inside = self
            .with_page(cx, |live, _| {
                let at = live.pos_of(&head)?;
                live.atoms(at.scene, at.block)
                    .into_iter()
                    .find(|atom| atom.start < at.byte && at.byte < atom.end)
                    .map(|atom| {
                        (
                            Hovered {
                                scene: at.scene,
                                block: at.block,
                                start: atom.start,
                            },
                            at.byte,
                        )
                    })
            })
            .flatten();
        let Some((pin, byte)) = inside else { return };
        if let Some((editing, _)) = self.pin_marker(pin, cx) {
            // The caret is where the key put it; the marker only opens.
            self.editing = Some(editing);
            self.caret.selection = Some(Selection::caret(place(editing.doc, editing.block, byte)));
        }
    }

    /// Whether the caret is a caret at the end of the marker being edited.
    pub(super) fn caret_at_editing_end(&self, cx: &App) -> bool {
        let (Some((editing, range)), Some(selection)) = (self.editing(cx), self.caret.selection)
        else {
            return false;
        };
        selection.is_empty()
            && selection.head.doc == editing.doc
            && selection.head.block == editing.block
            && selection.head.byte == range.end
    }

    /// A key typed right after the closing bracket of an open marker leaves
    /// it first: the marker collapses (and is normalised, as a step of its
    /// own) and then the key does what it does.
    pub(super) fn leave_marker_before_key(&mut self, cx: &mut Context<Self>) {
        if self.caret_at_editing_end(cx) {
            self.collapse_marker(cx);
        }
    }

    /// A `]` was typed and the caret is after a marker it closed: the marker
    /// is open, as source.
    pub(super) fn open_marker_just_closed(&mut self, cx: &mut Context<Self>) {
        let Some(selection) = self
            .caret
            .selection
            .filter(|selection| selection.is_empty())
        else {
            return;
        };
        let head = selection.head;
        let found = self
            .session
            .read(cx)
            .store()
            .get(head.doc)
            .and_then(|open| {
                let block = open
                    .doc
                    .blocks
                    .iter()
                    .find(|block| block.id == head.block)?;
                block
                    .markers()
                    .into_iter()
                    .find(|marker| !marker.escaped && marker.found.range.end == head.byte)
                    .map(|marker| EditingMarker {
                        doc: head.doc,
                        block: block.id,
                        start: marker.found.range.start,
                    })
            });
        if let Some(editing) = found {
            self.editing = Some(editing);
        }
    }

    /// The marker being edited is shown as a pin again. A marker with an
    /// empty note is first written without its colon, as one step of its own;
    /// the caret and the other end of the selection are carried through it.
    pub(super) fn collapse_marker(&mut self, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.take() else {
            return;
        };
        let Some(selection) = self.caret.selection else {
            return;
        };
        let stamp = Stamp {
            origin: Some(cx.entity_id()),
            now: Instant::now(),
        };
        let carried = self.session.update(cx, |session, cx| {
            let blocks = &session.store().get(editing.doc)?.doc.blocks;
            let index = blocks.iter().position(|block| block.id == editing.block)?;
            let edit = collapse_edit(blocks, index, editing.start)?;
            let cursor = |at: &Place| {
                if at.doc != editing.doc {
                    return None;
                }
                let point = point_of(blocks, at)?;
                Some(cursor_of(blocks, point))
            };
            let start = Cursor {
                block: editing.block,
                byte: editing.start,
            };
            let (anchor, head) = (
                cursor(&selection.anchor).unwrap_or(start),
                cursor(&selection.head).unwrap_or(start),
            );
            let map = |at: Cursor| map_cursor(&edit.change, at).unwrap_or(at);
            let carried = (
                cursor(&selection.anchor).map(map),
                cursor(&selection.head).map(map),
            );
            let before = DocSelection {
                doc: editing.doc,
                anchor,
                head,
            };
            session
                .apply_edit(editing.doc, edit, Intent::Atomic, before, stamp, cx)
                .ok()?;
            Some(carried)
        });
        if let Some((anchor, head)) = carried {
            let moved = |old: Place, new: Option<Cursor>| {
                new.map_or(old, |cursor| Place {
                    block: cursor.block,
                    byte: cursor.byte,
                    ..old
                })
            };
            self.caret.selection = Some(Selection {
                anchor: moved(selection.anchor, anchor),
                head: moved(selection.head, head),
            });
        }
        cx.notify();
    }

    /// Looks at where the caret is after a move or an edit. The marker that is
    /// being edited stays open while the caret is inside it, between its
    /// brackets or right after the closing one (so that Backspace there takes
    /// the bracket), or a selection is wholly in it. It goes back to a pin, and
    /// is normalised, when the caret rests before its opening bracket, however
    /// it came there; a key typed after the closing bracket ends it too. It
    /// goes back to a pin as well when the selection leaves it, and it is
    /// forgotten when it is not a marker any more.
    pub(super) fn settle_marker(&mut self, cx: &mut Context<Self>) {
        let Some(editing) = self.editing else {
            self.keep_out_of_pins(cx);
            return;
        };
        let Some(selection) = self.caret.selection else {
            self.editing = None;
            return;
        };
        let Some(range) = self.editing_range(editing, cx) else {
            self.editing = None;
            return;
        };
        let here = |at: &Place| at.doc == editing.doc && at.block == editing.block;
        let within = |at: &Place| here(at) && range.start <= at.byte && at.byte <= range.end;
        if within(&selection.anchor) && within(&selection.head) {
            if selection.is_empty() && selection.head.byte == range.start {
                self.collapse_marker(cx);
            }
            return;
        }
        // An end that is left strictly inside moves out, to the edge that
        // faces the other end.
        let inside = |at: &Place| here(at) && range.start < at.byte && at.byte < range.end;
        let marker_pos = Place {
            byte: range.start,
            ..place(editing.doc, editing.block, range.start)
        };
        let outward = self
            .with_page(cx, |live, _| {
                let marker = live.pos_of(&marker_pos)?;
                let anchor = live.pos_of(&selection.anchor)?;
                let head = live.pos_of(&selection.head)?;
                Some((
                    anchor.order() < marker.order(),
                    head.order() < marker.order(),
                ))
            })
            .flatten();
        let mut moved = selection;
        if let Some((anchor_before, head_before)) = outward {
            if inside(&selection.anchor) {
                moved.anchor.byte = if head_before { range.start } else { range.end };
            }
            if inside(&selection.head) {
                moved.head.byte = if anchor_before {
                    range.start
                } else {
                    range.end
                };
            }
        }
        self.caret.selection = Some(moved);
        self.collapse_marker(cx);
    }

    /// A caret or an end of a selection that a change of the text left inside
    /// a pin (an undo, a change from another page) goes to the nearer edge of
    /// the pin: a pin is one place wide.
    fn keep_out_of_pins(&mut self, cx: &mut Context<Self>) {
        let Some(selection) = self.caret.selection else {
            return;
        };
        let moved = self
            .with_page(cx, |live, _| {
                let nearer = |at: &Place| {
                    let pos = live.pos_of(at)?;
                    let atom = live
                        .atoms(pos.scene, pos.block)
                        .into_iter()
                        .find(|atom| atom.start < pos.byte && pos.byte < atom.end)?;
                    let byte = if pos.byte - atom.start <= atom.end - pos.byte {
                        atom.start
                    } else {
                        atom.end
                    };
                    Some(Place { byte, ..*at })
                };
                let (anchor, head) = (nearer(&selection.anchor), nearer(&selection.head));
                (anchor.is_some() || head.is_some()).then(|| Selection {
                    anchor: anchor.unwrap_or(selection.anchor),
                    head: head.unwrap_or(selection.head),
                })
            })
            .flatten();
        if let Some(moved) = moved {
            self.caret.selection = Some(moved);
        }
    }

    /// `Esc`: the marker being edited goes back to a pin and the caret is
    /// after it. With no marker being edited a selection collapses to its
    /// head.
    pub fn collapse_marker_key(&mut self, cx: &mut Context<Self>) {
        self.begin_action(cx);
        let editing = self.editing(cx);
        let selection = self.caret.selection.is_some_and(|s| !s.is_empty());
        let step = escape_step(
            editing.is_some(),
            self.tools.shown,
            self.find_open(),
            selection,
        );
        let Some((editing, range)) = editing else {
            match step {
                Escape::Bubble => {
                    self.dismiss_bubble();
                    cx.notify();
                }
                Escape::Find => cx.emit(super::pin_menu::PageEvent::CloseFind),
                Escape::Selection => self.collapse_selection(cx),
                Escape::Marker | Escape::Nothing => {}
            }
            return;
        };
        self.caret.selection = Some(Selection::caret(place(
            editing.doc,
            editing.block,
            range.end,
        )));
        self.caret.goal_x = None;
        self.caret_moved(cx);
        self.collapse_marker(cx);
        self.show_head(cx);
        self.touch_caret(cx);
        cx.notify();
    }
}

/// What one `Esc` in the page takes away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Escape {
    /// The marker being edited goes back to a pin.
    Marker,
    /// The bubble over the selection hides; the selection stays.
    Bubble,
    /// The Find strip of the page's pane closes.
    Find,
    /// The selection collapses to its head.
    Selection,
    Nothing,
}

/// What one `Esc` takes away when the page has the focus, one thing per
/// press, the nearest first: the marker being edited, the bubble, the Find
/// strip, the selection.
pub fn escape_step(editing: bool, bubble: bool, find: bool, selection: bool) -> Escape {
    if editing {
        Escape::Marker
    } else if bubble {
        Escape::Bubble
    } else if find {
        Escape::Find
    } else if selection {
        Escape::Selection
    } else {
        Escape::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Takes away what one `Esc` takes, as the page does.
    fn press(state: &mut [bool; 4]) -> Escape {
        let [editing, bubble, find, selection] = *state;
        let step = escape_step(editing, bubble, find, selection);
        match step {
            Escape::Marker => state[0] = false,
            Escape::Bubble => state[1] = false,
            Escape::Find => state[2] = false,
            Escape::Selection => {
                state[3] = false;
                // A bubble needs a selection.
                state[1] = false;
            }
            Escape::Nothing => {}
        }
        step
    }

    #[test]
    fn each_esc_takes_away_the_nearest_thing_until_nothing_is_left() {
        use Escape::*;
        // (editing, bubble, find, selection) → every step to the end.
        let table: [([bool; 4], &[Escape]); 10] = [
            ([false, false, false, false], &[Nothing]),
            ([true, false, false, false], &[Marker, Nothing]),
            ([false, true, false, true], &[Bubble, Selection, Nothing]),
            ([false, false, true, false], &[Find, Nothing]),
            ([false, false, false, true], &[Selection, Nothing]),
            ([false, false, true, true], &[Find, Selection, Nothing]),
            (
                [false, true, true, true],
                &[Bubble, Find, Selection, Nothing],
            ),
            ([true, false, true, false], &[Marker, Find, Nothing]),
            (
                [true, false, true, true],
                &[Marker, Find, Selection, Nothing],
            ),
            (
                [true, true, true, true],
                &[Marker, Bubble, Find, Selection, Nothing],
            ),
        ];
        for (start, expected) in table {
            let mut state = start;
            let steps: Vec<Escape> = (0..expected.len()).map(|_| press(&mut state)).collect();
            assert_eq!(steps, expected, "{start:?}");
        }
    }
}
