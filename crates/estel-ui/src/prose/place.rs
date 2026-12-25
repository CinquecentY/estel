//! Where the caret is, named so that it survives scrolling, resizing and a
//! change of style: by the scene, the block and the byte of the block's
//! text, never by a row or a pixel.

use estel_core::BlockId;
use estel_workspace::DocId;

/// Which row a place at the end of one row and the start of the next belongs
/// to. It matters only at a byte where a row was cut without a break in the
/// text; elsewhere it is [`Affinity::Downstream`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Affinity {
    /// The row that starts at the byte.
    #[default]
    Downstream,
    /// The row that ends at the byte.
    Upstream,
}

/// One place in the text of the page: a grapheme boundary of a block. Two
/// places at the same byte with different affinity are one position in the
/// text and two positions on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Place {
    /// The scene's document. A block's id is only unique inside its scene.
    pub doc: DocId,
    pub block: BlockId,
    /// The byte of the block's text, on a grapheme boundary.
    pub byte: usize,
    pub affinity: Affinity,
}

/// What is selected: from `anchor`, where the selection began, to `head`,
/// where the caret is. Either can come first in the text. A caret is a
/// selection whose ends are the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Selection<P = Place> {
    pub anchor: P,
    pub head: P,
}

impl<P: Copy + PartialEq> Selection<P> {
    /// The selection of a caret at `at`.
    pub fn caret(at: P) -> Self {
        Self {
            anchor: at,
            head: at,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// The end that comes first in the text, as `order` says: places cannot
    /// be ordered by their ids, so the page that knows the order is asked.
    pub fn start_by<K: Ord>(&self, order: impl Fn(&P) -> K) -> P {
        if order(&self.anchor) <= order(&self.head) {
            self.anchor
        } else {
            self.head
        }
    }

    /// The end that comes last in the text, as `order` says.
    pub fn end_by<K: Ord>(&self, order: impl Fn(&P) -> K) -> P {
        if order(&self.anchor) <= order(&self.head) {
            self.head
        } else {
            self.anchor
        }
    }
}

/// How a drag grows the selection: by character, by word after a double
/// press, by block after a triple press.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Granularity {
    #[default]
    Character,
    Word,
    Block,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_caret_is_a_selection_with_equal_ends() {
        let caret = Selection::caret(3_usize);
        assert!(caret.is_empty());
        assert!(!Selection { anchor: 3, head: 5 }.is_empty());
    }

    #[test]
    fn the_start_and_the_end_follow_the_order_the_page_gives() {
        let forward = Selection { anchor: 2, head: 9 };
        let backward = Selection { anchor: 9, head: 2 };
        for selection in [forward, backward] {
            assert_eq!(selection.start_by(|&at| at), 2);
            assert_eq!(selection.end_by(|&at| at), 9);
        }
        // An order that is the reverse of the numbers: the ids mean nothing.
        assert_eq!(forward.start_by(|&at| std::cmp::Reverse(at)), 9);
    }
}
