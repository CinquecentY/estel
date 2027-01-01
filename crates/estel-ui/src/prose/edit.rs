//! What the keys do to the text: typing, deleting, splitting, indenting,
//! marking, cutting, undoing. Each one reads the blocks of the caret's scene,
//! asks the rules of `estel-core` for the change, and hands it to the shared
//! session, which applies it, keeps it for undo and tells every other page.

use std::time::Instant;

use estel_core::edit::{self, Cursor, Edit, Point, Selection as Core, map_cursor_at, sanitize};
use estel_core::{Block, BlockId, MarkFlags};
use estel_workspace::{DocId, DocSelection, Intent, SessionEvent, Stamp};
use gpui_kit::{App, Context};

use super::caret::Pending;
use super::marker_edit::{stopped_word_back, stopped_word_forward};
use super::nav::Page;
use super::place::{Affinity, Place, Selection};
use super::view::ProseView;

/// A place of the page as a place of its scene's blocks. A scene with no
/// block has the one empty paragraph that stands for it.
pub(super) fn point_of(blocks: &[Block], place: &Place) -> Option<Point> {
    if blocks.is_empty() {
        return (place.block == BlockId::VIRTUAL).then_some(Point { index: 0, byte: 0 });
    }
    let index = blocks.iter().position(|block| block.id == place.block)?;
    Some(Point {
        index,
        byte: place.byte.min(blocks[index].text().len()),
    })
}

pub(super) fn cursor_of(blocks: &[Block], point: Point) -> Cursor {
    Cursor {
        block: blocks
            .get(point.index)
            .map_or(BlockId::VIRTUAL, |block| block.id),
        byte: point.byte,
    }
}

pub(super) fn place_of(doc: DocId, cursor: Cursor) -> Place {
    Place {
        doc,
        block: cursor.block,
        byte: cursor.byte,
        affinity: Affinity::Downstream,
    }
}

impl ProseView {
    /// The scenes this page shows: what undo and redo are scoped by.
    pub(super) fn visible_docs(&self) -> Vec<DocId> {
        self.page.slots().iter().map(|slot| slot.doc).collect()
    }

    /// Whether `Ctrl+Z` would undo a step of the scenes on the page.
    pub fn can_undo(&self, cx: &App) -> bool {
        self.session
            .read(cx)
            .peek_undo(&self.visible_docs())
            .is_some()
    }

    /// Whether `Ctrl+Y` would do an undone step of the page again.
    pub fn can_redo(&self, cx: &App) -> bool {
        self.session
            .read(cx)
            .peek_redo(&self.visible_docs())
            .is_some()
    }

    /// The caret or the selection ended or moved: what typing may still join
    /// is over, a format toggled for the next letter is dropped, and the
    /// bubble `Esc` hid may come back.
    pub(super) fn caret_moved(&mut self, cx: &mut Context<Self>) {
        self.forget_dismissal_if_moved();
        self.caret.pending = None;
        self.dash = None;
        self.session.update(cx, |session, _| session.close_group());
    }

    /// Makes one edit of the caret's scene and puts the caret where the edit
    /// says. Does nothing, silently, when the rules make no change or when the
    /// ends of the selection are in different scenes.
    pub(super) fn run_edit(
        &mut self,
        intent: Intent,
        cx: &mut Context<Self>,
        make: impl FnOnce(&[Block], Core) -> Option<Edit>,
    ) -> bool {
        self.begin_action(cx);
        let Some(selection) = self.caret.selection else {
            return false;
        };
        if selection.anchor.doc != selection.head.doc {
            return false;
        }
        let doc = selection.head.doc;
        let stamp = Stamp {
            origin: Some(cx.entity_id()),
            now: Instant::now(),
        };
        let mut carried = self.carry_editing(cx);
        let after = self.session.update(cx, |session, cx| {
            let (edit, before) = {
                let blocks = &session.store().get(doc)?.doc.blocks;
                let anchor = point_of(blocks, &selection.anchor)?;
                let head = point_of(blocks, &selection.head)?;
                let before = DocSelection {
                    doc,
                    anchor: cursor_of(blocks, anchor),
                    head: cursor_of(blocks, head),
                };
                (make(blocks, Core { anchor, head })?, before)
            };
            if let Some(carried) = carried.as_mut() {
                carried.through(&edit.change);
            }
            session
                .apply_edit(doc, edit, intent, before, stamp, cx)
                .ok()
        });
        let Some(after) = after else {
            return false;
        };
        self.follow_marker(carried, cx);
        self.caret.pending = None;
        self.put_caret(after, cx);
        true
    }

    /// Sets the caret to a selection of a scene and brings the head into view.
    pub(super) fn put_caret(&mut self, at: DocSelection, cx: &mut Context<Self>) {
        self.caret.selection = Some(Selection {
            anchor: place_of(at.doc, at.anchor),
            head: place_of(at.doc, at.head),
        });
        self.settle_marker(cx);
        self.caret.goal_x = None;
        self.show_head(cx);
        self.touch_caret(cx);
        cx.notify();
    }

    /// Text arrives: typed, or a letter made with a dead key. It replaces the
    /// selection and takes the format of the letter before it, or the format
    /// that was toggled for it.
    pub fn type_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let text = sanitize(text);
        if text.is_empty() {
            return;
        }
        self.leave_marker_before_key(cx);
        let flags = self.pending_flags();
        let closes = text.ends_with(']');
        self.run_edit(Intent::Typing, cx, |blocks, selection| {
            edit::splice(blocks, selection, &text, flags)
        });
        self.keep_armed_flags(flags, cx);
        if closes {
            self.open_marker_just_closed(cx);
        }
    }

    /// The format that was armed for the text just typed stays armed for the
    /// next letter when the edit left none of it on the characters before the
    /// caret (a marker that was typed carries no format).
    fn keep_armed_flags(&mut self, armed: Option<MarkFlags>, cx: &App) {
        let (Some(armed), Some(selection)) = (armed, self.caret.selection) else {
            return;
        };
        let head = selection.head;
        let carried = self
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
                Some(edit::flags_before(block, head.byte))
            });
        if carried.is_some_and(|carried| carried != armed) {
            self.caret.pending = Some(Pending {
                place: head,
                flags: armed,
            });
        }
    }

    /// The format that was toggled for the next letter, if the caret is still
    /// where it was toggled.
    pub(super) fn pending_flags(&self) -> Option<MarkFlags> {
        let selection = self.caret.selection?;
        self.caret
            .pending
            .filter(|pending| pending.place == selection.head && selection.is_empty())
            .map(|pending| pending.flags)
    }

    /// A caret that is not a selection.
    fn caret_only(&self) -> bool {
        self.caret.selection.is_some_and(|s| s.is_empty())
    }

    pub fn insert_newline(&mut self, cx: &mut Context<Self>) {
        self.leave_marker_before_key(cx);
        self.run_edit(Intent::Atomic, cx, edit::enter);
    }

    pub fn insert_soft_break(&mut self, cx: &mut Context<Self>) {
        self.leave_marker_before_key(cx);
        self.run_edit(Intent::Atomic, cx, edit::soft_break);
    }

    pub fn delete_backward(&mut self, cx: &mut Context<Self>) {
        if let Some(pin) = self.pin_at_caret(true, cx) {
            self.open_pin(pin, true, cx);
            return;
        }
        let intent = if self.caret_only() {
            Intent::Backspace
        } else {
            Intent::Atomic
        };
        self.run_edit(intent, cx, edit::backspace);
    }

    pub fn delete_forward(&mut self, cx: &mut Context<Self>) {
        if let Some(pin) = self.pin_at_caret(false, cx) {
            self.open_pin(pin, false, cx);
            return;
        }
        let intent = if self.caret_only() {
            Intent::DeleteForward
        } else {
            Intent::Atomic
        };
        self.run_edit(intent, cx, edit::delete_forward);
    }

    pub fn delete_word_backward(&mut self, cx: &mut Context<Self>) {
        if let Some(pin) = self.pin_at_caret(true, cx) {
            self.open_pin(pin, true, cx);
            return;
        }
        let stops = self.pins_at_caret_block(cx);
        self.run_edit(Intent::Atomic, cx, |blocks, selection| {
            if let Some(range) = stopped_word_back(blocks, selection, &stops) {
                return edit::splice(blocks, range, "", None);
            }
            edit::delete_word_back(blocks, selection)
        });
    }

    pub fn delete_word_forward(&mut self, cx: &mut Context<Self>) {
        if let Some(pin) = self.pin_at_caret(false, cx) {
            self.open_pin(pin, false, cx);
            return;
        }
        let stops = self.pins_at_caret_block(cx);
        self.run_edit(Intent::Atomic, cx, |blocks, selection| {
            if let Some(range) = stopped_word_forward(blocks, selection, &stops) {
                return edit::splice(blocks, range, "", None);
            }
            edit::delete_word_forward(blocks, selection)
        });
    }

    pub fn indent_item(&mut self, cx: &mut Context<Self>) {
        self.run_edit(Intent::Atomic, cx, edit::indent);
    }

    pub fn outdent_item(&mut self, cx: &mut Context<Self>) {
        self.run_edit(Intent::Atomic, cx, edit::outdent);
    }

    /// `Ctrl+B`, `Ctrl+I`, `Ctrl+Shift+X`. On a selection the format is
    /// toggled over it; on a caret it is toggled for the next letter.
    pub fn toggle_format(&mut self, flag: MarkFlags, cx: &mut Context<Self>) {
        self.begin_action(cx);
        let Some(selection) = self.caret.selection else {
            return;
        };
        // A marker's source takes no format, and none is armed in it.
        if self.editing(cx).is_some() {
            return;
        }
        if !selection.is_empty() {
            self.run_edit(Intent::Atomic, cx, |blocks, selection| {
                edit::toggle_mark(blocks, selection, flag)
            });
            return;
        }
        let head = selection.head;
        let current = self.pending_flags();
        let flags = if head.block == BlockId::VIRTUAL {
            Some(MarkFlags::NONE)
        } else {
            self.session
                .read(cx)
                .store()
                .get(head.doc)
                .and_then(|open| {
                    let block = open
                        .doc
                        .blocks
                        .iter()
                        .find(|block| block.id == head.block)?;
                    Some(edit::flags_before(block, head.byte))
                })
        };
        // A raw block, a scene break and a scene with no block take no format.
        let Some(flags) = flags else {
            return;
        };
        let base = current.unwrap_or(flags);
        let toggled = if base.contains(flag) {
            base.without(flag)
        } else {
            base.with(flag)
        };
        self.caret.pending = Some(Pending {
            place: head,
            flags: toggled,
        });
        self.session.update(cx, |session, _| session.close_group());
        cx.notify();
    }

    /// `Ctrl+X`: the selected text goes to the clipboard as plain text and is
    /// deleted, as one step. A selection across scenes does nothing.
    pub fn cut_selection(&mut self, cx: &mut Context<Self>) {
        self.begin_action(cx);
        let Some(selection) = self.caret.selection else {
            return;
        };
        if selection.is_empty() || selection.anchor.doc != selection.head.doc {
            return;
        }
        self.copy_selection(cx);
        self.run_edit(Intent::Atomic, cx, |blocks, selection| {
            edit::splice(blocks, selection, "", None)
        });
    }

    /// `Ctrl+Z`. When the place it would go back to is wholly out of the pane,
    /// the page scrolls there and nothing is undone; the next press finds the
    /// place in view and undoes.
    pub fn undo(&mut self, cx: &mut Context<Self>) {
        self.begin_action(cx);
        let visible = self.visible_docs();
        let Some(target) = self.session.read(cx).peek_undo(&visible) else {
            return;
        };
        let place = place_of(target.doc, target.head);
        if self.out_of_view(&place, cx) {
            self.show_place(&place, cx);
            cx.notify();
            return;
        }
        self.undo_step(cx);
    }

    /// Undoes the latest step of the scenes the page shows at once, wherever
    /// it is, and shows its place. What a link that offers Undo does.
    pub fn undo_now(&mut self, cx: &mut Context<Self>) {
        self.begin_action(cx);
        self.undo_step(cx);
    }

    fn undo_step(&mut self, cx: &mut Context<Self>) {
        let visible = self.visible_docs();
        let origin = cx.entity_id();
        let done = self
            .session
            .update(cx, |session, cx| session.undo(&visible, Some(origin), cx));
        if let Some(at) = done {
            self.caret.pending = None;
            self.editing = None;
            self.put_caret(at, cx);
        }
    }

    /// `Ctrl+Y` and `Ctrl+Shift+Z`: does the undone step again, at once, and
    /// shows where.
    pub fn redo(&mut self, cx: &mut Context<Self>) {
        self.begin_action(cx);
        let visible = self.visible_docs();
        let origin = cx.entity_id();
        let done = self
            .session
            .update(cx, |session, cx| session.redo(&visible, Some(origin), cx));
        if let Some(at) = done {
            self.caret.pending = None;
            self.editing = None;
            self.put_caret(at, cx);
        }
    }

    /// Whether the row of `place` is wholly outside the pane. A place that is
    /// not on the page any more is not.
    fn out_of_view(&mut self, place: &Place, cx: &App) -> bool {
        let pane_height = f64::from(self.pane.1);
        self.with_page(cx, |live, page| {
            let pos = live.pos_of(place)?;
            if !page.materialize_range().contains(&pos.scene) {
                return Some(true);
            }
            let rows = live.rows(pos.scene, pos.block);
            let row = super::nav::row_of(&rows, pos.byte, pos.upstream);
            let top = page.offset(pos.scene) + f64::from(live.row_top(pos.scene, pos.block, row));
            let bottom = top + f64::from(live.row_height(pos.scene, pos.block, row));
            Some(bottom <= page.scroll_top() || top >= page.scroll_top() + pane_height)
        })
        .flatten()
        .unwrap_or(false)
    }

    /// Another page of the session changed a scene: the caret and the
    /// selection of this one are carried through the change, each end on its
    /// own, by where the edit really began. This page does not scroll: it
    /// keeps its place by its scenes and pixels, not by a place in the text.
    pub(super) fn on_session_event(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
        let SessionEvent::Changed {
            doc,
            change,
            origin,
            place: began,
            ..
        } = event;
        // A motion belongs to the pin it was started for. The blocks a change
        // touches may hold other pins now, so their motions end and the pins
        // show the state the key chose; when the change adds or takes out
        // blocks, or moves them, the same goes for the whole scene.
        let same_count = change.removed.len() == change.inserted.len();
        for (slot, _) in self
            .page
            .slots()
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.doc == *doc)
        {
            if same_count {
                // A change may carry blocks it leaves as they were.
                for (nth, (was, now)) in change.removed.iter().zip(&change.inserted).enumerate() {
                    if was != now {
                        self.motions
                            .end_blocks(slot, change.at + nth..change.at + nth + 1);
                    }
                }
            } else {
                self.motions.end_scene(slot);
            }
        }
        if *origin != Some(cx.entity_id())
            && let Some(selection) = self.caret.selection
        {
            let carry = |place: Place| {
                if place.doc != *doc {
                    return place;
                }
                let mut cursor = Cursor {
                    block: place.block,
                    byte: place.byte,
                };
                if cursor.block == BlockId::VIRTUAL {
                    // The scene had no block: the first one made holds it.
                    if let Some(first) = change.inserted.first() {
                        cursor = Cursor {
                            block: first.id,
                            byte: 0,
                        };
                    }
                } else if let Some(mapped) = map_cursor_at(change, cursor, *began) {
                    cursor = mapped;
                }
                Place {
                    block: cursor.block,
                    byte: cursor.byte,
                    ..place
                }
            };
            let (anchor, head) = (carry(selection.anchor), carry(selection.head));
            let meet =
                anchor.doc == head.doc && anchor.block == head.block && anchor.byte == head.byte;
            self.caret.selection = Some(Selection {
                anchor: if meet { head } else { anchor },
                head,
            });
            self.caret.pending = None;
            self.caret.goal_x = None;
        }
        // Another page changed the block the dash was made in.
        if *origin != Some(cx.entity_id())
            && self
                .dash
                .is_some_and(|dash| change.removed.iter().any(|block| block.id == dash.block))
        {
            self.dash = None;
        }
        self.find_changed(*doc, cx);
        cx.notify();
    }
}
