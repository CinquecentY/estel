//! Edits that belong to markers and no other text.

use super::{Edit, Point, Selection, splice};
use crate::marker::marker_at;
use crate::scene::Block;

/// The edit that normalises a marker that was being edited, when it is
/// collapsed: a marker with an empty or blank-only note loses the blanks before
/// its colon, the colon and the blanks after it (`[Todo : ]` becomes `[Todo]`;
/// the name's spelling stays). `None` for a marker with a note, one with no
/// colon, one that is escaped, and a `start` that is no marker.
///
/// It is one edit, so one step of the history. The caret ends where the colon
/// was, after the name.
pub fn collapse_edit(blocks: &[Block], index: usize, start: usize) -> Option<Edit> {
    let block = blocks.get(index)?;
    if block.escaped().binary_search(&start).is_ok() {
        return None;
    }
    let found = marker_at(block.text(), start)?;
    let colon = found.colon?;
    if !found.note.is_empty() {
        return None;
    }
    let at = |byte| Point { index, byte };
    let selection = Selection {
        anchor: at(colon.start),
        head: at(colon.end),
    };
    splice(blocks, selection, "", None)
}
