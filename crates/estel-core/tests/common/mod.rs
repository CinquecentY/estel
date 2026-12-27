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

/// Fiction dialogue with dashes, interruptions, nested single quotes and
/// contractions: each paragraph as it is typed with straight quotes, and as
/// it reads once Smart Typography has made it curly.
pub const DIALOGUE: [(&str, &str); 9] = [
    (
        "\"Wait--\" Mara caught his sleeve. \"You can't just leave.\"",
        "\u{201C}Wait\u{2014}\u{201D} Mara caught his sleeve. \u{201C}You can\u{2019}t just leave.\u{201D}",
    ),
    (
        "He didn't turn. \"Watch me.\"",
        "He didn\u{2019}t turn. \u{201C}Watch me.\u{201D}",
    ),
    (
        "\"If you go now--\" She stopped, swallowed. \"If you go now, don't come back.\"",
        "\u{201C}If you go now\u{2014}\u{201D} She stopped, swallowed. \u{201C}If you go now, don\u{2019}t come back.\u{201D}",
    ),
    (
        "She said--\"never\"--and meant it.",
        "She said\u{2014}\u{201C}never\u{201D}\u{2014}and meant it.",
    ),
    (
        "\"Tom told me, 'I'll be there by nine--' and then he wasn't.\"",
        "\u{201C}Tom told me, \u{2018}I\u{2019}ll be there by nine\u{2014}\u{2019} and then he wasn\u{2019}t.\u{201D}",
    ),
    (
        "\"Mother always said--\" he paused at the door \"--that the sea keeps what it takes.\"",
        "\u{201C}Mother always said\u{2014}\u{201D} he paused at the door \u{201C}\u{2014}that the sea keeps what it takes.\u{201D}",
    ),
    (
        "'Don't,' she whispered. 'Not--' Her voice broke. 'Not yet.'",
        "\u{2018}Don\u{2019}t,\u{2019} she whispered. \u{2018}Not\u{2014}\u{2019} Her voice broke. \u{2018}Not yet.\u{2019}",
    ),
    ("\"I walked for days--", "\u{201C}I walked for days\u{2014}"),
    (
        "\"and nights--\" he said, \"and I'd do it again--every step.\"",
        "\u{201C}and nights\u{2014}\u{201D} he said, \u{201C}and I\u{2019}d do it again\u{2014}every step.\u{201D}",
    ),
];
