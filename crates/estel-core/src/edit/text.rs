//! Putting text in and taking text out, and the rules every edit leaves behind.

use std::borrow::Cow;

use super::{Draft, Edit, Point, Selection, floor, is_empty_paragraph, is_raw, marks};
use crate::scene::{Block, BlockKind, MarkFlags};

/// The text a writer types or an input method composes, as the page takes it:
/// characters of the general category Cc (which hold the line ends and the
/// tab) go, nothing else does. Format characters, such as the zero-width
/// joiner, are text.
pub fn sanitize(text: &str) -> Cow<'_, str> {
    if text.chars().any(char::is_control) {
        Cow::Owned(text.chars().filter(|ch| !ch.is_control()).collect())
    } else {
        Cow::Borrowed(text)
    }
}

/// Replaces the selection with `text` (typing, a composed text, a cut when
/// `text` is empty). New text carries `flags`, or, when they are `None`, the
/// marks of the character before the selection.
pub fn splice(
    blocks: &[Block],
    selection: Selection,
    text: &str,
    flags: Option<MarkFlags>,
) -> Option<Edit> {
    let text = sanitize(text);
    if text.is_empty() && selection.is_caret() {
        return None;
    }
    let (start, end) = (selection.start(), selection.end());
    let mut draft = Draft::window(blocks, start.index, end.index, start.index != end.index);
    let caret = replace_range(&mut draft, start, end, &text, flags)?;
    draft.finish(caret, caret)
}

/// The work of [`splice`] on a draft; returns the caret, as an index of the
/// draft and a byte.
pub(super) fn replace_range(
    draft: &mut Draft,
    start: Point,
    end: Point,
    text: &str,
    flags: Option<MarkFlags>,
) -> Option<(usize, usize)> {
    let mut first = draft.at(start.index);
    let mut last = draft.at(end.index);
    let (mut start_byte, mut end_byte) = (start.byte, end.byte);
    if first >= draft.new.len() {
        return None;
    }
    let last_clamped = last.min(draft.new.len() - 1);
    if last_clamped != last {
        last = last_clamped;
        end_byte = draft.new[last].text().len();
    }
    // A selection that starts on a scene break covers it; one that ends on a
    // scene break stops before it.
    if first < last && draft.new[first].kind() == BlockKind::SceneDivider {
        draft.new.remove(first);
        last -= 1;
        start_byte = 0;
    }
    if first < last && draft.new[last].kind() == BlockKind::SceneDivider {
        last -= 1;
        end_byte = draft.new[last].text().len();
    }
    if first > last {
        first = last;
    }
    if first == last {
        return replace_in_block(draft, first, start_byte, end_byte, text, flags);
    }

    let (head, tail) = (draft.new[first].clone(), draft.new[last].clone());
    let start_byte = floor(head.text(), start_byte);
    let end_byte = floor(tail.text(), end_byte);
    let inherit = flags.unwrap_or_else(|| marks::flags_before(head.marks(), start_byte));
    let flags = if text.is_empty() {
        MarkFlags::NONE
    } else {
        inherit
    };
    let head_marks = marks::replace(
        head.text().len(),
        head.marks(),
        start_byte..head.text().len(),
        text.len(),
        flags,
    );
    let mut head_text = head.text()[..start_byte].to_owned();
    head_text.push_str(text);
    let tail_text = &tail.text()[end_byte..];
    let tail_marks = marks::slice(tail.marks(), end_byte..tail.text().len());
    let joinable = |block: &Block| !is_raw(block) && block.kind() != BlockKind::SceneDivider;
    if joinable(&head) && joinable(&tail) {
        let offset = head_text.len();
        head_text.push_str(tail_text);
        let joined = marks::joined(&head_marks, &tail_marks, offset);
        let mut escaped = head.escapes_in(0..start_byte, 0);
        escaped.extend(tail.escapes_in(end_byte..tail.text().len(), offset));
        draft.new[first].set_text_with_escapes(head_text, joined, escaped);
        draft.new.drain(first + 1..=last);
    } else {
        if head.kind() == BlockKind::SceneDivider {
            // Cannot happen: a scene break at the start was removed above.
            return None;
        }
        let head_escapes = head.escapes_in(0..start_byte, 0);
        let tail_escapes = tail.escapes_in(end_byte..tail.text().len(), 0);
        draft.new[first].set_text_with_escapes(head_text, head_marks, head_escapes);
        draft.new[last].set_text_with_escapes(tail_text, tail_marks, tail_escapes);
        draft.new.drain(first + 1..last);
    }
    let caret = (first, start_byte + text.len());
    let kind_of = |block: &mut Block| {
        if is_raw(block) && block.text().is_empty() {
            block.set_kind(BlockKind::Paragraph);
        }
    };
    draft.new.iter_mut().for_each(kind_of);
    Some(caret)
}

fn replace_in_block(
    draft: &mut Draft,
    at: usize,
    start_byte: usize,
    end_byte: usize,
    text: &str,
    flags: Option<MarkFlags>,
) -> Option<(usize, usize)> {
    let block = &draft.new[at];
    if block.kind() == BlockKind::SceneDivider {
        if text.is_empty() {
            return None;
        }
        // Text typed on a scene break starts a paragraph after it.
        let id = draft.fresh_id();
        let marks = flagged(text.len(), flags.unwrap_or(MarkFlags::NONE));
        draft.new.insert(
            at + 1,
            Block::created(id, BlockKind::Paragraph, text.to_owned(), marks),
        );
        return Some((at + 1, text.len()));
    }
    let len = block.text().len();
    let start_byte = floor(block.text(), start_byte.min(len));
    let end_byte = floor(block.text(), end_byte.min(len)).max(start_byte);
    if text.is_empty() && start_byte == end_byte {
        return None;
    }
    let flags = if text.is_empty() {
        MarkFlags::NONE
    } else {
        flags.unwrap_or_else(|| marks::flags_before(block.marks(), start_byte))
    };
    let new_marks = marks::replace(len, block.marks(), start_byte..end_byte, text.len(), flags);
    let mut new_text = String::with_capacity(len + text.len());
    new_text.push_str(&block.text()[..start_byte]);
    new_text.push_str(text);
    new_text.push_str(&block.text()[end_byte..]);
    let block = &mut draft.new[at];
    block.set_text_at(new_text, new_marks, start_byte..end_byte, text.len());
    if is_raw(block) && block.text().is_empty() {
        block.set_kind(BlockKind::Paragraph);
    }
    Some((at, start_byte + text.len()))
}

/// Marks that give the first `len` bytes `flags`.
fn flagged(len: usize, flags: MarkFlags) -> Vec<crate::scene::Mark> {
    if flags.is_empty() || len == 0 {
        Vec::new()
    } else {
        vec![crate::scene::Mark {
            range: 0..len,
            flags,
        }]
    }
}

/// The rules every block keeps after an edit: no line break at the start of a
/// block, none twice in a row, none at all in a heading, at most one at the end;
/// list items that follow each other as Markdown reads them; an emptied raw
/// block is an empty paragraph; no two empty paragraphs next to each other.
/// `carets` are places of the draft and follow the blocks they are in.
pub(super) fn normalize(
    blocks: &mut Vec<Block>,
    carets: &mut [&mut (usize, usize)],
    above: ListState,
) {
    for (index, block) in blocks.iter_mut().enumerate() {
        if is_raw(block) {
            if block.text().is_empty() {
                block.set_kind(BlockKind::Paragraph);
            }
            continue;
        }
        if block.kind() == BlockKind::SceneDivider {
            continue;
        }
        clean_breaks(block, index, carets);
    }
    list_runs(blocks, above);
    let mut index = 1;
    while index < blocks.len() {
        if is_empty_paragraph(&blocks[index]) && is_empty_paragraph(&blocks[index - 1]) {
            blocks.remove(index);
            for caret in carets.iter_mut() {
                if caret.0 == index {
                    **caret = (index - 1, 0);
                } else if caret.0 > index {
                    caret.0 -= 1;
                }
            }
        } else {
            index += 1;
        }
    }
}

fn clean_breaks(block: &mut Block, index: usize, carets: &mut [&mut (usize, usize)]) {
    let text = block.text();
    if !text.contains('\n') {
        return;
    }
    let heading = matches!(block.kind(), BlockKind::Heading(_));
    // Single bytes to take out, and (in a heading) to turn into a space.
    let mut remove: Vec<usize> = Vec::new();
    let mut turn: Vec<usize> = Vec::new();
    let mut previous_break = true; // a break at the very start counts as doubled
    for (at, ch) in text.char_indices() {
        if ch == '\n' {
            if heading {
                turn.push(at);
            } else if previous_break {
                remove.push(at);
            }
            previous_break = true;
        } else {
            previous_break = false;
        }
    }
    if remove.is_empty() && turn.is_empty() {
        return;
    }
    let mut new_text = text.to_owned();
    let mut new_marks = block.marks().to_vec();
    let mut taken: Vec<std::ops::Range<usize>> = remove.iter().map(|&at| at..at + 1).collect();
    taken.sort_by_key(|range| range.start);
    for &at in turn.iter() {
        new_text.replace_range(at..at + 1, " ");
    }
    for &at in remove.iter().rev() {
        let len = new_text.len();
        new_text.remove(at);
        new_marks = marks::replace(len, &new_marks, at..at + 1, 0, MarkFlags::NONE);
    }
    for caret in carets.iter_mut() {
        if caret.0 == index {
            caret.1 -= remove.iter().filter(|&&at| at < caret.1).count();
        }
    }
    block.set_text_removing(new_text, new_marks, &taken);
}

/// Runs of list items as Markdown reads them: the first of a run is at depth
/// 0, no item is more than one deeper than the item before it, items at one
/// depth inside a list are all ordered or all not (an item at depth 0 of the
/// other kind starts a list of its own), and an item is numbered one more than
/// the item before it at its depth (the first of a list keeps its number, a
/// bullet starts at 0).
fn list_runs(blocks: &mut [Block], above: ListState) {
    let ListState {
        mut previous_depth,
        mut ordered_at,
        mut number_at,
    } = above;
    for block in blocks.iter_mut() {
        let BlockKind::ListItem {
            ordered,
            index,
            depth,
        } = block.kind()
        else {
            previous_depth = None;
            ordered_at.clear();
            number_at.clear();
            continue;
        };
        let depth = depth
            .min(previous_depth.map_or(0, |above| above + 1))
            .min(2);
        let level = usize::from(depth);
        if level == 0
            && ordered_at
                .first()
                .copied()
                .flatten()
                .is_some_and(|kind| kind != ordered)
        {
            // A list of the other kind is a list of its own: it starts again
            // and nothing about it changes.
            ordered_at.clear();
            number_at.clear();
        }
        ordered_at.truncate(level + 1);
        number_at.truncate(level + 1);
        ordered_at.resize(level + 1, None);
        number_at.resize(level + 1, None);
        let ordered = ordered_at[level].unwrap_or(ordered);
        let index = match number_at[level] {
            Some(last) => last + 1,
            None if ordered => index,
            None => 0,
        };
        ordered_at[level] = Some(ordered);
        number_at[level] = Some(index);
        previous_depth = Some(depth);
        block.set_kind(BlockKind::ListItem {
            ordered,
            index,
            depth,
        });
    }
}

/// Where a run of list items stands at the start of a window: how deep the
/// item above is, and for each level the kind and number of the last item
/// there. A window that starts inside a run is read as the run goes on, not as
/// a list of its own.
#[derive(Default)]
pub(super) struct ListState {
    previous_depth: Option<u8>,
    ordered_at: Vec<Option<bool>>,
    number_at: Vec<Option<u64>>,
}

impl ListState {
    /// The state before `all[at]`, read from the list items above it.
    pub(super) fn before(all: &[Block], at: usize) -> Self {
        let mut state = Self::default();
        let Some(BlockKind::ListItem { depth, .. }) = at.checked_sub(1).map(|i| all[i].kind())
        else {
            return state;
        };
        let level = usize::from(depth);
        state.previous_depth = Some(depth);
        state.ordered_at = vec![None; level + 1];
        state.number_at = vec![None; level + 1];
        // Going up from the item above: the nearest item at each level
        // above is the one the run is at there.
        let mut wanted = Some(level);
        for block in all[..at].iter().rev() {
            let BlockKind::ListItem {
                ordered,
                index,
                depth,
            } = block.kind()
            else {
                break;
            };
            let Some(now) = wanted else { break };
            let depth = usize::from(depth);
            if depth == now {
                state.ordered_at[now] = Some(ordered);
                state.number_at[now] = Some(index);
                wanted = now.checked_sub(1);
            } else if depth < now {
                break;
            }
        }
        state
    }
}
