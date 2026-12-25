//! Scene to Markdown: one canonical form.
//!
//! Blocks are separated by one blank line, so a scene break is always
//! `\n\n---\n\n` and can never turn the paragraph above it into a heading.

use estel_io::frontmatter::is_fence;
use estel_io::text::is_blank;

use crate::scene::{Block, BlockKind, Mark, MarkFlags, SceneDoc, SceneError};

pub(crate) fn document(doc: &SceneDoc) -> Result<String, SceneError> {
    let body = settled(&doc.blocks);
    let mut out = String::new();
    match &doc.frontmatter {
        Some(frontmatter) => {
            out.push_str("---\n");
            out.push_str(&frontmatter.to_yaml()?);
            out.push_str("---\n\n");
            if !body.is_empty() {
                out.push_str(&body);
                out.push('\n');
            }
        }
        None if body.is_empty() => {}
        None => {
            // A first line of `---` would be read back as frontmatter.
            if body.split('\n').next().is_some_and(is_fence) {
                out.push('\n');
            }
            out.push_str(&body);
            out.push('\n');
        }
    }
    Ok(out)
}

/// The body as a reader gives it back and a second save writes it. Source text
/// that was edited can run into the source text before it (an indented line
/// after a blank line goes on with the list above) and is then read as other
/// blocks than the ones written; writing what is read gives the text a second
/// save would write, and that is what is saved, so a save, a reload and a save
/// write the same bytes. A scene with no edited source text is written as it
/// is.
fn settled(blocks: &[Block]) -> String {
    let mut text = body(blocks);
    if blocks
        .iter()
        .any(|block| block.kind() == BlockKind::RawPassthrough && block.rev() != 0)
    {
        for _ in 0..4 {
            let again = body(&super::load::body_blocks(&text));
            if again == text {
                break;
            }
            text = again;
        }
    }
    text
}

/// The blocks as text, separated by blank lines. Items of a list are only
/// separated by a line break.
///
/// What is not written (a block an edit left empty) does not part two lists:
/// two lists with nothing between them are one list, which is also how a
/// reader finds them.
fn body(blocks: &[Block]) -> String {
    let flat = flatten(blocks);
    let mut parts: Vec<String> = Vec::new();
    let mut index = 0;
    while index < flat.len() {
        if matches!(flat[index].kind(), BlockKind::ListItem { .. }) {
            let run = flat[index..]
                .iter()
                .take_while(|block| matches!(block.kind(), BlockKind::ListItem { .. }))
                .count();
            let items: Vec<Block> = flat[index..index + run]
                .iter()
                .map(|block| block.as_ref().clone())
                .collect();
            parts.push(list(&items, true));
            index += run;
        } else {
            let block = &flat[index];
            parts.push(match block.source() {
                Some(source) => source.to_owned(),
                None => canonical(block, true),
            });
            index += 1;
        }
    }
    parts.join("\n\n")
}

/// The blocks that are written, in order: the ones an edit left empty are
/// out, and source text that was edited is the blocks it reads as now, so that
/// reading the file and writing it again gives the same file. A raw block
/// that was edited and leaves something open (a fence, a comment) is closed,
/// so that it cannot take the blocks after it into itself.
fn flatten(blocks: &[Block]) -> Vec<std::borrow::Cow<'_, Block>> {
    use std::borrow::Cow;
    let mut flat: Vec<Cow<Block>> = Vec::new();
    for block in blocks {
        if block.kind() == BlockKind::RawPassthrough && block.rev() != 0 {
            let source = super::load::trim_blank_lines(block.text());
            let mut read = super::load::body_blocks(source);
            if let Some(last) = read.last_mut()
                && last.kind() == BlockKind::RawPassthrough
            {
                let text = close_open_constructs(last.text());
                if text != last.text() {
                    *last = Block::from_parts(last.id, last.kind(), text, Vec::new());
                }
            }
            flat.extend(read.into_iter().map(Cow::Owned));
        } else if !is_left_out(block) {
            flat.push(Cow::Borrowed(block));
        }
    }
    flat
}

/// The lines that end a construct which goes on past blank lines: a fence of
/// backticks or tildes, and the HTML blocks that do not end at a blank line (a
/// comment, a processing instruction, a declaration, CDATA, and `script`,
/// `pre`, `style` and `textarea`).
const CLOSING_LINES: [&str; 8] = [
    "-->",
    "?>",
    "]]>",
    ">",
    "</pre>",
    "</script>",
    "</style>",
    "</textarea>",
];

/// Whether a block of this source, written with a blank line and a paragraph
/// after it, takes that paragraph into itself.
fn absorbs_what_follows(source: &str) -> bool {
    let read = super::load::body_blocks(&format!("{source}\n\nzz"));
    !matches!(
        read.last(),
        Some(last) if last.kind() == BlockKind::Paragraph && last.text() == "zz"
    )
}

/// `source` with a closing line added if it would otherwise take the blocks
/// after it into itself; the same text when it does not.
fn close_open_constructs(source: &str) -> String {
    if !absorbs_what_follows(source) {
        return source.to_owned();
    }
    let run = |fence: char| {
        source
            .split(|ch| ch != fence)
            .map(str::len)
            .max()
            .unwrap_or(0)
            .max(3)
    };
    let fences = ["`".repeat(run('`')), "~".repeat(run('~'))];
    for line in fences.iter().map(String::as_str).chain(CLOSING_LINES) {
        let closed = format!("{source}\n{line}");
        if !absorbs_what_follows(&closed) {
            return closed;
        }
    }
    source.to_owned()
}

/// Whether an edit left the block with nothing to write: no words, only
/// blanks and line breaks. Markdown has no such block, so it is not written.
/// A block as it was read is always written back as it was. A list item with
/// nothing in it is an item all the same: it keeps the items after it in
/// their place.
fn is_left_out(block: &Block) -> bool {
    block.rev() != 0
        && block.kind() != BlockKind::SceneDivider
        && !matches!(block.kind(), BlockKind::ListItem { .. })
        && block
            .text()
            .chars()
            .all(|ch| matches!(ch, ' ' | '\t' | '\n'))
}

/// The block with the blanks (space and tab) at the edges of each line, and
/// the line breaks at its ends, taken off, so what is written reads back as
/// the same text. Marks move with the text they cover. Raw text and scene
/// breaks are the writer's own and stay as they are.
fn tidy(block: &Block) -> std::borrow::Cow<'_, Block> {
    use std::borrow::Cow;
    let text = block.text();
    if matches!(
        block.kind(),
        BlockKind::RawPassthrough | BlockKind::SceneDivider
    ) || !(text.contains('\n') || text.starts_with([' ', '\t']) || text.ends_with([' ', '\t']))
    {
        return Cow::Borrowed(block);
    }
    let blank = |ch: char| ch == ' ' || ch == '\t';
    // The byte ranges of `text` that are kept, in order.
    let mut kept: Vec<std::ops::Range<usize>> = Vec::new();
    let mut offset = 0;
    for line in text.split('\n') {
        let lead = line.len() - line.trim_start_matches(blank).len();
        let trail = line.len() - line.trim_end_matches(blank).len();
        let (from, to) = if lead == line.len() {
            (offset, offset)
        } else {
            (offset + lead, offset + line.len() - trail)
        };
        kept.push(from..to);
        offset += line.len() + 1;
    }
    // Lines are joined by a break; breaks at either end and blank lines go.
    let mut new_text = String::new();
    let mut map: Vec<(std::ops::Range<usize>, usize)> = Vec::new();
    for range in kept.into_iter().filter(|range| !range.is_empty()) {
        if !new_text.is_empty() {
            new_text.push('\n');
        }
        map.push((range.clone(), new_text.len()));
        new_text.push_str(&text[range]);
    }
    let mut marks: Vec<Mark> = Vec::new();
    for mark in block.marks() {
        for (range, start) in &map {
            let from = mark.range.start.max(range.start);
            let to = mark.range.end.min(range.end);
            if from >= to {
                continue;
            }
            let new = start + from - range.start..start + to - range.start;
            match marks.last_mut() {
                Some(last) if last.range.end == new.start && last.flags == mark.flags => {
                    last.range.end = new.end;
                }
                _ => marks.push(Mark {
                    range: new,
                    flags: mark.flags,
                }),
            }
        }
    }
    Cow::Owned(Block::from_parts(block.id, block.kind(), new_text, marks))
}

/// A block in the serializer's own style. With `check` off the inline text is
/// not tried against the reader (the reader itself uses it that way).
pub(crate) fn canonical(block: &Block, check: bool) -> String {
    let block = &*tidy(block);
    match block.kind() {
        BlockKind::Paragraph => inline(block, false, check),
        BlockKind::Heading(level) => {
            let text = Block::from_parts(
                block.id,
                block.kind(),
                block.text().replace('\n', " "),
                block.marks().to_vec(),
            );
            format!(
                "{} {}",
                "#".repeat(usize::from(level)),
                inline(&text, true, check)
            )
        }
        BlockKind::Blockquote => inline(block, false, check)
            .split('\n')
            .map(|line| format!("> {line}"))
            .collect::<Vec<_>>()
            .join("\n"),
        BlockKind::SceneDivider => "---".to_owned(),
        BlockKind::RawPassthrough => block.text().to_owned(),
        BlockKind::ListItem { .. } => list(std::slice::from_ref(block), check),
    }
}

/// A run of list items in canonical form. A nested item is indented to the
/// text of the item above it.
pub(crate) fn list(items: &[Block], check: bool) -> String {
    let mut content_columns: Vec<usize> = Vec::new();
    let mut numbers: Vec<Option<u64>> = Vec::new();
    let mut kinds: Vec<Option<bool>> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    for item in items {
        let BlockKind::ListItem {
            ordered,
            index,
            depth,
        } = item.kind()
        else {
            continue;
        };
        let item = &*tidy(item);
        let depth = usize::from(depth).min(content_columns.len());
        if item.text().is_empty() && depth > 0 && depth == content_columns.len() {
            // An item with nothing in it cannot start the list inside an item:
            // its marker alone, right under the line of the item above, would
            // be read as part of that line.
            continue;
        }
        content_columns.truncate(depth);
        // Items are numbered the way a reader numbers them: the first of a
        // list keeps its number and each one after it is one more. A list
        // inside an item starts at one, because only a list that starts at one
        // can break into the lines of the item above it.
        numbers.truncate(depth + 1);
        numbers.resize(depth + 1, None);
        // Items at one depth are all ordered or all not, as the first of them
        // is: a list of the other kind would be a second list.
        kinds.truncate(depth + 1);
        kinds.resize(depth + 1, None);
        let ordered = kinds[depth].unwrap_or(ordered);
        kinds[depth] = Some(ordered);
        let first = if depth == 0 { index } else { 1 };
        let index = numbers[depth].map_or(first, |last| last + 1);
        numbers[depth] = Some(index);
        let base = depth
            .checked_sub(1)
            .map_or(0, |parent| content_columns[parent]);
        let marker = if ordered {
            format!("{index}. ")
        } else {
            "- ".to_owned()
        };
        let continuation = " ".repeat(base + marker.len());
        for (number, line) in inline(item, false, check).split('\n').enumerate() {
            if number == 0 {
                // An item with nothing in it is its marker alone.
                let marker = if line.is_empty() {
                    marker.trim_end()
                } else {
                    &marker
                };
                lines.push(format!("{}{marker}{line}", " ".repeat(base)));
            } else {
                lines.push(format!("{continuation}{line}"));
            }
        }
        content_columns.push(base + marker.len());
    }
    lines.join("\n")
}

const DELIMITERS: [(MarkFlags, &str); 3] = [
    (MarkFlags::STRIKE, "~~"),
    (MarkFlags::BOLD, "**"),
    (MarkFlags::ITALIC, "*"),
];

/// The block's text with its marks written as Markdown and every symbol that
/// would start Markdown written with a backslash. Blanks at the edge of a
/// marked run go outside the delimiters, where Markdown needs them.
fn inline(block: &Block, heading: bool, check: bool) -> String {
    let out = inline_with_marks(block, heading);
    if !check || super::load::reads_back(&out, block, heading) {
        return out;
    }
    // A mark cannot always be written where it stands: bold that ends in a
    // bracket and goes on in a word cannot be closed there. The mark is kept
    // and its edge moves in past the punctuation that is in the way, as far as
    // needed and no further.
    let with = |marks: Vec<Mark>| {
        Block::from_parts(block.id, block.kind(), block.text().to_owned(), marks)
    };
    let mut kept: Vec<Mark> = Vec::new();
    for mark in block.marks() {
        if let Some(fitted) = fit(block, &kept, mark, heading) {
            kept.push(fitted);
        }
    }
    inline_with_marks(&with(kept), heading)
}

/// Whether the text is made of punctuation and symbols alone: no letter, no
/// number, no blank.
fn is_punctuation(text: &str) -> bool {
    text.chars()
        .all(|ch| !ch.is_alphanumeric() && !ch.is_whitespace())
}

/// The mark with its edges moved in past punctuation as little as Markdown
/// needs to read it back with the marks kept so far, or `None` when nothing
/// but punctuation is left of it.
fn fit(block: &Block, kept: &[Mark], mark: &Mark, heading: bool) -> Option<Mark> {
    let text = block.text();
    let run = &text[mark.range.clone()];
    let lead = run.len() - run.trim_start().len();
    let trail = run.len() - run.trim_end().len();
    if lead == run.len() {
        // Blanks only: written as they are, with no delimiter.
        return Some(mark.clone());
    }
    let inner = mark.range.start + lead..mark.range.end - trail;
    // The clusters of punctuation at either end of the run.
    let stops: Vec<usize> = {
        let mut stops = vec![0];
        stops.extend(crate::text_breaks::grapheme_starts(&text[inner.clone()]));
        stops.push(inner.len());
        stops.dedup();
        stops
    };
    let clusters =
        |from: usize, to: usize| is_punctuation(&text[inner.start + from..inner.start + to]);
    let leading = stops
        .windows(2)
        .take_while(|pair| clusters(pair[0], pair[1]))
        .count();
    let trailing = stops
        .windows(2)
        .rev()
        .take_while(|pair| clusters(pair[0], pair[1]))
        .count();
    let count = stops.len() - 1;
    for moved in 0..=(leading + trailing).min(count) {
        for front in 0..=moved.min(leading) {
            let back = moved - front;
            if back > trailing || front + back >= count {
                continue;
            }
            let range = inner.start + stops[front]..inner.start + stops[count - back];
            let candidate = Mark {
                range,
                flags: mark.flags,
            };
            let mut marks = kept.to_vec();
            marks.push(candidate.clone());
            let trial = Block::from_parts(block.id, block.kind(), text.to_owned(), marks);
            if super::load::reads_back(&inline_with_marks(&trial, heading), &trial, heading) {
                return Some(candidate);
            }
        }
    }
    None
}

fn inline_with_marks(block: &Block, heading: bool) -> String {
    let text = block.text();
    let mut pieces: Vec<(std::ops::Range<usize>, MarkFlags)> = Vec::new();
    let mut position = 0;
    for Mark { range, flags } in block.marks() {
        if range.start > position {
            pieces.push((position..range.start, MarkFlags::NONE));
        }
        let run = &text[range.clone()];
        let lead = run.len() - run.trim_start().len();
        let trail = run.len() - run.trim_end().len();
        if lead == run.len() {
            pieces.push((range.clone(), MarkFlags::NONE));
        } else {
            if lead > 0 {
                pieces.push((range.start..range.start + lead, MarkFlags::NONE));
            }
            pieces.push((range.start + lead..range.end - trail, *flags));
            if trail > 0 {
                pieces.push((range.end - trail..range.end, MarkFlags::NONE));
            }
        }
        position = range.end;
    }
    if position < text.len() {
        pieces.push((position..text.len(), MarkFlags::NONE));
    }

    let mut out = String::new();
    let mut open: Vec<usize> = Vec::new();
    for (range, flags) in pieces {
        let wanted: Vec<usize> = (0..DELIMITERS.len())
            .filter(|&at| flags.contains(DELIMITERS[at].0))
            .collect();
        let kept = open.iter().zip(&wanted).take_while(|(a, b)| a == b).count();
        for at in open.drain(kept..).rev() {
            delimiter(&mut out, DELIMITERS[at].1);
        }
        for &at in &wanted[kept..] {
            delimiter(&mut out, DELIMITERS[at].1);
            open.push(at);
        }
        escape(&mut out, text, range, heading);
    }
    for at in open.into_iter().rev() {
        delimiter(&mut out, DELIMITERS[at].1);
    }
    out
}

/// Appends a delimiter. A backslash of the text just before it would escape
/// its first character, so that one is written as a backslash of its own.
fn delimiter(out: &mut String, delimiter: &str) {
    let backslashes = out.chars().rev().take_while(|&ch| ch == '\\').count();
    if backslashes % 2 == 1 {
        out.push('\\');
    }
    out.push_str(delimiter);
}

/// Appends `text[range]`, escaping what Markdown would take for syntax.
/// `[` and a lone `]` stay as they are: a bracketed word is not a link.
fn escape(out: &mut String, text: &str, range: std::ops::Range<usize>, heading: bool) {
    for (offset, ch) in text[range.clone()].char_indices() {
        let at = range.start + offset;
        let before = text[..at].chars().next_back();
        let rest = &text[at + ch.len_utf8()..];
        let after = rest.chars().next();
        let line_start_at = text[..at].rfind('\n').map_or(0, |newline| newline + 1);
        let line_start = at == line_start_at && !(heading && at == 0);
        let blank_after = matches!(after, None | Some('\n' | ' ' | '\t'));
        let escaped = match ch {
            '`' | '*' | '~' => true,
            '\\' => after.is_none_or(|next| next == '\n' || next.is_ascii_punctuation()),
            '_' => {
                !(before.is_some_and(char::is_alphanumeric)
                    && after.is_some_and(char::is_alphanumeric))
            }
            '<' => after.is_some_and(|next| next.is_alphabetic() || "/!?".contains(next)),
            '&' => starts_entity(rest),
            ']' => after.is_some_and(|next| "([:".contains(next)),
            '#' if heading => is_blank(rest),
            '#' => line_start && (blank_after || after == Some('#')),
            '>' => line_start,
            '-' => line_start && (blank_after || after == Some('-')),
            '+' => line_start && blank_after,
            '=' => line_start && (blank_after || after == Some('=')),
            '.' | ')' => {
                let number = &text[line_start_at..at];
                !(heading && line_start_at == 0)
                    && (1..=9).contains(&number.len())
                    && number.bytes().all(|byte| byte.is_ascii_digit())
                    && blank_after
            }
            _ => false,
        };
        if escaped {
            out.push('\\');
        }
        out.push(ch);
    }
}

/// Whether `rest` (the text after an `&`) continues as `name;` or `#123;`.
fn starts_entity(rest: &str) -> bool {
    let rest = rest.strip_prefix('#').unwrap_or(rest);
    let name = rest.chars().take_while(char::is_ascii_alphanumeric).count();
    (1..=32).contains(&name) && rest[name..].starts_with(';')
}
