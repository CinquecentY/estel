//! Random sequences of every editing key on generated scenes, then the scene
//! is written and read back.
//!
//! After every key the blocks the key did not touch are compared with the
//! blocks before it. After the last key the scene is written, read back and
//! written again; the second file must be the first, and the blocks read back
//! must be what the writer was asked for, except for this closed list of
//! differences, and nothing else:
//!
//! 1. blanks (space and tab) at the edge of a line or block;
//! 2. a line break at the end of a block;
//! 3. a block with nothing in it but blanks and line breaks that is not a
//!    list item (it is not written);
//! 4. a raw block that was edited, which reads back as the blocks it reads as;
//! 5. a mark on a blank character;
//! 6. a mark on punctuation at the edge of a marked run where Markdown cannot
//!    open or close it;
//! 7. a closing line the writer adds to an edited raw block that would
//!    otherwise take the blocks after it into itself;
//! 8. two lists with only an empty block between them, which read back as one
//!    list, an ordered one numbered on;
//! 9. an empty list item that Markdown cannot write, the first item of a
//!    nested level, which is dropped like any empty block; the items nested
//!    under it read back one level up, as the list rule allows, and no other
//!    item changes its depth;
//! 10. list items directly next to list-shaped source text (nothing but empty
//!     blocks between them) may read back as part of that source text, and two
//!     list-shaped source blocks with only a blank line between them read back
//!     as one. Only a run of such blocks, never a heading, paragraph, quote,
//!     scene break or other source text, and what is in the run keeps all its
//!     characters in order, with nothing added but list markers and escapes.
//!
//! Whatever is excused, `save, reload, save` writes the same bytes twice.
//!
//! The run prints how many documents used each of the entries 6 to 10.
//!
//! The generator is deterministic; a failure prints the seed and the document
//! so it can be repeated.

use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

use estel_core::edit::{self, Change, Cursor, Edit, Point, Selection};
use estel_core::{Block, BlockKind, MarkFlags, SceneDoc, grapheme_starts};

/// How many documents needed each of the entries 6 to 10.
static NEEDED: [AtomicUsize; 5] = [const { AtomicUsize::new(0) }; 5];

thread_local! {
    /// The entries the document in hand needed, 6 to 10.
    static USED: Cell<[bool; 5]> = const { Cell::new([false; 5]) };
}

fn used(entry: usize) {
    USED.with(|used| {
        let mut all = used.get();
        all[entry - 6] = true;
        used.set(all);
    });
}

const SEEDS: [u64; 6] = [1, 2, 3, 5, 8, 13];
const DOCUMENTS_PER_SEED: usize = 120;
const STEPS: usize = 45;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<'a>(&mut self, items: &'a [&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

/// Pieces of a scene file; joined with a blank line they make a document.
const FRAGMENTS: [&str; 30] = [
    "Plain words here",
    "Some **bold** and *italic* and ~~gone~~ text",
    "***both*** and **bold *and italic* mix**",
    "# Heading one",
    "## Second heading",
    "### Third *marked* heading",
    "> quoted line",
    "> quoted\n> over two lines",
    "- a\n- b\n  - c\n    - d\n- e",
    "1. one\n2. two\n   1. sub\n   2. sub two\n3. three",
    "---",
    "```\ncode here\n```",
    "| a | b |\n|---|---|\n| 1 | 2 |",
    "<div>html</div>",
    "[ref]: http://example.com",
    "* star\n* list",
    "1) paren list",
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd}",
    "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645}",
    "emoji \u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} here",
    "no\u{a0}break\u{3000}spaces",
    "tab\there",
    "line one\nline two",
    "hard  \nbreak",
    "Setext\n======",
    "- loose\n\n- list",
    "trailing blanks  ",
    "e\u{301}\u{301} cluster",
    "- [ ] task",
    "Text with a [link](http://x) in it",
];

/// Frontmatter, now and then.
const HEAD: [&str; 3] = [
    "",
    "---\nid: 0194e0d5-0000-7000-8000-000000000001\ntitle: A title\n---\n\n",
    "---\nid: 0194e0d5-0000-7000-8000-000000000002\nsummary: Odd one here\n---\n\n",
];

/// Text a writer types, including everything Markdown would take for syntax.
const TYPED: [&str; 39] = [
    "a",
    "word",
    "Hello",
    " ",
    "  ",
    "\u{ea}",
    "e\u{301}",
    "\u{1f44d}",
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd}",
    "\u{645}\u{631}\u{62d}\u{628}\u{627}",
    "\u{a0}",
    "\u{3000}",
    "\u{200d}",
    "\u{200f}",
    "*",
    "**",
    "_",
    "~~",
    "#",
    "# ",
    "> ",
    "- ",
    "+ ",
    "1. ",
    "1.",
    "2)",
    "---",
    "===",
    "`",
    "```",
    "[x](y)",
    "[",
    "]",
    "<b>",
    "<",
    "&amp;",
    "&",
    "\\",
    "|",
];

fn document(rng: &mut Rng) -> String {
    let mut text = rng.pick(&HEAD).to_owned();
    let count = 1 + rng.below(7);
    let parts: Vec<&str> = (0..count).map(|_| rng.pick(&FRAGMENTS)).collect();
    text.push_str(&parts.join("\n\n"));
    text.push('\n');
    text
}

/// One step of the writer: a key and where the caret or selection was.
struct Writer {
    blocks: Vec<Block>,
    selection: Selection,
    done: Vec<Change>,
    undone: Vec<Change>,
    log: String,
}

impl Writer {
    fn index_of(&self, cursor: Cursor) -> usize {
        self.blocks
            .iter()
            .position(|block| block.id == cursor.block)
            .expect("the caret is in a block")
    }

    fn apply(&mut self, edit: Edit, structural: bool) -> Result<(), String> {
        let before = self.blocks.clone();
        let wanted = self.selection;
        let summary = |blocks: &[Block]| {
            blocks
                .iter()
                .map(|b| format!("{:?}:{:?}", b.kind(), b.text()))
                .collect::<Vec<_>>()
        };
        self.log = format!(
            "{} change at {} removed {:?} inserted {:?}",
            self.log,
            edit.change.at,
            summary(&edit.change.removed),
            summary(&edit.change.inserted)
        );
        edit.change
            .apply(&mut self.blocks)
            .expect("an edit applies to the blocks it was made from");
        untouched_blocks_keep_their_state(&before, &self.blocks, wanted, structural)
            .map_err(|why| format!("{why}; {}", self.log))?;
        let anchor = Point {
            index: self.index_of(edit.anchor),
            byte: edit.anchor.byte,
        };
        let head = Point {
            index: self.index_of(edit.head),
            byte: edit.head.byte,
        };
        self.selection = Selection { anchor, head };
        self.done.push(edit.change);
        self.undone.clear();
        Ok(())
    }

    /// A random place: a block and a grapheme boundary of its text.
    fn place(&self, rng: &mut Rng) -> Point {
        if self.blocks.is_empty() {
            return Point { index: 0, byte: 0 };
        }
        let index = rng.below(self.blocks.len());
        let stops = boundaries(self.blocks[index].text());
        Point {
            index,
            byte: stops[rng.below(stops.len())],
        }
    }

    fn step(&mut self, rng: &mut Rng) -> Result<(), String> {
        let key = rng.below(21);
        let selection = self.selection;
        self.log = format!(
            "key {key} at {selection:?} in {:?}",
            self.blocks
                .iter()
                .map(|b| b.text().to_owned())
                .collect::<Vec<_>>()
        );
        let edit = match key {
            0..=4 => {
                let text = rng.pick(&TYPED);
                let flags = [None, None, Some(MarkFlags::BOLD), Some(MarkFlags::NONE)];
                edit::splice(&self.blocks, selection, text, flags[rng.below(4)])
            }
            5 => edit::enter(&self.blocks, selection),
            6 => edit::soft_break(&self.blocks, selection),
            7 => edit::backspace(&self.blocks, selection),
            8 => edit::delete_forward(&self.blocks, selection),
            9 => edit::delete_word_back(&self.blocks, selection),
            10 => edit::delete_word_forward(&self.blocks, selection),
            11 => edit::indent(&self.blocks, selection),
            12 => edit::outdent(&self.blocks, selection),
            13 => {
                let flag = [MarkFlags::BOLD, MarkFlags::ITALIC, MarkFlags::STRIKE][rng.below(3)];
                edit::toggle_mark(&self.blocks, selection, flag)
            }
            14 => edit::splice(&self.blocks, selection, "", None),
            15 => {
                // Undo.
                if let Some(change) = self.done.pop() {
                    change
                        .unapply(&mut self.blocks)
                        .expect("undo finds the blocks it made");
                    self.selection = self.clamped(self.selection);
                    self.undone.push(change);
                }
                return Ok(());
            }
            16 => {
                if let Some(change) = self.undone.pop() {
                    change
                        .apply(&mut self.blocks)
                        .expect("redo finds the blocks undo made");
                    self.selection = self.clamped(self.selection);
                    self.done.push(change);
                }
                return Ok(());
            }
            _ => {
                // Move the caret, or select.
                let head = self.place(rng);
                let anchor = if rng.below(3) == 0 {
                    self.place(rng)
                } else {
                    head
                };
                self.selection = Selection { anchor, head };
                return Ok(());
            }
        };
        if let Some(edit) = edit {
            // These keys may change how list items follow each other, or how
            // many blocks there are; the others change the blocks of the
            // selection and nothing else.
            let structural = matches!(key, 5 | 7..=12)
                || edit.change.removed.len() != edit.change.inserted.len();
            self.apply(edit, structural)?;
        }
        Ok(())
    }

    /// A place that still exists after blocks came and went.
    fn clamped(&self, selection: Selection) -> Selection {
        let fix = |point: Point| {
            if self.blocks.is_empty() {
                return Point { index: 0, byte: 0 };
            }
            let index = point.index.min(self.blocks.len() - 1);
            let text = self.blocks[index].text();
            let mut byte = point.byte.min(text.len());
            while !text.is_char_boundary(byte) {
                byte -= 1;
            }
            let byte = boundaries(text)
                .into_iter()
                .rev()
                .find(|&stop| stop <= byte)
                .unwrap_or(0);
            Point { index, byte }
        };
        Selection {
            anchor: fix(selection.anchor),
            head: fix(selection.head),
        }
    }
}

/// What a key may change is the blocks of the selection, and for a key that
/// joins, splits, indents or removes, the block before and after them and the
/// list run they stand in. Every other block keeps its id, revision, kind,
/// depth, text and marks. This compares the blocks before the key with the
/// blocks after it, never with a reload.
fn untouched_blocks_keep_their_state(
    before: &[Block],
    after: &[Block],
    selection: Selection,
    structural: bool,
) -> Result<(), String> {
    let (first, last) = (
        selection.anchor.index.min(selection.head.index),
        selection.anchor.index.max(selection.head.index),
    );
    let is_item = |block: &Block| matches!(block.kind(), BlockKind::ListItem { .. });
    let (zone_start, zone_end) = if structural {
        // Taking a block away can make the list before it and the list after
        // it one run, so the zone reaches two blocks past the selection.
        let mut end = (last + 2).min(before.len().saturating_sub(1));
        if before.get(end).is_some_and(is_item) {
            while end + 1 < before.len() && is_item(&before[end + 1]) {
                end += 1;
            }
        }
        (first.saturating_sub(1), end)
    } else {
        (first, last)
    };
    if !structural && before.len() != after.len() {
        return Err("a key that only changes the selection changed the block count".to_owned());
    }
    for (index, block) in before.iter().enumerate() {
        if (zone_start..=zone_end).contains(&index) {
            continue;
        }
        match after.iter().find(|other| other.id == block.id) {
            Some(now) if now == block => {}
            Some(now) => {
                return Err(format!(
                    "block {index} {:?} was outside {zone_start}..={zone_end} and is now {:?}                      (kind {:?}, rev {}, was kind {:?}, rev {})",
                    block.text(),
                    now.text(),
                    now.kind(),
                    now.rev(),
                    block.kind(),
                    block.rev()
                ));
            }
            None => return Err(format!("block {index} was outside the zone and is gone")),
        }
    }
    Ok(())
}

/// Every place of a text: the start, each cluster start and the end.
fn boundaries(text: &str) -> Vec<usize> {
    let mut stops = vec![0];
    stops.extend(grapheme_starts(text));
    stops.push(text.len());
    stops.dedup();
    stops
}

fn is_blank(ch: char) -> bool {
    ch == ' ' || ch == '\t'
}

/// A block as it is compared: its kind, its text with the blanks at the edges
/// of each line gone, and the flags of every character that is not whitespace.
#[derive(Debug, Clone)]
struct Shape {
    kind: BlockKind,
    lines: Vec<String>,
    /// For each non-whitespace character, with the flags it carries and the
    /// flags it may lose (difference 6).
    marks: Vec<(char, u8, u8)>,
}

fn flags_bits(flags: MarkFlags) -> u8 {
    [MarkFlags::BOLD, MarkFlags::ITALIC, MarkFlags::STRIKE]
        .iter()
        .enumerate()
        .map(|(bit, flag)| u8::from(flags.contains(*flag)) << bit)
        .sum()
}

/// Whether a cluster is punctuation or a symbol: no letter, number or blank.
fn is_punctuation(cluster: &str) -> bool {
    cluster
        .chars()
        .all(|ch| !ch.is_alphanumeric() && !ch.is_whitespace())
}

/// The byte offsets of the characters that are punctuation at the start or at
/// the end of the run of a mark, once the whitespace at its ends is taken
/// off: the characters whose mark Markdown may refuse.
fn edge_punctuation(text: &str, range: std::ops::Range<usize>) -> Vec<usize> {
    let run = &text[range.clone()];
    let lead = run.len() - run.trim_start().len();
    let trail = run.len() - run.trim_end().len();
    if lead == run.len() {
        return Vec::new();
    }
    let (start, end) = (range.start + lead, range.end - trail);
    let inner = &text[start..end];
    let stops = boundaries(inner);
    let clusters: Vec<(usize, usize)> = stops.windows(2).map(|pair| (pair[0], pair[1])).collect();
    let mut edge = Vec::new();
    for &(from, to) in &clusters {
        if !is_punctuation(&inner[from..to]) {
            break;
        }
        edge.extend(start + from..start + to);
    }
    for &(from, to) in clusters.iter().rev() {
        if !is_punctuation(&inner[from..to]) {
            break;
        }
        edge.extend(start + from..start + to);
    }
    edge
}

fn shape(block: &Block) -> Shape {
    let text = block.text();
    let mut marks = Vec::new();
    let edge: Vec<(usize, MarkFlags)> = block
        .marks()
        .iter()
        .flat_map(|mark| {
            edge_punctuation(text, mark.range.clone())
                .into_iter()
                .map(|at| (at, mark.flags))
        })
        .collect();
    for (at, ch) in text.char_indices() {
        // Markdown puts a space at the edge of a styled run outside of it, so a
        // style on a space of any kind is not compared (difference 5).
        if ch.is_whitespace() {
            continue;
        }
        let flags = block
            .marks()
            .iter()
            .find(|mark| mark.range.contains(&at))
            .map_or(MarkFlags::NONE, |mark| mark.flags);
        let loses = edge
            .iter()
            .filter(|(place, _)| *place == at)
            .fold(0, |all, (_, flags)| all | flags_bits(*flags));
        marks.push((ch, flags_bits(flags), loses));
    }
    let lines: Vec<String> = if block.kind() == BlockKind::RawPassthrough {
        // Source text is compared as it is, but for the empty lines at its ends.
        let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
        while lines.last().is_some_and(|line| line.chars().all(is_blank)) {
            lines.pop();
        }
        while lines.first().is_some_and(|line| line.chars().all(is_blank)) {
            lines.remove(0);
        }
        lines
    } else {
        let mut lines: Vec<String> = text
            .split('\n')
            .map(|line| line.trim_matches(is_blank).to_owned())
            .collect();
        lines.retain(|line| !line.is_empty());
        lines
    };
    Shape {
        kind: block.kind(),
        lines,
        marks,
    }
}

/// Whether `have` is `wanted`, with the marks that difference 6 lets go.
fn same(wanted: &Shape, have: &Shape) -> bool {
    wanted.kind == have.kind
        && wanted.lines == have.lines
        && wanted.marks.len() == have.marks.len()
        && wanted
            .marks
            .iter()
            .zip(&have.marks)
            .all(|((ch, flags, loses), (other, got, _))| {
                ch == other && got & !flags == 0 && (flags & !got) & !loses == 0
            })
}

/// Whether a mark of `wanted` is not in `have`: difference 6 was needed.
fn lost_a_mark(wanted: &Shape, have: &Shape) -> bool {
    wanted
        .marks
        .iter()
        .zip(&have.marks)
        .any(|((_, flags, _), (_, got, _))| flags & !got != 0)
}

fn is_empty(block: &Block) -> bool {
    block.kind() != BlockKind::SceneDivider
        && !matches!(block.kind(), BlockKind::ListItem { .. })
        && block.text().chars().all(|c| is_blank(c) || c == '\n')
}

/// What `source` reads as: the blocks of a scene file that holds only it.
fn read_as(source: &str) -> Vec<Block> {
    SceneDoc::parse(&format!("\n{source}\n"))
        .expect("a body parses")
        .blocks
}

/// The lines the writer may add to close what source text leaves open.
const CLOSERS: [&str; 10] = [
    "```",
    "~~~",
    "-->",
    "?>",
    "]]>",
    ">",
    "</pre>",
    "</script>",
    "</style>",
    "</textarea>",
];

/// Whether a block holding `source` takes a paragraph after it into itself.
fn takes_in_what_follows(source: &str) -> bool {
    let read = read_as(&format!("{source}\n\nzz"));
    !matches!(
        read.last(),
        Some(last) if last.kind() == BlockKind::Paragraph && last.text() == "zz"
    )
}

/// The source text as it reads once the writer has closed what it leaves open
/// (difference 7): the source and a closing line, or the source.
fn with_closing_line(source: &str) -> String {
    if !takes_in_what_follows(source) {
        return source.to_owned();
    }
    let longest = |fence: char| {
        source
            .split(|ch| ch != fence)
            .map(str::len)
            .max()
            .unwrap_or(0)
            .max(3)
    };
    let fences = ["`".repeat(longest('`')), "~".repeat(longest('~'))];
    for line in fences
        .iter()
        .map(String::as_str)
        .chain(CLOSERS.into_iter().skip(2))
    {
        let closed = format!("{source}\n{line}");
        if !takes_in_what_follows(&closed) {
            return closed;
        }
    }
    panic!("nothing closes {source:?}");
}

/// Whether the last of the shapes is a list item or the source of a list: the
/// reader keeps a list that comes straight after a list as source text.
fn after_a_list(shapes: &[Shape]) -> bool {
    shapes.last().is_some_and(list_shaped)
}

/// Whether a shape is a list item or source text that starts as a list.
fn list_shaped(shape: &Shape) -> bool {
    match shape {
        Shape {
            kind: BlockKind::ListItem { .. },
            ..
        } => true,
        Shape {
            kind: BlockKind::RawPassthrough,
            lines,
            ..
        } => lines.first().is_some_and(|line| {
            let line = line.trim_start_matches(' ');
            let digits = line.chars().take_while(char::is_ascii_digit).count();
            let rest = &line[digits..];
            let marker = if digits == 0 {
                rest.starts_with(['-', '+', '*'])
            } else {
                digits <= 9 && rest.starts_with(['.', ')'])
            };
            marker
                && rest[1.min(rest.len())..]
                    .chars()
                    .next()
                    .is_none_or(|ch| ch == ' ' || ch == '\t')
        }),
        _ => false,
    }
}

/// The blocks a reload must give for `blocks`: nothing for an empty block that
/// is not a list item, the blocks an edited raw block reads as, and list items
/// numbered, nested and of one kind as the reader finds them, with two lists
/// that have only an empty block between them as one.
fn expected(blocks: &[Block]) -> Vec<Shape> {
    let mut flat: Vec<Shape> = Vec::new();
    // Whether an empty block that is not written stands after the last item.
    let mut gap = false;
    for block in blocks {
        if is_empty(block) {
            gap = flat
                .last()
                .is_some_and(|last| matches!(last.kind, BlockKind::ListItem { .. }));
            continue;
        }
        if matches!(block.kind(), BlockKind::ListItem { .. }) && gap {
            // Difference 8: two lists with an empty block between them.
            used(8);
        }
        gap = false;
        if block.kind() != BlockKind::RawPassthrough {
            flat.push(shape(block));
            continue;
        }
        let source = block.text().trim_matches('\n');
        if block.rev() != 0 {
            // Difference 4 and 7.
            let closed = with_closing_line(source);
            if closed != source {
                used(7);
            }
            flat.extend(read_as(&closed).iter().map(shape));
        } else if after_a_list(&flat) {
            // A list straight after a list is kept as it is, source text.
            flat.push(shape(block));
        } else {
            // Source text that was read as it was because of what stood in
            // front of it reads as what it is when nothing does.
            flat.extend(read_as(source).iter().map(shape));
        }
    }
    let mut previous: Option<u8> = None;
    let mut ordered_at: Vec<Option<bool>> = Vec::new();
    let mut number_at: Vec<Option<u64>> = Vec::new();
    let mut kept: Vec<Shape> = Vec::new();
    for mut shape in flat {
        if let BlockKind::ListItem {
            ordered,
            index,
            depth,
        } = shape.kind
        {
            let depth = depth.min(previous.map_or(0, |above| above + 1)).min(2);
            if depth > 0 && previous == Some(depth - 1) && shape.lines.is_empty() {
                // Difference 9: nothing can write an empty item as the first
                // of a nested level, so it is not written; what was nested
                // under it is one level up by the clamp above.
                used(9);
                continue;
            }
            let level = usize::from(depth);
            ordered_at.truncate(level + 1);
            number_at.truncate(level + 1);
            ordered_at.resize(level + 1, None);
            number_at.resize(level + 1, None);
            let ordered = ordered_at[level].unwrap_or(ordered);
            let index = match number_at[level] {
                Some(last) => last + 1,
                None if ordered && level == 0 => index,
                None if ordered => 1,
                None => 0,
            };
            ordered_at[level] = Some(ordered);
            number_at[level] = Some(index);
            previous = Some(depth);
            shape.kind = BlockKind::ListItem {
                ordered,
                index,
                depth,
            };
        } else {
            previous = None;
            ordered_at.clear();
            number_at.clear();
        }
        kept.push(shape);
    }
    kept
}

/// Whether each of `wanted` is the one of `got` at its place, and nothing
/// more is in `got`.
fn same_blocks(wanted: &[Shape], got: &[Shape]) -> Result<(), String> {
    for (number, want) in wanted.iter().enumerate() {
        match got.get(number) {
            Some(have) if same(want, have) => {}
            other => {
                return Err(format!(
                    "block {number} reads back as {other:?}, wanted {want:?}"
                ));
            }
        }
    }
    if got.len() > wanted.len() {
        return Err(format!(
            "{} blocks more than were written: {:?}",
            got.len() - wanted.len(),
            &got[wanted.len()..]
        ));
    }
    Ok(())
}

/// The shapes cut into runs of list items and list-shaped source text, and
/// runs of everything else, in turn.
fn runs(shapes: &[Shape]) -> Vec<(bool, &[Shape])> {
    let mut runs = Vec::new();
    let mut start = 0;
    while start < shapes.len() {
        let kind = list_shaped(&shapes[start]);
        let length = shapes[start..]
            .iter()
            .take_while(|shape| list_shaped(shape) == kind)
            .count();
        runs.push((kind, &shapes[start..start + length]));
        start += length;
    }
    runs
}

/// Whether `got` has every non-blank character of `wanted` in order and, but
/// for those, only the characters a list is written with (difference 10).
fn only_list_marks_added(wanted: &[Shape], got: &[Shape]) -> bool {
    let chars = |shapes: &[Shape]| -> Vec<char> {
        shapes
            .iter()
            .flat_map(|shape| shape.lines.iter().flat_map(|line| line.chars()))
            .filter(|ch| !ch.is_whitespace())
            .collect()
    };
    let (wanted, got) = (chars(wanted), chars(got));
    let mut next = wanted.iter().peekable();
    for ch in got {
        if next.peek() == Some(&&ch) {
            next.next();
        } else if !(ch.is_ascii_digit() || "-+*.)\\_~".contains(ch)) {
            return false;
        }
    }
    next.peek().is_none()
}

/// Whether `reloaded` is what `blocks` reads back as, block for block, but for
/// the differences of the closed list.
fn reads_back(blocks: &[Block], reloaded: &[Block]) -> Result<(), String> {
    let wanted = expected(blocks);
    let got: Vec<Shape> = reloaded.iter().map(shape).collect();
    let exact = same_blocks(&wanted, &got);
    let mut loose = false;
    if let Err(why) = exact {
        // Difference 10 covers a run of list items and list-shaped source
        // text that stand next to each other, and nothing else.
        let (cut_wanted, cut_got) = (runs(&wanted), runs(&got));
        if cut_wanted.len() != cut_got.len() {
            return Err(why);
        }
        for ((is_list, want), (other, have)) in cut_wanted.into_iter().zip(cut_got) {
            if is_list != other {
                return Err(why);
            }
            if same_blocks(want, have).is_ok() {
                continue;
            }
            let raw = want
                .iter()
                .any(|shape| shape.kind == BlockKind::RawPassthrough);
            if is_list && want.len() > 1 && raw && only_list_marks_added(want, have) {
                loose = true;
            } else {
                return Err(why);
            }
        }
    }
    if loose {
        used(10);
    } else if wanted
        .iter()
        .zip(&got)
        .any(|(want, have)| lost_a_mark(want, have))
    {
        used(6);
    }
    Ok(())
}

/// Every non-blank character of the blocks, in order, is in the file in order.
fn all_words_in_file(blocks: &[Block], file: &str) -> Result<(), String> {
    let mut chars = file.chars().filter(|&c| !is_blank(c) && c != '\n');
    for block in blocks {
        for ch in block.text().chars().filter(|&c| !is_blank(c) && c != '\n') {
            if !chars.any(|c| c == ch) {
                return Err(format!("{ch:?} of the text is not in the file in order"));
            }
        }
    }
    Ok(())
}

fn check_normal_form(blocks: &[Block]) -> Result<(), String> {
    let mut previous: Option<&Block> = None;
    let mut depth: Option<u8> = None;
    for block in blocks {
        let text = block.text();
        let raw = block.kind() == BlockKind::RawPassthrough;
        if !raw {
            if text.starts_with('\n') || text.contains("\n\n") || text.ends_with("\n\n") {
                return Err(format!("breaks in {text:?}"));
            }
            if matches!(block.kind(), BlockKind::Heading(_)) && text.contains('\n') {
                return Err(format!("a break in the heading {text:?}"));
            }
        }
        if let Some(previous) = previous
            && block.kind() == BlockKind::Paragraph
            && previous.kind() == BlockKind::Paragraph
            && text.is_empty()
            && previous.text().is_empty()
        {
            return Err("two empty paragraphs next to each other".to_owned());
        }
        if let BlockKind::ListItem { depth: own, .. } = block.kind() {
            if own > depth.map_or(0, |above| above + 1) {
                return Err(format!("list item {text:?} is too deep"));
            }
            depth = Some(own);
        } else {
            depth = None;
        }
        for mark in block.marks() {
            if !(text.is_char_boundary(mark.range.start) && text.is_char_boundary(mark.range.end))
                || mark.range.end > text.len()
                || mark.range.is_empty()
            {
                return Err(format!("a mark {:?} in {text:?}", mark.range));
            }
        }
        if block
            .marks()
            .windows(2)
            .any(|pair| pair[0].range.end > pair[1].range.start)
        {
            return Err(format!("marks overlap in {text:?}"));
        }
        previous = Some(block);
    }
    Ok(())
}

fn run(rng: &mut Rng) -> Result<(), String> {
    USED.with(|used| used.set([false; 5]));
    let outcome = generated_document(rng);
    if outcome.is_ok() {
        USED.with(|used| {
            for (count, used) in NEEDED.iter().zip(used.get()) {
                count.fetch_add(usize::from(used), Ordering::Relaxed);
            }
        });
    }
    outcome
}

fn generated_document(rng: &mut Rng) -> Result<(), String> {
    let source = document(rng);
    // A generated file that is not a scene file (a first line of dashes with no
    // end) is not a case.
    let Ok(doc) = SceneDoc::parse(&source) else {
        return Ok(());
    };
    let start = doc.blocks.clone();
    let mut writer = Writer {
        blocks: doc.blocks.clone(),
        selection: Selection::caret(Point { index: 0, byte: 0 }),
        done: Vec::new(),
        undone: Vec::new(),
        log: String::new(),
    };
    for step in 0..STEPS {
        writer
            .step(rng)
            .map_err(|why| format!("after step {step}: {why}"))?;
        check_normal_form(&writer.blocks).map_err(|why| format!("after step {step}: {why}"))?;
        let head = writer.selection.head;
        if let Some(block) = writer.blocks.get(head.index)
            && !boundaries(block.text()).contains(&head.byte)
        {
            return Err(format!(
                "after step {step}: caret {head:?} is inside a cluster; {}",
                writer.log
            ));
        }
    }
    let edited = SceneDoc {
        frontmatter: doc.frontmatter.clone(),
        blocks: writer.blocks.clone(),
    };
    let file = edited.to_markdown().map_err(|error| error.to_string())?;
    let reloaded = SceneDoc::parse(&file).map_err(|error| format!("reload: {error}"))?;
    let second = reloaded.to_markdown().map_err(|error| error.to_string())?;
    if second != file {
        let blocks: Vec<String> = edited
            .blocks
            .iter()
            .map(|b| format!("{:?} {:?} rev {}", b.kind(), b.text(), b.rev()))
            .collect();
        let again: Vec<String> = reloaded
            .blocks
            .iter()
            .map(|b| format!("{:?} {:?}", b.kind(), b.text()))
            .collect();
        return Err(format!(
            "the second save differs:\n{file:?}\n{second:?}\nblocks {blocks:#?}\nreloaded {again:#?}"
        ));
    }
    all_words_in_file(&edited.blocks, &file)?;
    reads_back(&edited.blocks, &reloaded.blocks).map_err(|why| {
        let blocks: Vec<String> = edited
            .blocks
            .iter()
            .map(|b| format!("{:?} {:?}", b.kind(), b.text()))
            .collect();
        format!("{why}\nfile {file:?}\nblocks {blocks:#?}")
    })?;
    if reloaded.frontmatter.as_ref().map(|f| &f.meta) != doc.frontmatter.as_ref().map(|f| &f.meta) {
        return Err("the frontmatter changed".to_owned());
    }
    // Undo of every step gives back the start.
    while let Some(change) = writer.done.pop() {
        change
            .unapply(&mut writer.blocks)
            .map_err(|_| "an undo did not find its blocks".to_owned())?;
    }
    if writer.blocks != start {
        return Err("undoing every step does not give the starting blocks".to_owned());
    }
    Ok(())
}

#[test]
fn random_edit_sequences_write_and_read_back_as_the_same_words() {
    let mut failures = Vec::new();
    for seed in SEEDS {
        let mut rng = Rng(seed);
        for case in 0..DOCUMENTS_PER_SEED {
            let before = Rng(rng.0);
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&mut rng)));
            match outcome {
                Ok(Ok(())) => {}
                Ok(Err(why)) => failures.push(format!(
                    "seed {seed} case {case} (state {}): {why}",
                    before.0
                )),
                Err(_) => failures.push(format!(
                    "seed {seed} case {case} (state {}): panic",
                    before.0
                )),
            }
            if failures.len() >= 8 {
                break;
            }
        }
    }
    let needed: Vec<usize> = NEEDED.iter().map(|n| n.load(Ordering::Relaxed)).collect();
    println!(
        "{} documents; needing difference 6: {}, 7: {}, 8: {}, 9: {}, 10: {}",
        SEEDS.len() * DOCUMENTS_PER_SEED,
        needed[0],
        needed[1],
        needed[2],
        needed[3],
        needed[4]
    );
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
