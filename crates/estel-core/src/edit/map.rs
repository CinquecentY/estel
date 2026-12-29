//! Where a place goes when another view changes the blocks.
//!
//! A change carries whole blocks. Read as one text (its blocks one after
//! another, with one separator between two blocks), it replaces one stretch of
//! that text by another, starting at the edit's place. When the place is
//! known, the text before it stays where it was and the text after the
//! replaced stretch moves by the difference in length; a place inside the
//! replaced stretch, or at its very start, goes to the start of what was put
//! in, so a place where another view types stays before the typed text. Only
//! when the place is not known is it found from the texts alone: the longest
//! run they share at the start and at the end, which may put an edit that
//! repeats the text beside it in the wrong copy.

use super::{Change, Cursor};

/// Between two blocks in the text of a change.
const SEPARATOR: char = '\u{1f}';

impl Change {
    /// Where `cursor` is in the text of this change, in the blocks it takes
    /// out or, failing that, in the blocks it puts in. `None` for a place in
    /// a block the change does not hold.
    pub fn offset_of(&self, cursor: Cursor) -> Option<usize> {
        offset_in(&self.removed, cursor).or_else(|| offset_in(&self.inserted, cursor))
    }

    /// The edit's place: the earliest of `points` that lies in the change, as
    /// an offset into its text. The selection before an edit and the caret
    /// after it never stand before the place where the edit begins.
    pub fn place_of(&self, points: &[Cursor]) -> Option<usize> {
        points
            .iter()
            .filter_map(|point| self.offset_of(*point))
            .min()
    }
}

fn offset_in(blocks: &[super::Block], cursor: Cursor) -> Option<usize> {
    let at = blocks.iter().position(|block| block.id == cursor.block)?;
    let before: usize = blocks[..at]
        .iter()
        .map(|block| block.text().len() + SEPARATOR.len_utf8())
        .sum();
    Some(before + cursor.byte.min(blocks[at].text().len()))
}

/// The blocks as one text, and where each block starts in it.
fn joined(blocks: &[super::Block]) -> (String, Vec<usize>) {
    let mut text = String::new();
    let mut starts = Vec::with_capacity(blocks.len());
    for (index, block) in blocks.iter().enumerate() {
        if index > 0 {
            text.push(SEPARATOR);
        }
        starts.push(text.len());
        text.push_str(block.text());
    }
    (text, starts)
}

/// The place `cursor` is at after `change`, found from the texts alone. See
/// [`map_cursor_at`].
pub fn map_cursor(change: &Change, cursor: Cursor) -> Option<Cursor> {
    map_cursor_at(change, cursor, None)
}

/// The place `cursor` is at after `change`, whose edit began at `place` (an
/// offset into the change's text, see [`Change::place_of`]), or `None` when
/// the change puts no block in.
pub fn map_cursor_at(change: &Change, cursor: Cursor, place: Option<usize>) -> Option<Cursor> {
    let Some(at) = change
        .removed
        .iter()
        .position(|block| block.id == cursor.block)
    else {
        return Some(cursor);
    };
    let (old, old_starts) = joined(&change.removed);
    let (new, new_starts) = joined(&change.inserted);
    if change.inserted.is_empty() {
        return None;
    }
    let offset = old_starts[at] + cursor.byte.min(change.removed[at].text().len());
    let mapped = map_offset(&old, &new, offset, place);
    let mut index = new_starts
        .iter()
        .rposition(|&start| start <= mapped)
        .unwrap_or(0);
    let gone = !change.inserted.iter().any(|block| block.id == cursor.block);
    let mut byte = mapped - new_starts[index];
    // A place in a block that went, that lands where two blocks meet, goes
    // to the end of the first: where the blocks were joined.
    if gone && byte == 0 && index > 0 {
        index -= 1;
        byte = change.inserted[index].text().len();
    }
    let block = &change.inserted[index];
    let byte = byte.min(block.text().len());
    Some(Cursor {
        block: block.id,
        byte: super::floor(block.text(), byte),
    })
}

/// Where `offset` of `old` is in `new`. The two share their text before the
/// edit's place and after the replaced stretch; the shared start goes no
/// further than `place` when it is known.
fn map_offset(old: &str, new: &str, offset: usize, place: Option<usize>) -> usize {
    let shared = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let mut prefix = shared.min(place.unwrap_or(usize::MAX));
    while prefix > 0 && !(old.is_char_boundary(prefix) && new.is_char_boundary(prefix)) {
        prefix -= 1;
    }
    let most = old.len().min(new.len()) - prefix;
    let mut suffix = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(most)
        .take_while(|(a, b)| a == b)
        .count();
    while suffix > 0
        && !(old.is_char_boundary(old.len() - suffix) && new.is_char_boundary(new.len() - suffix))
    {
        suffix -= 1;
    }
    let old_tail = old.len() - suffix;
    let mapped = if offset <= prefix {
        offset
    } else if offset >= old_tail {
        offset - old_tail + (new.len() - suffix)
    } else {
        prefix
    };
    let mut mapped = mapped.min(new.len());
    while !new.is_char_boundary(mapped) {
        mapped -= 1;
    }
    mapped
}
