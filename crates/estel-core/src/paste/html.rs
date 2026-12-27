//! Clipboard HTML read into blocks. Only bold, italic, strikethrough, three
//! levels of headings, quotes, lists to two levels deep and scene breaks come
//! through; everything else goes and the text of it stays.
//!
//! The page is parsed to a tree by `html5ever`, the tree is walked without
//! recursion into a stream of [`Item`]s, and a small builder turns the stream
//! into blocks. Nothing here writes HTML.

use std::borrow::Cow;

use html5ever::tendril::TendrilSink;
use html5ever::{ParseOpts, QualName, local_name, namespace_url, ns, parse_fragment};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

use crate::scene::{Block, BlockId, BlockKind, Mark, MarkFlags};

/// Elements nested deeper than this give no `Open` and `Close`; their text is
/// still read.
const MAX_DEPTH: usize = 256;

/// The deepest list level of a block.
const MAX_LIST_DEPTH: usize = 2;

/// Elements whose content is never read.
const HIDDEN: [&str; 9] = [
    "script", "style", "head", "title", "xml", "template", "noscript", "iframe", "object",
];

/// The most elements the parser is let to hold open at once. The parser looks
/// back along its open elements for every tag, so a page that opens a hundred
/// thousand of them and never closes one would take minutes; past this depth
/// the start tags are left out and the text between them stays.
const MAX_PARSED_DEPTH: usize = 512;

/// The most formatting elements (`b`, `i`, `a`, `font` and the like) the
/// parser is let to hold open at once. It builds each of them again at every
/// block, so a page that never closes them would take time in proportion to
/// the square of its size; past this number the start tags are left out and
/// the text between them stays.
const MAX_OPEN_FORMATTING: usize = 32;

/// Elements the parser keeps in its list of formatting elements.
const FORMATTING: [&str; 14] = [
    "a", "b", "big", "code", "em", "font", "i", "nobr", "s", "small", "strike", "strong", "tt", "u",
];

/// Elements whose content is text up to their end tag, which the scan for
/// tags must not look into.
const RAW_TEXT: [&str; 10] = [
    "script",
    "style",
    "textarea",
    "title",
    "xmp",
    "iframe",
    "noembed",
    "noframes",
    "noscript",
    "plaintext",
];

/// Start tags that take the parser out of an `svg` or `math` element: what
/// they open is an ordinary element again.
const BREAKOUT: [&str; 44] = [
    "b",
    "big",
    "blockquote",
    "body",
    "br",
    "center",
    "code",
    "dd",
    "div",
    "dl",
    "dt",
    "em",
    "embed",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "hr",
    "i",
    "img",
    "li",
    "listing",
    "menu",
    "meta",
    "nobr",
    "ol",
    "p",
    "pre",
    "ruby",
    "s",
    "small",
    "span",
    "strong",
    "strike",
    "sub",
    "sup",
    "table",
    "tt",
    "u",
    "ul",
    "var",
];

/// Elements with no end tag, and elements whose end tag may be left out; the
/// parser closes them itself, so they do not add to the depth of a page.
const NO_DEPTH: [&str; 34] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr", "p", "li", "dt", "dd", "tr", "td", "th", "tbody", "thead", "tfoot", "option",
    "optgroup", "colgroup", "rb", "rt", "rp", "rtc", "caption", "frame", "keygen",
];

/// What the walk of the parsed tree gives, well nested.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Item {
    Open { name: String, style: Option<String> },
    Close { name: String },
    Text(String),
}

/// The blocks of the HTML of a clipboard.
pub fn sanitize_html(html: &str) -> Vec<Block> {
    let mut builder = Builder::default();
    for item in items(html) {
        builder.item(item);
    }
    builder.finish()
}

/// The stream of the page: elements opened and closed and the text between
/// them. Comments, doctypes, processing instructions and the content of the
/// hidden elements are not in it; entities are decoded; names are lower case.
pub(super) fn items(html: &str) -> Vec<Item> {
    let html = prepare(html);
    let dom = parse_fragment(
        RcDom::default(),
        ParseOpts::default(),
        QualName::new(None, ns!(html), local_name!("body")),
        Vec::new(),
    )
    .one(&*html);
    let mut out = Vec::new();
    walk(&dom.document, &mut out);
    out
    // `dom` is dropped here; the tree takes its nodes apart without recursion.
}

/// A start or end tag as the tokenizer of the parser reads it.
struct Tag<'a> {
    /// Where the tag ends, after its `>`.
    end: usize,
    /// Whether it ends in `/>`.
    self_closing: bool,
    /// The value of the first `style` attribute.
    style: Option<&'a str>,
    /// Whether it has a `color`, `face` or `size` attribute, which takes a
    /// `font` out of `svg` and `math`.
    sized: bool,
}

/// Reads the attributes of a tag from `at`, just after its name, to its `>`,
/// by the rules of the parser: a quote opens a value only straight after the
/// `=` (white space may stand between), an unquoted value ends at white space
/// or `>` and may hold quotes, `<` and `=`, and a `>` inside a quoted value
/// ends nothing. `None` when the page ends inside the tag, where the parser
/// drops the tag.
fn scan_tag(html: &str, mut at: usize) -> Option<Tag<'_>> {
    let bytes = html.as_bytes();
    let space = |b: u8| b.is_ascii_whitespace();
    let mut style = None;
    let mut sized = false;
    loop {
        while bytes.get(at).copied().is_some_and(space) {
            at += 1;
        }
        match *bytes.get(at)? {
            b'>' => {
                return Some(Tag {
                    end: at + 1,
                    self_closing: false,
                    style,
                    sized,
                });
            }
            b'/' => {
                at += 1;
                if bytes.get(at) == Some(&b'>') {
                    return Some(Tag {
                        end: at + 1,
                        self_closing: true,
                        style,
                        sized,
                    });
                }
                continue;
            }
            _ => {}
        }
        // A name: a first `=` belongs to it.
        let name_start = at;
        at += 1;
        while bytes
            .get(at)
            .is_some_and(|&b| !space(b) && !matches!(b, b'/' | b'>' | b'='))
        {
            at += 1;
        }
        let name = &html[name_start..at];
        while bytes.get(at).copied().is_some_and(space) {
            at += 1;
        }
        let mut value = "";
        if bytes.get(at) == Some(&b'=') {
            at += 1;
            while bytes.get(at).copied().is_some_and(space) {
                at += 1;
            }
            match *bytes.get(at)? {
                quote @ (b'"' | b'\'') => {
                    let from = at + 1;
                    let to = from + html[from..].find(quote as char)?;
                    value = &html[from..to];
                    at = to + 1;
                }
                // No value: the tag ends here.
                b'>' => {}
                _ => {
                    let from = at;
                    while bytes.get(at).is_some_and(|&b| !space(b) && b != b'>') {
                        at += 1;
                    }
                    value = &html[from..at];
                }
            }
        }
        if style.is_none() && name.eq_ignore_ascii_case("style") {
            style = Some(value);
        }
        sized |= ["color", "face", "size"]
            .iter()
            .any(|n| name.eq_ignore_ascii_case(n));
    }
}

/// Where the comment whose text starts at `from` ends: after `-->` or `--!>`,
/// and at once for `<!-->` and `<!--->`.
fn end_of_comment(html: &str, from: usize) -> usize {
    let bytes = html.as_bytes();
    if bytes.get(from) == Some(&b'>') {
        return from + 1;
    }
    if bytes[from..].starts_with(b"->") {
        return from + 2;
    }
    let mut at = from;
    while let Some(found) = html[at..].find("--") {
        let dashes = at + found;
        match bytes.get(dashes + 2) {
            Some(b'>') => return dashes + 3,
            Some(b'!') if bytes.get(dashes + 3) == Some(&b'>') => return dashes + 4,
            // `--->` ends it too: look again one dash on.
            _ => at = dashes + 1,
        }
    }
    html.len()
}

/// Whether `name` (lower case) stands at `at` in `bytes`, in any case, and is
/// followed by white space, a slash or a `>`, as the end of a tag name.
fn name_at(bytes: &[u8], at: usize, name: &str) -> bool {
    bytes.len() >= at + name.len()
        && bytes[at..at + name.len()].eq_ignore_ascii_case(name.as_bytes())
        && bytes
            .get(at + name.len())
            .is_none_or(|&b| b.is_ascii_whitespace() || matches!(b, b'/' | b'>'))
}

/// The start of the end tag that ends a `script`, from `from`. The parser
/// reads the text of a script in three parts: plain, after a `<!--` (escaped),
/// and, there, after a `<script` (double escaped). A `-->` in the second or
/// third part goes back to the first. An end tag ends the script in the first
/// and the second part; in the third it only goes back to the second.
fn end_of_script(html: &str, from: usize) -> usize {
    #[derive(PartialEq)]
    enum Part {
        Plain,
        Escaped,
        Double,
    }
    let bytes = html.as_bytes();
    let mut part = Part::Plain;
    // The dashes just before this byte.
    let mut dashes = 0usize;
    let mut at = from;
    while at < bytes.len() {
        let byte = bytes[at];
        let was = dashes;
        dashes = if byte == b'-' { dashes + 1 } else { 0 };
        match byte {
            b'>' if part != Part::Plain && was >= 2 => part = Part::Plain,
            b'<' if part == Part::Plain && bytes[at + 1..].starts_with(b"!--") => {
                part = Part::Escaped;
                // The two dashes of the opener count for a `-->`.
                dashes = 2;
                at += 3;
            }
            b'<' if bytes.get(at + 1) == Some(&b'/') && name_at(bytes, at + 2, "script") => {
                if part != Part::Double {
                    return at;
                }
                part = Part::Escaped;
                at += 8;
                dashes = 0;
                continue;
            }
            b'<' if part == Part::Escaped && name_at(bytes, at + 1, "script") => {
                part = Part::Double;
                at += 7;
                dashes = 0;
                continue;
            }
            _ => {}
        }
        at += 1;
    }
    html.len()
}

/// The start of the end tag of `name` that closes a text element, from `from`.
fn end_of_raw_text(html: &str, from: usize, name: &str) -> usize {
    // Nothing ends the text of `plaintext`.
    if name.eq_ignore_ascii_case("plaintext") {
        return html.len();
    }
    if name.eq_ignore_ascii_case("script") {
        return end_of_script(html, from);
    }
    let bytes = html.as_bytes();
    let mut at = from;
    while let Some(found) = html[at..].find("</") {
        let start = at + found;
        let candidate = &bytes[start + 2..];
        if candidate.len() >= name.len()
            && candidate[..name.len()].eq_ignore_ascii_case(name.as_bytes())
            && candidate
                .get(name.len())
                .is_none_or(|&b| b.is_ascii_whitespace() || matches!(b, b'/' | b'>'))
        {
            return start;
        }
        at = start + 2;
    }
    html.len()
}

/// The page made ready for the parser, which does not take every page in
/// time in proportion to its size. Every attribute but `style` goes (nothing
/// visible is in one, and pages that differ only in an attribute make the
/// parser keep every element apart); the start tags that open elements deeper
/// than [`MAX_PARSED_DEPTH`], or formatting elements past
/// [`MAX_OPEN_FORMATTING`], are left out, with their end tags. No text goes.
/// A page that needs none of it is returned as it is. The tags are found by a
/// plain scan that knows quotes, comments and the elements that hold text;
/// it only has to be right about pages nobody wrote by hand.
fn prepare(html: &str) -> Cow<'_, str> {
    let bytes = html.as_bytes();
    // The names of the elements open, and how many of them are formatting.
    let mut open: Vec<&str> = Vec::new();
    // For each of them, whether it is an `svg` or `math` element or inside
    // one: there the elements that hold text hold elements like any other.
    let mut foreign: Vec<bool> = Vec::new();
    let mut formatting = 0usize;
    let mut over: Vec<&str> = Vec::new();
    // What replaces each range of the page, in order.
    let mut changes: Vec<(usize, usize, Option<String>)> = Vec::new();
    let is_formatting = |name: &str| FORMATTING.iter().any(|f| f.eq_ignore_ascii_case(name));
    let mut at = 0;
    while let Some(found) = html[at..].find('<') {
        let start = at + found;
        let after = start + 1;
        let Some(&next) = bytes.get(after) else {
            break;
        };
        if html[after..].starts_with("!--") {
            at = end_of_comment(html, after + 3);
            continue;
        }
        let closing = next == b'/';
        let name_start = if closing { after + 1 } else { after };
        if !bytes.get(name_start).is_some_and(u8::is_ascii_alphabetic) {
            // A doctype, a processing instruction or an end tag with no name
            // is a comment of its own up to the next `>`; nothing in it is a
            // tag. A `<` that starts nothing is text.
            at = if matches!(next, b'!' | b'?') || (closing && bytes.len() > name_start) {
                html[after..]
                    .find('>')
                    .map_or(html.len(), |end| after + end + 1)
            } else {
                after
            };
            continue;
        }
        let name_end = html[name_start..]
            .find(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')
            .map_or(html.len(), |end| name_start + end);
        let name = &html[name_start..name_end];
        // The end of the tag, as the parser reads its attributes.
        let Some(tag) = scan_tag(html, name_end) else {
            break;
        };
        let end = tag.end;
        at = end;
        let named = |names: &[&str]| names.iter().any(|n| n.eq_ignore_ascii_case(name));
        // Inside `svg` and `math` the parser makes an element of whatever
        // comes, but for the tags that take it out, and for the children of
        // `foreignObject`, `desc` and `title`, which it reads as HTML.
        let html_inside = |open: &[&str]| {
            open.last().is_some_and(|parent| {
                ["foreignobject", "desc", "title"]
                    .iter()
                    .any(|n| n.eq_ignore_ascii_case(parent))
            })
        };
        // A start tag that takes the parser out of foreign content, and the
        // end tags of `p` and `br`, end the elements of it that are open, up
        // to one read as HTML.
        let breaks_out = if closing {
            named(&["p", "br"])
        } else {
            named(&BREAKOUT) || (named(&["font"]) && tag.sized)
        };
        if breaks_out {
            while foreign.last() == Some(&true) && !html_inside(&open) {
                if let Some(gone) = open.pop() {
                    formatting -= usize::from(is_formatting(gone));
                }
                foreign.pop();
            }
        }
        if closing {
            if let Some(&last) = over.last()
                && last.eq_ignore_ascii_case(name)
            {
                over.pop();
                changes.push((start, end, None));
            } else if let Some(place) = open
                .iter()
                .rev()
                .take(8)
                .position(|opened| opened.eq_ignore_ascii_case(name))
            {
                let keep = open.len() - 1 - place;
                formatting -= open[keep..].iter().filter(|n| is_formatting(n)).count();
                open.truncate(keep);
                foreign.truncate(keep);
            }
            continue;
        }
        let self_closing = tag.self_closing;
        let parent_foreign = foreign.last().copied().unwrap_or(false);
        let in_foreign =
            named(&["svg", "math"]) || (parent_foreign && !html_inside(&open) && !breaks_out);
        // The parser ignores a slash before the `>` of an element that is not
        // void: it stays open and adds to the depth. In `svg` and `math` it
        // closes the element.
        let counted = !NO_DEPTH.iter().any(|skip| skip.eq_ignore_ascii_case(name))
            && !(in_foreign && self_closing);
        let too_deep = counted && open.len() >= MAX_PARSED_DEPTH;
        let too_many = counted && is_formatting(name) && formatting >= MAX_OPEN_FORMATTING;
        if too_deep || too_many {
            over.push(name);
            changes.push((start, end, None));
            continue;
        }
        if counted {
            open.push(name);
            foreign.push(in_foreign);
            formatting += usize::from(is_formatting(name));
        }
        // Only `style` stays of the attributes.
        if !html[name_end..end - 1].trim().is_empty() {
            let mut made = format!("<{name}");
            // A `font` that takes the parser out of `svg` and `math` keeps one
            // attribute that does it.
            if named(&["font"]) && tag.sized {
                made.push_str(" color=\"\"");
            }
            if let Some(style) = tag.style {
                made.push_str(" style=\"");
                made.push_str(&style.replace('"', "&quot;"));
                made.push('"');
            }
            if self_closing {
                made.push('/');
            }
            made.push('>');
            if made != html[start..end] {
                changes.push((start, end, Some(made)));
            }
        }
        // The text of a text element is not looked into for tags. A slash
        // before the `>` of its start tag changes nothing: it is still open.
        if !in_foreign && RAW_TEXT.iter().any(|raw| raw.eq_ignore_ascii_case(name)) {
            at = end_of_raw_text(html, end, name);
        }
    }
    if changes.is_empty() {
        return Cow::Borrowed(html);
    }
    let mut made = String::with_capacity(html.len());
    let mut from = 0;
    for (start, end, with) in changes {
        made.push_str(&html[from..start]);
        if let Some(with) = with {
            made.push_str(&with);
        }
        from = end;
    }
    made.push_str(&html[from..]);
    Cow::Owned(made)
}

enum Step {
    Visit(Handle),
    Leave { name: String, emitted: bool },
}

fn walk(root: &Handle, out: &mut Vec<Item>) {
    let mut stack = vec![Step::Visit(root.clone())];
    let mut depth = 0usize;
    while let Some(step) = stack.pop() {
        match step {
            Step::Leave { name, emitted } => {
                depth -= 1;
                if emitted {
                    out.push(Item::Close { name });
                }
            }
            Step::Visit(node) => match &node.data {
                NodeData::Document => {
                    stack.extend(
                        node.children
                            .borrow()
                            .iter()
                            .rev()
                            .cloned()
                            .map(Step::Visit),
                    );
                }
                NodeData::Text { contents } => {
                    let text = contents.borrow();
                    if !text.is_empty() {
                        out.push(Item::Text(text.to_string()));
                    }
                }
                NodeData::Element { name, attrs, .. } => {
                    let tag: &str = &name.local;
                    if HIDDEN.contains(&tag) {
                        continue;
                    }
                    let emitted = depth < MAX_DEPTH;
                    if emitted {
                        let style = attrs
                            .borrow()
                            .iter()
                            .find(|attr| &*attr.name.local == "style")
                            .map(|attr| attr.value.to_string());
                        out.push(Item::Open {
                            name: tag.to_ascii_lowercase(),
                            style,
                        });
                    }
                    depth += 1;
                    stack.push(Step::Leave {
                        name: tag.to_ascii_lowercase(),
                        emitted,
                    });
                    stack.extend(
                        node.children
                            .borrow()
                            .iter()
                            .rev()
                            .cloned()
                            .map(Step::Visit),
                    );
                }
                NodeData::Comment { .. }
                | NodeData::Doctype { .. }
                | NodeData::ProcessingInstruction { .. } => {}
            },
        }
    }
}

/// The three properties read from the `style` of an element.
#[derive(Debug, Default, Clone, Copy)]
struct Css {
    /// `Some(true)` for a bold weight, `Some(false)` for a lighter one.
    bold: Option<bool>,
    /// `Some(true)` for italic or oblique, `Some(false)` for normal.
    italic: Option<bool>,
    /// Whether the decoration holds `line-through`.
    strike: bool,
    /// `Some(true)` when line ends in the text are kept (`white-space` of
    /// `pre`, `pre-wrap` or `pre-line`), `Some(false)` for any other value.
    /// Read for that and never written.
    lines: Option<bool>,
}

/// The declarations of a `style`: name (lower case) and value, with
/// `!important` taken off. Quotes and brackets hide a `;`.
fn declarations(style: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut start = 0;
    let mut quote: Option<char> = None;
    let mut parens = 0usize;
    let bytes = style.as_bytes();
    let mut at = 0;
    let mut finish = |from: usize, to: usize| {
        let part = &style[from..to];
        let Some((name, value)) = part.split_once(':') else {
            return;
        };
        let name = name.trim().to_ascii_lowercase();
        let mut value = value.trim();
        let lower = value.to_ascii_lowercase();
        if let Some(bang) = lower.rfind('!')
            && lower[bang + 1..].trim() == "important"
        {
            value = value[..bang].trim();
        }
        if !name.is_empty() {
            found.push((name, value.to_owned()));
        }
    };
    while at < bytes.len() {
        let byte = bytes[at];
        match (quote, byte) {
            (Some(q), b) if b == q as u8 => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(byte as char),
            (None, b'(') => parens += 1,
            (None, b')') => parens = parens.saturating_sub(1),
            (None, b';') if parens == 0 => {
                finish(start, at);
                start = at + 1;
            }
            _ => {}
        }
        at += 1;
    }
    finish(start, bytes.len());
    found
}

fn css(style: &str) -> Css {
    let mut read = Css::default();
    for (name, value) in declarations(style) {
        let value = value.to_ascii_lowercase();
        match name.as_str() {
            "font-weight" => {
                let words: Vec<&str> = value.split_whitespace().collect();
                if let [word] = words[..] {
                    read.bold = match word {
                        "bold" | "bolder" => Some(true),
                        "normal" | "lighter" => Some(false),
                        number => match number.parse::<u32>() {
                            Ok(weight @ 1..=1000) => Some(weight >= 600),
                            _ => read.bold,
                        },
                    };
                }
            }
            "font-style" => {
                let first = value.split_whitespace().next().unwrap_or_default();
                match first {
                    "italic" | "oblique" => read.italic = Some(true),
                    "normal" => read.italic = Some(false),
                    _ => {}
                }
            }
            "white-space" => {
                read.lines = match value.as_str() {
                    "pre" | "pre-wrap" | "pre-line" => Some(true),
                    "normal" | "nowrap" => Some(false),
                    _ => read.lines,
                };
            }
            "text-decoration" | "text-decoration-line" => {
                read.strike = value.split_whitespace().any(|word| word == "line-through");
            }
            _ => {}
        }
    }
    read
}

/// The level of a Word list paragraph: the number after `level` in `mso-list`.
fn word_level(style: &str) -> Option<usize> {
    let (_, value) = declarations(style)
        .into_iter()
        .rev()
        .find(|(name, _)| name == "mso-list")?;
    let value = value.to_ascii_lowercase();
    let at = value.find("level")? + "level".len();
    let digits: String = value[at..]
        .chars()
        .take_while(char::is_ascii_digit)
        .take(6)
        .collect();
    digits.parse().ok()
}

/// Whether the style of an element is the one Word gives the fake bullet of a
/// list item.
fn word_ignored(style: &str) -> bool {
    declarations(style)
        .into_iter()
        .any(|(name, value)| name == "mso-list" && value.to_ascii_lowercase().contains("ignore"))
}

/// Whether a bullet reads as a number: digits or letters (roman numerals are
/// letters) followed by `.` or `)`.
fn numbered(bullet: &str) -> bool {
    let bullet = bullet.trim_matches(|c: char| c == '\u{a0}' || c.is_whitespace());
    let Some(body) = bullet
        .strip_suffix('.')
        .or_else(|| bullet.strip_suffix(')'))
    else {
        return false;
    };
    !body.is_empty()
        && (body.chars().all(|c| c.is_ascii_digit())
            || body.chars().all(|c| c.is_ascii_alphabetic()))
}

/// What an open element stands for, so its close can undo it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Plain,
    /// A paragraph or division: an end of block.
    Block,
    Heading,
    Quote,
    List,
    Item,
    /// A paragraph that Word made a list item of.
    WordItem,
    /// The fake bullet of a Word list item.
    Bullet,
}

struct Frame {
    role: Role,
    flags: MarkFlags,
    /// Whether line ends in the text of the element are line breaks.
    lines: bool,
}

/// A paragraph of Word that is a list item.
struct WordItem {
    depth: u8,
    numbered: bool,
}

#[derive(Default)]
struct Builder {
    out: Vec<Block>,
    text: String,
    marks: Vec<Mark>,
    /// The flags of the last character put in the text.
    last: MarkFlags,
    pending_space: bool,
    frames: Vec<Frame>,
    /// One for each list open, `true` when it is numbered.
    lists: Vec<bool>,
    quotes: usize,
    headings: Vec<u8>,
    /// How many `li` are open.
    items: usize,
    word: Option<WordItem>,
    /// The number of the last numbered item at each depth of the run.
    counts: [u64; 3],
    /// Open fake bullets, and the text they hold.
    bullets: usize,
    bullet: String,
}

impl Builder {
    fn keeps_lines(&self) -> bool {
        self.frames.last().is_some_and(|frame| frame.lines)
    }

    fn flags(&self) -> MarkFlags {
        self.frames
            .last()
            .map_or(MarkFlags::NONE, |frame| frame.flags)
    }

    fn in_item(&self) -> bool {
        self.items > 0 || self.word.is_some()
    }

    fn kind(&self) -> BlockKind {
        if let Some(word) = &self.word {
            return BlockKind::ListItem {
                ordered: word.numbered,
                index: 1,
                depth: word.depth,
            };
        }
        if self.items > 0 {
            let depth = self.lists.len().saturating_sub(1).min(MAX_LIST_DEPTH) as u8;
            return BlockKind::ListItem {
                ordered: self.lists.last().copied().unwrap_or(false),
                index: 1,
                depth,
            };
        }
        if let Some(&level) = self.headings.last() {
            return BlockKind::Heading(level);
        }
        if self.quotes > 0 {
            BlockKind::Blockquote
        } else {
            BlockKind::Paragraph
        }
    }

    fn item(&mut self, item: Item) {
        match item {
            Item::Text(text) => self.add_text(&text),
            Item::Open { name, style } => self.open(&name, style.as_deref()),
            Item::Close { .. } => self.close(),
        }
    }

    fn open(&mut self, name: &str, style: Option<&str>) {
        let parent = self.flags();
        let mut flags = parent;
        let read = style.map(css).unwrap_or_default();
        match name {
            "b" | "strong" if read.bold != Some(false) => flags = flags.with(MarkFlags::BOLD),
            "i" | "em" if read.italic != Some(false) => flags = flags.with(MarkFlags::ITALIC),
            "s" | "strike" | "del" => flags = flags.with(MarkFlags::STRIKE),
            _ => {}
        }
        // A heading is heavy by being one; a page that says so on the heading
        // itself does not mark every word of it.
        let heading = matches!(name, "h1" | "h2" | "h3");
        if read.bold == Some(true) && !heading {
            flags = flags.with(MarkFlags::BOLD);
        }
        if read.italic == Some(true) {
            flags = flags.with(MarkFlags::ITALIC);
        }
        if read.strike {
            flags = flags.with(MarkFlags::STRIKE);
        }
        let mut role = Role::Plain;
        match name {
            "br" => self.line_break(),
            "hr" => {
                self.flush();
                self.out.push(Block::from_parts(
                    self.next_id(),
                    BlockKind::SceneDivider,
                    String::new(),
                    Vec::new(),
                ));
            }
            "p" | "div" => {
                let level = style.and_then(word_level);
                match level {
                    Some(level) if name == "p" => {
                        self.flush();
                        self.word = Some(WordItem {
                            depth: level.saturating_sub(1).min(MAX_LIST_DEPTH) as u8,
                            numbered: false,
                        });
                        role = Role::WordItem;
                    }
                    _ => {
                        self.end_block();
                        role = Role::Block;
                    }
                }
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.end_block();
                let level = name.as_bytes()[1] - b'0';
                if level <= 3 {
                    self.headings.push(level);
                    role = Role::Heading;
                } else {
                    role = Role::Block;
                }
            }
            "blockquote" => {
                self.end_block();
                self.quotes += 1;
                role = Role::Quote;
            }
            "ul" | "ol" => {
                self.flush();
                self.lists.push(name == "ol");
                role = Role::List;
            }
            "li" => {
                self.flush();
                self.items += 1;
                role = Role::Item;
            }
            "tr" | "table" | "tbody" | "thead" | "tfoot" | "pre" => {
                self.end_block();
                role = Role::Block;
            }
            "td" | "th" => {
                if !self.text.is_empty() {
                    self.pending_space = true;
                }
            }
            _ => {
                if self.word.is_some() && style.is_some_and(word_ignored) {
                    self.bullets += 1;
                    role = Role::Bullet;
                }
            }
        }
        let lines = read.lines.unwrap_or(name == "pre" || self.keeps_lines());
        self.frames.push(Frame { role, flags, lines });
    }

    fn close(&mut self) {
        let Some(frame) = self.frames.pop() else {
            return;
        };
        match frame.role {
            Role::Plain => {}
            Role::Block => self.end_block(),
            Role::Heading => {
                self.end_block();
                self.headings.pop();
            }
            Role::Quote => {
                self.end_block();
                self.quotes = self.quotes.saturating_sub(1);
            }
            Role::List => {
                self.flush();
                self.lists.pop();
            }
            Role::Item => {
                self.flush();
                self.items = self.items.saturating_sub(1);
            }
            Role::WordItem => {
                self.flush();
                self.word = None;
            }
            Role::Bullet => {
                self.bullets = self.bullets.saturating_sub(1);
                if self.bullets == 0 {
                    let bullet = std::mem::take(&mut self.bullet);
                    if let Some(word) = &mut self.word {
                        word.numbered = numbered(&bullet);
                    }
                }
            }
        }
    }

    fn next_id(&self) -> BlockId {
        BlockId(self.out.len() as u64)
    }

    /// The end of a paragraph, a division, a heading or a quote: a block ends,
    /// except inside a list item, where the next one goes on after a soft
    /// line break.
    fn end_block(&mut self) {
        if self.in_item() {
            if !self.text.is_empty() && !self.text.ends_with('\n') {
                self.text.push('\n');
                self.pending_space = false;
            }
        } else {
            self.flush();
        }
    }

    /// `br`: a soft line break; a second one in a row ends the block.
    fn line_break(&mut self) {
        if self.text.is_empty() {
            return;
        }
        let in_heading = !self.in_item() && !self.headings.is_empty();
        if in_heading {
            self.pending_space = true;
        } else if self.text.ends_with('\n') {
            self.flush();
        } else {
            self.text.push('\n');
            self.pending_space = false;
        }
    }

    fn add_text(&mut self, text: &str) {
        if self.bullets > 0 {
            self.bullet.push_str(text);
            return;
        }
        let flags = self.flags();
        let lines = self.keeps_lines();
        for c in text.chars() {
            if lines && c == '\n' {
                self.line_break();
                continue;
            }
            if matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}') {
                if !self.text.is_empty() && !self.text.ends_with('\n') {
                    self.pending_space = true;
                }
                continue;
            }
            if self.pending_space {
                self.pending_space = false;
                let both = self.last.without(self.last.without(flags));
                self.push(' ', both);
            }
            self.push(c, flags);
        }
    }

    fn push(&mut self, c: char, flags: MarkFlags) {
        let start = self.text.len();
        self.text.push(c);
        self.last = flags;
        if flags.is_empty() {
            return;
        }
        match self.marks.last_mut() {
            Some(mark) if mark.range.end == start && mark.flags == flags => {
                mark.range.end = self.text.len();
            }
            _ => self.marks.push(Mark {
                range: start..self.text.len(),
                flags,
            }),
        }
    }

    /// Ends the block in hand. A block with nothing in it but blanks and
    /// no-break spaces is not a block.
    fn flush(&mut self) {
        let text = std::mem::take(&mut self.text);
        let marks = std::mem::take(&mut self.marks);
        self.pending_space = false;
        self.last = MarkFlags::NONE;
        let blank = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{a0}');
        let trimmed = text.trim_matches(blank);
        if trimmed.is_empty() {
            return;
        }
        let lead = text.len() - text.trim_start_matches(blank).len();
        let end = lead + trimmed.len();
        let marks: Vec<Mark> = marks
            .into_iter()
            .filter_map(|mark| {
                let start = mark.range.start.max(lead);
                let stop = mark.range.end.min(end);
                (start < stop).then(|| Mark {
                    range: start - lead..stop - lead,
                    flags: mark.flags,
                })
            })
            .collect();
        let mut kind = self.kind();
        match &mut kind {
            BlockKind::ListItem {
                ordered: true,
                index,
                depth,
            } => {
                let depth = usize::from(*depth);
                self.counts[depth] += 1;
                for deeper in &mut self.counts[depth + 1..] {
                    *deeper = 0;
                }
                *index = self.counts[depth];
            }
            BlockKind::ListItem { depth, .. } => {
                for deeper in &mut self.counts[usize::from(*depth)..] {
                    *deeper = 0;
                }
            }
            _ => self.counts = [0; 3],
        }
        self.out.push(Block::from_parts(
            self.next_id(),
            kind,
            trimmed.to_owned(),
            marks,
        ));
    }

    fn finish(mut self) -> Vec<Block> {
        self.flush();
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(name: &str) -> Item {
        Item::Open {
            name: name.to_owned(),
            style: None,
        }
    }

    fn close(name: &str) -> Item {
        Item::Close {
            name: name.to_owned(),
        }
    }

    fn text(text: &str) -> Item {
        Item::Text(text.to_owned())
    }

    fn names(items: &[Item]) -> Vec<String> {
        items
            .iter()
            .filter_map(|item| match item {
                Item::Open { name, .. } => Some(format!("<{name}>")),
                Item::Close { name } => Some(format!("</{name}>")),
                Item::Text(_) => None,
            })
            .collect()
    }

    #[test]
    fn the_stream_is_well_nested_and_holds_no_comment_or_hidden_content() {
        let stream =
            items("<p>a<!-- c --><script>x</script><style>y</style><b>b</b></p><title>t</title>");
        assert_eq!(
            stream,
            [
                open("html"),
                open("p"),
                text("a"),
                open("b"),
                text("b"),
                close("b"),
                close("p"),
                close("html"),
            ]
        );
    }

    #[test]
    fn names_are_lower_case_and_entities_are_decoded() {
        let stream = items("<P STYLE=\"color:red\">a &amp; b</P>");
        assert!(stream.contains(&Item::Open {
            name: "p".to_owned(),
            style: Some("color:red".to_owned()),
        }));
        assert!(stream.contains(&text("a & b")));
    }

    #[test]
    fn elements_deeper_than_the_limit_give_no_open_or_close_and_keep_their_text() {
        let html = format!("{}deep{}", "<span>".repeat(300), "</span>".repeat(300));
        let stream = items(&html);
        let opens = names(&stream)
            .iter()
            .filter(|name| *name == "<span>")
            .count();
        assert!((MAX_DEPTH - 2..300).contains(&opens), "{opens}");
        assert_eq!(
            names(&stream)
                .iter()
                .filter(|name| name.starts_with("</"))
                .count(),
            names(&stream)
                .iter()
                .filter(|name| !name.starts_with("</"))
                .count()
        );
        assert!(stream.contains(&text("deep")));
    }

    #[test]
    fn a_page_that_needs_nothing_is_not_changed_and_a_deep_one_loses_only_tags() {
        let page = "<div><p>a</p><ul><li>b</ul></div>";
        assert!(matches!(prepare(page), Cow::Borrowed(_)));
        let deep = format!("{}words{}", "<div>".repeat(2_000), "</div>".repeat(2_000));
        let cut = prepare(&deep);
        assert!(cut.contains("words"));
        assert_eq!(cut.matches("<div>").count(), MAX_PARSED_DEPTH);
        assert_eq!(cut.matches("</div>").count(), MAX_PARSED_DEPTH);
        let bold = format!("{}words{}", "<b>".repeat(100), "</b>".repeat(100));
        let cut = prepare(&bold);
        assert!(cut.contains("words"));
        assert_eq!(cut.matches("<b>").count(), MAX_OPEN_FORMATTING);
        assert_eq!(cut.matches("</b>").count(), MAX_OPEN_FORMATTING);
    }

    #[test]
    fn every_attribute_but_style_goes_and_a_text_element_is_left_alone() {
        assert_eq!(
            prepare("<p class=\"a\" STYLE='font-weight:700' id=x>t</p>"),
            "<p style=\"font-weight:700\">t</p>"
        );
        assert_eq!(prepare("<b x=0 y>t</b>"), "<b>t</b>");
        assert_eq!(prepare("<br class=a/>"), "<br>");
        assert_eq!(prepare("<br class=a />"), "<br/>");
        assert_eq!(
            prepare("<span style=\"a&quot;b\">"),
            "<span style=\"a&quot;b\">"
        );
        assert_eq!(
            prepare("<span style='a\"b'>t"),
            "<span style=\"a&quot;b\">t"
        );
        let text = "<textarea class=a><b class=c>words</b></textarea><b class=d>x</b>";
        assert_eq!(
            prepare(text),
            "<textarea><b class=c>words</b></textarea><b>x</b>"
        );
        fn style(tag: &str) -> Option<&str> {
            scan_tag(tag, 1).and_then(|t| t.style)
        }
        assert_eq!(style("a a=1 b style = \"x;y\" c>"), Some("x;y"));
        assert_eq!(style("a a=1 b>"), None);
    }

    #[test]
    fn declarations_keep_a_semicolon_inside_quotes_and_drop_important() {
        assert_eq!(
            declarations("a: 1; font-family: 'x;y'; B : c !IMPORTANT ;; d"),
            [
                ("a".to_owned(), "1".to_owned()),
                ("font-family".to_owned(), "'x;y'".to_owned()),
                ("b".to_owned(), "c".to_owned()),
            ]
        );
    }
}
