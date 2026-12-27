//! Putting pasted blocks in a scene, and turning pasted break lines into scene
//! breaks.

use super::text::replace_range;
use super::{Draft, Edit, OpenQuotes, Point, Selection, floor, marks};
use crate::paste::Tidy;
use crate::scene::{Block, BlockId, BlockKind, Mark};

/// The character right before `at`, when its block is a text block.
pub fn char_before(blocks: &[Block], at: Point) -> Option<char> {
    let block = blocks.get(at.index)?;
    if matches!(
        block.kind(),
        BlockKind::RawPassthrough | BlockKind::SceneDivider
    ) {
        return None;
    }
    let byte = floor(block.text(), at.byte.min(block.text().len()));
    block.text()[..byte].chars().next_back()
}

/// What tidying a paste at `at` starts from: the character before it and the
/// quotes its paragraph has open there.
pub fn tidy_at(blocks: &[Block], at: Point) -> Tidy {
    let open = blocks
        .get(at.index)
        .filter(|block| is_text(block.kind()))
        .map(|block| {
            let text = block.text();
            OpenQuotes::after(&text[..floor(text, at.byte.min(text.len()))])
        })
        .unwrap_or_default();
    Tidy::On {
        before: char_before(blocks, at),
        open,
    }
}

fn is_text(kind: BlockKind) -> bool {
    matches!(
        kind,
        BlockKind::Paragraph
            | BlockKind::Heading(_)
            | BlockKind::Blockquote
            | BlockKind::ListItem { .. }
    )
}

/// A block about to be put in: what it is, what it says, its marks, and the id
/// it keeps when it is the block that was pasted into.
struct Item {
    kind: BlockKind,
    text: String,
    marks: Vec<Mark>,
    escaped: Vec<usize>,
    id: Option<BlockId>,
}

impl Item {
    fn of(block: &Block) -> Self {
        Self {
            kind: block.kind(),
            text: block.text().to_owned(),
            marks: block.marks().to_vec(),
            escaped: block.escaped().to_vec(),
            id: None,
        }
    }
}

/// Replaces the selection with the pasted blocks, as one edit.
///
/// The block pasted into is split at the caret. The first pasted text block
/// joins the text before the caret and the last joins the text after it, and
/// both take the kind of the block pasted into; a side with no text is not a
/// join, and the pasted block stands with its own kind. One pasted paragraph is
/// text of the block it lands in. Raw blocks and scene breaks are never joined:
/// the block is split around them. Pasting into a raw block puts `verbatim` in
/// as it is; on a scene break the blocks go after it. `None` when nothing
/// changes.
pub fn paste(
    blocks: &[Block],
    selection: Selection,
    pasted: &[Block],
    verbatim: &str,
) -> Option<Edit> {
    let (start, end) = (selection.start(), selection.end());
    let mut draft = Draft::window(blocks, start.index, end.index, true);
    let caret = if selection.is_caret() {
        let at = draft.at(start.index).min(draft.new.len() - 1);
        let text = draft.new[at].text();
        (at, floor(text, start.byte.min(text.len())))
    } else {
        replace_range(&mut draft, start, end, "", None)?
    };
    let (w, byte) = (caret.0.min(draft.new.len() - 1), caret.1);
    let destination = draft.new[w].clone();
    let landed = match destination.kind() {
        BlockKind::RawPassthrough => {
            if verbatim.is_empty() {
                return None;
            }
            let mut text = destination.text().to_owned();
            let byte = floor(&text, byte);
            text.insert_str(byte, verbatim);
            draft.new[w].set_text(text, Vec::new());
            (w, byte + verbatim.len())
        }
        BlockKind::SceneDivider => {
            if pasted.is_empty() {
                return None;
            }
            let items: Vec<Item> = pasted.iter().map(Item::of).collect();
            place(&mut draft, w + 1, 0, items, None)
        }
        _ => {
            if pasted.is_empty() {
                return None;
            }
            let (items, caret) = split(&destination, byte, pasted);
            place(&mut draft, w, 1, items, Some(caret))
        }
    };
    draft.finish(landed, landed)
}

/// The blocks that come out when `pasted` goes into `destination` at `byte`,
/// and where the caret is: the index of a block among them and a byte.
fn split(destination: &Block, byte: usize, pasted: &[Block]) -> (Vec<Item>, (usize, usize)) {
    let text = destination.text();
    let byte = floor(text, byte.min(text.len()));
    let (head, tail) = (&text[..byte], &text[byte..]);
    let head_marks = marks::slice(destination.marks(), 0..byte);
    let tail_marks = marks::slice(destination.marks(), byte..text.len());
    let kind = destination.kind();
    let own = |text: &str, marks: Vec<Mark>, escaped: Vec<usize>, id: Option<BlockId>| Item {
        kind,
        text: text.to_owned(),
        marks,
        escaped,
        id,
    };
    let head_escapes = destination.escapes_in(0..byte, 0);
    let tail_escapes = destination.escapes_in(byte..text.len(), 0);
    let (n, first, last) = (pasted.len(), &pasted[0], &pasted[pasted.len() - 1]);

    // One pasted paragraph, or one text block with text on the destination's
    // head side, is text of the destination.
    if n == 1 && is_text(first.kind()) && (first.kind() == BlockKind::Paragraph || !head.is_empty())
    {
        let joined = marks::joined(&head_marks, first.marks(), head.len());
        let at = head.len() + first.text().len();
        let all = marks::joined(&joined, &tail_marks, at);
        let mut escaped = head_escapes;
        escaped.extend(first.escapes_in(0..first.text().len(), head.len()));
        escaped.extend(tail_escapes.iter().map(|offset| offset + at));
        let item = own(
            &format!("{head}{}{tail}", first.text()),
            all,
            escaped,
            Some(destination.id),
        );
        return (vec![item], (0, at));
    }

    let mut items: Vec<Item> = Vec::new();
    let mut rest = pasted;
    let head_has = !head.is_empty();
    let tail_has = !tail.is_empty();
    if head_has && is_text(first.kind()) {
        let marks = marks::joined(&head_marks, first.marks(), head.len());
        let mut escaped = head_escapes;
        escaped.extend(first.escapes_in(0..first.text().len(), head.len()));
        items.push(own(
            &format!("{head}{}", first.text()),
            marks,
            escaped,
            Some(destination.id),
        ));
        rest = &pasted[1..];
    } else if head_has {
        items.push(own(head, head_marks, head_escapes, Some(destination.id)));
    }
    let mut tail_item: Option<Item> = None;
    let mut joined_tail = false;
    if tail_has && n > 1 && rest.last().is_some_and(|b| is_text(b.kind())) {
        let marks = marks::joined(last.marks(), &tail_marks, last.text().len());
        let mut escaped = last.escapes_in(0..last.text().len(), 0);
        escaped.extend(tail_escapes.iter().map(|offset| offset + last.text().len()));
        tail_item = Some(own(&format!("{}{tail}", last.text()), marks, escaped, None));
        rest = &rest[..rest.len() - 1];
        joined_tail = true;
    } else if tail_has {
        tail_item = Some(own(tail, tail_marks, tail_escapes, None));
    }
    items.extend(rest.iter().map(Item::of));
    let tail_at = items.len();
    let has_tail = tail_item.is_some();
    items.extend(tail_item);
    // The caret is at the end of the last pasted text; after a block that is
    // not text, it is at the start of the block that follows it.
    let caret = if joined_tail {
        (tail_at, last.text().len())
    } else {
        let before = tail_at - 1;
        match (items[before].kind, has_tail) {
            (BlockKind::RawPassthrough | BlockKind::SceneDivider, true) => (tail_at, 0),
            (BlockKind::SceneDivider, false) => (before, 0),
            (_, _) => (before, items[before].text.len()),
        }
    };
    (items, caret)
}

/// Puts `items` in the draft in the place of `replaced` blocks from `at`, as
/// blocks with new ids (the one a block keeps, when it has one, is its own).
/// Returns the caret, as an index of the draft and a byte.
fn place(
    draft: &mut Draft,
    at: usize,
    replaced: usize,
    items: Vec<Item>,
    caret: Option<(usize, usize)>,
) -> (usize, usize) {
    let caret = caret.unwrap_or_else(|| {
        let last = items.len() - 1;
        let end = match items[last].kind {
            BlockKind::SceneDivider => 0,
            _ => items[last].text.len(),
        };
        (last, end)
    });
    draft.new.drain(at..(at + replaced).min(draft.new.len()));
    for (offset, item) in items.into_iter().enumerate() {
        let id = item.id.unwrap_or_else(|| draft.fresh_id());
        let block = Block::created(id, item.kind, item.text, item.marks).with_escaped(item.escaped);
        draft.new.insert(at + offset, block);
    }
    (at + caret.0, caret.1)
}

/// One edit that turns the paragraphs at `at` (indexes of the scene) into scene
/// breaks, and nothing else. `None` when none of them is a paragraph.
pub fn make_scene_breaks(blocks: &[Block], at: &[usize]) -> Option<Edit> {
    let first = *at.iter().min()?;
    let last = *at.iter().max()?;
    if last >= blocks.len() {
        return None;
    }
    let mut draft = Draft::window(blocks, first, last, false);
    let mut caret = None;
    for &index in at {
        let w = draft.at(index);
        if draft.new[w].kind() != BlockKind::Paragraph {
            continue;
        }
        draft.new[w].set_text(String::new(), Vec::new());
        draft.new[w].set_kind(BlockKind::SceneDivider);
        caret = Some(caret.map_or(w, |earlier: usize| earlier.max(w)));
    }
    let caret = (caret?, 0);
    draft.finish(caret, caret)
}
