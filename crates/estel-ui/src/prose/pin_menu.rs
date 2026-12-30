//! What the page offers for a marker's pin through its right-click menu, and
//! what it reports after a paste: the page finds the marker or the pasted
//! break lines and says so; the window shows the menu or the toast, and
//! calls back here for what was chosen.
//!
//! Each action is one step of the history and leaves every other character
//! of the scene as it was. An action applies only to the very marker it was
//! offered for: the same block, the same bytes at the same place.

use std::collections::HashSet;
use std::time::Instant;

use estel_core::edit::{self, Change, Cursor, Edit, map_cursor};
use estel_core::{Block, BlockId, BlockKind};
use estel_workspace::{DocId, DocSelection, Intent, Stamp};
use gpui_kit::{Context, EventEmitter, Window};

use super::edit::{cursor_of, point_of};
use super::nav::Page;
use super::pins::{EditingMarker, Hovered};
use super::place::{Affinity, Place, Selection};
use super::view::ProseView;
use crate::kit::menu::Area;

/// A marker the menu was opened for: where it is and what its bytes were.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinTarget {
    pub doc: DocId,
    pub block: BlockId,
    pub start: usize,
    pub source: String,
}

/// What the page tells the window.
#[derive(Debug, Clone, PartialEq)]
pub enum PageEvent {
    /// The writer asked for a pin's menu: by the pointer at `anchor`, or by
    /// a key with `anchor` the pin's area. `anchor` is in window pixels.
    PinMenu {
        target: PinTarget,
        anchor: Area,
        by_key: bool,
    },
    /// The `+` of an empty line was pressed: its block menu opens under the
    /// line, from `anchor`, in window pixels.
    BlockMenu { anchor: Area },
    /// A search of the Find strip has its result: its count changed.
    FindCounted,
    /// `Esc` in the page closed the Find strip of its pane.
    CloseFind,
    /// A paste with `Ctrl+V` brought in `words` words and the break lines
    /// `breaks` (block ids of the scene `doc`), at least one.
    Pasted {
        doc: DocId,
        words: usize,
        breaks: Vec<BlockId>,
    },
}

impl EventEmitter<PageEvent> for ProseView {}

impl ProseView {
    /// Where the page's left and top edges are in the window.
    fn origin(&self) -> (f32, f32) {
        self.area
            .map_or((0.0, 0.0), |(left, top, _, _)| (left, top))
    }

    /// The marker of a pin as a target, when it still is one.
    fn target_of_pin(&self, pin: Hovered, cx: &gpui_kit::App) -> Option<PinTarget> {
        let doc = self.page.slots().get(pin.scene)?.doc;
        let block = self
            .session
            .read(cx)
            .store()
            .get(doc)?
            .doc
            .blocks
            .get(pin.block)?
            .id;
        self.target_at(doc, block, pin.start, cx)
    }

    fn target_at(
        &self,
        doc: DocId,
        block: BlockId,
        start: usize,
        cx: &gpui_kit::App,
    ) -> Option<PinTarget> {
        let blocks = &self.session.read(cx).store().get(doc)?.doc.blocks;
        let found = blocks.iter().find(|candidate| candidate.id == block)?;
        let marker = found
            .markers()
            .into_iter()
            .find(|marker| marker.found.range.start == start && !marker.escaped)?;
        Some(PinTarget {
            doc,
            block,
            start,
            source: found.text()[marker.found.range].to_owned(),
        })
    }

    /// The index of the target's block when its marker is still the same
    /// marker: the same bytes at the same place.
    fn still_there(&self, target: &PinTarget, cx: &gpui_kit::App) -> Option<usize> {
        let now = self.target_at(target.doc, target.block, target.start, cx)?;
        if now.source != target.source {
            return None;
        }
        let blocks = &self.session.read(cx).store().get(target.doc)?.doc.blocks;
        blocks.iter().position(|block| block.id == target.block)
    }

    /// A press of the right button at `x`, `y` of the pane. Over a pin it
    /// asks for the pin's menu and is the page's; anywhere else it does
    /// nothing at all: the caret and the selection stay.
    pub fn right_press(&mut self, x: f32, y: f32, cx: &mut Context<Self>) -> bool {
        let Some(pin) = self.pin_at(x, y) else {
            return false;
        };
        let Some(target) = self.target_of_pin(pin, cx) else {
            return false;
        };
        let (left, top) = self.origin();
        cx.emit(PageEvent::PinMenu {
            target,
            anchor: Area {
                x: left + x,
                y: top + y,
                width: 0.0,
                height: 0.0,
            },
            by_key: false,
        });
        true
    }

    /// The context-menu key or `Shift+F10`: the menu of the marker being
    /// edited, else of the pin right before the caret, else of the one right
    /// after it. With none of them nothing happens.
    pub fn open_context_menu(&mut self, cx: &mut Context<Self>) {
        let (left, top) = self.origin();
        if let Some((editing, _)) = self.editing(cx) {
            let Some(target) = self.target_at(editing.doc, editing.block, editing.start, cx) else {
                return;
            };
            let anchor = self.caret_area(cx).unwrap_or(Area {
                x: left,
                y: top,
                width: 0.0,
                height: 0.0,
            });
            cx.emit(PageEvent::PinMenu {
                target,
                anchor,
                by_key: true,
            });
            return;
        }
        let pin = self
            .pin_at_caret(true, cx)
            .or_else(|| self.pin_at_caret(false, cx));
        let Some(pin) = pin else { return };
        let Some(target) = self.target_of_pin(pin, cx) else {
            return;
        };
        let area = self
            .pins_in_pane()
            .into_iter()
            .find(|(found, ..)| *found == pin)
            .map(|(_, l, u, r, d)| Area {
                x: left + l,
                y: top + u,
                width: r - l,
                height: d - u,
            });
        let anchor = area.or_else(|| self.caret_area(cx)).unwrap_or(Area {
            x: left,
            y: top,
            width: 0.0,
            height: 0.0,
        });
        cx.emit(PageEvent::PinMenu {
            target,
            anchor,
            by_key: true,
        });
    }

    /// The caret's bar in window pixels.
    fn caret_area(&mut self, cx: &mut Context<Self>) -> Option<Area> {
        let head = self.caret.selection?.head;
        let column_left = self.column_left;
        let (left, top) = self.origin();
        let (x, y, width, height) = self
            .with_page(cx, |live, page| {
                let pos = live.pos_of(&head)?;
                let rows = live.rows(pos.scene, pos.block);
                let row = super::nav::row_of(&rows, pos.byte, pos.upstream);
                let scene_top = (page.offset(pos.scene) - page.scroll_top()) as f32;
                Some(live.caret_rect(pos.scene, pos.block, row, pos.byte, scene_top))
            })
            .flatten()?;
        Some(Area {
            x: left + column_left + x,
            y: top + y,
            width,
            height,
        })
    }

    /// Makes one edit of the scene `doc`, as one step, and carries this
    /// page's caret and selection through it. Nothing scrolls.
    fn run_doc_edit(
        &mut self,
        doc: DocId,
        cx: &mut Context<Self>,
        make: impl FnOnce(&[Block]) -> Option<Edit>,
    ) -> Option<Change> {
        self.begin_action(cx);
        let selection = self.caret.selection;
        let stamp = Stamp {
            origin: Some(cx.entity_id()),
            now: Instant::now(),
        };
        let change = self.session.update(cx, |session, cx| {
            let blocks = &session.store().get(doc)?.doc.blocks;
            let edit = make(blocks)?;
            let cursor = |at: &Place| {
                (at.doc == doc)
                    .then(|| point_of(blocks, at).map(|point| cursor_of(blocks, point)))
                    .flatten()
            };
            let before = match selection.and_then(|s| Some((cursor(&s.anchor)?, cursor(&s.head)?)))
            {
                Some((anchor, head)) => DocSelection { doc, anchor, head },
                None => DocSelection {
                    doc,
                    anchor: edit.anchor,
                    head: edit.head,
                },
            };
            let change = edit.change.clone();
            session
                .apply_edit_away(doc, edit, Intent::Atomic, before, stamp, cx)
                .ok()?;
            Some(change)
        })?;
        if let Some(selection) = self.caret.selection {
            let carry = |place: Place| {
                if place.doc != doc {
                    return place;
                }
                let cursor = Cursor {
                    block: place.block,
                    byte: place.byte,
                };
                let moved = map_cursor(&change, cursor).unwrap_or(cursor);
                Place {
                    block: moved.block,
                    byte: moved.byte,
                    ..place
                }
            };
            self.caret.selection = Some(Selection {
                anchor: carry(selection.anchor),
                head: carry(selection.head),
            });
        }
        self.caret.pending = None;
        self.settle_marker(cx);
        self.touch_caret(cx);
        cx.notify();
        Some(change)
    }

    /// `Edit Note`: the marker opens as its source with the caret at the end
    /// of its note, before `]`, as a click on its pin from the right does.
    pub fn edit_note(&mut self, target: &PinTarget, window: &mut Window, cx: &mut Context<Self>) {
        if self.still_there(target, cx).is_none() {
            return;
        }
        window.focus(&self.focus_handle().clone(), cx);
        self.begin_action(cx);
        let end = target.start + target.source.len() - 1;
        self.editing = Some(EditingMarker {
            doc: target.doc,
            block: target.block,
            start: target.start,
        });
        self.caret.selection = Some(Selection::caret(Place {
            doc: target.doc,
            block: target.block,
            byte: end,
            affinity: Affinity::Downstream,
        }));
        self.caret.goal_x = None;
        self.caret.pending = None;
        self.caret_moved(cx);
        self.show_head(cx);
        self.touch_caret(cx);
        cx.notify();
    }

    /// `Keep as Text`: the marker is written `\[NAME…]` and reads, counts and
    /// copies out as plain text.
    pub fn keep_as_text(&mut self, target: &PinTarget, cx: &mut Context<Self>) -> bool {
        let Some(index) = self.still_there(target, cx) else {
            return false;
        };
        self.leave_target(target);
        let start = target.start;
        self.run_doc_edit(target.doc, cx, |blocks| {
            edit::keep_as_text(blocks, index, start)
        })
        .is_some()
    }

    /// `Delete Marker`: the marker's bytes from `[` to `]` go.
    pub fn delete_marker(&mut self, target: &PinTarget, cx: &mut Context<Self>) -> bool {
        let Some(index) = self.still_there(target, cx) else {
            return false;
        };
        self.leave_target(target);
        let start = target.start;
        self.run_doc_edit(target.doc, cx, |blocks| {
            edit::delete_marker(blocks, index, start)
        })
        .is_some()
    }

    /// The target stops being edited before it changes, without the step
    /// that tidies an empty note.
    fn leave_target(&mut self, target: &PinTarget) {
        if self.editing.is_some_and(|editing| {
            editing.doc == target.doc
                && editing.block == target.block
                && editing.start == target.start
        }) {
            self.editing = None;
        }
    }

    /// `Make N Scene Breaks`: the pasted break lines `breaks` of `doc` that
    /// are still paragraphs reading as a break line become scene breaks, as
    /// one step. The caret stays where it was.
    pub fn make_scene_breaks(
        &mut self,
        doc: DocId,
        breaks: &[BlockId],
        cx: &mut Context<Self>,
    ) -> bool {
        let wanted: HashSet<BlockId> = breaks.iter().copied().collect();
        self.run_doc_edit(doc, cx, |blocks| {
            let indexes: Vec<usize> = estel_core::paste::break_lines(blocks)
                .into_iter()
                .map(|line| line.index)
                .filter(|&index| wanted.contains(&blocks[index].id))
                .collect();
            edit::make_scene_breaks(blocks, &indexes)
        })
        .is_some()
    }

    /// `Esc` with no marker being edited: a selection collapses to its head.
    pub(super) fn collapse_selection(&mut self, cx: &mut Context<Self>) {
        let Some(selection) = self.caret.selection.filter(|s| !s.is_empty()) else {
            return;
        };
        self.caret.selection = Some(Selection::caret(selection.head));
        self.caret.goal_x = None;
        self.caret_moved(cx);
        self.touch_caret(cx);
        cx.notify();
    }
}

/// The new paragraphs of a paste that read as one of its break lines: blocks
/// of `after` that were not in `before`, are paragraphs, and read exactly as
/// a break line of `pasted` (each pasted line matched once).
pub(super) fn pasted_breaks(
    pasted: &[Block],
    before: &HashSet<BlockId>,
    after: &[Block],
) -> Vec<BlockId> {
    let mut lines: Vec<&str> = estel_core::paste::break_lines(pasted)
        .into_iter()
        .map(|line| pasted[line.index].text())
        .collect();
    let mut found = Vec::new();
    for block in after {
        if before.contains(&block.id) || block.kind() != BlockKind::Paragraph {
            continue;
        }
        if let Some(at) = lines.iter().position(|line| *line == block.text()) {
            lines.remove(at);
            found.push(block.id);
        }
    }
    found
}
