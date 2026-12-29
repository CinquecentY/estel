//! Edits of a scene as changes that can be applied and taken back.
//!
//! Every edit is one [`Change`]: a run of blocks of one scene that comes out
//! and the run that goes in its place. Typing, deleting, splitting, joining,
//! changing a block's kind, indenting and marking are all of that one shape, so
//! undo is putting the old blocks back. The functions here read the blocks and
//! a selection and return the change and where the caret ends; they never
//! touch the scene themselves.

mod forms;
mod map;
mod markers;
pub(crate) mod marks;
mod paste;
mod structure;
mod text;
mod typed;

use crate::scene::{Block, BlockId, BlockKind};

pub use forms::{Style, insert_scene_break, selection_has, set_style, toggle_list};
pub use map::{map_cursor, map_cursor_at};
pub use markers::{collapse_edit, delete_marker, keep_as_text};
pub use paste::{char_before, make_scene_breaks, paste, tidy_at};
pub use structure::{
    backspace, delete_forward, delete_word_back, delete_word_forward, enter, indent, outdent,
    soft_break, toggle_mark,
};
pub use text::{sanitize, splice};
pub(crate) use typed::quote_opens;
pub use typed::{Conversion, DashFact, OpenQuotes, Typed, Typing, type_char};

/// The marks that text typed at `byte` of `block` carries: those of the
/// character before it, none at the start. A raw block and a scene break have
/// none.
pub fn flags_before(block: &Block, byte: usize) -> crate::scene::MarkFlags {
    if is_raw(block) || block.kind() == BlockKind::SceneDivider {
        return crate::scene::MarkFlags::NONE;
    }
    marks::flags_before(block.marks(), byte)
}

/// A place in a scene: a block by its index and a byte of its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Point {
    pub index: usize,
    pub byte: usize,
}

/// A place in a scene that stays true when blocks come and go: a block by its
/// id and a byte of its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub block: BlockId,
    pub byte: usize,
}

/// An anchor and a head. They are equal for a caret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Point,
    pub head: Point,
}

impl Selection {
    pub fn caret(at: Point) -> Self {
        Self {
            anchor: at,
            head: at,
        }
    }

    pub fn is_caret(&self) -> bool {
        self.anchor == self.head
    }

    /// The end that comes first on the page.
    pub fn start(&self) -> Point {
        self.anchor.min(self.head)
    }

    /// The end that comes last on the page.
    pub fn end(&self) -> Point {
        self.anchor.max(self.head)
    }
}

/// The blocks a change takes out and puts in, at an index of the scene.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub at: usize,
    pub removed: Vec<Block>,
    pub inserted: Vec<Block>,
}

/// A change found other blocks than it expected, so it was not applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mismatch;

impl std::fmt::Display for Mismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the blocks are not the ones the change expects")
    }
}

impl std::error::Error for Mismatch {}

impl Change {
    /// Puts the inserted blocks in the place of the removed ones.
    pub fn apply(&self, blocks: &mut Vec<Block>) -> Result<(), Mismatch> {
        replace(blocks, self.at, &self.removed, &self.inserted)
    }

    /// Puts the removed blocks back in the place of the inserted ones.
    pub fn unapply(&self, blocks: &mut Vec<Block>) -> Result<(), Mismatch> {
        replace(blocks, self.at, &self.inserted, &self.removed)
    }

    /// Whether `later` takes out exactly the blocks this change puts in.
    pub fn is_followed_by(&self, later: &Self) -> bool {
        self.at == later.at && same_blocks(&self.inserted, &later.removed)
    }

    /// The one change that does what this change and then `later` do.
    /// `later` must follow this change ([`Change::is_followed_by`]).
    pub fn then(mut self, later: Self) -> Self {
        self.inserted = later.inserted;
        self
    }

    /// The bytes of text and marks the change stores, for the size of a
    /// history.
    /// The change that turns the blocks `before` into `after`: the run
    /// between what the two have alike at their start and at their end.
    pub fn between(before: &[Block], after: &[Block]) -> Self {
        let start = before.iter().zip(after).take_while(|(a, b)| a == b).count();
        let most = before.len().min(after.len()) - start;
        let end = before
            .iter()
            .rev()
            .zip(after.iter().rev())
            .take(most)
            .take_while(|(a, b)| a == b)
            .count();
        Self {
            at: start,
            removed: before[start..before.len() - end].to_vec(),
            inserted: after[start..after.len() - end].to_vec(),
        }
    }

    pub fn size(&self) -> usize {
        const BLOCK: usize = 64;
        let of = |blocks: &[Block]| {
            blocks
                .iter()
                .map(|block| BLOCK + block.text().len() + std::mem::size_of_val(block.marks()))
                .sum::<usize>()
        };
        of(&self.removed) + of(&self.inserted)
    }
}

fn same_blocks(a: &[Block], b: &[Block]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| a.id == b.id && a.rev() == b.rev())
}

fn replace(
    blocks: &mut Vec<Block>,
    at: usize,
    expected: &[Block],
    with: &[Block],
) -> Result<(), Mismatch> {
    let end = at + expected.len();
    match blocks.get(at..end) {
        Some(found) if same_blocks(found, expected) => {
            blocks.splice(at..end, with.iter().cloned());
            Ok(())
        }
        _ => Err(Mismatch),
    }
}

/// A change and the selection the writer has after it.
#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    pub change: Change,
    pub anchor: Cursor,
    pub head: Cursor,
}

fn is_list(block: &Block) -> bool {
    matches!(block.kind(), BlockKind::ListItem { .. })
}

fn is_raw(block: &Block) -> bool {
    block.kind() == BlockKind::RawPassthrough
}

fn is_empty_paragraph(block: &Block) -> bool {
    block.kind() == BlockKind::Paragraph && block.text().is_empty()
}

/// The blocks an edit works on: a few around the place it touches, as copies.
/// The edit changes the copies, and [`Draft::finish`] turns the difference
/// into a [`Change`]. A scene with no block is worked on as if it had one empty
/// paragraph, which only becomes a block when the edit puts something in it.
struct Draft<'a> {
    all: &'a [Block],
    lo: usize,
    hi: usize,
    new: Vec<Block>,
}

impl<'a> Draft<'a> {
    /// The blocks from `first` to `last` (indexes of the scene) with the ones
    /// next to them. For an edit that changes how list items follow each
    /// other, the whole run of list items it touches comes too.
    fn window(all: &'a [Block], first: usize, last: usize, lists: bool) -> Self {
        if all.is_empty() {
            let id = BlockId::VIRTUAL;
            return Self {
                all,
                lo: 0,
                hi: 0,
                new: vec![Block::from_virtual(id)],
            };
        }
        let last = last.min(all.len() - 1);
        let first = first.min(last);
        let mut lo = first.saturating_sub(1);
        let mut hi = (last + 2).min(all.len());
        if lists {
            while lo > 0 && is_list(&all[lo]) {
                lo -= 1;
            }
            while hi < all.len() && is_list(&all[hi]) {
                hi += 1;
            }
        }
        Self {
            all,
            lo,
            hi,
            new: all[lo..hi].to_vec(),
        }
    }

    /// The index in the draft of an index of the scene.
    fn at(&self, index: usize) -> usize {
        index.saturating_sub(self.lo)
    }

    /// An id no block of the scene has.
    fn fresh_id(&self) -> BlockId {
        let largest = self
            .all
            .iter()
            .chain(&self.new)
            .filter(|block| block.id != BlockId::VIRTUAL)
            .map(|block| block.id.0)
            .max();
        // The blocks this draft made are in `new`, so the next call sees them.
        BlockId(largest.map_or(0, |largest| largest + 1))
    }

    fn finish(mut self, mut anchor: (usize, usize), mut head: (usize, usize)) -> Option<Edit> {
        let above = text::ListState::before(self.all, self.lo);
        text::normalize(&mut self.new, &mut [&mut anchor, &mut head], above);
        markers::keep_marks_off_markers(&self.all[self.lo..self.hi], &mut self.new);
        // A block that stood for an empty scene is a real block now.
        if let Some(index) = self.new.iter().position(|b| b.id == BlockId::VIRTUAL) {
            let id = self.fresh_id();
            let old = &self.new[index];
            self.new[index] =
                Block::created(id, old.kind(), old.text().to_owned(), old.marks().to_vec())
                    .with_escaped(old.escaped().to_vec());
        }
        let old = &self.all[self.lo..self.hi];
        if old == self.new.as_slice() {
            return None;
        }
        let cursor = |(index, byte): (usize, usize)| {
            let block = self.new.get(index).or_else(|| self.new.last())?;
            Some(Cursor {
                block: block.id,
                byte: ceil(block.text(), byte),
            })
        };
        let (anchor, head) = (cursor(anchor)?, cursor(head)?);
        Some(Edit {
            anchor,
            head,
            change: Change {
                at: self.lo,
                removed: old.to_vec(),
                inserted: self.new,
            },
        })
    }
}

impl Block {
    /// The empty paragraph that stands for a scene with no block.
    fn from_virtual(id: BlockId) -> Self {
        Self::from_parts(id, BlockKind::Paragraph, String::new(), Vec::new())
    }
}

/// `byte` as a place after an edit: text typed in front of a mark that joins
/// the letter before it (an accent, a joiner) makes one cluster with it, and
/// the caret goes to the end of that cluster.
fn ceil(text: &str, byte: usize) -> usize {
    if byte >= text.len() {
        text.len()
    } else if byte == 0 || crate::text_breaks::grapheme_starts(text).contains(&byte) {
        byte
    } else {
        crate::text_breaks::grapheme_after(text, byte)
    }
}

/// `byte` as a place of `text`: on a character and grapheme boundary, not past
/// the end.
fn floor(text: &str, byte: usize) -> usize {
    if byte >= text.len() {
        return text.len();
    }
    if byte == 0 || crate::text_breaks::grapheme_starts(text).contains(&byte) {
        byte
    } else {
        crate::text_breaks::grapheme_before(text, byte)
    }
}

/// The edit that makes a scene's blocks those of `with`, as one change: the
/// blocks alike at the start and at the end (written the same way, too)
/// keep their ids, the run between
/// is replaced by copies of `with`'s blocks under ids no block of the scene
/// has. The caret goes to the start of the first block that changed. `None`
/// when nothing would change.
pub fn replace_all(blocks: &[Block], with: &[Block]) -> Option<Edit> {
    // A scene is never left without a block: nothing is one empty paragraph.
    let empty = [Block::created(
        BlockId(0),
        BlockKind::Paragraph,
        String::new(),
        Vec::new(),
    )];
    let with = if with.is_empty() { &empty[..] } else { with };
    let alike = |a: &Block, b: &Block| a.same_as(b);
    let start = blocks
        .iter()
        .zip(with)
        .take_while(|(a, b)| alike(a, b))
        .count();
    let most = blocks.len().min(with.len()) - start;
    let end = blocks
        .iter()
        .rev()
        .zip(with.iter().rev())
        .take(most)
        .take_while(|(a, b)| alike(a, b))
        .count();
    if start == blocks.len() && start == with.len() {
        return None;
    }
    let mut next = blocks
        .iter()
        .filter(|block| block.id != BlockId::VIRTUAL)
        .map(|block| block.id.0 + 1)
        .max()
        .unwrap_or(0);
    let inserted: Vec<Block> = with[start..with.len() - end]
        .iter()
        .map(|block| {
            let id = BlockId(next);
            next += 1;
            block.renamed(id)
        })
        .collect();
    let change = Change {
        at: start,
        removed: blocks[start..blocks.len() - end].to_vec(),
        inserted,
    };
    let caret_block = change
        .inserted
        .first()
        .or_else(|| blocks.get(start + change.removed.len()))
        .or_else(|| start.checked_sub(1).and_then(|at| blocks.get(at)))?;
    let caret = Cursor {
        block: caret_block.id,
        byte: 0,
    };
    Some(Edit {
        change,
        anchor: caret,
        head: caret,
    })
}

#[cfg(test)]
mod replace_tests {
    use super::replace_all;
    use crate::SceneDoc;

    #[test]
    fn replacing_keeps_the_blocks_alike_and_gives_new_ones_fresh_ids() {
        let old = SceneDoc::parse("One.\n\nTwo.\n\nThree.\n").unwrap();
        let new = SceneDoc::parse("One.\n\nTwo and more.\n\nNew.\n\nThree.\n").unwrap();
        let edit = replace_all(&old.blocks, &new.blocks).unwrap();
        assert_eq!(edit.change.at, 1);
        assert_eq!(edit.change.removed.len(), 1);
        assert_eq!(edit.change.inserted.len(), 2);
        let mut blocks = old.blocks.clone();
        edit.change.apply(&mut blocks).unwrap();
        let texts: Vec<&str> = blocks.iter().map(|b| b.text()).collect();
        assert_eq!(texts, ["One.", "Two and more.", "New.", "Three."]);
        let ids: std::collections::BTreeSet<u64> = blocks.iter().map(|b| b.id.0).collect();
        assert_eq!(ids.len(), 4, "every block has its own id");
        edit.change.unapply(&mut blocks).unwrap();
        assert_eq!(blocks, old.blocks);
        assert!(replace_all(&old.blocks, &old.blocks).is_none());
        // Into an empty scene, and down to nothing.
        let edit = replace_all(&[], &new.blocks).unwrap();
        assert_eq!(edit.change.inserted.len(), 4);
        assert!(replace_all(&old.blocks, &[]).is_some());
    }

    #[test]
    fn repeated_blocks_alike_are_kept_and_a_new_one_gets_its_own_id() {
        let old = SceneDoc::parse("Again.\n\nAgain.\n").unwrap();
        let new = SceneDoc::parse("Again.\n\nAgain.\n\nAgain.\n").unwrap();
        let edit = replace_all(&old.blocks, &new.blocks).unwrap();
        assert!(edit.change.removed.is_empty());
        assert_eq!(edit.change.inserted.len(), 1);
        let mut blocks = old.blocks.clone();
        edit.change.apply(&mut blocks).unwrap();
        assert_eq!(blocks.len(), 3);
        assert!(blocks.iter().all(|b| b.text() == "Again."));
        let ids: std::collections::BTreeSet<u64> = blocks.iter().map(|b| b.id.0).collect();
        assert_eq!(ids.len(), 3, "every block has its own id");
        // And back down to two.
        let edit = replace_all(&blocks, &old.blocks).unwrap();
        assert!(edit.change.inserted.is_empty());
        assert_eq!(edit.change.removed.len(), 1);
    }

    #[test]
    fn the_same_words_written_another_way_are_replaced_as_written() {
        let old = SceneDoc::parse(
            "__Bold__ words.
",
        )
        .unwrap();
        let new = SceneDoc::parse(
            "**Bold** words.
",
        )
        .unwrap();
        assert_eq!(old.blocks[0].text(), new.blocks[0].text());
        let edit = replace_all(&old.blocks, &new.blocks).expect("written another way");
        assert!(edit.change.inserted[0].same_as(&new.blocks[0]));
    }
}
