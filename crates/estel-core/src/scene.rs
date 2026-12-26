//! A scene as blocks of text with marks.

use std::ops::{BitOr, Range};
use std::sync::atomic::{AtomicU64, Ordering};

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

impl BlockId {
    /// The id of the empty paragraph that stands for a scene with no block. It
    /// is never stored in a scene and no block is ever given it.
    pub const VIRTUAL: Self = Self(u64::MAX);
}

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

    /// These flags and the ones in `other`.
    pub fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// These flags without the ones in `other`.
    pub fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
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
///
/// The kind, the words and the marks can only be changed through the
/// `set_*` methods, and each of them takes a new revision number when it
/// really changes something. The number comes from one counter for the whole
/// program and is never used twice, and a clone keeps the number of the block
/// it was copied from. Two blocks of one scene that carry the same `(id, rev)`
/// therefore have the same content, so whatever caches by that pair can trust
/// it, even when a block is edited in two copies.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub id: BlockId,
    rev: u64,
    kind: BlockKind,
    /// The visible text, without any Markdown symbols.
    text: String,
    /// Sorted and not overlapping.
    marks: Vec<Mark>,
    /// The block's own Markdown, kept when the file wrote it in a style the
    /// serializer does not use (`__bold__`, an underlined heading). It holds
    /// what the block was when it was read, and the writer uses it only
    /// while the block still is that.
    verbatim: Option<Verbatim>,
}

/// A block's source text and the block as it was when that text was read.
#[derive(Debug, Clone, PartialEq)]
struct Verbatim {
    source: String,
    kind: BlockKind,
    text: String,
    marks: Vec<Mark>,
}

/// The last revision number handed out. A block as it was read has 0, so the
/// first real change takes 1.
static LAST_REVISION: AtomicU64 = AtomicU64::new(0);

/// A revision number no block has had before in this program.
fn fresh_revision() -> u64 {
    LAST_REVISION.fetch_add(1, Ordering::Relaxed) + 1
}

impl Block {
    pub fn new(id: BlockId, kind: BlockKind, text: impl Into<String>) -> Self {
        Self::from_parts(id, kind, text.into(), Vec::new())
    }

    /// A block that an edit makes. It takes a revision no block has had
    /// before, so the pair of its id and revision never names two texts, even
    /// when an id is used again after an undo.
    pub fn created(id: BlockId, kind: BlockKind, text: String, marks: Vec<Mark>) -> Self {
        let mut block = Self::from_parts(id, kind, text, marks);
        block.rev = fresh_revision();
        block
    }

    /// A block with its marks, at revision 0.
    pub(crate) fn from_parts(id: BlockId, kind: BlockKind, text: String, marks: Vec<Mark>) -> Self {
        Self {
            id,
            rev: 0,
            kind,
            text,
            marks,
            verbatim: None,
        }
    }

    /// A number that names this content: 0 for a block as it was read, and a
    /// new, larger number each time its content really changes.
    pub fn rev(&self) -> u64 {
        self.rev
    }

    pub fn kind(&self) -> BlockKind {
        self.kind
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn marks(&self) -> &[Mark] {
        &self.marks
    }

    /// Whether `other` is the same kind with the same words and marks. Ids,
    /// revisions and the kept source text do not count.
    pub fn same_content(&self, other: &Self) -> bool {
        self.kind == other.kind && self.text == other.text && self.marks == other.marks
    }

    /// Replaces the text and the marks. Takes a new revision unless both are
    /// what they were.
    pub fn set_text(&mut self, text: impl Into<String>, marks: Vec<Mark>) {
        let text = text.into();
        if self.text != text || self.marks != marks {
            self.text = text;
            self.marks = marks;
            self.rev = fresh_revision();
        }
    }

    /// Replaces the marks. Takes a new revision unless they are what they were.
    pub fn set_marks(&mut self, marks: Vec<Mark>) {
        if self.marks != marks {
            self.marks = marks;
            self.rev = fresh_revision();
        }
    }

    /// Changes what the block is. Takes a new revision unless it is that already.
    pub fn set_kind(&mut self, kind: BlockKind) {
        if self.kind != kind {
            self.kind = kind;
            self.rev = fresh_revision();
        }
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
    /// that text said. Any change to the kind, the words or the marks ends it.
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

/// A scene written as text, with a report of how it was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// The text of the file.
    pub text: String,
    /// How many times more than once the body was written: source text that
    /// was edited can read back as other blocks than the ones written, and
    /// writing what is read gives the text a second save would write.
    pub rounds: usize,
    /// Whether the text stopped changing. When it did not, the last text is
    /// the one given, and a second save may write other bytes.
    pub settled: bool,
}

impl SceneDoc {
    /// How many more times than once the text is written at most, each time
    /// from what a reader makes of the text before.
    pub const MOST_ROUNDS: usize = markdown::write::MOST_ROUNDS;

    /// Reads a scene file's text. Fails only for a file whose frontmatter is
    /// damaged; such a file must not be written.
    pub fn parse(raw: &str) -> Result<Self, SceneError> {
        markdown::load::parse(raw)
    }

    /// The text to write to the scene's file.
    pub fn to_markdown(&self) -> Result<String, SceneError> {
        Ok(markdown::write::document(self, Self::MOST_ROUNDS)?.text)
    }

    /// The text to write, and how it came about: how many more times the
    /// text was written and read to make it the text a second save writes,
    /// and whether it got there.
    pub fn to_markdown_report(&self) -> Result<Written, SceneError> {
        markdown::write::document(self, Self::MOST_ROUNDS)
    }

    /// As `to_markdown`, but the search for the best way to write a run of
    /// marks is left to go on to the end. Only the tests of the writer call
    /// this; no other code does.
    #[doc(hidden)]
    pub fn to_markdown_searching_to_the_end(&self) -> Result<String, SceneError> {
        Ok(markdown::write::document_searching_to_the_end(self, Self::MOST_ROUNDS)?.text)
    }

    /// As `to_markdown_report`, with at most `rounds` more rounds of writing.
    pub fn to_markdown_report_within(&self, rounds: usize) -> Result<Written, SceneError> {
        markdown::write::document(self, rounds)
    }

    /// The scene's `id` from its frontmatter, if it has one.
    pub fn id(&self) -> Option<&str> {
        self.frontmatter.as_ref()?.meta.id.as_deref()
    }
}
