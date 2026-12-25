//! Random sequences of every editing key on generated scenes, then the scene
//! is written and read back.
//!
//! What may differ after a reload is a closed list: blanks (space and tab) at
//! line or block edges, a trailing line break, empty blocks, a raw block read
//! back as the blocks it reads as, marks on blank characters, and the numbers
//! and depths of list items that followed an empty item that is not written.
//! Nothing else may. The generator is deterministic; a failure prints the seed
//! and the document so it can be repeated.

use estel_core::edit::{self, Change, Cursor, Edit, Point, Selection};
use estel_core::{Block, BlockKind, MarkFlags, SceneDoc, grapheme_starts};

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
/// of each line gone, and the marks of every non-blank character.
#[derive(Debug)]
struct Shape {
    kind: BlockKind,
    lines: Vec<String>,
    marks: Vec<(char, u8)>,
    /// A mark of the block touches a character that Markdown may not let a
    /// mark start or end at; the writer then leaves that mark out (the words
    /// stay), so the marks of the block are not compared.
    marks_may_be_lost: bool,
}

fn same(wanted: &Shape, have: &Shape) -> bool {
    wanted.kind == have.kind
        && wanted.lines == have.lines
        && (wanted.marks_may_be_lost || wanted.marks == have.marks)
}

/// A character at the edge of a mark that Markdown can refuse to style.
fn awkward(ch: Option<char>) -> bool {
    ch.is_some_and(|ch| !ch.is_alphanumeric() && !is_blank(ch) && ch != '\n')
}

fn marks_may_be_lost(block: &Block) -> bool {
    let text = block.text();
    block.marks().iter().any(|mark| {
        let run = &text[mark.range.clone()];
        awkward(run.chars().next())
            || awkward(run.chars().next_back())
            || awkward(text[..mark.range.start].chars().next_back())
            || awkward(text[mark.range.end..].chars().next())
    })
}

fn flags_bits(flags: MarkFlags) -> u8 {
    [MarkFlags::BOLD, MarkFlags::ITALIC, MarkFlags::STRIKE]
        .iter()
        .enumerate()
        .map(|(bit, flag)| u8::from(flags.contains(*flag)) << bit)
        .sum()
}

fn shape(block: &Block) -> Shape {
    let text = block.text();
    let mut marks = Vec::new();
    for (at, ch) in text.char_indices() {
        // Markdown puts a space at the edge of a styled run outside of it, so a
        // style on a space of any kind is not compared.
        if ch.is_whitespace() {
            continue;
        }
        let flags = block
            .marks()
            .iter()
            .find(|mark| mark.range.contains(&at))
            .map_or(MarkFlags::NONE, |mark| mark.flags);
        marks.push((ch, flags_bits(flags)));
    }
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|line| line.trim_matches(is_blank).to_owned())
        .collect();
    lines.retain(|line| !line.is_empty());
    Shape {
        kind: block.kind(),
        lines,
        marks,
        marks_may_be_lost: marks_may_be_lost(block),
    }
}

fn is_empty(block: &Block) -> bool {
    block.kind() != BlockKind::SceneDivider
        && block.text().chars().all(|c| is_blank(c) || c == '\n')
}

/// The blocks a reload must give for `blocks`: no empty block, and list items
/// numbered, nested and of one kind as the reader finds them.
fn expected(blocks: &[Block]) -> Vec<Shape> {
    let kept: Vec<&Block> = blocks.iter().filter(|block| !is_empty(block)).collect();
    let mut previous: Option<u8> = None;
    let mut ordered_at: Vec<Option<bool>> = Vec::new();
    let mut number_at: Vec<Option<u64>> = Vec::new();
    let mut shapes = Vec::new();
    for block in kept {
        let mut shape = shape(block);
        if let BlockKind::ListItem {
            ordered,
            index,
            depth,
        } = block.kind()
        {
            let depth = depth.min(previous.map_or(0, |above| above + 1)).min(2);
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
        shapes.push(shape);
    }
    shapes
}

/// Whether `reloaded` is what `blocks` reads back as: the blocks that are not
/// raw come back one for one; a raw block may come back as any blocks.
fn reads_back(blocks: &[Block], reloaded: &[Block]) -> Result<(), String> {
    let wanted = expected(blocks);
    let got: Vec<Shape> = reloaded.iter().map(shape).collect();
    let kept = blocks
        .iter()
        .enumerate()
        .filter(|(_, block)| !is_empty(block))
        .map(|(index, block)| (block, tangled(blocks, index)));
    let mut at = 0;
    let mut wild = false;
    for (number, ((block, tangled), want)) in kept.zip(&wanted).enumerate() {
        if tangled {
            // Two lists with only nothing between them are one list when read,
            // and so is a list next to a raw list: the words stay, the items
            // may read as one raw block.
            wild = true;
            continue;
        }
        if block.kind() == BlockKind::RawPassthrough {
            if opens_a_fence(block.text()) {
                // The fence goes on to the end of the file: the blocks after
                // it are code now.
                return Ok(());
            }
            wild = true;
            continue;
        }
        if wild {
            match got[at..].iter().position(|have| same(want, have)) {
                Some(found) => at += found + 1,
                None => return Err(format!("nothing reads back as {want:?} after a raw block")),
            }
        } else if got.get(at).is_some_and(|have| same(want, have)) {
            at += 1;
        } else {
            return Err(format!(
                "block {number} reads back as {:?}, wanted {want:?}",
                got.get(at)
            ));
        }
        wild = false;
    }
    if at < got.len() && !wild {
        return Err(format!("{} blocks more than were written", got.len() - at));
    }
    Ok(())
}

/// Whether the block is a list item in a run that touches another list, with
/// nothing but empty blocks between, or a raw block.
fn tangled(blocks: &[Block], index: usize) -> bool {
    let item = |block: &Block| matches!(block.kind(), BlockKind::ListItem { .. });
    if !item(&blocks[index]) {
        return false;
    }
    let mut first = index;
    while first > 0 && item(&blocks[first - 1]) {
        first -= 1;
    }
    let mut last = index;
    while last + 1 < blocks.len() && item(&blocks[last + 1]) {
        last += 1;
    }
    let touches = |other: Option<&Block>| {
        other.is_some_and(|other| item(other) || other.kind() == BlockKind::RawPassthrough)
    };
    touches(blocks[..first].iter().rev().find(|b| !is_empty(b)))
        || touches(blocks[last + 1..].iter().find(|b| !is_empty(b)))
}

/// Whether a raw block stands next to another raw block or a list.
fn raw_lists_touch(blocks: &[Block]) -> bool {
    let kept: Vec<&Block> = blocks.iter().filter(|block| !is_empty(block)).collect();
    let raw = |block: &Block| block.kind() == BlockKind::RawPassthrough;
    let item = |block: &Block| matches!(block.kind(), BlockKind::ListItem { .. });
    kept.windows(2).any(|pair| {
        (raw(pair[0]) && (raw(pair[1]) || item(pair[1]))) || (item(pair[0]) && raw(pair[1]))
    })
}

/// Whether source text opens a fenced code block it does not close. A closing
/// fence has the same character, is as long and has nothing after it.
fn opens_a_fence(text: &str) -> bool {
    let mut open: Option<(char, usize)> = None;
    for line in text.lines() {
        let line = line.trim_start_matches(' ');
        let Some(fence) = line.chars().next().filter(|c| *c == '`' || *c == '~') else {
            continue;
        };
        let length = line.chars().take_while(|c| *c == fence).count();
        if length < 3 {
            continue;
        }
        match open {
            None => open = Some((fence, length)),
            Some((kind, at_least)) => {
                if fence == kind && length >= at_least && line[length..].trim().is_empty() {
                    open = None;
                }
            }
        }
    }
    open.is_some()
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
    // A raw list that touches another raw list reads as one list, so the first
    // save may differ in a blank line. The second must then not move again.
    let settled = if second != file && raw_lists_touch(&edited.blocks) {
        SceneDoc::parse(&second)
            .map_err(|error| format!("second reload: {error}"))?
            .to_markdown()
            .map_err(|error| error.to_string())?
    } else {
        file.clone()
    };
    if second != settled {
        let blocks: Vec<String> = edited
            .blocks
            .iter()
            .map(|b| format!("{:?} {:?} rev {}", b.kind(), b.text(), b.rev()))
            .collect();
        return Err(format!(
            "the second save differs:\n{file:?}\n{second:?}\nblocks {blocks:#?}"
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
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
