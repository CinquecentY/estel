//! Markdown to scene.
//!
//! Only what the model can write back faithfully becomes a structured block.
//! Everything else, and any source text no block covers, is kept as
//! `RawPassthrough` with its exact text, so reading and saving never drops a
//! word.

use std::ops::Range;

use estel_io::frontmatter::{Frontmatter, split};
use estel_io::text::{is_blank, normalize};
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use super::write;
use crate::scene::{Block, BlockId, BlockKind, Mark, MarkFlags, SceneDoc, SceneError};

type Events<'a> = [(Event<'a>, Range<usize>)];

pub(crate) fn parse(raw: &str) -> Result<SceneDoc, SceneError> {
    let text = normalize(raw);
    let parts = split(&text)?;
    let frontmatter = parts.yaml.map(Frontmatter::parse).transpose()?;
    Ok(SceneDoc {
        frontmatter,
        blocks: body_blocks(parts.body),
    })
}

/// Whether `inline` (as written for `block`) is read back as the same text
/// and marks.
pub(crate) fn reads_back(inline: &str, block: &Block, heading: bool) -> bool {
    let source = if heading {
        format!("# {inline}")
    } else {
        inline.to_owned()
    };
    // Markdown cannot style the blanks at the edge of a run.
    let expected: Vec<Mark> = block
        .marks()
        .iter()
        .filter_map(|mark| {
            let run = &block.text()[mark.range.clone()];
            let lead = run.len() - run.trim_start().len();
            let trail = run.len() - run.trim_end().len();
            (lead < run.len()).then(|| Mark {
                range: mark.range.start + lead..mark.range.end - trail,
                flags: mark.flags,
            })
        })
        .collect();
    match body_blocks(&source).as_slice() {
        [read] => read.text() == block.text() && read.marks() == expected,
        _ => false,
    }
}

/// A block before it has an id.
struct Piece {
    kind: BlockKind,
    text: String,
    marks: Vec<Mark>,
}

pub(super) fn body_blocks(body: &str) -> Vec<Block> {
    let events: Vec<_> = Parser::new_ext(body, Options::ENABLE_STRIKETHROUGH)
        .into_offset_iter()
        .collect();
    let mut blocks: Vec<Block> = Vec::new();
    let mut next_id = 0;
    let mut push = |blocks: &mut Vec<Block>, piece: Piece, verbatim: Option<String>| {
        let mut block = Block::from_parts(BlockId(next_id), piece.kind, piece.text, piece.marks);
        if let Some(source) = verbatim {
            block.keep_source(source);
        }
        next_id += 1;
        blocks.push(block);
    };
    let raw = |source: &str| Piece {
        kind: BlockKind::RawPassthrough,
        text: source.to_owned(),
        marks: Vec::new(),
    };

    let mut covered = 0;
    let mut index = 0;
    let mut previous_was_list = false;
    while index < events.len() {
        let last = block_end(&events, index);
        let range = events[index].1.clone();
        let line_start = body[..range.start]
            .rfind('\n')
            .map_or(0, |newline| newline + 1)
            .max(covered);
        // Source that no block covers, such as a link reference definition.
        let gap = trim_blank_lines(&body[covered..line_start]);
        if !gap.is_empty() {
            push(&mut blocks, raw(gap), None);
        }
        // The parser's end offset can run over blank-only lines and over the
        // indentation of the next block (a list does), so the source ends at
        // the last line that holds something. Spaces and tabs at the end of
        // that line are the writer's text.
        let source = trim_trailing_blank_lines(&body[line_start..range.end]);
        let is_list = matches!(events[index].0, Event::Start(Tag::List(_)));
        match convert(&events[index..=last]) {
            Some(pieces) if is_list => {
                let items: Vec<Block> = pieces.iter().map(trial_block).collect();
                if previous_was_list || write::list(&items, false) != source {
                    push(&mut blocks, raw(source), None);
                } else {
                    for piece in pieces {
                        push(&mut blocks, piece, None);
                    }
                }
            }
            Some(mut pieces) => {
                let piece = pieces.remove(0);
                let verbatim = (write::canonical(&trial_block(&piece), false) != source)
                    .then(|| source.to_owned());
                push(&mut blocks, piece, verbatim);
            }
            None => push(&mut blocks, raw(source), None),
        }
        previous_was_list = is_list;
        covered = line_start + source.len();
        index = last + 1;
    }
    let tail = trim_blank_lines(&body[covered..]);
    if !tail.is_empty() {
        push(&mut blocks, raw(tail), None);
    }
    blocks
}

/// A block to compare with the source; its id does not matter.
fn trial_block(piece: &Piece) -> Block {
    Block::from_parts(
        BlockId(0),
        piece.kind,
        piece.text.clone(),
        piece.marks.clone(),
    )
}

/// Drops the blank lines in front and behind; see `trim_trailing_blank_lines`.
pub(super) fn trim_blank_lines(text: &str) -> &str {
    let mut rest = text;
    while let Some((line, after)) = rest.split_once('\n') {
        if !is_blank(line) {
            break;
        }
        rest = after;
    }
    trim_trailing_blank_lines(rest)
}

/// Drops the blank lines at the end, and the line end of the last line that
/// holds something. Only what Markdown counts as blank goes, and only whole
/// lines: a line of no-break spaces is text, and the spaces at the end of the
/// last line of words are kept.
fn trim_trailing_blank_lines(text: &str) -> &str {
    let mut rest = text;
    loop {
        rest = rest.trim_end_matches('\n');
        let line_start = rest.rfind('\n').map_or(0, |newline| newline + 1);
        if !is_blank(&rest[line_start..]) {
            return rest;
        }
        if line_start == 0 {
            return "";
        }
        rest = &rest[..line_start];
    }
}

/// The index of the last event of the top-level block that starts at `from`.
fn block_end(events: &Events, from: usize) -> usize {
    if !matches!(events[from].0, Event::Start(_)) {
        return from;
    }
    let mut depth = 0;
    for (index, (event, _)) in events.iter().enumerate().skip(from) {
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => {
                depth -= 1;
                if depth == 0 {
                    return index;
                }
            }
            _ => {}
        }
    }
    events.len() - 1
}

/// Turns the events of one top-level block into pieces, or `None` when the
/// block is not something the model writes back faithfully.
fn convert(events: &Events) -> Option<Vec<Piece>> {
    let inner = |from: usize, to: usize| inline(events[from..to].iter().map(|(event, _)| event));
    match &events[0].0 {
        Event::Rule => Some(vec![Piece {
            kind: BlockKind::SceneDivider,
            text: String::new(),
            marks: Vec::new(),
        }]),
        Event::Start(Tag::Paragraph) => {
            let (text, marks) = inner(1, events.len() - 1)?;
            Some(vec![Piece {
                kind: BlockKind::Paragraph,
                text,
                marks,
            }])
        }
        Event::Start(Tag::Heading { level, .. }) => {
            let level = match level {
                HeadingLevel::H1 => 1,
                HeadingLevel::H2 => 2,
                HeadingLevel::H3 => 3,
                _ => return None,
            };
            let (text, marks) = inner(1, events.len() - 1)?;
            if text.contains('\n') {
                return None;
            }
            Some(vec![Piece {
                kind: BlockKind::Heading(level),
                text,
                marks,
            }])
        }
        Event::Start(Tag::BlockQuote(_)) => {
            let body = &events[1..events.len() - 1];
            let single = matches!(
                (body.first(), body.last()),
                (
                    Some((Event::Start(Tag::Paragraph), _)),
                    Some((Event::End(TagEnd::Paragraph), _))
                )
            );
            if !single {
                return None;
            }
            let (text, marks) = inline(body[1..body.len() - 1].iter().map(|(event, _)| event))?;
            Some(vec![Piece {
                kind: BlockKind::Blockquote,
                text,
                marks,
            }])
        }
        Event::Start(Tag::List(_)) => {
            let mut pieces = Vec::new();
            list_at(events, 0, 0, &mut pieces)?;
            Some(pieces)
        }
        _ => None,
    }
}

/// Reads the list that starts at `events[from]` and the lists inside it, and
/// returns the index of its last event.
fn list_at(events: &Events, from: usize, depth: u8, pieces: &mut Vec<Piece>) -> Option<usize> {
    if depth > 2 {
        return None;
    }
    let Event::Start(Tag::List(start)) = &events[from].0 else {
        return None;
    };
    let mut number = start.unwrap_or(0);
    let mut at = from + 1;
    while !matches!(events[at].0, Event::End(TagEnd::List(_))) {
        if !matches!(events[at].0, Event::Start(Tag::Item)) {
            return None;
        }
        at += 1;
        let text_from = at;
        // The item's own text runs up to a nested list or the end of the item.
        while !matches!(
            events[at].0,
            Event::End(TagEnd::Item) | Event::Start(Tag::List(_))
        ) {
            at += 1;
        }
        let (text, marks) = inline(events[text_from..at].iter().map(|(event, _)| event))?;
        pieces.push(Piece {
            kind: BlockKind::ListItem {
                ordered: start.is_some(),
                index: number,
                depth,
            },
            text,
            marks,
        });
        if matches!(events[at].0, Event::Start(Tag::List(_))) {
            at = list_at(events, at, depth + 1, pieces)? + 1;
            if !matches!(events[at].0, Event::End(TagEnd::Item)) {
                return None;
            }
        }
        at += 1;
        number += 1;
    }
    Some(at)
}

/// The visible text and marks of inline events, or `None` when they hold
/// anything but text, line breaks, bold, italic and strikethrough.
fn inline<'a>(events: impl Iterator<Item = &'a Event<'a>>) -> Option<(String, Vec<Mark>)> {
    let mut text = String::new();
    let mut marks: Vec<Mark> = Vec::new();
    let mut open = [0_u32; 3];
    let flags = |open: &[u32; 3]| {
        [MarkFlags::BOLD, MarkFlags::ITALIC, MarkFlags::STRIKE]
            .into_iter()
            .zip(open)
            .filter(|(_, count)| **count > 0)
            .fold(MarkFlags::NONE, |all, (flag, _)| all | flag)
    };
    let mut add = |text: &mut String, piece: &str, open: &[u32; 3]| {
        let start = text.len();
        text.push_str(piece);
        let flags = flags(open);
        if flags.is_empty() || piece.is_empty() {
            return;
        }
        match marks.last_mut() {
            Some(last) if last.range.end == start && last.flags == flags => {
                last.range.end = text.len();
            }
            _ => marks.push(Mark {
                range: start..text.len(),
                flags,
            }),
        }
    };
    for event in events {
        match event {
            Event::Text(piece) => add(&mut text, piece, &open),
            Event::SoftBreak => add(&mut text, "\n", &open),
            Event::Start(Tag::Strong) => open[0] += 1,
            Event::Start(Tag::Emphasis) => open[1] += 1,
            Event::Start(Tag::Strikethrough) => open[2] += 1,
            Event::End(TagEnd::Strong) => open[0] -= 1,
            Event::End(TagEnd::Emphasis) => open[1] -= 1,
            Event::End(TagEnd::Strikethrough) => open[2] -= 1,
            _ => return None,
        }
    }
    Some((text, marks))
}
