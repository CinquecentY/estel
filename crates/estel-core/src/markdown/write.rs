//! Scene to Markdown: one canonical form.
//!
//! Blocks are separated by one blank line, so a scene break is always
//! `\n\n---\n\n` and can never turn the paragraph above it into a heading.

use estel_io::frontmatter::is_fence;
use estel_io::text::is_blank;

use crate::scene::{Block, BlockKind, Mark, MarkFlags, SceneDoc, SceneError};

pub(crate) fn document(doc: &SceneDoc) -> Result<String, SceneError> {
    let body = blocks(&doc.blocks);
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

/// The blocks as text, separated by blank lines. Items of a list are only
/// separated by a line break.
pub(crate) fn blocks(blocks: &[Block]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut index = 0;
    while index < blocks.len() {
        if matches!(blocks[index].kind(), BlockKind::ListItem { .. }) {
            let run = blocks[index..]
                .iter()
                .take_while(|block| matches!(block.kind(), BlockKind::ListItem { .. }))
                .count();
            parts.push(list(&blocks[index..index + run], true));
            index += run;
        } else {
            let block = &blocks[index];
            parts.push(match block.source() {
                Some(source) => source.to_owned(),
                None => canonical(block, true),
            });
            index += 1;
        }
    }
    parts.join("\n\n")
}

/// A block in the serializer's own style. With `check` off the inline text is
/// not tried against the reader (the reader itself uses it that way).
pub(crate) fn canonical(block: &Block, check: bool) -> String {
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
        let depth = usize::from(depth).min(content_columns.len());
        content_columns.truncate(depth);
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
    // Some mixes of adjacent styles cannot be written in Markdown. The words
    // matter more than the style, so the style is dropped.
    let plain = Block::from_parts(block.id, block.kind(), block.text().to_owned(), Vec::new());
    inline_with_marks(&plain, heading)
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
            out.push_str(DELIMITERS[at].1);
        }
        for &at in &wanted[kept..] {
            out.push_str(DELIMITERS[at].1);
            open.push(at);
        }
        escape(&mut out, text, range, heading);
    }
    for at in open.into_iter().rev() {
        out.push_str(DELIMITERS[at].1);
    }
    out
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
