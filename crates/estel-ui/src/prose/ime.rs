//! The page as the text input of the window: what the operating system's input
//! method reads and writes. Ranges are counted in UTF-16 units only at this
//! border; inside, text is bytes and places are blocks and bytes.
//!
//! While an input method composes, the unfinished text is in the block itself,
//! written through untracked rewrites, so every other page sees it and the
//! history sees nothing. When the composition ends, one step holds all of it.

use std::ops::Range;
use std::time::Instant;

use estel_core::edit::{self, Change, Cursor, Edit, Point, Selection as Core, sanitize};
use estel_core::{Block, BlockId, MarkFlags};
use estel_workspace::{DocId, DocSelection, Intent, Stamp};
use gpui_kit::{
    App, Bounds, Context, EntityInputHandler, Pixels, UTF16Selection, Window, point, px, size,
};

use super::nav::{Page, row_of};
use super::place::{Affinity, Place, Selection};
use super::view::ProseView;

/// The text of one scene as the input method sees it: its blocks joined by a
/// line feed. Converts between UTF-16 offsets of that text and blocks with
/// bytes, and never panics: an offset past the end is the end, one inside a
/// surrogate pair is the start of the pair.
#[derive(Debug, Clone)]
pub struct SceneText {
    blocks: Vec<String>,
}

fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

impl SceneText {
    /// A scene with no block reads as one empty block.
    pub fn new<'a>(blocks: impl IntoIterator<Item = &'a str>) -> Self {
        let mut blocks: Vec<String> = blocks.into_iter().map(str::to_owned).collect();
        if blocks.is_empty() {
            blocks.push(String::new());
        }
        Self { blocks }
    }

    pub fn len16(&self) -> usize {
        self.blocks.iter().map(|b| utf16_len(b) + 1).sum::<usize>() - 1
    }

    /// The offset of `byte` of block `block`.
    pub fn offset(&self, block: usize, byte: usize) -> usize {
        let block = block.min(self.blocks.len() - 1);
        let before: usize = self.blocks[..block].iter().map(|b| utf16_len(b) + 1).sum();
        let text = &self.blocks[block];
        let mut byte = byte.min(text.len());
        while !text.is_char_boundary(byte) {
            byte -= 1;
        }
        before + utf16_len(&text[..byte])
    }

    /// The block and byte of an offset.
    pub fn locate(&self, offset: usize) -> (usize, usize) {
        let mut start = 0;
        for (index, text) in self.blocks.iter().enumerate() {
            let end = start + utf16_len(text);
            if offset <= end {
                let mut left = offset - start;
                let mut byte = 0;
                for ch in text.chars() {
                    let width = ch.len_utf16();
                    if left < width {
                        break;
                    }
                    left -= width;
                    byte += ch.len_utf8();
                }
                return (index, byte);
            }
            start = end + 1;
        }
        let last = self.blocks.len() - 1;
        (last, self.blocks[last].len())
    }

    /// The text of a range of offsets, clamped to the text and to whole
    /// characters.
    pub fn slice(&self, range: Range<usize>) -> (String, Range<usize>) {
        let (from, to) = (
            self.locate(range.start),
            self.locate(range.end.max(range.start)),
        );
        let mut out = String::new();
        for (index, text) in self.blocks.iter().enumerate().take(to.0 + 1).skip(from.0) {
            let a = if index == from.0 { from.1 } else { 0 };
            let b = if index == to.0 { to.1 } else { text.len() };
            out.push_str(&text[a..b.max(a)]);
            if index < to.0 {
                out.push('\n');
            }
        }
        let adjusted = self.offset(from.0, from.1)..self.offset(to.0, to.1);
        (out, adjusted)
    }
}

/// The text an input method is composing, and what it took the place of.
#[derive(Debug, Clone)]
pub struct Composition {
    doc: DocId,
    /// Where in the scene the blocks that were replaced stood, and what they
    /// were.
    at: usize,
    original: Vec<Block>,
    /// How many blocks stand there while composing.
    len: usize,
    selection_before: DocSelection,
    /// The block that holds the unfinished text and the bytes it takes.
    block: BlockId,
    marked: Range<usize>,
    /// The format the composed text carries when one was toggled for it.
    flags: Option<MarkFlags>,
}

/// A result the input method may still send for text that was just finished:
/// it is dropped once if it is the same text, and not at all after anything
/// else happens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Absorb {
    doc: DocId,
    text: String,
}

/// How many frames the page refuses text input after it finished a
/// composition itself, so that the system ends the composition on its side.
const REFUSAL_FRAMES: u8 = 2;

impl ProseView {
    /// Whether an input method is composing text now. The later smart
    /// transforms of text read this and change nothing while it is true.
    pub fn composing(&self) -> bool {
        self.composition.is_some()
    }

    /// The bytes of a block's text that are being composed, as the frame
    /// underlines them: the scene's place on the page, the block's index and
    /// the range.
    pub(super) fn composing_range(
        &self,
        session: &estel_workspace::WorkspaceSession,
    ) -> Option<(usize, usize, Range<usize>)> {
        let c = self.composition.as_ref()?;
        let slot = self.page.slots().iter().position(|s| s.doc == c.doc)?;
        let blocks = &session.store().get(c.doc)?.doc.blocks;
        let block = blocks.iter().position(|b| b.id == c.block)?;
        Some((slot, block, c.marked.clone()))
    }

    /// Counts a frame towards the end of the refusal of text input.
    pub(super) fn count_frame(&mut self) {
        if self.committing {
            self.committing_frames += 1;
            if self.committing_frames >= REFUSAL_FRAMES {
                self.committing = false;
            }
        }
    }

    /// The scene text of the scene that holds the caret.
    fn scene_text(&self, doc: DocId, cx: &App) -> Option<SceneText> {
        let blocks = &self.session.read(cx).store().get(doc)?.doc.blocks;
        Some(SceneText::new(blocks.iter().map(Block::text)))
    }

    fn block_index(&self, doc: DocId, block: BlockId, cx: &App) -> Option<usize> {
        let blocks = &self.session.read(cx).store().get(doc)?.doc.blocks;
        if blocks.is_empty() {
            return (block == BlockId::VIRTUAL).then_some(0);
        }
        blocks.iter().position(|b| b.id == block)
    }

    fn place_at(&self, doc: DocId, index: usize, byte: usize, cx: &App) -> Option<Place> {
        let blocks = &self.session.read(cx).store().get(doc)?.doc.blocks;
        let block = blocks.get(index).map_or(BlockId::VIRTUAL, |block| block.id);
        Some(Place {
            doc,
            block,
            byte,
            affinity: Affinity::Downstream,
        })
    }

    /// Ends the composition as the page's own decision: a key, a click, a
    /// save, a close, the loss of the focus. What was composed stays as text,
    /// as one step of the history. The system is told to end its side too, and
    /// a result it may still send for the same text is dropped once.
    pub fn finish_composition(&mut self, cx: &mut Context<Self>) {
        let Some(text) = self.end_composition(cx) else {
            return;
        };
        self.committing = true;
        self.committing_frames = 0;
        self.absorb = Some(text);
        // The system ends its side of the composition when the page is drawn
        // and finds that it takes no text input; without a frame it would stay
        // open.
        cx.notify();
    }

    /// What a key action, a click, a paste does first: a result the system
    /// still owed for an earlier commit is not waited for any longer, a
    /// composition that is open ends, and the em dash the last keystroke made
    /// is no longer the one just before the caret. A typed character reads
    /// that fact before it calls this.
    pub(super) fn begin_action(&mut self, cx: &mut Context<Self>) {
        self.dash = None;
        self.settle_composition(cx);
    }

    /// What a save does first: what [`Self::begin_action`] does but for the
    /// em dash, which a save leaves as it is.
    pub fn settle_composition(&mut self, cx: &mut Context<Self>) {
        self.absorb = None;
        self.finish_composition(cx);
    }

    /// Records the composition as one step and forgets it. Returns the
    /// composed text and its scene.
    fn end_composition(&mut self, cx: &mut Context<Self>) -> Option<Absorb> {
        let composition = self.composition.take()?;
        self.caret.pending = None;
        let Composition {
            doc,
            at,
            original,
            len,
            selection_before,
            block,
            marked,
            ..
        } = composition;
        let now = Instant::now();
        let session = self.session.clone();
        let text = session.update(cx, |session, _| {
            let blocks = &session.store().get(doc)?.doc.blocks;
            let inserted = blocks.get(at..at + len)?.to_vec();
            let composed = blocks
                .iter()
                .find(|b| b.id == block)
                .and_then(|b| b.text().get(marked.clone()))
                .unwrap_or("")
                .to_owned();
            let head = Cursor {
                block,
                byte: marked.end,
            };
            let after = DocSelection {
                doc,
                anchor: head,
                head,
            };
            session.record_applied(
                doc,
                Change {
                    at,
                    removed: original,
                    inserted,
                },
                Intent::Typing,
                selection_before,
                after,
                now,
            );
            Some(composed)
        })?;
        Some(Absorb { doc, text })
    }

    /// Puts the caret inside the composed text, or after it.
    fn caret_in(&mut self, doc: DocId, block: BlockId, byte: usize, cx: &mut Context<Self>) {
        let place = Place {
            doc,
            block,
            byte,
            affinity: Affinity::Downstream,
        };
        self.caret.selection = Some(Selection::caret(place));
        self.caret.goal_x = None;
        self.show_head(cx);
        self.touch_caret(cx);
        cx.notify();
    }

    /// The first state of a composition: the text takes the place of the
    /// selection, or of `range`, and is marked.
    fn begin_composition(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        cx: &mut Context<Self>,
    ) {
        if let Some(range) = range {
            self.select_range16(range, cx);
        }
        let Some(selection) = self.caret.selection else {
            return;
        };
        if selection.anchor.doc != selection.head.doc {
            return;
        }
        let doc = selection.head.doc;
        self.session.update(cx, |session, _| session.close_group());
        let flags = self.pending_flags_for_composition();
        let stamp = Stamp {
            origin: Some(cx.entity_id()),
            now: Instant::now(),
        };
        let begun = self.session.update(cx, |session, cx| {
            let blocks = &session.store().get(doc)?.doc.blocks;
            let point_of = |place: &Place| -> Option<Point> {
                if blocks.is_empty() {
                    return (place.block == BlockId::VIRTUAL)
                        .then_some(Point { index: 0, byte: 0 });
                }
                let index = blocks.iter().position(|b| b.id == place.block)?;
                Some(Point {
                    index,
                    byte: place.byte.min(blocks[index].text().len()),
                })
            };
            let anchor = point_of(&selection.anchor)?;
            let head = point_of(&selection.head)?;
            let core = Core { anchor, head };
            let cursor = |p: Point| Cursor {
                block: blocks.get(p.index).map_or(BlockId::VIRTUAL, |b| b.id),
                byte: p.byte,
            };
            let before = DocSelection {
                doc,
                anchor: cursor(anchor),
                head: cursor(head),
            };
            let edit: Edit = edit::splice(blocks, core, text, flags)?;
            let (at, original, len) = (
                edit.change.at,
                edit.change.removed.clone(),
                edit.change.inserted.len(),
            );
            let start = core.start().byte;
            let starts = [before.anchor, before.head];
            let after = session
                .apply_untracked(doc, &edit, stamp.origin, &starts, cx)
                .ok()?;
            // The text is where the caret stands after it, unless a joining
            // mark after it moved the caret on.
            let end = after.head.byte;
            let block = &session.store().get(doc)?.doc.blocks;
            let held = block.iter().find(|b| b.id == after.head.block)?.text();
            let marked = if end >= text.len() && held.get(end - text.len()..end) == Some(text) {
                end - text.len()..end
            } else {
                start..start + text.len()
            };
            Some(Composition {
                doc,
                at,
                original,
                len,
                selection_before: before,
                block: after.head.block,
                marked,
                flags,
            })
        });
        if let Some(composition) = begun {
            let (doc, block, end) = (composition.doc, composition.block, composition.marked.end);
            self.composition = Some(composition);
            self.caret_in(doc, block, end, cx);
        }
    }

    /// The pending format, if the caret is where it was toggled; it is used by
    /// the commit, not by the first state alone.
    fn pending_flags_for_composition(&self) -> Option<MarkFlags> {
        let selection = self.caret.selection?;
        self.caret
            .pending
            .filter(|p| p.place == selection.head && selection.is_empty())
            .map(|p| p.flags)
    }

    /// Replaces the composed text with `text`, keeping it marked.
    fn rewrite_composition(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(composition) = self.composition.clone() else {
            return;
        };
        let Composition {
            doc,
            block,
            marked,
            flags,
            ..
        } = composition;
        let stamp = Stamp {
            origin: Some(cx.entity_id()),
            now: Instant::now(),
        };
        let done = self.session.update(cx, |session, cx| {
            let blocks = &session.store().get(doc)?.doc.blocks;
            let index = blocks.iter().position(|b| b.id == block)?;
            let len = blocks[index].text().len();
            if marked.end > len || !blocks[index].text().is_char_boundary(marked.start) {
                return None;
            }
            let core = Core {
                anchor: Point {
                    index,
                    byte: marked.start,
                },
                head: Point {
                    index,
                    byte: marked.end,
                },
            };
            let edit = edit::splice(blocks, core, text, flags)?;
            let start = Cursor {
                block,
                byte: marked.start,
            };
            session
                .apply_untracked(doc, &edit, stamp.origin, &[start], cx)
                .ok()?;
            Some(marked.start..marked.start + text.len())
        });
        match done {
            Some(range) => {
                if let Some(c) = self.composition.as_mut() {
                    c.marked = range.clone();
                }
                self.caret_in(doc, block, range.end, cx);
            }
            None => {
                // The block is gone or changed under the composition: what is
                // there stays as text and the composition is over.
                self.composition = None;
            }
        }
    }

    /// Gives the original text back and ends the composition without a step
    /// of the history.
    fn cancel_composition(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.composition.take() else {
            return;
        };
        let stamp = Stamp {
            origin: Some(cx.entity_id()),
            now: Instant::now(),
        };
        let restored = self.session.update(cx, |session, cx| {
            let blocks = &session.store().get(c.doc)?.doc.blocks;
            let current = blocks.get(c.at..c.at + c.len)?.to_vec();
            let edit = Edit {
                change: Change {
                    at: c.at,
                    removed: current,
                    inserted: c.original.clone(),
                },
                anchor: c.selection_before.anchor,
                head: c.selection_before.head,
            };
            let starts = [c.selection_before.anchor, c.selection_before.head];
            session
                .apply_untracked(c.doc, &edit, stamp.origin, &starts, cx)
                .ok()
        });
        if let Some(at) = restored {
            self.caret.selection = Some(Selection {
                anchor: Place {
                    doc: at.doc,
                    block: at.anchor.block,
                    byte: at.anchor.byte,
                    affinity: Affinity::Downstream,
                },
                head: Place {
                    doc: at.doc,
                    block: at.head.block,
                    byte: at.head.byte,
                    affinity: Affinity::Downstream,
                },
            });
            self.show_head(cx);
            cx.notify();
        }
    }

    /// Makes the selection the range of offsets, in the scene of the caret.
    fn select_range16(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        let Some(selection) = self.caret.selection else {
            return;
        };
        let doc = selection.head.doc;
        let Some(text) = self.scene_text(doc, cx) else {
            return;
        };
        let (from, to) = (text.locate(range.start), text.locate(range.end));
        if let (Some(anchor), Some(head)) = (
            self.place_at(doc, from.0, from.1, cx),
            self.place_at(doc, to.0, to.1, cx),
        ) {
            self.caret.selection = Some(Selection { anchor, head });
        }
    }
}

impl EntityInputHandler for ProseView {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        self.absorb = None;
        self.committing = false;
        let doc = self.caret.selection?.head.doc;
        let (text, adjusted) = self.scene_text(doc, cx)?.slice(range);
        *adjusted_range = Some(adjusted);
        Some(text)
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        self.absorb = None;
        self.committing = false;
        let selection = self.caret.selection?;
        if selection.anchor.doc != selection.head.doc {
            return None;
        }
        let doc = selection.head.doc;
        let text = self.scene_text(doc, cx)?;
        let at = |place: &Place| -> Option<usize> {
            let index = self.block_index(doc, place.block, cx)?;
            Some(text.offset(index, place.byte))
        };
        let (anchor, head) = (at(&selection.anchor)?, at(&selection.head)?);
        Some(UTF16Selection {
            range: anchor.min(head)..anchor.max(head),
            reversed: anchor > head,
        })
    }

    fn marked_text_range(&self, _: &mut Window, cx: &mut Context<Self>) -> Option<Range<usize>> {
        let c = self.composition.as_ref()?;
        let text = self.scene_text(c.doc, cx)?;
        let index = self.block_index(c.doc, c.block, cx)?;
        Some(text.offset(index, c.marked.start)..text.offset(index, c.marked.end))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.absorb = None;
        self.committing = false;
        // The system ended it and knows: nothing is sent afterwards.
        self.end_composition(cx);
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let late = self.absorb.take();
        self.committing = false;
        if range.is_none()
            && self.composition.is_none()
            && late.is_some_and(|late| late.text == text)
        {
            // The result of a composition the page already finished.
            return;
        }
        if self.composition.is_some() {
            let text = sanitize(text).into_owned();
            if text.is_empty() {
                self.cancel_composition(cx);
            } else {
                self.rewrite_composition(&text, cx);
                self.end_composition(cx);
            }
            return;
        }
        let mut chars = text.chars();
        if let (None, Some(c), None) = (&range, chars.next(), chars.next())
            && self.type_character(c, cx)
        {
            return;
        }
        if let Some(range) = range {
            self.select_range16(range, cx);
        }
        self.type_text(text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.absorb = None;
        self.committing = false;
        self.dash = None;
        let text = sanitize(new_text).into_owned();
        if text.is_empty() {
            self.cancel_composition(cx);
            return;
        }
        if self.composition.is_none() {
            self.begin_composition(range, &text, cx);
        } else {
            self.rewrite_composition(&text, cx);
        }
        // The caret goes where the input method says, inside the text.
        if let (Some(c), Some(inside)) = (self.composition.clone(), new_selected_range) {
            let mut byte = 0;
            let mut units = 0;
            for ch in text.chars() {
                if units >= inside.end {
                    break;
                }
                units += ch.len_utf16();
                byte += ch.len_utf8();
            }
            self.caret_in(c.doc, c.block, c.marked.start + byte, cx);
        }
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        self.absorb = None;
        let doc = self.caret.selection?.head.doc;
        let text = self.scene_text(doc, cx)?;
        let (index, byte) = text.locate(range_utf16.start);
        let place = self.place_at(doc, index, byte, cx)?;
        let column_left = self.column_left;
        let (x, y, width, height) = self
            .with_page(cx, |live, page| {
                let pos = live.pos_of(&place)?;
                let rows = live.rows(pos.scene, pos.block);
                let row = row_of(&rows, pos.byte, pos.upstream);
                let scene_top = (page.offset(pos.scene) - page.scroll_top()) as f32;
                let (x, top, width, height) =
                    live.caret_rect(pos.scene, pos.block, row, pos.byte, scene_top);
                Some((column_left + x, top, width, height))
            })
            .flatten()?;
        Some(Bounds::new(
            element_bounds.origin + point(px(x), px(y)),
            size(px(width), px(height)),
        ))
    }

    fn character_index_for_point(
        &mut self,
        at: gpui_kit::Point<Pixels>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<usize> {
        self.absorb = None;
        let hit = self.hit(f32::from(at.x), f32::from(at.y))?.pos;
        let doc = self.page.slots().get(hit.scene)?.doc;
        let text = self.scene_text(doc, cx)?;
        Some(text.offset(hit.block, hit.byte))
    }

    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        !self.committing
    }
}

#[cfg(test)]
mod tests {
    use super::SceneText;

    fn text(blocks: &[&str]) -> SceneText {
        SceneText::new(blocks.iter().copied())
    }

    #[test]
    fn offsets_count_utf16_units_and_one_for_each_block_break() {
        let scene = text(&["ab", "c\u{1F600}d", ""]);
        assert_eq!(scene.len16(), 2 + 1 + 4 + 1);
        assert_eq!(scene.offset(0, 2), 2);
        assert_eq!(scene.offset(1, 0), 3);
        assert_eq!(scene.offset(1, 1), 4);
        assert_eq!(scene.offset(1, 5), 6);
        assert_eq!(scene.offset(2, 0), 8);
    }

    #[test]
    fn locating_goes_back_to_the_block_and_byte() {
        let scene = text(&["ab", "c\u{1F600}d", ""]);
        assert_eq!(scene.locate(0), (0, 0));
        assert_eq!(scene.locate(2), (0, 2));
        assert_eq!(scene.locate(3), (1, 0));
        assert_eq!(scene.locate(4), (1, 1));
        assert_eq!(scene.locate(6), (1, 5));
        assert_eq!(scene.locate(8), (2, 0));
    }

    #[test]
    fn an_offset_inside_a_surrogate_pair_is_the_start_of_the_pair() {
        let scene = text(&["c\u{1F600}d"]);
        assert_eq!(scene.locate(2), (0, 1));
    }

    #[test]
    fn an_offset_past_the_end_is_the_end() {
        let scene = text(&["ab", "cd"]);
        assert_eq!(scene.locate(99), (1, 2));
        assert_eq!(scene.slice(0..99).0, "ab\ncd");
        let backwards = std::ops::Range { start: 5, end: 2 };
        assert_eq!(scene.slice(backwards).0, "");
    }

    #[test]
    fn combining_marks_and_right_to_left_text_count_every_unit() {
        let scene = text(&["e\u{301}", "\u{5e9}\u{5dc}\u{5d5}\u{5dd}"]);
        assert_eq!(scene.offset(0, 3), 2);
        assert_eq!(scene.offset(1, 4), 3 + 2);
        assert_eq!(scene.locate(5), (1, 4));
        assert_eq!(scene.slice(1..4).0, "\u{301}\n\u{5e9}");
    }

    #[test]
    fn a_scene_with_no_block_reads_as_one_empty_block() {
        let scene = text(&[]);
        assert_eq!(scene.len16(), 0);
        assert_eq!(scene.locate(3), (0, 0));
        assert_eq!(scene.offset(0, 0), 0);
    }

    #[test]
    fn a_slice_reports_the_range_it_really_gave() {
        let scene = text(&["c\u{1F600}d"]);
        let (text, range) = scene.slice(2..4);
        assert_eq!(text, "\u{1F600}d");
        assert_eq!(range, 1..4);
    }
}
