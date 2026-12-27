//! A tiny page for the tests of the typed rules: blocks, a selection and the
//! one fact the page keeps, with every edit applied the way the history does.

#![allow(dead_code)]

use estel_core::edit::{Cursor, DashFact, Edit, Point, Selection, Typed, Typing, type_char};
use estel_core::{Block, BlockId, BlockKind, MarkFlags};

pub struct Page {
    pub blocks: Vec<Block>,
    pub selection: Selection,
    pub dash: Option<DashFact>,
    pub pending: Option<MarkFlags>,
    pub smart: bool,
    /// Every edit applied, with the selection before it.
    pub done: Vec<(Edit, Selection)>,
    /// The conversions of the last keystroke.
    pub last: Option<Typed>,
}

pub fn at(index: usize, byte: usize) -> Point {
    Point { index, byte }
}

impl Page {
    /// One empty paragraph, the caret in it.
    pub fn empty() -> Self {
        Self::with(vec![Block::new(BlockId(0), BlockKind::Paragraph, "")])
    }

    pub fn with(blocks: Vec<Block>) -> Self {
        let last = blocks.len().saturating_sub(1);
        let byte = blocks.last().map_or(0, |block| block.text().len());
        Self {
            blocks,
            selection: Selection::caret(at(last, byte)),
            dash: None,
            pending: None,
            smart: true,
            done: Vec::new(),
            last: None,
        }
    }

    pub fn paragraphs(texts: &[&str]) -> Self {
        Self::with(
            texts
                .iter()
                .enumerate()
                .map(|(id, text)| Block::new(BlockId(id as u64), BlockKind::Paragraph, *text))
                .collect(),
        )
    }

    pub fn caret(&mut self, index: usize, byte: usize) {
        self.selection = Selection::caret(at(index, byte));
        self.dash = None;
        self.pending = None;
    }

    fn point(&self, cursor: Cursor) -> Point {
        let index = self
            .blocks
            .iter()
            .position(|block| block.id == cursor.block)
            .expect("the cursor is in a block");
        at(index, cursor.byte)
    }

    fn apply(&mut self, edit: Edit) {
        let before = self.selection;
        edit.change
            .apply(&mut self.blocks)
            .expect("the edit applies");
        self.selection = Selection {
            anchor: self.point(edit.anchor),
            head: self.point(edit.head),
        };
        self.done.push((edit, before));
    }

    /// Types one character, the way the page does for an ordinary key.
    pub fn key(&mut self, c: char) -> Option<Typed> {
        let typing = Typing {
            smart: self.smart,
            dash: self.dash,
        };
        let typed = type_char(&self.blocks, self.selection, c, self.pending, &typing)?;
        for edit in typed.edits.clone() {
            self.apply(edit);
        }
        self.dash = typed.dash;
        self.pending = typed.pending;
        self.last = Some(typed.clone());
        Some(typed)
    }

    pub fn type_str(&mut self, text: &str) {
        for c in text.chars() {
            self.key(c);
        }
    }

    /// Pastes blocks at the selection, as the page does.
    pub fn paste(&mut self, pasted: &[Block], verbatim: &str) -> bool {
        match estel_core::edit::paste(&self.blocks, self.selection, pasted, verbatim) {
            Some(edit) => {
                self.apply(edit);
                self.dash = None;
                self.pending = None;
                true
            }
            None => false,
        }
    }

    /// Takes back the last edit (one step of the history).
    pub fn undo(&mut self) {
        let (edit, before) = self.done.pop().expect("something to undo");
        edit.change
            .unapply(&mut self.blocks)
            .expect("the edit unapplies");
        self.selection = before;
        self.dash = None;
        self.pending = None;
    }

    pub fn texts(&self) -> Vec<String> {
        self.blocks
            .iter()
            .map(|block| block.text().to_owned())
            .collect()
    }

    pub fn shown(&self) -> Vec<String> {
        self.blocks.iter().map(show).collect()
    }

    pub fn text(&self) -> String {
        self.texts().join("|")
    }
}

/// A block as `kind:text`, with each mark as `{flags range}` after it.
pub fn show(block: &Block) -> String {
    let head = match block.kind() {
        BlockKind::Paragraph => "p".to_owned(),
        BlockKind::Heading(level) => format!("h{level}"),
        BlockKind::Blockquote => "q".to_owned(),
        BlockKind::SceneDivider => "hr".to_owned(),
        BlockKind::RawPassthrough => "raw".to_owned(),
        BlockKind::ListItem {
            ordered: false,
            depth,
            ..
        } => format!("ul{depth}"),
        BlockKind::ListItem {
            ordered: true,
            index,
            depth,
        } => format!("ol{depth}:{index}"),
    };
    let marks: String = block
        .marks()
        .iter()
        .map(|mark| {
            let mut letters = String::new();
            for (flag, letter) in [
                (MarkFlags::BOLD, 'b'),
                (MarkFlags::ITALIC, 'i'),
                (MarkFlags::STRIKE, 's'),
            ] {
                if mark.flags.contains(flag) {
                    letters.push(letter);
                }
            }
            format!("{{{letters} {}..{}}}", mark.range.start, mark.range.end)
        })
        .collect();
    format!("{head}:{}{marks}", block.text())
}
