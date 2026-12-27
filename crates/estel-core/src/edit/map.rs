//! Where a place goes when another view changes the blocks.

use super::{Change, Cursor};

/// The place `cursor` is at after `change`, or `None` when the change took the
/// block away and put nothing near it (the reader then looks for the nearest
/// block).
///
/// In a block that stays, the text that comes before and the text that comes
/// after the changed part keep their places; a place inside the changed part,
/// and one at its very start, goes to the start of the changed part. A block
/// that is gone goes to the point where it was joined to the block before it;
/// if no block before it stays, to the start of the first block put in.
pub fn map_cursor(change: &Change, cursor: Cursor) -> Option<Cursor> {
    let Some(at) = change
        .removed
        .iter()
        .position(|block| block.id == cursor.block)
    else {
        return Some(cursor);
    };
    if let Some(new) = change
        .inserted
        .iter()
        .find(|block| block.id == cursor.block)
    {
        let old = &change.removed[at];
        return Some(Cursor {
            block: cursor.block,
            byte: map_byte(old.text(), new.text(), cursor.byte),
        });
    }
    // The block is gone: look for the nearest block before it that stays.
    for before in change.removed[..at].iter().rev() {
        if let Some(survivor) = change.inserted.iter().find(|block| block.id == before.id) {
            let byte = before.text().len().min(survivor.text().len());
            return Some(Cursor {
                block: survivor.id,
                byte: super::floor(survivor.text(), byte),
            });
        }
    }
    change.inserted.first().map(|first| Cursor {
        block: first.id,
        byte: 0,
    })
}

fn map_byte(old: &str, new: &str, byte: usize) -> usize {
    let prefix = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let prefix = super::floor(old, prefix.min(super::floor(new, prefix)));
    let max_suffix = old.len().min(new.len()) - prefix;
    let suffix = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(max_suffix)
        .take_while(|(a, b)| a == b)
        .count();
    let mut suffix = suffix;
    while suffix > 0 && !new.is_char_boundary(new.len() - suffix) {
        suffix -= 1;
    }
    let old_tail = old.len() - suffix;
    let mapped = if byte <= prefix {
        byte
    } else if byte >= old_tail {
        byte - old_tail + (new.len() - suffix)
    } else {
        prefix
    };
    super::floor(new, mapped)
}
