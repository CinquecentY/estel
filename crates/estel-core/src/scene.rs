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
    /// The byte offsets of the `[` of the markers that are escaped (`\[TODO]`
    /// in the file): they are plain text and never pins. Sorted, and each is
    /// the start of a marker of `text`.
    escaped: Vec<usize>,
    /// The block's own Markdown, kept when the file wrote it in a style the
    /// serializer does not use (`__bold__`, an underlined heading). It holds
    /// what the block was when it was read, and the writer uses it only
    /// while the block still is that.
    verbatim: Option<Verbatim>,
    /// For a list item read from a file, the sign it was written with there:
    /// `-`, `*` or `+` for a bullet, `.` or `)` after a number. A list keeps
    /// its sign when it is edited.
    sign: Option<char>,
}

/// A block's source text and the block as it was when that text was read.
#[derive(Debug, Clone, PartialEq)]
struct Verbatim {
    source: String,
    kind: BlockKind,
    text: String,
    marks: Vec<Mark>,
    escaped: Vec<usize>,
}

/// A marker of a block's text, and whether the block holds it escaped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marker {
    pub found: crate::marker::Found,
    pub escaped: bool,
}

/// Whether blocks of this kind can hold markers.
fn holds_markers(kind: BlockKind) -> bool {
    !matches!(kind, BlockKind::SceneDivider | BlockKind::RawPassthrough)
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
            escaped: Vec::new(),
            verbatim: None,
            sign: None,
        }
    }

    /// The block with `sign` as the sign its list is written with (see
    /// [`Self::list_sign`]).
    pub(crate) fn with_list_sign(mut self, sign: Option<char>) -> Self {
        self.sign = sign;
        self
    }

    /// The sign this item was written with in the file it was read from:
    /// `-`, `*` or `+` for a bullet, `.` or `)` after a number. It counts
    /// only while the block is an item of that kind. An item an edit makes
    /// has none and is written with the sign of its list.
    pub fn list_sign(&self) -> Option<char> {
        match (self.kind, self.sign) {
            (BlockKind::ListItem { ordered: false, .. }, Some(sign @ ('-' | '*' | '+')))
            | (BlockKind::ListItem { ordered: true, .. }, Some(sign @ ('.' | ')'))) => Some(sign),
            _ => None,
        }
    }

    /// Whether `other` is this block but for its id: the same kind, words,
    /// marks and escapes, written the same way.
    pub fn same_as(&self, other: &Block) -> bool {
        self.kind == other.kind
            && self.text == other.text
            && self.marks == other.marks
            && self.escaped == other.escaped
            && self.verbatim == other.verbatim
            && self.sign == other.sign
    }

    /// This block under another id, written the way it was.
    pub fn renamed(&self, id: BlockId) -> Block {
        let mut block = self.clone();
        block.id = id;
        block
    }

    /// The block with these markers escaped. An offset that does not start a
    /// marker of the text is dropped.
    pub fn with_escaped(mut self, escaped: Vec<usize>) -> Self {
        self.escaped = self.valid_escapes(escaped);
        self
    }

    /// Keeps the offsets that start a marker of this block's text.
    fn valid_escapes(&self, mut escaped: Vec<usize>) -> Vec<usize> {
        if escaped.is_empty() || !holds_markers(self.kind) {
            return Vec::new();
        }
        escaped.sort_unstable();
        escaped.dedup();
        let starts: Vec<usize> = crate::marker::markers_in(&self.text)
            .iter()
            .map(|found| found.range.start)
            .collect();
        escaped.retain(|offset| starts.contains(offset));
        escaped
    }

    /// The offsets of the `[` of the escaped markers.
    pub fn escaped(&self) -> &[usize] {
        &self.escaped
    }

    /// The markers of the block's text, none for source text and scene breaks.
    pub fn markers(&self) -> Vec<Marker> {
        if !holds_markers(self.kind) {
            return Vec::new();
        }
        crate::marker::markers_in(&self.text)
            .into_iter()
            .map(|found| Marker {
                escaped: self.escaped.binary_search(&found.range.start).is_ok(),
                found,
            })
            .collect()
    }

    /// Replaces which markers are escaped. Takes a new revision unless it is
    /// that already.
    pub fn set_escaped(&mut self, escaped: Vec<usize>) {
        let escaped = self.valid_escapes(escaped);
        if self.escaped != escaped {
            self.escaped = escaped;
            self.rev = fresh_revision();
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
        self.kind == other.kind
            && self.text == other.text
            && self.marks == other.marks
            && self.escaped == other.escaped
    }

    /// Replaces the text and the marks. Takes a new revision unless both are
    /// what they were.
    ///
    /// The block keeps no escaped marker: a caller that has an escape to keep
    /// says what it changed, with `set_text_at`, `set_text_removing` or
    /// `set_text_with_escapes`. (What calls this holds source text, which has
    /// no markers, or empties a block.)
    pub fn set_text(&mut self, text: impl Into<String>, marks: Vec<Mark>) {
        self.put(text.into(), marks, Vec::new());
    }

    /// As `set_text`, for an edit that replaced `removed` (offsets of the old
    /// text) with `inserted_len` bytes. An escape before the edit stays, one
    /// after it moves with the text, one inside it is gone.
    pub fn set_text_at(
        &mut self,
        text: impl Into<String>,
        marks: Vec<Mark>,
        removed: Range<usize>,
        inserted_len: usize,
    ) {
        let escaped = self
            .escaped
            .iter()
            .filter_map(|&offset| {
                if offset < removed.start {
                    Some(offset)
                } else if offset >= removed.end {
                    Some(offset - removed.len() + inserted_len)
                } else {
                    None
                }
            })
            .collect();
        self.put(text.into(), marks, escaped);
    }

    /// The escapes whose `[` lies in `range`, as offsets from `new_start`.
    pub(crate) fn escapes_in(&self, range: Range<usize>, new_start: usize) -> Vec<usize> {
        self.escaped
            .iter()
            .filter(|offset| range.contains(offset))
            .map(|offset| offset - range.start + new_start)
            .collect()
    }

    /// Replaces the text, the marks and the escapes together, for an edit that
    /// cut or joined blocks and so knows where each escape went.
    pub(crate) fn set_text_with_escapes(
        &mut self,
        text: impl Into<String>,
        marks: Vec<Mark>,
        escaped: Vec<usize>,
    ) {
        self.put(text.into(), marks, escaped);
    }

    /// As `set_text_at`, for an edit that took out several ranges (sorted, not
    /// overlapping, offsets of the old text) and put nothing in.
    pub(crate) fn set_text_removing(
        &mut self,
        text: impl Into<String>,
        marks: Vec<Mark>,
        removed: &[Range<usize>],
    ) {
        let escaped = self
            .escaped
            .iter()
            .filter_map(|&offset| {
                if removed.iter().any(|range| range.contains(&offset)) {
                    return None;
                }
                let gone: usize = removed
                    .iter()
                    .filter(|range| range.end <= offset)
                    .map(|range| range.len())
                    .sum();
                Some(offset - gone)
            })
            .collect();
        self.put(text.into(), marks, escaped);
    }

    fn put(&mut self, text: String, marks: Vec<Mark>, escaped: Vec<usize>) {
        let changed = self.text != text;
        self.text = text;
        let escaped = self.valid_escapes(escaped);
        if changed || self.marks != marks || self.escaped != escaped {
            self.marks = marks;
            self.escaped = escaped;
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
    /// A block that stops being a list item, or turns between bullet and
    /// numbered, forgets the sign of its list.
    pub fn set_kind(&mut self, kind: BlockKind) {
        if self.kind != kind {
            let ordered = |of: BlockKind| match of {
                BlockKind::ListItem { ordered, .. } => Some(ordered),
                _ => None,
            };
            if ordered(kind).is_none() || ordered(kind) != ordered(self.kind) {
                self.sign = None;
            }
            self.kind = kind;
            let kept = std::mem::take(&mut self.escaped);
            self.escaped = self.valid_escapes(kept);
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
            escaped: self.escaped.clone(),
        });
    }

    /// The text the block was read from, as long as the block still is what
    /// that text said. Any change to the kind, the words or the marks ends it.
    pub(crate) fn source(&self) -> Option<&str> {
        self.verbatim
            .as_ref()
            .filter(|kept| {
                kept.kind == self.kind
                    && kept.text == self.text
                    && kept.marks == self.marks
                    && kept.escaped == self.escaped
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

#[cfg(test)]
mod tests {
    use super::*;

    fn escaped_block(text: &str) -> Block {
        let at = crate::marker::markers_in(text)[0].range.start;
        Block::new(BlockId(1), BlockKind::Paragraph, text).with_escaped(vec![at])
    }

    #[test]
    fn a_block_is_the_same_only_when_it_is_written_the_same_way() {
        let parsed = |text: &str| SceneDoc::parse(text).unwrap().blocks.remove(0);
        let plain = parsed("Some [TODO] words.\n");
        assert!(plain.same_as(&plain.renamed(BlockId(99))));
        let heading = parsed("# Some words.\n");
        let marked = parsed("*Some* words.\n");
        let bold = parsed("__Some__ words.\n");
        type Change = fn(&mut Block, &[&Block]);
        let changes: [(&str, Change); 6] = [
            ("kind", |b, donors| b.kind = donors[0].kind),
            ("text", |b, _| b.text.push('!')),
            ("marks", |b, donors| b.marks = donors[1].marks.clone()),
            ("escaped", |b, _| b.escaped = vec![5]),
            ("verbatim", |b, donors| {
                b.verbatim = donors[2].verbatim.clone()
            }),
            ("sign", |b, _| b.sign = Some('*')),
        ];
        assert!(bold.verbatim.is_some(), "the donor is written another way");
        for (field, change) in changes {
            let mut other = plain.renamed(BlockId(99));
            change(&mut other, &[&heading, &marked, &bold]);
            assert!(!plain.same_as(&other), "{field}");
        }
    }

    #[test]
    fn an_escape_belongs_to_the_start_of_a_marker_only() {
        let block = Block::new(BlockId(1), BlockKind::Paragraph, "a [TODO] [x]")
            .with_escaped(vec![2, 9, 40]);
        assert_eq!(block.escaped(), &[2]);
        let divider =
            Block::new(BlockId(1), BlockKind::SceneDivider, "[TODO]").with_escaped(vec![0]);
        assert!(divider.escaped().is_empty() && divider.markers().is_empty());
    }

    #[test]
    fn markers_tell_whether_they_are_escaped() {
        let block =
            Block::new(BlockId(1), BlockKind::Paragraph, "[TODO] [RETCON]").with_escaped(vec![7]);
        let marks: Vec<bool> = block.markers().iter().map(|m| m.escaped).collect();
        assert_eq!(marks, [false, true]);
    }

    #[test]
    fn an_edit_before_or_after_an_escaped_marker_keeps_it() {
        let mut block = escaped_block("ab [TODO] cd");
        block.set_text_at("abXY [TODO] cd", Vec::new(), 2..2, 2);
        assert_eq!(block.escaped(), &[5]);
        block.set_text_at("abXY [TODO] c", Vec::new(), 12..13, 0);
        assert_eq!(block.escaped(), &[5]);
        block.set_text_at("b [TODO] c", Vec::new(), 0..3, 0);
        assert_eq!(block.escaped(), &[2]);
    }

    #[test]
    fn an_edit_inside_an_escaped_marker_ends_the_escape() {
        let mut block = escaped_block("a [TODO] b");
        block.set_text_at("a [TOD] b", Vec::new(), 6..7, 0);
        assert!(block.escaped().is_empty());
        let mut block = escaped_block("a [TODO] b");
        block.set_text_at("a [TODO: x] b", Vec::new(), 7..7, 3);
        assert_eq!(
            block.escaped(),
            &[2],
            "a note typed in keeps the marker's escape"
        );
        let mut block = escaped_block("a [TODO] b");
        block.set_text_at("a TODO] b", Vec::new(), 2..3, 0);
        assert!(
            block.escaped().is_empty(),
            "the bracket gone, the escape gone"
        );
    }

    #[test]
    fn the_unranged_form_keeps_no_escape() {
        let mut block = escaped_block("ab [TODO] cd");
        block.set_text("abc [TODO] cd", Vec::new());
        assert!(block.escaped().is_empty());
    }

    #[test]
    fn an_escape_changes_the_content_and_the_revision() {
        let a = Block::new(BlockId(1), BlockKind::Paragraph, "[TODO]");
        let mut b = a.clone();
        assert!(a.same_content(&b));
        b.set_escaped(vec![0]);
        assert!(!a.same_content(&b));
        assert_ne!(a.rev(), b.rev());
        let mut c = escaped_block("[TODO]");
        let rev = c.rev();
        c.set_escaped(vec![0]);
        assert_eq!(c.rev(), rev, "no change, no new revision");
    }
}
