//! A scene as blocks of text with marks.

use std::ops::{BitOr, Range};

use estel_io::frontmatter::{Frontmatter, FrontmatterError};

use crate::markdown;

/// A scene file cannot be read as a scene and must be left as it is.
#[derive(Debug, PartialEq, Eq)]
pub enum SceneError {
    Damaged(FrontmatterError),
}

impl std::fmt::Display for SceneError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Damaged(error) => write!(f, "damaged frontmatter: {error}"),
        }
    }
}

impl std::error::Error for SceneError {}

impl From<FrontmatterError> for SceneError {
    fn from(error: FrontmatterError) -> Self {
        Self::Damaged(error)
    }
}

/// Identifies a block inside one open scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockId(pub u64);

/// Bold, italic and strikethrough, any mix of them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MarkFlags(u8);

impl MarkFlags {
    pub const NONE: Self = Self(0);
    pub const BOLD: Self = Self(1);
    pub const ITALIC: Self = Self(2);
    pub const STRIKE: Self = Self(4);

    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl BitOr for MarkFlags {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// A run of text, as byte offsets into the block's text, with its style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub range: Range<usize>,
    pub flags: MarkFlags,
}

/// What a block is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    Paragraph,
    /// Level 1 to 3.
    Heading(u8),
    Blockquote,
    /// One item of a list. `depth` is 0 to 2 and never more than one deeper
    /// than the item before it. `index` is the number of an ordered item.
    ListItem {
        ordered: bool,
        index: u64,
        depth: u8,
    },
    SceneDivider,
    /// Markdown the model does not represent. Its `text` is the exact source.
    RawPassthrough,
}

/// One block of a scene.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub id: BlockId,
    /// Counts the changes made to the block.
    pub rev: u64,
    pub kind: BlockKind,
    /// The visible text, without any Markdown symbols.
    pub text: String,
    /// Sorted and not overlapping.
    pub marks: Vec<Mark>,
    /// The block's own Markdown, kept when the file wrote it in a style the
    /// serializer does not use (`__bold__`, an underlined heading). It holds
    /// what the block was when it was read, and the writer uses it only
    /// while the block still is that.
    pub(crate) verbatim: Option<Verbatim>,
}

/// A block's source text and the block as it was when that text was read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Verbatim {
    source: String,
    kind: BlockKind,
    text: String,
    marks: Vec<Mark>,
}

impl Block {
    pub fn new(id: BlockId, kind: BlockKind, text: impl Into<String>) -> Self {
        Self {
            id,
            rev: 0,
            kind,
            text: text.into(),
            marks: Vec::new(),
            verbatim: None,
        }
    }

    /// Replaces the text and the marks and counts a revision.
    pub fn set_text(&mut self, text: impl Into<String>, marks: Vec<Mark>) {
        self.text = text.into();
        self.marks = marks;
        self.rev += 1;
    }

    /// Changes what the block is and counts a revision.
    pub fn set_kind(&mut self, kind: BlockKind) {
        self.kind = kind;
        self.rev += 1;
    }

    /// Remembers `source` as the block's own text, for a block read from a
    /// file in a style the serializer does not write.
    pub(crate) fn keep_source(&mut self, source: String) {
        self.verbatim = Some(Verbatim {
            source,
            kind: self.kind,
            text: self.text.clone(),
            marks: self.marks.clone(),
        });
    }

    /// The text the block was read from, as long as the block still is what
    /// that text said. Any change to the kind, the words or the marks, by
    /// whatever means, ends it.
    pub(crate) fn source(&self) -> Option<&str> {
        self.verbatim
            .as_ref()
            .filter(|kept| {
                kept.kind == self.kind && kept.text == self.text && kept.marks == self.marks
            })
            .map(|kept| kept.source.as_str())
    }
}

/// A scene: the YAML block at the top of its file, if it had one, and the
/// blocks of its prose.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SceneDoc {
    pub frontmatter: Option<Frontmatter>,
    pub blocks: Vec<Block>,
}

impl SceneDoc {
    /// Reads a scene file's text. Fails only for a file whose frontmatter is
    /// damaged; such a file must not be written.
    pub fn parse(raw: &str) -> Result<Self, SceneError> {
        markdown::load::parse(raw)
    }

    /// The text to write to the scene's file.
    pub fn to_markdown(&self) -> Result<String, SceneError> {
        markdown::write::document(self)
    }

    /// The scene's `id` from its frontmatter, if it has one.
    pub fn id(&self) -> Option<&str> {
        self.frontmatter.as_ref()?.meta.id.as_deref()
    }
}
