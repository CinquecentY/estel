//! Markdown to scene.
//!
//! Only what the model can write back faithfully becomes a structured block.
//! Everything else, and any source text no block covers, is kept as
//! `RawPassthrough` with its exact text, so reading and saving never drops a
//! word.

use std::ops::Range;

use estel_io::frontmatter::{Frontmatter, split};
use estel_io::text::{is_blank, normalize};
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd};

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
    let mut expected: Vec<Mark> = Vec::new();
    for mark in block.marks() {
        let run = &block.text()[mark.range.clone()];
        let lead = run.len() - run.trim_start().len();
        let trail = run.len() - run.trim_end().len();
        if lead == run.len() {
            continue;
        }
        let range = mark.range.start + lead..mark.range.end - trail;
        // The reader gives one mark for two that touch and have the same flags.
        match expected.last_mut() {
            Some(last) if last.range.end == range.start && last.flags == mark.flags => {
                last.range.end = range.end;
            }
            _ => expected.push(Mark {
                range,
                flags: mark.flags,
            }),
        }
    }
    // What is read here is only compared with blocks as written plain: no
    // form of writing is tried again inside.
    match read_with_definitions(&source, false).as_slice() {
        [read] => read.text() == block.text() && read.marks() == expected,
        _ => false,
    }
}

/// The one block `inline` (as written for a block) is read as, with the text
/// and the marks the reader finds, none of them added to or left out.
pub(crate) fn read_inline(inline: &str, heading: bool) -> Option<Block> {
    let source = if heading {
        format!("# {inline}")
    } else {
        inline.to_owned()
    };
    match read_with_definitions(&source, false).as_slice() {
        [read] => Some(read.clone()),
        _ => None,
    }
}

/// A block before it has an id.
struct Piece {
    kind: BlockKind,
    text: String,
    marks: Vec<Mark>,
    /// Where the escaped markers start in `text`.
    escaped: Vec<usize>,
    /// The sign a list item is written with.
    sign: Option<char>,
}

pub(super) fn body_blocks(body: &str) -> Vec<Block> {
    read_with_definitions(body, true)
}

/// What the reader compares with how a block is written knows of no
/// definitions but those of the text it reads: a first look finds them (they
/// are source text), and a second read goes with them when there are any.
/// With `check` off, the forms of writing that need the reader are not tried.
fn read_with_definitions(body: &str, check: bool) -> Vec<Block> {
    let first = read_blocks(body, &write::Defined::none(), check);
    let defined = write::Defined::of(&first);
    if defined.is_empty() {
        return first;
    }
    read_blocks(body, &defined, check)
}

/// Whether the writer gives `source` for a block: plain, which is how almost
/// everything is written, or, with `check` on, with the marks tried against
/// the reader.
fn is_written_as(source: &str, check: bool, write: impl Fn(bool) -> String) -> bool {
    write(false) == source || (check && write(true) == source)
}

fn read_blocks(body: &str, defined: &write::Defined, check: bool) -> Vec<Block> {
    let events: Vec<_> = Parser::new_ext(body, Options::ENABLE_STRIKETHROUGH)
        .into_offset_iter()
        .collect();
    let mut blocks: Vec<Block> = Vec::new();
    let mut next_id = 0;
    let mut push = |blocks: &mut Vec<Block>, piece: Piece, verbatim: Option<String>| {
        let mut block = Block::from_parts(BlockId(next_id), piece.kind, piece.text, piece.marks)
            .with_escaped(piece.escaped)
            .with_list_sign(piece.sign);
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
        escaped: Vec::new(),
        sign: None,
    };

    let mut covered = 0;
    let mut index = 0;
    let mut previous_was_list = false;
    // The kind of the list just before, when it was read as items.
    let mut previous_items: Option<bool> = None;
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
            // A block of its own stands between this block and the one
            // before it, so a list here does not follow a list straight.
            previous_was_list = false;
            previous_items = None;
        }
        // The parser's end offset can run over blank-only lines and over the
        // indentation of the next block (a list does), so the source ends at
        // the last line that holds something. Spaces and tabs at the end of
        // that line are the writer's text.
        let source = trim_trailing_blank_lines(&body[line_start..range.end]);
        let is_list = matches!(events[index].0, Event::Start(Tag::List(_)));
        let ordered = matches!(events[index].0, Event::Start(Tag::List(Some(_))));
        let mut items_now: Option<bool> = None;
        match convert(&events[index..=last], body) {
            Some(pieces) if is_list => {
                let items: Vec<Block> = pieces.iter().map(trial_block).collect();
                // A list straight after a list is source text, unless the
                // list before it was items of the other kind: then it is a
                // list of its own, as the writer parts them. (A list of the
                // same kind straight after a list has another sign, and the
                // writer runs items of one kind together.)
                let follows_other_kind = previous_items == Some(!ordered);
                if (previous_was_list && !follows_other_kind)
                    || !is_written_as(source, check, |tried| write::list(&items, tried, defined))
                {
                    push(&mut blocks, raw(source), None);
                } else {
                    items_now = Some(ordered);
                    for piece in pieces {
                        push(&mut blocks, piece, None);
                    }
                }
            }
            Some(mut pieces) => {
                let piece = pieces.remove(0);
                let trial = trial_block(&piece);
                // A block is kept as it is read when it is not written the same
                // way, and also when the way it is written depends on the
                // definitions in the file: a definition taken out later must not
                // change a block that was not edited.
                let written_as_read = |defined: &write::Defined| {
                    is_written_as(source, check, |tried| {
                        write::canonical(&trial, tried, defined)
                    })
                };
                let verbatim = (!written_as_read(defined)
                    || (!defined.is_empty() && !written_as_read(&write::Defined::none())))
                .then(|| source.to_owned());
                push(&mut blocks, piece, verbatim);
            }
            None => push(&mut blocks, raw(source), None),
        }
        previous_was_list = is_list;
        previous_items = items_now;
        covered = line_start + source.len();
        index = last + 1;
    }
    let tail = trim_blank_lines(&body[covered..]);
    if !tail.is_empty() {
        push(&mut blocks, raw(tail), None);
    }
    blocks
}

/// The byte ranges of the fenced code blocks and the tables of `text`, each as
/// the loader would keep it: the whole lines of the block, from its first line
/// to its last that holds something. The text is read the way a file is, except
/// that tables are switched on to see a table as a block (a file reads one as a
/// paragraph kept as source text); every other block ends where it does there.
pub(crate) fn verbatim_runs(text: &str) -> Vec<Range<usize>> {
    let options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES;
    let events: Vec<_> = Parser::new_ext(text, options).into_offset_iter().collect();
    let mut runs = Vec::new();
    let mut covered = 0;
    let mut index = 0;
    while index < events.len() {
        let last = block_end(&events, index);
        let range = events[index].1.clone();
        let line_start = text[..range.start]
            .rfind('\n')
            .map_or(0, |newline| newline + 1)
            .max(covered);
        let source = trim_trailing_blank_lines(&text[line_start..range.end]);
        if matches!(
            events[index].0,
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(_)) | Tag::Table(_))
        ) {
            runs.push(line_start..line_start + source.len());
        }
        covered = line_start + source.len();
        index = last + 1;
    }
    runs
}

/// A block to compare with the source; its id does not matter.
fn trial_block(piece: &Piece) -> Block {
    Block::from_parts(
        BlockId(0),
        piece.kind,
        piece.text.clone(),
        piece.marks.clone(),
    )
    .with_escaped(piece.escaped.clone())
    .with_list_sign(piece.sign)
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
fn convert(events: &Events, body: &str) -> Option<Vec<Piece>> {
    let inner = |from: usize, to: usize| inline(&events[from..to], body);
    match &events[0].0 {
        Event::Rule => Some(vec![Piece {
            kind: BlockKind::SceneDivider,
            text: String::new(),
            marks: Vec::new(),
            escaped: Vec::new(),
            sign: None,
        }]),
        Event::Start(Tag::Paragraph) => {
            let (text, marks, escaped) = inner(1, events.len() - 1)?;
            Some(vec![Piece {
                kind: BlockKind::Paragraph,
                text,
                marks,
                escaped,
                sign: None,
            }])
        }
        Event::Start(Tag::Heading { level, .. }) => {
            let level = match level {
                HeadingLevel::H1 => 1,
                HeadingLevel::H2 => 2,
                HeadingLevel::H3 => 3,
                _ => return None,
            };
            let (text, marks, escaped) = inner(1, events.len() - 1)?;
            if text.contains('\n') {
                return None;
            }
            Some(vec![Piece {
                kind: BlockKind::Heading(level),
                text,
                marks,
                escaped,
                sign: None,
            }])
        }
        Event::Start(Tag::BlockQuote(_)) => {
            let source = body;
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
            let (text, marks, escaped) = inline(&body[1..body.len() - 1], source)?;
            Some(vec![Piece {
                kind: BlockKind::Blockquote,
                text,
                marks,
                escaped,
                sign: None,
            }])
        }
        Event::Start(Tag::List(_)) => {
            let mut pieces = Vec::new();
            list_at(events, body, 0, 0, &mut pieces)?;
            Some(pieces)
        }
        _ => None,
    }
}

/// Reads the list that starts at `events[from]` and the lists inside it, and
/// returns the index of its last event.
fn list_at(
    events: &Events,
    body: &str,
    from: usize,
    depth: u8,
    pieces: &mut Vec<Piece>,
) -> Option<usize> {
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
        let sign = sign_at(&body[events[at].1.start..], start.is_some());
        at += 1;
        let text_from = at;
        // The item's own text runs up to a nested list or the end of the item.
        while !matches!(
            events[at].0,
            Event::End(TagEnd::Item) | Event::Start(Tag::List(_))
        ) {
            at += 1;
        }
        let (text, marks, escaped) = inline(&events[text_from..at], body)?;
        pieces.push(Piece {
            kind: BlockKind::ListItem {
                ordered: start.is_some(),
                index: number,
                depth,
            },
            text,
            marks,
            escaped,
            sign,
        });
        if matches!(events[at].0, Event::Start(Tag::List(_))) {
            at = list_at(events, body, at, depth + 1, pieces)? + 1;
            if !matches!(events[at].0, Event::End(TagEnd::Item)) {
                return None;
            }
        }
        at += 1;
        number += 1;
    }
    Some(at)
}

/// The sign of the list item whose source starts `source`: `-`, `*` or `+`
/// for a bullet, `.` or `)` after a number.
fn sign_at(source: &str, ordered: bool) -> Option<char> {
    let after_number = source.trim_start_matches(|c: char| c.is_ascii_digit());
    match (ordered, source.chars().next(), after_number.chars().next()) {
        (false, Some(sign @ ('-' | '*' | '+')), _) | (true, _, Some(sign @ ('.' | ')'))) => {
            Some(sign)
        }
        _ => None,
    }
}

/// The visible text, marks and escaped markers of inline events, or `None`
/// when they hold anything but text, line breaks, bold, italic, strikethrough
/// and a link that is only a marker written as it is. `body` is the source the
/// events' ranges point into.
///
/// A `[` that a backslash escapes (an odd number of them right before it)
/// starts an escaped marker when a marker starts there. A shortcut link whose
/// source is exactly a registered marker is no link: the marker wins over a
/// definition that has the same label. Any other link makes the block source
/// text.
fn inline(events: &Events, body: &str) -> Option<(String, Vec<Mark>, Vec<usize>)> {
    let mut text = String::new();
    let mut marks: Vec<Mark> = Vec::new();
    let mut escaped: Vec<usize> = Vec::new();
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
    let mut at = 0;
    while at < events.len() {
        let (event, range) = &events[at];
        match event {
            Event::Text(piece) => {
                if body.get(range.clone()) == Some(piece.as_ref()) {
                    for (offset, _) in piece.match_indices('[') {
                        let before = &body.as_bytes()[..range.start + offset];
                        let slashes = before.iter().rev().take_while(|&&b| b == b'\\').count();
                        if slashes % 2 == 1 {
                            escaped.push(text.len() + offset);
                        }
                    }
                }
                add(&mut text, piece, &open);
            }
            Event::SoftBreak => add(&mut text, "\n", &open),
            Event::Start(Tag::Strong) => open[0] += 1,
            Event::Start(Tag::Emphasis) => open[1] += 1,
            Event::Start(Tag::Strikethrough) => open[2] += 1,
            Event::End(TagEnd::Strong) => open[0] -= 1,
            Event::End(TagEnd::Emphasis) => open[1] -= 1,
            Event::End(TagEnd::Strikethrough) => open[2] -= 1,
            Event::Start(Tag::Link {
                link_type: LinkType::Shortcut,
                ..
            }) => {
                let end = (at + 1..events.len())
                    .find(|&i| matches!(events[i].0, Event::End(TagEnd::Link)))?;
                let mut label = String::new();
                for (inner, _) in &events[at + 1..end] {
                    let Event::Text(piece) = inner else {
                        return None;
                    };
                    label.push_str(piece);
                }
                let source = body.get(range.clone())?;
                if source != format!("[{label}]") || !crate::marker::plain_source(source) {
                    return None;
                }
                add(&mut text, source, &open);
                at = end;
            }
            _ => return None,
        }
        at += 1;
    }
    Some((text, marks, escaped))
}

#[cfg(test)]
mod tests {
    use super::is_written_as;

    // The two forms of writing a block: plain, and with the marks tried
    // against the reader. A source is the block's own when either gives it.

    #[test]
    fn the_plain_form_alone_is_a_way_a_block_is_written() {
        let write = |tried: bool| if tried { "tried" } else { "plain" }.to_owned();
        assert!(is_written_as("plain", true, write));
        assert!(is_written_as("plain", false, write));
    }

    #[test]
    fn the_form_with_the_marks_tried_alone_is_a_way_a_block_is_written() {
        let write = |tried: bool| if tried { "tried" } else { "plain" }.to_owned();
        assert!(is_written_as("tried", true, write));
        // With the forms that need the reader off, only the plain one counts.
        assert!(!is_written_as("tried", false, write));
    }

    #[test]
    fn a_text_that_neither_form_gives_is_not_the_blocks_own() {
        let write = |tried: bool| if tried { "tried" } else { "plain" }.to_owned();
        assert!(!is_written_as("other", true, write));
        assert!(!is_written_as("other", false, write));
    }
}
