//! The keys that change how blocks follow each other: splitting, joining,
//! deleting at a block's edge, indenting and marking.

use super::text::replace_range;
use super::{Draft, Edit, Point, Selection, floor, is_empty_paragraph, is_list, is_raw, marks};
use crate::scene::{Block, BlockKind, MarkFlags};
use crate::text_breaks::{grapheme_after, grapheme_before, word_end_after, word_start_before};

/// `Backspace`: the selection, else the grapheme before the caret; at a
/// block's start what the block's kind says.
pub fn backspace(blocks: &[Block], selection: Selection) -> Option<Edit> {
    delete_back(blocks, selection, false)
}

/// `Ctrl+Backspace`: as [`backspace`], but back to the previous word start.
pub fn delete_word_back(blocks: &[Block], selection: Selection) -> Option<Edit> {
    delete_back(blocks, selection, true)
}

/// `Delete`: the selection, else the grapheme after the caret; at a block's
/// end what the block's kind says.
pub fn delete_forward(blocks: &[Block], selection: Selection) -> Option<Edit> {
    delete_ahead(blocks, selection, false)
}

/// `Ctrl+Delete`: as [`delete_forward`], but up to the next word end.
pub fn delete_word_forward(blocks: &[Block], selection: Selection) -> Option<Edit> {
    delete_ahead(blocks, selection, true)
}

fn delete_back(blocks: &[Block], selection: Selection, word: bool) -> Option<Edit> {
    if !selection.is_caret() {
        return super::text::splice(blocks, selection, "", None);
    }
    let at = selection.head;
    if blocks.is_empty() || at.index >= blocks.len() {
        return None;
    }
    let block = &blocks[at.index];
    let byte = floor(block.text(), at.byte);
    if byte > 0 && block.kind() != BlockKind::SceneDivider {
        let from = if word {
            word_start_before(block.text(), byte)
        } else {
            grapheme_before(block.text(), byte)
        };
        let range = Selection {
            anchor: Point {
                index: at.index,
                byte: from,
            },
            head: Point {
                index: at.index,
                byte,
            },
        };
        return super::text::splice(blocks, range, "", None);
    }
    // At a scene's first place nothing happens, whatever the block is.
    if at.index == 0 {
        return None;
    }
    let mut draft = Draft::window(blocks, at.index, at.index, true);
    let w = draft.at(at.index);
    let caret = match draft.new[w].kind() {
        BlockKind::SceneDivider => {
            draft.new.remove(w);
            end_of(&draft, w - 1)
        }
        BlockKind::Heading(_) | BlockKind::Blockquote => {
            draft.new[w].set_kind(BlockKind::Paragraph);
            (w, 0)
        }
        BlockKind::ListItem { depth, .. } => {
            if depth > 0 {
                out_one_level(&mut draft, w)?;
            } else {
                draft.new[w].set_kind(BlockKind::Paragraph);
            }
            (w, 0)
        }
        BlockKind::Paragraph => {
            let previous = draft.new[w - 1].clone();
            if is_raw(&previous) || previous.kind() == BlockKind::SceneDivider {
                if !draft.new[w].text().is_empty() {
                    return None;
                }
                draft.new.remove(w);
                end_of(&draft, w - 1)
            } else {
                let joined = join(&previous, &draft.new[w]);
                let at_join = previous.text().len();
                draft.new[w - 1].set_text_with_escapes(joined.0, joined.1, joined.2);
                draft.new.remove(w);
                (w - 1, at_join)
            }
        }
        BlockKind::RawPassthrough => return None,
    };
    draft.finish(caret, caret)
}

fn delete_ahead(blocks: &[Block], selection: Selection, word: bool) -> Option<Edit> {
    if !selection.is_caret() {
        return super::text::splice(blocks, selection, "", None);
    }
    let at = selection.head;
    if blocks.is_empty() || at.index >= blocks.len() {
        return None;
    }
    let block = &blocks[at.index];
    let byte = floor(block.text(), at.byte);
    if byte < block.text().len() && block.kind() != BlockKind::SceneDivider {
        let to = if word {
            word_end_after(block.text(), byte)
        } else {
            grapheme_after(block.text(), byte)
        };
        let range = Selection {
            anchor: Point {
                index: at.index,
                byte,
            },
            head: Point {
                index: at.index,
                byte: to,
            },
        };
        return super::text::splice(blocks, range, "", None);
    }
    // At a scene's last place nothing happens, whatever the block is.
    if at.index + 1 >= blocks.len() || is_raw(block) {
        return None;
    }
    let mut draft = Draft::window(blocks, at.index, at.index + 1, true);
    let w = draft.at(at.index);
    let next = draft.new[w + 1].clone();
    let caret = if draft.new[w].kind() == BlockKind::SceneDivider {
        draft.new.remove(w);
        (w, 0)
    } else if is_raw(&next) || next.kind() == BlockKind::SceneDivider {
        if !draft.new[w].text().is_empty() {
            return None;
        }
        draft.new.remove(w);
        (w, 0)
    } else if is_empty_paragraph(&draft.new[w]) {
        // Nothing to join: the paragraph goes and what follows it stays as it
        // is, whatever it is.
        draft.new.remove(w);
        (w, 0)
    } else {
        let at_join = draft.new[w].text().len();
        let joined = join(&draft.new[w], &next);
        draft.new[w].set_text_with_escapes(joined.0, joined.1, joined.2);
        draft.new.remove(w + 1);
        (w, at_join)
    };
    draft.finish(caret, caret)
}

/// The text, marks and escapes of `first` followed by those of `second`.
fn join(first: &Block, second: &Block) -> (String, Vec<crate::scene::Mark>, Vec<usize>) {
    let mut text = first.text().to_owned();
    let offset = text.len();
    text.push_str(second.text());
    let mut escaped = first.escaped().to_vec();
    escaped.extend(second.escapes_in(0..second.text().len(), offset));
    (
        text,
        marks::joined(first.marks(), second.marks(), offset),
        escaped,
    )
}

fn end_of(draft: &Draft, at: usize) -> (usize, usize) {
    let block = &draft.new[at];
    if block.kind() == BlockKind::SceneDivider {
        (at, 0)
    } else {
        (at, block.text().len())
    }
}

/// An item and the items under it, one level out. `None` when the item is not
/// in the draft as a list item.
fn out_one_level(draft: &mut Draft, at: usize) -> Option<()> {
    let end = family_end(&draft.new, at);
    for block in &mut draft.new[at..=end] {
        let BlockKind::ListItem {
            ordered,
            index,
            depth,
        } = block.kind()
        else {
            return None;
        };
        block.set_kind(BlockKind::ListItem {
            ordered,
            index,
            depth: depth.checked_sub(1)?,
        });
    }
    Some(())
}

/// The index of the last item that moves with the item at `at`: those that
/// follow it and are deeper.
fn family_end(blocks: &[Block], at: usize) -> usize {
    let BlockKind::ListItem { depth, .. } = blocks[at].kind() else {
        return at;
    };
    let mut end = at;
    while let Some(BlockKind::ListItem { depth: next, .. }) = blocks.get(end + 1).map(Block::kind) {
        if next <= depth {
            break;
        }
        end += 1;
    }
    end
}

/// `Enter`: deletes the selection, then splits or continues the block.
pub fn enter(blocks: &[Block], selection: Selection) -> Option<Edit> {
    let (start, end) = (selection.start(), selection.end());
    let mut draft = Draft::window(blocks, start.index, end.index, true);
    let (index, byte) = if selection.is_caret() {
        (draft.at(start.index), start.byte)
    } else {
        replace_range(&mut draft, start, end, "", None)?
    };
    if draft.new.is_empty() {
        return None;
    }
    let caret = enter_at(&mut draft, index, byte)?;
    draft.finish(caret, caret)
}

fn enter_at(draft: &mut Draft, w: usize, byte: usize) -> Option<(usize, usize)> {
    let block = draft.new[w].clone();
    let byte = floor(block.text(), byte);
    let empty = block.text().is_empty();
    if is_raw(&block) {
        let mut text = block.text().to_owned();
        text.insert(byte, '\n');
        let len = block.text().len();
        let marks = marks::replace(len, block.marks(), byte..byte, 1, MarkFlags::NONE);
        draft.new[w].set_text(text, marks);
        return Some((w, byte + 1));
    }
    let neighbour_empty = |at: Option<usize>, draft: &Draft| {
        at.and_then(|at| draft.new.get(at))
            .is_some_and(is_empty_paragraph)
    };
    match block.kind() {
        BlockKind::SceneDivider => {
            if neighbour_empty(Some(w + 1), draft) {
                return None;
            }
            let id = draft.fresh_id();
            draft.new.insert(
                w + 1,
                Block::created(id, BlockKind::Paragraph, String::new(), vec![]),
            );
            Some((w + 1, 0))
        }
        BlockKind::Paragraph if empty => None,
        BlockKind::Heading(_) | BlockKind::Blockquote | BlockKind::ListItem { .. } if empty => {
            draft.new[w].set_kind(BlockKind::Paragraph);
            Some((w, 0))
        }
        kind => {
            let continued = match kind {
                BlockKind::Heading(_) => BlockKind::Paragraph,
                other => other,
            };
            if byte == 0 {
                let above = continued_above(kind);
                let previous_empty = w.checked_sub(1).is_some_and(|at| {
                    draft.new.get(at).is_some_and(is_empty_paragraph) && !above.is_list_like()
                });
                if previous_empty {
                    return None;
                }
                let id = draft.fresh_id();
                draft
                    .new
                    .insert(w, Block::created(id, above, String::new(), vec![]));
                Some((w + 1, 0))
            } else if byte == block.text().len() {
                if continued == BlockKind::Paragraph && neighbour_empty(Some(w + 1), draft) {
                    return None;
                }
                let id = draft.fresh_id();
                draft.new.insert(
                    w + 1,
                    Block::created(id, next_kind(continued), String::new(), vec![]),
                );
                Some((w + 1, 0))
            } else {
                let mut left = block.text()[..byte].to_owned();
                if left.ends_with('\n') {
                    left.pop();
                }
                let right = block.text()[byte..].to_owned();
                let len = block.text().len();
                let left_marks = marks::slice(block.marks(), 0..left.len());
                let right_marks = marks::slice(block.marks(), byte..len);
                let left_escapes = block.escapes_in(0..left.len(), 0);
                let right_escapes = block.escapes_in(byte..len, 0);
                draft.new[w].set_text_with_escapes(left, left_marks, left_escapes);
                let id = draft.fresh_id();
                draft.new.insert(
                    w + 1,
                    Block::created(id, next_kind(continued), right, right_marks)
                        .with_escaped(right_escapes),
                );
                Some((w + 1, 0))
            }
        }
    }
}

trait ListLike {
    fn is_list_like(&self) -> bool;
}

impl ListLike for BlockKind {
    fn is_list_like(&self) -> bool {
        !matches!(self, BlockKind::Paragraph)
    }
}

/// What `Enter` at the start of a block puts above it: a block of the same
/// kind, a paragraph above a heading and a paragraph.
fn continued_above(kind: BlockKind) -> BlockKind {
    match kind {
        BlockKind::Heading(_) | BlockKind::Paragraph => BlockKind::Paragraph,
        other => other,
    }
}

/// The block that follows a block of `kind` after `Enter`: the same kind, a
/// list item numbered one on.
fn next_kind(kind: BlockKind) -> BlockKind {
    match kind {
        BlockKind::ListItem {
            ordered,
            index,
            depth,
        } => BlockKind::ListItem {
            ordered,
            index: index + 1,
            depth,
        },
        other => other,
    }
}

/// The parts of `range` that lie outside the markers of `block` that are not
/// escaped (an escaped marker is ordinary text).
pub(super) fn outside_markers(
    block: &Block,
    range: std::ops::Range<usize>,
) -> Vec<std::ops::Range<usize>> {
    let mut pieces = Vec::new();
    let mut from = range.start;
    for marker in block.markers().into_iter().filter(|m| !m.escaped) {
        let found = marker.found.range;
        if found.end <= from || found.start >= range.end {
            continue;
        }
        if from < found.start {
            pieces.push(from..found.start);
        }
        from = from.max(found.end);
    }
    if from < range.end {
        pieces.push(from..range.end);
    }
    pieces
}

/// `Shift+Enter`: a line break inside the block, not at its start, not next to
/// another break and not in a heading or on a scene break.
pub fn soft_break(blocks: &[Block], selection: Selection) -> Option<Edit> {
    let (start, end) = (selection.start(), selection.end());
    let mut draft = Draft::window(blocks, start.index, end.index, start.index != end.index);
    let (index, byte) = if selection.is_caret() {
        (draft.at(start.index), start.byte)
    } else {
        replace_range(&mut draft, start, end, "", None)?
    };
    let block = draft.new.get(index)?.clone();
    let byte = floor(block.text(), byte);
    match block.kind() {
        BlockKind::Heading(_) | BlockKind::SceneDivider => return None,
        BlockKind::RawPassthrough => {}
        _ => {
            let text = block.text();
            if byte == 0 || text[..byte].ends_with('\n') || text[byte..].starts_with('\n') {
                return None;
            }
        }
    }
    let inherit = marks::flags_before(block.marks(), byte);
    let len = block.text().len();
    let mut text = block.text().to_owned();
    text.insert(byte, '\n');
    let new_marks = marks::replace(len, block.marks(), byte..byte, 1, inherit);
    draft.new[index].set_text_at(text, new_marks, byte..byte, 1);
    let caret = (index, byte + 1);
    draft.finish(caret, caret)
}

/// `Tab`: the selected list items and the items under them one level in.
/// Nothing when a block of the selection is not a list item, the first item has
/// no item above to go under, or an item would pass depth 2.
pub fn indent(blocks: &[Block], selection: Selection) -> Option<Edit> {
    move_items(blocks, selection, true)
}

/// `Shift+Tab`: the selected list items and the items under them one level out.
pub fn outdent(blocks: &[Block], selection: Selection) -> Option<Edit> {
    move_items(blocks, selection, false)
}

fn move_items(blocks: &[Block], selection: Selection, deeper: bool) -> Option<Edit> {
    let (start, end) = (selection.start(), selection.end());
    if end.index >= blocks.len() || !blocks[start.index..=end.index].iter().all(is_list) {
        return None;
    }
    let mut draft = Draft::window(blocks, start.index, end.index, true);
    let (first, last) = (draft.at(start.index), draft.at(end.index));
    let last = family_end(&draft.new, last);
    let depth_of = |block: &Block| match block.kind() {
        BlockKind::ListItem { depth, .. } => depth,
        _ => 0,
    };
    if deeper {
        let above = first.checked_sub(1).and_then(|at| draft.new.get(at))?;
        if !is_list(above) || depth_of(&draft.new[first]) > depth_of(above) {
            return None;
        }
        if draft.new[first..=last].iter().any(|b| depth_of(b) >= 2) {
            return None;
        }
    } else if draft.new[first..=last].iter().any(|b| depth_of(b) == 0) {
        return None;
    }
    for block in &mut draft.new[first..=last] {
        if let BlockKind::ListItem {
            ordered,
            index,
            depth,
        } = block.kind()
        {
            let depth = if deeper { depth + 1 } else { depth - 1 };
            block.set_kind(BlockKind::ListItem {
                ordered,
                index,
                depth,
            });
        }
    }
    let at = |point: Point| (draft.at(point.index), point.byte);
    let (anchor, head) = (at(selection.anchor), at(selection.head));
    draft.finish(anchor, head)
}

/// `Ctrl+B`, `Ctrl+I`, `Ctrl+Shift+X`: if every character of the selection that
/// can be marked has `flag`, takes it away, else gives it to all of them. Raw
/// blocks and scene breaks are left out; a selection of nothing else changes
/// nothing.
pub fn toggle_mark(blocks: &[Block], selection: Selection, flag: MarkFlags) -> Option<Edit> {
    if selection.is_caret() {
        return None;
    }
    let (start, end) = (selection.start(), selection.end());
    if end.index >= blocks.len() {
        return None;
    }
    let mut draft = Draft::window(blocks, start.index, end.index, false);
    let mut ranges: Vec<(usize, std::ops::Range<usize>)> = Vec::new();
    for index in start.index..=end.index {
        let w = draft.at(index);
        let block = &draft.new[w];
        if is_raw(block) || block.kind() == BlockKind::SceneDivider {
            continue;
        }
        let len = block.text().len();
        let from = if index == start.index {
            floor(block.text(), start.byte)
        } else {
            0
        };
        let to = if index == end.index {
            floor(block.text(), end.byte)
        } else {
            len
        };
        // Marker bytes never take or lose a mark: only what lies outside
        // every marker is marked.
        for piece in outside_markers(block, from..to) {
            ranges.push((w, piece));
        }
    }
    if ranges.is_empty() {
        return None;
    }
    let every = ranges.iter().all(|(w, range)| {
        let block = &draft.new[*w];
        marks::flags_in(block.text().len(), block.marks(), range.clone())
            .iter()
            .all(|(_, flags)| flags.contains(flag))
    });
    for (w, range) in ranges {
        let block = &mut draft.new[w];
        let new_marks = marks::with_flag(block.text().len(), block.marks(), range, flag, !every);
        block.set_marks(new_marks);
    }
    let at = |point: Point| (draft.at(point.index), point.byte);
    let (anchor, head) = (at(selection.anchor), at(selection.head));
    draft.finish(anchor, head)
}
