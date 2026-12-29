//! What is pasted, as blocks: plain text cut into paragraphs, fenced code and
//! tables kept as source text, quotes and dashes tidied the way typed ones are,
//! and the lines of a pasted text that stand for a scene break.
//!
//! Where the blocks go is [`crate::edit::paste`].

mod html;

use std::ops::Range;

use estel_io::text::is_blank;

use crate::edit::{OpenQuotes, marks, quote_opens};
use crate::markdown::load::verbatim_runs;
use crate::scene::{Block, BlockId, BlockKind, Mark};

pub use html::sanitize_html;

/// What is pasted.
#[derive(Debug, Clone, Copy)]
pub enum PasteSource<'a> {
    /// Text and nothing else.
    Plain(&'a str),
    /// The HTML of the clipboard, read for bold, italic, strikethrough,
    /// headings, quotes, lists and scene breaks, and nothing else.
    Html(&'a str),
}

/// Whether pasted text is tidied as typed text is: straight quotes become
/// curly by where they stand and exactly two hyphens an em dash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tidy {
    Off,
    /// `before` is the character before the caret the first text block joins,
    /// and `open` the quotes its paragraph has open there
    /// ([`crate::edit::tidy_at`] reads both).
    On {
        before: Option<char>,
        open: OpenQuotes,
    },
}

/// Where tidying starts: the character before and the quotes open there.
#[derive(Debug, Clone, Copy, Default)]
struct Start {
    before: Option<char>,
    open: OpenQuotes,
}

/// The blocks of a paste, with placeholder ids. Fenced code and tables are
/// raw blocks with their exact text and are never tidied; the rest is
/// paragraphs, one for each line that holds something.
pub fn blocks(source: PasteSource, tidy: Tidy) -> Vec<Block> {
    match source {
        PasteSource::Plain(text) => plain_blocks(text, tidy),
        PasteSource::Html(html) => {
            let mut blocks = sanitize_html(html);
            if let Tidy::On { before, open } = tidy {
                let mut first = true;
                for block in &mut blocks {
                    if matches!(
                        block.kind(),
                        BlockKind::SceneDivider | BlockKind::RawPassthrough
                    ) {
                        continue;
                    }
                    let start = if first {
                        Start { before, open }
                    } else {
                        Start::default()
                    };
                    first = false;
                    *block = tidy_block(block, start);
                }
            }
            blocks
        }
    }
}

/// The text of a paste as it goes into a raw block: line ends are line feeds,
/// tabs stay, other control characters go, nothing else changes.
pub fn for_raw(text: &str) -> String {
    drop_controls(&line_feeds(text), true)
}

/// The text of blocks, one line each, for a raw block when the clipboard has no
/// plain text.
pub fn text_of(blocks: &[Block]) -> String {
    blocks
        .iter()
        .map(Block::text)
        .collect::<Vec<_>>()
        .join("\n")
}

/// How many words the pasted blocks hold by the app's count: markers are
/// left out, escaped ones count, scene breaks and break lines hold none.
pub fn words_of(pasted: &[Block]) -> usize {
    pasted
        .iter()
        .filter(|block| block.kind() != BlockKind::SceneDivider)
        .map(|block| crate::marker::words_outside_markers(block.text(), block.escaped()))
        .sum()
}

/// A paragraph of a paste whose text is a break line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BreakLine {
    /// Its index in the pasted blocks.
    pub index: usize,
}

/// The paragraphs that are a break line: three or more of one of `*`, `-`,
/// `_`, with blanks allowed anywhere and nothing else on the line.
pub fn break_lines(pasted: &[Block]) -> Vec<BreakLine> {
    pasted
        .iter()
        .enumerate()
        .filter(|(_, block)| block.kind() == BlockKind::Paragraph && is_break_line(block.text()))
        .map(|(index, _)| BreakLine { index })
        .collect()
}

fn is_break_line(text: &str) -> bool {
    let mut marks = text.chars().filter(|c| !matches!(c, ' ' | '\t'));
    let Some(first @ ('*' | '-' | '_')) = marks.next() else {
        return false;
    };
    let mut count = 1;
    for c in marks {
        if c != first {
            return false;
        }
        count += 1;
    }
    count >= 3
}

fn line_feeds(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push('\n');
            }
            '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}' => out.push('\n'),
            other => out.push(other),
        }
    }
    out
}

/// `text` without its control characters, except the line feed and, when
/// `keep_tabs`, the tab.
fn drop_controls(text: &str, keep_tabs: bool) -> String {
    text.chars()
        .filter(|&c| !c.is_control() || c == '\n' || (keep_tabs && c == '\t'))
        .collect()
}

fn placeholder(index: usize, kind: BlockKind, text: String) -> Block {
    Block::new(BlockId(index as u64), kind, text)
}

fn plain_blocks(text: &str, tidy: Tidy) -> Vec<Block> {
    let text = line_feeds(text);
    let mut out: Vec<Block> = Vec::new();
    let mut at = 0;
    for run in verbatim_runs(&text) {
        lines(&text[at..run.start], &mut out, tidy);
        let raw = drop_controls(&text[run.clone()], true);
        out.push(placeholder(out.len(), BlockKind::RawPassthrough, raw));
        at = run.end;
    }
    lines(&text[at..], &mut out, tidy);
    out
}

/// Adds a paragraph for each line of `text` that holds something. Only the
/// first block of the paste has a character before it.
fn lines(text: &str, out: &mut Vec<Block>, tidy: Tidy) {
    for line in text.split('\n') {
        let line = line.trim_matches('\t').replace('\t', " ");
        let line = drop_controls(&line, false);
        if is_blank(&line) {
            continue;
        }
        let line = match tidy {
            Tidy::On { before, open } => {
                let start = if out.is_empty() {
                    Start { before, open }
                } else {
                    Start::default()
                };
                tidy_text(&line, start)
            }
            Tidy::Off => line,
        };
        out.push(placeholder(out.len(), BlockKind::Paragraph, line));
    }
}

/// `text` with the replacements of [`tidy_ranges`] made.
fn tidy_text(text: &str, start: Start) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (range, with) in tidy_ranges(text, start) {
        out.push_str(&text[at..range.start]);
        out.push_str(with);
        at = range.end;
    }
    out.push_str(&text[at..]);
    out
}

/// The places of `text` that tidying changes, in order: a straight quote is
/// opening or closing as a typed one is, by the character before it and the
/// quotes open in the paragraph (`start` for the first character), and a run
/// of exactly two hyphens is an em dash.
fn tidy_ranges(text: &str, start: Start) -> Vec<(Range<usize>, &'static str)> {
    let mut found = Vec::new();
    let mut previous = start.before;
    let mut open = start.open;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let next = chars.peek().map(|&(_, next)| next);
        match c {
            '"' | '\'' => {
                let with = match (c, quote_opens(c, previous, open)) {
                    ('"', true) => "\u{201C}",
                    ('"', false) => "\u{201D}",
                    (_, true) => "\u{2018}",
                    (_, false) => "\u{2019}",
                };
                found.push((at..at + 1, with));
                let curly = with.chars().next();
                if let Some(curly) = curly {
                    open.pass(previous, curly, next);
                }
                previous = curly;
            }
            '-' => {
                let mut end = at + 1;
                while let Some(&(next, '-')) = chars.peek() {
                    end = next + 1;
                    chars.next();
                }
                if end - at == 2 {
                    found.push((at..end, "\u{2014}"));
                    previous = Some('\u{2014}');
                } else {
                    previous = Some('-');
                }
            }
            other => {
                open.pass(previous, other, next);
                previous = Some(other);
            }
        }
    }
    found
}

/// A block with the replacements of tidying made in its text, the marks of
/// the rest staying where they are and the new character taking the marks of
/// the first one it replaces.
fn tidy_block(block: &Block, start: Start) -> Block {
    let ranges = tidy_ranges(block.text(), start);
    if ranges.is_empty() {
        return block.clone();
    }
    let mut text = block.text().to_owned();
    let mut found: Vec<Mark> = block.marks().to_vec();
    for (range, with) in ranges.into_iter().rev() {
        let len = text.len();
        let flags = marks::flags_before(&found, range.start + 1);
        found = marks::replace(len, &found, range.clone(), with.len(), flags);
        text.replace_range(range, with);
    }
    Block::from_parts(block.id, block.kind(), text, found)
}
