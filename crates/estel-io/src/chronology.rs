//! A scene's day label: the `chronology:` line of its front matter.
//!
//! Setting the label changes that one entry in the file's text and nothing
//! else: the body after the closing fence and every other line of the front
//! matter keep their bytes, line ends, comments and order. The result is read
//! back before it is given out; text that would not read back as asked is
//! refused, so a file is never written with anything else changed.

use serde_json::Value;
use thiserror::Error;

use crate::frontmatter::{Frontmatter, FrontmatterError, SceneMeta, is_fence, split};
use crate::text::normalize;

/// The key of the day label.
pub const KEY: &str = "chronology";

/// The label could not be set in a file's text. The text is then left as it
/// is.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ChronologyError {
    #[error(transparent)]
    Damaged(#[from] FrontmatterError),
    #[error("the day label could not be set without changing other text")]
    NotKept,
}

/// The label a front matter holds: its text when it is a single value, shown
/// as written; none when it is missing, empty, null, a list or a map.
pub fn label_of(frontmatter: Option<&Frontmatter>) -> Option<String> {
    let value = frontmatter?.meta.extra.get(KEY)?;
    let text = match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        _ => return None,
    };
    tidy(&text)
}

/// `label` as it is kept: on one line (a line break or a tab is a space),
/// trimmed; none when nothing is left.
pub fn tidy(label: &str) -> Option<String> {
    let line = label.replace("\r\n", " ").replace(['\r', '\n', '\t'], " ");
    let line = line.trim();
    (!line.is_empty()).then(|| line.to_owned())
}

/// The one line that holds `label`, without its line end: plain when the
/// YAML reader gives the plain form back as the same text, otherwise in
/// double quotes.
pub fn line_of(label: &str) -> String {
    let plain = format!("{KEY}: {label}");
    if read_label(&plain).as_deref() == Some(label) {
        return plain;
    }
    let quoted = serde_json::to_string(label).expect("a string always serializes");
    format!("{KEY}: {quoted}")
}

/// The text value of the key in the YAML `text`, when it is a string.
fn read_label(text: &str) -> Option<String> {
    let meta: SceneMeta = serde_saphyr::from_str(text).ok()?;
    match meta.extra.get(KEY)? {
        Value::String(text) => Some(text.clone()),
        _ => None,
    }
}

/// `file` with its day label set to `label` (`None` or blank: the entry
/// removed). `None` when the file already says so and nothing needs writing.
pub fn set_label(file: &str, label: Option<&str>) -> Result<Option<String>, ChronologyError> {
    let label = label.and_then(tidy);
    let before = parse(file)?;
    if label_of(before.as_ref()) == label {
        return Ok(None);
    }
    let marks = file.len() - file.trim_start_matches('\u{feff}').len();
    let (bom, text) = file.split_at(marks);
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let block = lines.first().filter(|line| is_fence(line)).and_then(|_| {
        let close = lines.iter().skip(1).position(|line| is_fence(line))? + 1;
        Some(close)
    });
    let end_of = |line: &str| {
        if line.ends_with("\r\n") { "\r\n" } else { "\n" }
    };
    let new_text = match block {
        None => match &label {
            None => return Ok(None),
            Some(label) => {
                // The new block takes the line ends the file already uses.
                let eol = lines.first().map_or("\n", |line| end_of(line));
                format!("{bom}---{eol}{}{eol}---{eol}{eol}{text}", line_of(label))
            }
        },
        Some(close) => {
            let eol = end_of(lines[0]);
            let mut inner: Vec<String> = lines[1..close].iter().map(|s| (*s).to_owned()).collect();
            // The entry: its key line and the lines that go on its value.
            let start = inner.iter().position(|line| key_line(line, KEY));
            let mut at = start.unwrap_or(inner.len());
            if let Some(start) = start {
                let end = entry_end(&inner, start);
                // Only a plain value has comment lines among its lines; they
                // are not part of it and stay.
                let plain = value_kind(&inner[start]) == ValueKind::Plain;
                let kept: Vec<String> = inner[start + 1..end]
                    .iter()
                    .filter(|line| plain && is_comment(line))
                    .cloned()
                    .collect();
                inner.splice(start..end, kept);
                at = start;
            } else {
                at = place_for_new(&inner).unwrap_or(at);
            }
            if let Some(label) = &label {
                inner.insert(at, format!("{}{eol}", line_of(label)));
            }
            let mut out = String::from(bom);
            out.push_str(lines[0]);
            for line in &inner {
                // A last line without its end would join the fence.
                out.push_str(line);
                if !line.ends_with('\n') {
                    out.push_str(eol);
                }
            }
            for line in &lines[close..] {
                out.push_str(line);
            }
            return check(file, &out, label.as_deref()).map(Some);
        }
    };
    check(file, &new_text, label.as_deref()).map(Some)
}

/// The front matter of `file`, read as a project reads it.
fn parse(file: &str) -> Result<Option<Frontmatter>, ChronologyError> {
    let text = normalize(file);
    let parts = split(&text)?;
    Ok(parts.yaml.map(Frontmatter::parse).transpose()?)
}

/// The new text reads back with the label as asked, the same body and the
/// same other keys; otherwise nothing is given out.
fn check(old: &str, new: &str, label: Option<&str>) -> Result<String, ChronologyError> {
    let old_text = normalize(old);
    let new_text = normalize(new);
    let old_parts = split(&old_text)?;
    let new_parts = split(&new_text).map_err(|_| ChronologyError::NotKept)?;
    if old_parts.body != new_parts.body
        && !(old_parts.yaml.is_none() && new_parts.body == format!("\n{}", old_parts.body))
    {
        return Err(ChronologyError::NotKept);
    }
    let old_meta = old_parts
        .yaml
        .map(Frontmatter::parse)
        .transpose()?
        .map(|f| f.meta)
        .unwrap_or_default();
    let new_front = new_parts
        .yaml
        .map(Frontmatter::parse)
        .transpose()
        .map_err(|_| ChronologyError::NotKept)?;
    if label_of(new_front.as_ref()).as_deref() != label {
        return Err(ChronologyError::NotKept);
    }
    let mut new_meta = new_front.map(|f| f.meta).unwrap_or_default();
    let mut old_meta = old_meta;
    old_meta.extra.remove(KEY);
    new_meta.extra.remove(KEY);
    if old_meta != new_meta {
        return Err(ChronologyError::NotKept);
    }
    Ok(new.to_owned())
}

/// Whether `line` starts the entry of `key` at the left edge, written plain,
/// in single or double quotes, with or without blanks before its colon.
fn key_line(line: &str, key: &str) -> bool {
    let forms = [key.to_owned(), format!("\"{key}\""), format!("'{key}'")];
    forms.iter().any(|form| {
        line.strip_prefix(form.as_str())
            .is_some_and(|rest| rest.trim_start_matches([' ', '\t']).starts_with(':'))
    })
}

/// Whether `line` is a comment and nothing else.
fn is_comment(line: &str) -> bool {
    line.trim_start().starts_with('#')
}

/// How the value on an entry's key line is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ValueKind {
    /// A block value: `|` or `>`.
    Block,
    /// A quoted value whose quote does not close on the key line.
    OpenQuote(char),
    /// Anything else: a value on the key line, or plain lines, a list or a
    /// map below it.
    Plain,
}

/// The kind of the value on the key line `line`.
fn value_kind(line: &str) -> ValueKind {
    let value = line
        .split_once(':')
        .map_or("", |(_, value)| value)
        .trim_start();
    if value.starts_with(['|', '>']) {
        return ValueKind::Block;
    }
    if let Some(quote) = value.chars().next().filter(|c| *c == '"' || *c == '\'') {
        let (closed, _) = quote_closes(&value[1..], quote, false);
        if !closed {
            return ValueKind::OpenQuote(quote);
        }
    }
    ValueKind::Plain
}

/// Whether a quote `quote` opened before `text` closes in it, and whether
/// `text` ends inside an escape (a double-quoted value's `\` at a line's
/// end), given whether it starts inside one.
fn quote_closes(text: &str, quote: char, mut escaped: bool) -> (bool, bool) {
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if escaped {
            escaped = false;
        } else if quote == '"' && c == '\\' {
            escaped = true;
        } else if c == quote {
            // In single quotes, two of them stand for one.
            if quote == '\'' && chars.peek() == Some(&'\'') {
                chars.next();
            } else {
                return (true, false);
            }
        }
    }
    (false, escaped)
}

/// Where the entry starting at `start` ends. The entry is its key line and:
///
/// - for a block value (`|`, `>`): every following line indented deeper,
///   blank lines inside it included, whatever the lines start with;
/// - for a quoted value that does not close on the key line: every line up
///   to and including the one that closes the quote, whatever it starts with;
/// - for a plain value over several lines (a list or a map included): the
///   following deeper-indented lines and list items that are not comments;
///   comment lines among them are not part of the value and stay.
///
/// Everything after the entry, comments included, is not part of it.
fn entry_end(inner: &[String], start: usize) -> usize {
    match value_kind(&inner[start]) {
        ValueKind::OpenQuote(quote) => {
            let mut escaped = false;
            for (at, line) in inner.iter().enumerate().skip(start + 1) {
                let (closed, still) = quote_closes(line, quote, escaped);
                if closed {
                    return at + 1;
                }
                escaped = still;
            }
            inner.len()
        }
        ValueKind::Block => {
            let mut end = start + 1;
            for (at, line) in inner.iter().enumerate().skip(start + 1) {
                if line.trim().is_empty() {
                    continue;
                }
                if !line.starts_with([' ', '\t']) {
                    break;
                }
                end = at + 1;
            }
            end
        }
        ValueKind::Plain => {
            let mut end = start + 1;
            let mut probe = end;
            while probe < inner.len() {
                if continues(&inner[probe..]) {
                    probe += 1;
                    end = probe;
                } else if is_comment(&inner[probe]) {
                    probe += 1;
                } else {
                    break;
                }
            }
            end
        }
    }
}

/// Whether the first of `lines` goes on a plain value above it: it is
/// indented and no comment, an item of a list at the left edge, or blank
/// with such a line after it.
fn continues(lines: &[String]) -> bool {
    let goes_on = |line: &str| {
        line.starts_with([' ', '\t']) && !line.trim().is_empty() && !is_comment(line)
            || line == "-\n"
            || line == "-\r\n"
            || line.starts_with("- ")
    };
    let first = &lines[0];
    if goes_on(first) {
        return true;
    }
    if first.trim().is_empty() {
        return lines
            .iter()
            .skip(1)
            .find(|line| !line.trim().is_empty())
            .is_some_and(|line| goes_on(line));
    }
    false
}

/// Where a new entry goes: after the entry of `title`, else of `id`; `None`
/// for the end of the block.
fn place_for_new(inner: &[String]) -> Option<usize> {
    let after = |key: &str| {
        let start = inner.iter().position(|line| key_line(line, key))?;
        Some(entry_end(inner, start))
    };
    after("title").or_else(|| after("id"))
}

#[cfg(test)]
mod tests;
