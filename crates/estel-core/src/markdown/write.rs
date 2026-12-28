//! Scene to Markdown: one canonical form.
//!
//! Blocks are separated by one blank line, so a scene break is always
//! `\n\n---\n\n` and can never turn the paragraph above it into a heading.

use estel_io::frontmatter::is_fence;
use estel_io::text::is_blank;

use crate::scene::{Block, BlockKind, Mark, MarkFlags, SceneDoc, SceneError, Written};

/// The link reference definitions in the source text of a scene.
///
/// A bracketed word that one of them makes a link in the same file reads as a
/// link, so a block that is written gets a backslash before its bracket. A
/// block that was not edited is written as it was read, and was read with the
/// definitions that were there then: only the definitions of source text that
/// was not edited count for it.
#[derive(Default)]
pub(crate) struct Defined {
    /// The labels of source text that was not edited.
    loaded: Labels,
    /// The labels of all source text.
    all: Labels,
}

/// The labels some definitions have. Whether a bracketed word is one of them
/// is asked of the reader, which matches a label with its white space and
/// line breaks folded to one space, trimmed at both ends, and its case
/// folded.
#[derive(Default)]
pub(crate) struct Labels {
    /// One definition for each label, as the reader keeps the label.
    source: String,
    /// What the reader said about a bracketed word already asked about.
    asked: std::cell::RefCell<std::collections::HashMap<String, bool>>,
}

impl Labels {
    fn add(&mut self, label: &str) {
        self.source.push('[');
        self.source.push_str(label);
        self.source.push_str("]: /\n");
    }

    /// Whether the bracketed word `[word]`, `word` as it stands between the
    /// brackets, is read as a link by a definition of these labels.
    fn make_a_link(&self, word: &str) -> bool {
        if self.source.is_empty() {
            return false;
        }
        if let Some(&known) = self.asked.borrow().get(word) {
            return known;
        }
        let source = format!("[{word}]\n\n{}", self.source);
        let links =
            pulldown_cmark::Parser::new_ext(&source, pulldown_cmark::Options::ENABLE_STRIKETHROUGH)
                .any(|event| {
                    matches!(
                        event,
                        pulldown_cmark::Event::Start(pulldown_cmark::Tag::Link { .. })
                    )
                });
        self.asked.borrow_mut().insert(word.to_owned(), links);
        links
    }
}

impl Defined {
    /// Nothing defined.
    pub(super) fn none() -> Self {
        Self::default()
    }

    /// The labels that the source text of `blocks` defines, as the reader
    /// finds them: a line of source text is a definition when the reader takes
    /// it for one, and not when it only looks like one.
    pub(super) fn of(blocks: &[Block]) -> Self {
        let mut defined = Self::default();
        for block in blocks
            .iter()
            .filter(|b| b.kind() == BlockKind::RawPassthrough && b.text().contains('['))
        {
            for label in labels_defined_by(block.text()) {
                if block.rev() == 0 {
                    defined.loaded.add(&label);
                }
                defined.all.add(&label);
            }
        }
        defined
    }

    /// Whether no label is defined.
    pub(super) fn is_empty(&self) -> bool {
        self.all.source.is_empty()
    }

    /// The labels to write a block with: all of them for a block that was
    /// edited, those that were there when the file was read for one that was
    /// not.
    fn labels(&self, edited: bool) -> &Labels {
        if edited { &self.all } else { &self.loaded }
    }
}

/// The labels the reader finds defined in `source`, read alone, as it keeps
/// them.
fn labels_defined_by(source: &str) -> Vec<String> {
    let parser =
        pulldown_cmark::Parser::new_ext(source, pulldown_cmark::Options::ENABLE_STRIKETHROUGH);
    let mut labels: Vec<String> = parser
        .reference_definitions()
        .iter()
        .map(|(label, _)| label.to_owned())
        // A label with nothing in it defines nothing.
        .filter(|label| !label.trim().is_empty())
        .collect();
    labels.sort();
    labels.dedup();
    labels
}

/// Puts a backslash in front of each `[` of `written` that opens a bracketed
/// word a definition makes a link, or in front of the `!` before a marker's
/// `[` where the reader would take the two for an image. The word is looked at as it is written,
/// with the delimiters of its marks and the backslashes in it.
fn escape_defined_labels(written: String, labels: &Labels) -> String {
    if labels.source.is_empty() || !written.contains('[') {
        return written;
    }
    let mut out = String::with_capacity(written.len() + 2);
    let mut chars = written.char_indices();
    // Where in `out` an unescaped `!` stands that ends right before the
    // character at hand, if one does.
    let mut bang = None;
    while let Some((at, ch)) = chars.next() {
        let after_bang = bang.take();
        match ch {
            '\\' => {
                out.push(ch);
                if let Some((_, next)) = chars.next() {
                    out.push(next);
                }
            }
            '!' => {
                bang = Some(out.len());
                out.push(ch);
            }
            '[' => {
                if let Some(word) = bracketed_word(&written[at + 1..])
                    && labels.make_a_link(word)
                {
                    if !crate::marker::plain_source(&written[at..at + word.len() + 2]) {
                        out.push('\\');
                    } else if let Some(bang) = after_bang {
                        // A marker stays the marker its brackets make, and
                        // beside an image mark a definition would make an
                        // image of it; the image mark is what gives way.
                        out.insert(bang, '\\');
                    }
                }
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

/// What stands between the `[` that was just read and the `]` that closes it,
/// if one does before another `[`; a backslash escapes the character after it.
fn bracketed_word(rest: &str) -> Option<&str> {
    let mut chars = rest.char_indices();
    while let Some((at, ch)) = chars.next() {
        match ch {
            '\\' => {
                chars.next();
            }
            '[' => return None,
            ']' => return Some(&rest[..at]),
            _ => {}
        }
    }
    None
}

/// How many times the body is written again at most, each time from what a
/// reader makes of the text before.
pub(crate) const MOST_ROUNDS: usize = 4;

thread_local! {
    /// Whether the search for the best way to write marks has no limit on the
    /// ways it asks about (set only by `document_searching_to_the_end`).
    static SEARCH_TO_THE_END: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// As `document`, but the search for the best way to write the marks of a run
/// has no limit on the ways it asks about; the limit on orders is the usual one.
pub(crate) fn document_searching_to_the_end(
    doc: &SceneDoc,
    most_rounds: usize,
) -> Result<Written, SceneError> {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            SEARCH_TO_THE_END.with(|on| on.set(self.0));
        }
    }
    let _reset = Reset(SEARCH_TO_THE_END.with(|on| on.replace(true)));
    document(doc, most_rounds)
}

pub(crate) fn document(doc: &SceneDoc, most_rounds: usize) -> Result<Written, SceneError> {
    let (body, rounds, settled) = settled(&doc.blocks, most_rounds);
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
    Ok(Written {
        text: out,
        rounds,
        settled,
    })
}

/// The body as a reader gives it back and a second save writes it, how many
/// times it was written again to get there, and whether it got there. Source
/// text that was edited can run into the source text before it (an indented
/// line after a blank line goes on with the list above) and is then read as
/// other blocks than the ones written; writing what is read gives the text a
/// second save would write, and that is what is saved, so a save, a reload and
/// a save write the same bytes. A scene with no edited source text is written
/// once. Only blank lines between blocks change from one round to the next.
fn settled(blocks: &[Block], most_rounds: usize) -> (String, usize, bool) {
    let mut text = body(blocks);
    if !blocks
        .iter()
        .any(|block| block.kind() == BlockKind::RawPassthrough && block.rev() != 0)
    {
        return (text, 0, true);
    }
    for rounds in 0..most_rounds {
        let again = body(&super::load::body_blocks(&text));
        if again == text {
            return (text, rounds, true);
        }
        text = again;
    }
    // One more look: the text of the last round may be the settled one.
    let settled = body(&super::load::body_blocks(&text)) == text;
    (text, most_rounds, settled)
}

/// The blocks as text, separated by blank lines. Items of a list are only
/// separated by a line break.
///
/// What is not written (a block an edit left empty) does not part two lists:
/// two lists with nothing between them are one list, which is also how a
/// reader finds them.
fn body(blocks: &[Block]) -> String {
    let defined = Defined::of(blocks);
    let (flat, edited) = flatten(blocks);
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
            parts.push(list(&items, true, &defined));
            index += run;
        } else {
            let block = &flat[index];
            parts.push(if edited[index] {
                // What an open construct takes in depends on what stands
                // before it: an indented fence after a list belongs to the
                // list.
                close_open_constructs(&parts.join("\n\n"), block.text())
            } else {
                match block.source() {
                    Some(source) => source.to_owned(),
                    None => canonical(block, true, &defined),
                }
            });
            index += 1;
        }
    }
    parts.join("\n\n")
}

/// The blocks that are written, in order: the ones an edit left empty are
/// out. A raw block that was edited and leaves something open (a fence, a
/// comment) is closed, so that it cannot take the blocks after it into
/// itself.
///
/// Alongside the blocks goes, for each, whether it is edited source text
/// whose closing line is still to be settled.
fn flatten(blocks: &[Block]) -> (Vec<std::borrow::Cow<'_, Block>>, Vec<bool>) {
    use std::borrow::Cow;
    let mut flat: Vec<Cow<Block>> = Vec::new();
    let mut edited: Vec<bool> = Vec::new();
    for block in blocks {
        if block.kind() == BlockKind::RawPassthrough && block.rev() != 0 {
            // Source text is written as it is: nothing but the blank lines
            // at its ends goes, and a line that closes what it leaves open
            // comes after it. It is never turned into other blocks, which
            // would write it in another form.
            let source = super::load::trim_blank_lines(block.text());
            if !source.is_empty() {
                flat.push(Cow::Owned(Block::from_parts(
                    block.id,
                    BlockKind::RawPassthrough,
                    source.to_owned(),
                    Vec::new(),
                )));
                edited.push(true);
            }
        } else if !is_left_out(block) {
            flat.push(Cow::Borrowed(block));
            edited.push(false);
        }
    }
    (flat, edited)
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
fn absorbs_what_follows(before: &str, source: &str) -> bool {
    let read = if before.is_empty() {
        super::load::body_blocks(&format!("{source}\n\nzz"))
    } else {
        super::load::body_blocks(&format!("{before}\n\n{source}\n\nzz"))
    };
    !matches!(
        read.last(),
        Some(last) if last.kind() == BlockKind::Paragraph && last.text() == "zz"
    )
}

/// `source` with a closing line added if, written after the text `before`, it
/// would otherwise take the blocks after it into itself; the same text when it
/// does not.
fn close_open_constructs(before: &str, source: &str) -> String {
    if !absorbs_what_follows(before, source) {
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
        if !absorbs_what_follows(before, &closed) {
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
    let mut escaped: Vec<usize> = Vec::new();
    for (range, start) in &map {
        escaped.extend(block.escapes_in(range.clone(), *start));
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
    Cow::Owned(Block::from_parts(block.id, block.kind(), new_text, marks).with_escaped(escaped))
}

/// A block in the serializer's own style. With `check` off the inline text is
/// not tried against the reader (the reader itself uses it that way, while it
/// tries a form of writing).
pub(crate) fn canonical(block: &Block, check: bool, defined: &Defined) -> String {
    let labels = defined.labels(block.rev() != 0);
    let block = &*tidy(block);
    match block.kind() {
        BlockKind::Paragraph => inline(block, false, check, labels),
        BlockKind::Heading(level) => {
            let text = Block::from_parts(
                block.id,
                block.kind(),
                block.text().replace('\n', " "),
                block.marks().to_vec(),
            )
            .with_escaped(block.escaped().to_vec());
            format!(
                "{} {}",
                "#".repeat(usize::from(level)),
                inline(&text, true, check, labels)
            )
        }
        BlockKind::Blockquote => inline(block, false, check, labels)
            .split('\n')
            .map(|line| format!("> {line}"))
            .collect::<Vec<_>>()
            .join("\n"),
        BlockKind::SceneDivider => "---".to_owned(),
        BlockKind::RawPassthrough => block.text().to_owned(),
        BlockKind::ListItem { .. } => list(std::slice::from_ref(block), check, defined),
    }
}

/// A run of list items in canonical form. A nested item is indented to the
/// text of the item above it.
///
/// Each list is written with its own sign: the one the first of its items
/// that has a sign was read with (`-`, `*` or `+`; `.` or `)` after a number);
/// when none has one, the sign of the list around it if it is of the same
/// kind, else `-` and `.`. An item an edit made, and an item of a list that
/// an edit ran into the list before it, takes the sign of its list.
pub(crate) fn list(items: &[Block], check: bool, defined: &Defined) -> String {
    let mut content_columns: Vec<usize> = Vec::new();
    let mut numbers: Vec<Option<u64>> = Vec::new();
    let mut kinds: Vec<Option<bool>> = Vec::new();
    let mut signs: Vec<char> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    for (at, item) in items.iter().enumerate() {
        let BlockKind::ListItem {
            ordered,
            index,
            depth,
        } = item.kind()
        else {
            continue;
        };
        let labels = defined.labels(item.rev() != 0);
        let item = &*tidy(item);
        // The depth the item has, and the one it is written at: no deeper
        // than one below the item above it.
        let own_depth = usize::from(depth);
        let depth = own_depth.min(content_columns.len());
        if depth == 0
            && kinds
                .first()
                .copied()
                .flatten()
                .is_some_and(|kind| kind != ordered)
        {
            // A list of the other kind is a list of its own, parted from the
            // one before it by a blank line, with its own markers.
            lines.push(String::new());
            content_columns.clear();
            numbers.clear();
            kinds.clear();
            signs.clear();
        }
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
        signs.truncate(depth + 1);
        if kinds[depth].is_none() {
            // A list inside an item with no sign of its own takes the sign of
            // the list around it when it is of the same kind.
            let around = depth
                .checked_sub(1)
                .filter(|&parent| kinds.get(parent).copied().flatten() == Some(ordered))
                .and_then(|parent| signs.get(parent).copied());
            signs.resize(depth, '-');
            signs.push(
                sign_of_list(&items[at..], own_depth, ordered)
                    .unwrap_or(around.unwrap_or(if ordered { '.' } else { '-' })),
            );
        }
        let ordered = kinds[depth].unwrap_or(ordered);
        kinds[depth] = Some(ordered);
        let sign = signs[depth];
        let first = if depth == 0 { index } else { 1 };
        let index = numbers[depth].map_or(first, |last| last + 1);
        numbers[depth] = Some(index);
        let base = depth
            .checked_sub(1)
            .map_or(0, |parent| content_columns[parent]);
        let marker = if ordered {
            format!("{index}{sign} ")
        } else {
            format!("{sign} ")
        };
        let continuation = " ".repeat(base + marker.len());
        for (number, line) in inline(item, false, check, labels).split('\n').enumerate() {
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

/// The sign of the list whose first item is the first of `items`, at that
/// item's own `depth`: the sign of the first of its items that has one. The
/// list ends at an item less deep and, at the top, at an item of the other
/// kind.
fn sign_of_list(items: &[Block], depth: usize, ordered: bool) -> Option<char> {
    for (at, item) in items.iter().enumerate() {
        let BlockKind::ListItem {
            ordered: kind,
            depth: its_depth,
            ..
        } = item.kind()
        else {
            break;
        };
        let its_depth = usize::from(its_depth);
        if its_depth < depth || (depth == 0 && at > 0 && its_depth == 0 && kind != ordered) {
            break;
        }
        if its_depth == depth
            && kind == ordered
            && let Some(sign) = item.list_sign()
        {
            return Some(sign);
        }
    }
    None
}

const DELIMITERS: [(MarkFlags, &str); 3] = [
    (MarkFlags::STRIKE, "~~"),
    (MarkFlags::BOLD, "**"),
    (MarkFlags::ITALIC, "*"),
];

/// The block's text with its marks written as Markdown and every symbol that
/// would start Markdown written with a backslash. Blanks at the edge of a
/// marked run go outside the delimiters, where Markdown needs them.
fn inline(block: &Block, heading: bool, check: bool, labels: &Labels) -> String {
    inline_within(
        block,
        heading,
        check,
        labels,
        &Search::usual_for(block.text().len()),
    )
}

/// As `inline`, with the limits of the search for how to write the marks.
///
/// When a mark cannot be carried, the text read back has fewer marks than the
/// block, and writing those would give other delimiters than the ones written
/// (the search has other marks to fit). A list whose item is not written as it
/// reads is source text, so what is written is the way the marks that are
/// carried are written: reading it gives the same marks and writing them
/// again gives the same text.
fn inline_within(
    block: &Block,
    heading: bool,
    check: bool,
    labels: &Labels,
    search: &Search,
) -> String {
    let out = inline_fitted(block, heading, check, labels, search);
    if !check || super::load::reads_back(&out, block, heading) {
        return out;
    }
    let Some(read) = super::load::read_inline(&out, heading) else {
        return out;
    };
    if read.text() != block.text() || read.marks() == block.marks() {
        return out;
    }
    // The marks that were carried, written on their own.
    let carried = Block::from_parts(
        block.id,
        block.kind(),
        block.text().to_owned(),
        read.marks().to_vec(),
    )
    .with_escaped(block.escaped().to_vec());
    // (With a search of its own: what the first one counted stays counted.)
    let own = Search::within(search.most_tries, search.most_orders);
    let again = inline_fitted(&carried, heading, check, labels, &own);
    if again != out && super::load::reads_back(&again, &carried, heading) {
        return again;
    }
    out
}

fn inline_fitted(
    block: &Block,
    heading: bool,
    check: bool,
    labels: &Labels,
    search: &Search,
) -> String {
    let all: Vec<Placed> = block.marks().iter().cloned().map(Placed::plain).collect();
    let out = inline_with_marks(block.text(), block.escaped(), &all, heading, labels);
    if !check || super::load::reads_back(&out, block, heading) {
        return out;
    }
    // A mark cannot always be written where it stands. Its edge moves in past
    // the punctuation that is in the way, as far as needed and no further; if
    // that is not enough its delimiters are tried in the other order; and when
    // two different marks start or end at one place inside a word, so that no
    // order of delimiters can close them both, the mark that cannot be closed
    // is the only one lost on that run and the others stay.
    let mut kept: Vec<Placed> = Vec::new();
    for mark in block.marks() {
        if let Some(fitted) = fit(block, &kept, mark, heading, labels) {
            kept.push(fitted);
        }
    }
    // When the one-by-one way lost something, the marks are tried again as a
    // whole with all their delimiters in view: what is lost is then no more
    // than what no order of delimiters can carry.
    let marks: Vec<Mark> = kept.iter().map(|p| p.mark.clone()).collect();
    let lost = lost_bits(block, &marks);
    if lost > 0
        && let Some(whole) = marks_as_a_whole(block, heading, lost, labels, search, &kept)
    {
        return whole;
    }
    inline_with_marks(block.text(), block.escaped(), &kept, heading, labels)
}

/// How far the search for a way to write the marks of one block goes. The
/// reader is asked about one way after the other; when the ways asked about
/// are as many as `most_tries` the search ends with the best way found so far
/// and, when it has none, the marks are written the way they were fitted one
/// by one, each against the marks before it. Nothing but a mark can be lost
/// that way, and the text is written whole and reads back as written.
struct Search {
    /// The most ways asked about for one group of marks that touch.
    most_tries: usize,
    /// The most orders of delimiters tried for one choice of marks.
    most_orders: usize,
    /// The ways asked about so far for the group of marks being settled.
    tries: std::cell::Cell<usize>,
}

impl Search {
    /// The usual limits for a block of `length` bytes: each way asked about
    /// costs a read of the whole block, so a long block gets fewer ways than a
    /// short one, and the time a block can take is about the same.
    fn usual_for(length: usize) -> Self {
        let most_tries = if SEARCH_TO_THE_END.with(std::cell::Cell::get) {
            usize::MAX
        } else {
            (600_000 / (length + 16)).clamp(500, 30_000)
        };
        Self::within(most_tries, 4096)
    }

    fn within(most_tries: usize, most_orders: usize) -> Self {
        Self {
            most_tries,
            most_orders,
            tries: std::cell::Cell::new(0),
        }
    }

    /// Counts one more way asked about, and whether it may be.
    fn one_more(&self) -> bool {
        self.tries.set(self.tries.get() + 1);
        self.tries.get() <= self.most_tries
    }
}

/// How many flags the characters of the block lose when it has `marks` and
/// not the marks it has.
fn lost_bits(block: &Block, marks: &[Mark]) -> usize {
    lost_among(block.text(), block.marks(), marks)
}

/// How many flags the characters of `text` lose when it has `marks` and not
/// the `original` ones.
fn lost_among(text: &str, original: &[Mark], marks: &[Mark]) -> usize {
    let mut lost = 0;
    for mark in original {
        for at in mark.range.clone() {
            if !text.is_char_boundary(at) {
                continue;
            }
            let kept = marks
                .iter()
                .find(|m| m.range.contains(&at))
                .map_or(MarkFlags::NONE, |m| m.flags);
            lost += DELIMITERS
                .iter()
                .filter(|(flag, _)| mark.flags.contains(*flag) && !kept.contains(*flag))
                .count();
        }
    }
    lost
}

/// The marks of the block written together, the delimiters of each in an
/// order chosen with the ones it touches in view, with as few flags left out
/// as can be and the least important ones first: the way that reads back and
/// loses less than `than`. `None` when there is none.
fn marks_as_a_whole(
    block: &Block,
    heading: bool,
    than: usize,
    labels: &Labels,
    search: &Search,
    fitted: &[Placed],
) -> Option<String> {
    // Marks that touch go together; the others do not change how a mark can be
    // written, and are settled one group after another.
    let marks = block.marks();
    let mut groups: Vec<Vec<Mark>> = Vec::new();
    for mark in marks {
        match groups.last_mut() {
            Some(group)
                if group
                    .last()
                    .is_some_and(|last| last.range.end == mark.range.start) =>
            {
                group.push(mark.clone());
            }
            _ => groups.push(vec![mark.clone()]),
        }
    }
    let mut decided: Vec<Placed> = Vec::new();
    // What the groups so far lose; the whole has to lose less than `than`.
    let mut spent = 0;
    for group in &groups {
        // Each group has the whole of the tries; one that uses them up does
        // not leave the next with none.
        search.tries.set(0);
        let room = (than - 1).checked_sub(spent)?;
        // A group that reads back only with the marks after it in the text
        // keeps the way it was fitted one by one.
        let known = Known {
            decided: &decided,
            fitted,
        };
        let ways = the_best_way_to_write(block, heading, known, group, labels, search, room)
            .unwrap_or_else(|| {
                let (from, to) = (group[0].range.start, group[group.len() - 1].range.end);
                fitted
                    .iter()
                    .filter(|placed| from <= placed.mark.range.start && placed.mark.range.end <= to)
                    .cloned()
                    .collect()
            });
        let kept: Vec<Mark> = ways.iter().map(|p| p.mark.clone()).collect();
        spent += lost_among(block.text(), group, &kept);
        decided.extend(ways);
    }
    let chosen: Vec<Mark> = decided.iter().map(|p| p.mark.clone()).collect();
    if lost_bits(block, &chosen) >= than {
        return None;
    }
    // The groups were each read with the ones before them; the whole is read
    // once more, for the ones that were not found one by one.
    let out = inline_with_marks(block.text(), block.escaped(), &decided, heading, labels);
    let whole = Block::from_parts(block.id, block.kind(), block.text().to_owned(), chosen)
        .with_escaped(block.escaped().to_vec());
    super::load::reads_back(&out, &whole, heading).then_some(out)
}

/// What is known about the marks around a group: how the marks before it are
/// written, and how each mark was fitted one by one.
#[derive(Clone, Copy)]
struct Known<'a> {
    decided: &'a [Placed],
    fitted: &'a [Placed],
}

/// How `group`, marks that touch, is written after the marks `decided`: the
/// first way that reads back, with the least left out, and no more than `room`
/// flags of characters left out; `None` when there is none.
fn the_best_way_to_write(
    block: &Block,
    heading: bool,
    known: Known<'_>,
    group: &[Mark],
    labels: &Labels,
    search: &Search,
    room: usize,
) -> Option<Vec<Placed>> {
    let Known { decided, fitted } = known;
    // Every flag of every mark: the mark it is on and its place in DELIMITERS.
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (at, mark) in group.iter().enumerate() {
        for (bit, (flag, _)) in DELIMITERS.iter().enumerate() {
            if mark.flags.contains(*flag) {
                pairs.push((at, bit));
            }
        }
    }
    let weight = |bit: usize| match DELIMITERS[bit].0 {
        MarkFlags::BOLD => 4,
        MarkFlags::ITALIC => 2,
        _ => 1,
    };
    // The sets of flags to leave out: none, then those that lose the fewest
    // characters their flag, the least important flags first.
    let many = pairs.len().min(16);
    let cost = |at: usize| {
        let text = block.text();
        let mark = &group[pairs[at].0];
        text[mark.range.clone()].chars().count()
    };
    let mut sets: Vec<Vec<usize>> = vec![Vec::new()];
    for size in 1..=many.min(3) {
        let mut pick: Vec<usize> = (0..size).collect();
        loop {
            sets.push(pick.clone());
            let Some(at) = (0..size).rev().find(|&at| pick[at] != many - size + at) else {
                break;
            };
            pick[at] += 1;
            for next in at + 1..size {
                pick[next] = pick[next - 1] + 1;
            }
        }
    }
    sets.sort_by_key(|set| {
        (
            set.iter().map(|&at| cost(at)).sum::<usize>(),
            set.iter().map(|&at| weight(pairs[at].1)).sum::<usize>(),
            set.len(),
        )
    });
    // The way that loses the fewest flags so far, and what it loses.
    let mut best: Option<(usize, Vec<Placed>)> = None;
    for set in sets {
        let dropped: usize = set.iter().map(|&at| cost(at)).sum();
        if dropped > room || best.as_ref().is_some_and(|(lost, _)| dropped >= *lost) {
            break;
        }
        let reduced: Vec<Mark> = group
            .iter()
            .enumerate()
            .filter_map(|(at, mark)| {
                let mut flags = mark.flags;
                for &index in &set {
                    let (owner, bit) = pairs[index];
                    if owner == at {
                        flags = flags.without(DELIMITERS[bit].0);
                    }
                }
                (!flags.is_empty()).then(|| Mark {
                    range: mark.range.clone(),
                    flags,
                })
            })
            .collect();
        // Each mark over its own range, and then over the ranges it may be
        // narrowed to; the least narrowing first.
        let ranges: Vec<Vec<std::ops::Range<usize>>> = reduced
            .iter()
            .map(|mark| {
                let ranges = narrowed(block, mark);
                if ranges.is_empty() {
                    vec![mark.range.clone()]
                } else {
                    ranges
                }
            })
            .collect();
        let mut fits: usize = 1;
        for each in &ranges {
            fits = fits.saturating_mul(each.len());
        }
        let mut assignments: Vec<Vec<usize>> = Vec::new();
        if fits <= MOST_NARROWINGS {
            for mut n in 0..fits {
                let mut pick = vec![0; ranges.len()];
                for (slot, each) in pick.iter_mut().zip(&ranges) {
                    *slot = n % each.len();
                    n /= each.len();
                }
                assignments.push(pick);
            }
            assignments.sort_by_key(|pick| pick.iter().sum::<usize>());
        } else {
            assignments.push(vec![0; ranges.len()]);
            // Too many to go through: the ranges the marks were fitted to
            // one by one are tried as well.
            let hinted: Vec<usize> = reduced
                .iter()
                .zip(&ranges)
                .map(|(mark, each)| {
                    fitted
                        .iter()
                        .filter(|p| {
                            mark.range.start <= p.mark.range.start
                                && p.mark.range.end <= mark.range.end
                        })
                        .find_map(|p| each.iter().position(|range| *range == p.mark.range))
                        .unwrap_or(0)
                })
                .collect();
            if hinted.iter().any(|&at| at != 0) {
                assignments.push(hinted);
            }
        }
        for pick in assignments {
            let narrowed_marks: Vec<Mark> = reduced
                .iter()
                .zip(ranges.iter().zip(&pick))
                .map(|(mark, (each, at))| Mark {
                    range: each[*at].clone(),
                    flags: mark.flags,
                })
                .collect();
            let trial = Block::from_parts(
                block.id,
                block.kind(),
                block.text().to_owned(),
                decided
                    .iter()
                    .map(|p| p.mark.clone())
                    .chain(narrowed_marks.iter().cloned())
                    .collect(),
            )
            .with_escaped(block.escaped().to_vec());
            let choices: Vec<Vec<Vec<usize>>> = narrowed_marks
                .iter()
                .map(|mark| orders(&delimiters_of(mark.flags)))
                .collect();
            for picks in the_closest_orders_first(&choices, search.most_orders) {
                if !search.one_more() {
                    return best.map(|(_, placed)| placed);
                }
                let mut placed: Vec<Placed> = decided.to_vec();
                placed.extend(narrowed_marks.iter().zip(choices.iter().zip(&picks)).map(
                    |(mark, (options, pick))| Placed {
                        mark: mark.clone(),
                        order: options[*pick].clone(),
                    },
                ));
                let out =
                    inline_with_marks(block.text(), block.escaped(), &placed, heading, labels);
                if super::load::reads_back(&out, &trial, heading) {
                    let ours = placed.split_off(decided.len());
                    let kept: Vec<Mark> = ours.iter().map(|p| p.mark.clone()).collect();
                    let lost = lost_among(block.text(), group, &kept);
                    if lost == dropped {
                        // Nothing is lost but what the set leaves out.
                        return Some(ours);
                    }
                    if lost <= room && best.as_ref().is_none_or(|(least, _)| lost < *least) {
                        best = Some((lost, ours));
                    }
                    // The first order that reads is the one for these ranges.
                    break;
                }
            }
        }
    }
    best.map(|(_, placed)| placed)
}

/// The most ways of narrowing the marks of a block that are tried together.
const MOST_NARROWINGS: usize = 64;

/// The ways to pick one order for each mark, `choices[mark][order]`, as the
/// index of the order each mark takes: first every mark in its usual order,
/// then the ways that change one mark, then two, and so on, at most `most` of
/// them. What reads back needs few marks in an order of their own, so it is
/// found among the first.
fn the_closest_orders_first(choices: &[Vec<Vec<usize>>], most: usize) -> Vec<Vec<usize>> {
    let marks = choices.len();
    let mut all: Vec<Vec<usize>> = Vec::new();
    if most == 0 {
        return all;
    }
    all.push(vec![0; marks]);
    // The marks that have another order to take.
    let free: Vec<usize> = (0..marks).filter(|&at| choices[at].len() > 1).collect();
    for changed in 1..=free.len() {
        // Every choice of `changed` marks, and every other order of each.
        let mut chosen: Vec<usize> = (0..changed).collect();
        loop {
            let mut next: Vec<usize> = vec![1; changed];
            loop {
                let mut picks = vec![0; marks];
                for (slot, &at) in chosen.iter().enumerate() {
                    picks[free[at]] = next[slot];
                }
                all.push(picks);
                if all.len() >= most {
                    return all;
                }
                // The next other order, the last mark changing first.
                let Some(slot) = (0..changed)
                    .rev()
                    .find(|&slot| next[slot] + 1 < choices[free[chosen[slot]]].len())
                else {
                    break;
                };
                next[slot] += 1;
                next[slot + 1..].fill(1);
            }
            let Some(at) = (0..changed)
                .rev()
                .find(|&at| chosen[at] != free.len() - changed + at)
            else {
                break;
            };
            chosen[at] += 1;
            for later in at + 1..changed {
                chosen[later] = chosen[later - 1] + 1;
            }
        }
    }
    all
}

/// A mark as it is written: the flags it carries, in the order their
/// delimiters open, the first being the outermost.
#[derive(Clone)]
struct Placed {
    mark: Mark,
    order: Vec<usize>,
}

impl Placed {
    /// The mark with its delimiters in the usual order.
    fn plain(mark: Mark) -> Self {
        let order = delimiters_of(mark.flags);
        Self { mark, order }
    }
}

/// The indexes into `DELIMITERS` of the flags, in the usual order.
fn delimiters_of(flags: MarkFlags) -> Vec<usize> {
    (0..DELIMITERS.len())
        .filter(|&at| flags.contains(DELIMITERS[at].0))
        .collect()
}

/// Every order of `items`, the order they come in first.
fn orders(items: &[usize]) -> Vec<Vec<usize>> {
    if items.len() <= 1 {
        return vec![items.to_vec()];
    }
    let mut all = Vec::new();
    for (at, &first) in items.iter().enumerate() {
        let mut rest = items.to_vec();
        rest.remove(at);
        for tail in orders(&rest) {
            let mut order = vec![first];
            order.extend(tail);
            all.push(order);
        }
    }
    all
}

/// The flags a mark may be written with when it cannot be written with all of
/// them: the most flags first, and among as many, the ones that matter most.
fn flag_subsets(flags: MarkFlags) -> Vec<MarkFlags> {
    let weight = |flag: MarkFlags| match flag {
        MarkFlags::BOLD => 4,
        MarkFlags::ITALIC => 2,
        _ => 1,
    };
    let own: Vec<MarkFlags> = DELIMITERS
        .iter()
        .map(|(flag, _)| *flag)
        .filter(|flag| flags.contains(*flag))
        .collect();
    let mut subsets: Vec<(usize, u32, MarkFlags)> = Vec::new();
    for bits in 1..(1u32 << own.len()) {
        let mut subset = MarkFlags::NONE;
        let (mut count, mut total) = (0, 0);
        for (at, flag) in own.iter().enumerate() {
            if bits & (1 << at) != 0 {
                subset = subset | *flag;
                count += 1;
                total += weight(*flag);
            }
        }
        subsets.push((count, total, subset));
    }
    subsets.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    subsets.into_iter().map(|(_, _, subset)| subset).collect()
}

/// Whether the text is made of punctuation and symbols alone: no letter, no
/// number, no blank.
fn is_punctuation(text: &str) -> bool {
    text.chars()
        .all(|ch| !ch.is_alphanumeric() && !ch.is_whitespace())
}

/// The ranges a mark may be written over: its own without the blanks at its
/// ends, then with its edges moved in past punctuation, as little first. None
/// when the mark holds nothing but blanks.
fn narrowed(block: &Block, mark: &Mark) -> Vec<std::ops::Range<usize>> {
    let text = block.text();
    let run = &text[mark.range.clone()];
    let lead = run.len() - run.trim_start().len();
    let trail = run.len() - run.trim_end().len();
    if lead == run.len() {
        return Vec::new();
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
    let mut ranges = Vec::new();
    for moved in 0..=(leading + trailing).min(count) {
        for front in 0..=moved.min(leading) {
            let back = moved - front;
            if back > trailing || front + back >= count {
                continue;
            }
            ranges.push(inner.start + stops[front]..inner.start + stops[count - back]);
        }
    }
    ranges
}

/// The mark as Markdown can carry it next to the marks kept so far: its edges
/// moved in past punctuation as little as Markdown needs, its delimiters in an
/// order that closes, and, only when no order does, with fewer of its flags.
/// `None` when nothing but punctuation is left of it.
fn fit(
    block: &Block,
    kept: &[Placed],
    mark: &Mark,
    heading: bool,
    labels: &Labels,
) -> Option<Placed> {
    let text = block.text();
    let ranges = narrowed(block, mark);
    if ranges.is_empty() {
        // Blanks only: written as they are, with no delimiter.
        return Some(Placed::plain(mark.clone()));
    }
    for flags in flag_subsets(mark.flags) {
        for range in &ranges {
            for order in orders(&delimiters_of(flags)) {
                let candidate = Placed {
                    mark: Mark {
                        range: range.clone(),
                        flags,
                    },
                    order,
                };
                let mut placed = kept.to_vec();
                placed.push(candidate.clone());
                let trial = Block::from_parts(
                    block.id,
                    block.kind(),
                    text.to_owned(),
                    placed.iter().map(|p| p.mark.clone()).collect(),
                )
                .with_escaped(block.escaped().to_vec());
                let written = inline_with_marks(text, block.escaped(), &placed, heading, labels);
                if super::load::reads_back(&written, &trial, heading) {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn inline_with_marks(
    text: &str,
    escaped: &[usize],
    marks: &[Placed],
    heading: bool,
    labels: &Labels,
) -> String {
    let mut pieces: Vec<(std::ops::Range<usize>, Vec<usize>)> = Vec::new();
    let mut position = 0;
    for Placed {
        mark: Mark { range, .. },
        order,
    } in marks
    {
        if range.start > position {
            pieces.push((position..range.start, Vec::new()));
        }
        let run = &text[range.clone()];
        let lead = run.len() - run.trim_start().len();
        let trail = run.len() - run.trim_end().len();
        if lead == run.len() {
            pieces.push((range.clone(), Vec::new()));
        } else {
            if lead > 0 {
                pieces.push((range.start..range.start + lead, Vec::new()));
            }
            pieces.push((range.start + lead..range.end - trail, order.clone()));
            if trail > 0 {
                pieces.push((range.end - trail..range.end, Vec::new()));
            }
        }
        position = range.end;
    }
    if position < text.len() {
        pieces.push((position..text.len(), Vec::new()));
    }

    let mut out = String::new();
    let mut open: Vec<usize> = Vec::new();
    for (range, wanted) in pieces {
        let kept = open.iter().zip(&wanted).take_while(|(a, b)| a == b).count();
        for at in open.drain(kept..).rev() {
            delimiter(&mut out, DELIMITERS[at].1);
        }
        for &at in &wanted[kept..] {
            delimiter(&mut out, DELIMITERS[at].1);
            open.push(at);
        }
        escape(&mut out, text, escaped, range, heading);
    }
    for at in open.into_iter().rev() {
        delimiter(&mut out, DELIMITERS[at].1);
    }
    escape_defined_labels(out, labels)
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
/// `[` and a lone `]` stay as they are, except the `[` of an escaped marker:
/// a bracketed word is not a link, and one a definition would make a link is
/// given its backslash after, from what is written.
fn escape(
    out: &mut String,
    text: &str,
    escaped: &[usize],
    range: std::ops::Range<usize>,
    heading: bool,
) {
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
            // A marker the block holds as plain text is written with its
            // backslash, so that it reads back as it is.
            '[' => escaped.binary_search(&at).is_ok(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlockId, MarkFlags};

    fn block(text: &str, marks: &[(std::ops::Range<usize>, MarkFlags)]) -> Block {
        Block::created(
            BlockId(1),
            BlockKind::Paragraph,
            text.to_owned(),
            marks
                .iter()
                .map(|(range, flags)| Mark {
                    range: range.clone(),
                    flags: *flags,
                })
                .collect(),
        )
    }

    fn write_within(block: &Block, search: &Search) -> String {
        inline_within(block, false, true, &Labels::default(), search)
    }

    /// A strike that closes only inside an italic, after a bold and strike.
    fn needing_a_second_order() -> Block {
        block(
            "x.y(z)w",
            &[
                (1..2, MarkFlags::BOLD | MarkFlags::STRIKE),
                (2..3, MarkFlags::ITALIC | MarkFlags::STRIKE),
            ],
        )
    }

    #[test]
    fn a_block_that_needs_a_second_order_of_delimiters_is_written_with_it() {
        let search = Search::usual_for(7);
        assert_eq!(
            write_within(&needing_a_second_order(), &search),
            "x~~**.**~~*~~y~~*(z)w"
        );
        // Few ways were asked about, far fewer than the limit.
        assert!(search.tries.get() < 100, "{}", search.tries.get());
    }

    #[test]
    fn with_one_order_a_second_order_is_not_found() {
        let search = Search::within(20_000, 1);
        assert_eq!(
            write_within(&needing_a_second_order(), &search),
            "x~~**.**~~*y*(z)w"
        );
    }

    #[test]
    fn when_the_search_is_out_of_tries_the_marks_are_written_one_by_one() {
        let block = needing_a_second_order();
        // With no way to ask about, the marks are the ones fitted one by one:
        // the bold and strike of the full stop are not carried.
        let out = write_within(&block, &Search::within(0, 4096));
        assert_eq!(out, "x.~~*y*~~(z)w");
        // With a few ways asked about, the search may have a better way or
        // not; either way the text is whole and nothing is read back that was
        // not written: no character has a flag it did not have.
        for most_tries in [0, 1, 2, 3] {
            let out = write_within(&block, &Search::within(most_tries, 4096));
            let read = super::super::load::body_blocks(&out);
            assert_eq!(read.len(), 1, "{most_tries}: {out:?}");
            assert_eq!(read[0].text(), "x.y(z)w", "{most_tries}: {out:?}");
            for mark in read[0].marks() {
                let wanted = block
                    .marks()
                    .iter()
                    .find(|m| m.range.start <= mark.range.start && mark.range.end <= m.range.end)
                    .map_or(MarkFlags::NONE, |m| m.flags);
                for (flag, _) in DELIMITERS {
                    assert!(
                        !mark.flags.contains(flag) || wanted.contains(flag),
                        "{most_tries}: {out:?}"
                    );
                }
            }
        }
    }

    /// A long word of touching runs of two letters, each with one, two or
    /// three marks, in an order that never repeats: the most a hand can make
    /// the search do, since no order of delimiters reads back for all of it
    /// and every set of flags to leave out is tried.
    fn a_word_of_many_touching_runs(runs: usize, mut state: u64) -> Block {
        let mut next = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) as usize
        };
        let text: String = ('a'..='z').cycle().take(runs * 2).collect();
        let mut marks = Vec::new();
        let mut previous = 0;
        for run in 0..runs {
            let mut kind = 1 + next() % 7;
            if kind == previous {
                kind = 1 + kind % 7;
            }
            previous = kind;
            let mut flags = MarkFlags::NONE;
            for (bit, flag) in [MarkFlags::BOLD, MarkFlags::ITALIC, MarkFlags::STRIKE]
                .into_iter()
                .enumerate()
            {
                if kind & (1 << bit) != 0 {
                    flags = flags | flag;
                }
            }
            marks.push((run * 2..run * 2 + 2, flags));
        }
        block(&text, &marks)
    }

    /// The word of many runs, a space, and the block that needs a second
    /// order: the two are far apart, so they are settled one after the other.
    fn a_heavy_group_then_a_small_one(runs: usize, state: u64) -> (Block, usize) {
        let heavy = a_word_of_many_touching_runs(runs, state);
        let tail = needing_a_second_order();
        let at = heavy.text().len() + 1;
        let mut marks: Vec<(std::ops::Range<usize>, MarkFlags)> = heavy
            .marks()
            .iter()
            .map(|m| (m.range.clone(), m.flags))
            .collect();
        marks.extend(
            tail.marks()
                .iter()
                .map(|m| (m.range.start + at..m.range.end + at, m.flags)),
        );
        (
            block(&format!("{} {}", heavy.text(), tail.text()), &marks),
            at,
        )
    }

    #[test]
    fn a_group_that_uses_the_whole_search_leaves_the_next_group_its_own() {
        let (block, at) = a_heavy_group_then_a_small_one(36, 101);
        // The first group alone uses up the tries.
        let alone = Search::within(300, 4096);
        write_within(&a_word_of_many_touching_runs(36, 101), &alone);
        assert!(alone.tries.get() > 300, "{}", alone.tries.get());
        let out = write_within(&block, &Search::within(300, 4096));
        let read = super::super::load::body_blocks(&out);
        assert_eq!(read.len(), 1, "{out:?}");
        assert_eq!(read[0].text(), block.text());
        // The small group at the end is carried whole: bold, italic and
        // strike where they were.
        let flags_at = |from: &Block, place: usize| {
            from.marks()
                .iter()
                .find(|m| m.range.contains(&place))
                .map_or(MarkFlags::NONE, |m| m.flags)
        };
        for place in at..block.text().len() {
            assert_eq!(
                flags_at(&read[0], place),
                flags_at(&block, place),
                "byte {place} of {out:?}"
            );
        }
    }

    #[test]
    fn the_worst_block_is_written_within_the_limit_with_all_its_text() {
        let mut reached = 0;
        for state in [99, 100, 101, 102] {
            let block = a_word_of_many_touching_runs(36, state);
            let search = Search::usual_for(block.text().len());
            let out = write_within(&block, &search);
            // Never more ways asked about than the limit allows, and one more
            // that is refused.
            assert!(
                search.tries.get() <= search.most_tries + 1,
                "{} ways asked about",
                search.tries.get()
            );
            reached += usize::from(search.tries.get() > search.most_tries);
            // The text is whole, and it reads back as one block.
            let read = super::super::load::body_blocks(&out);
            assert_eq!(read.len(), 1, "{out:?}");
            assert_eq!(read[0].text(), block.text());
            // And what is read back is no more than was written: no character
            // has a flag it did not have.
            for mark in read[0].marks() {
                for at in mark.range.clone() {
                    let wanted = block
                        .marks()
                        .iter()
                        .find(|m| m.range.contains(&at))
                        .map_or(MarkFlags::NONE, |m| m.flags);
                    for (flag, _) in DELIMITERS {
                        assert!(
                            !mark.flags.contains(flag) || wanted.contains(flag),
                            "{out:?}"
                        );
                    }
                }
            }
        }
        // The limit is what ended the search for at least one of them.
        assert!(reached > 0);
    }

    /// A small generator, the same on every machine.
    struct Dice(u64);

    impl Dice {
        fn below(&mut self, n: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 33) as usize) % n
        }
    }

    /// A character from the sets that make marks hard to write: Latin,
    /// Arabic and Chinese letters, digits, punctuation, the characters of
    /// Markdown, blanks and a line break.
    fn a_character(dice: &mut Dice) -> char {
        const SETS: [&str; 8] = [
            "abcdefghijklmnopqrstuvwxyz",
            "مرحباسلامكتاب",
            "漢字仮名文章書物",
            "0123456789",
            ".,;:!?()[]{}<>\"'/@&%$^=|",
            "_*~#>-+\\`",
            " ",
            "\n",
        ];
        const WEIGHTS: [usize; 8] = [45, 8, 8, 4, 15, 12, 6, 2];
        let mut at = dice.below(WEIGHTS.iter().sum());
        let mut set = 0;
        while at >= WEIGHTS[set] {
            at -= WEIGHTS[set];
            set += 1;
        }
        let chars: Vec<char> = SETS[set].chars().collect();
        chars[dice.below(chars.len())]
    }

    /// A character of punctuation or Markdown.
    fn a_punctuation(dice: &mut Dice) -> char {
        let chars: Vec<char> = ".,;:!?()[]{}<>\"'/@&%$^=|_*~#>-+\\`".chars().collect();
        chars[dice.below(chars.len())]
    }

    /// The flags of the marks of a run, `flags` in all, as sets of one, two
    /// or three of the three, in an order the dice give.
    fn a_chain_of_flags(dice: &mut Dice, flags: usize) -> Vec<MarkFlags> {
        const SETS: [[MarkFlags; 3]; 3] = [
            [MarkFlags::BOLD, MarkFlags::ITALIC, MarkFlags::STRIKE],
            [MarkFlags::ITALIC, MarkFlags::STRIKE, MarkFlags::BOLD],
            [MarkFlags::STRIKE, MarkFlags::BOLD, MarkFlags::ITALIC],
        ];
        let mut chain = Vec::new();
        let mut left = flags;
        while left > 0 {
            let size = 1 + dice.below(left.min(3));
            let first = dice.below(3);
            let mut set = MarkFlags::NONE;
            // One flag, or two of the three, or all three.
            for flag in &SETS[first][..size] {
                set = set.with(*flag);
            }
            chain.push(set);
            left -= size;
        }
        chain
    }

    /// The flags of a block's run of touching marks, the most of any.
    fn flags_of_the_run(block: &Block) -> usize {
        let mut most = 0;
        let mut now = 0;
        let mut end = None;
        for mark in block.marks() {
            if end != Some(mark.range.start) {
                now = 0;
            }
            now += DELIMITERS
                .iter()
                .filter(|(flag, _)| mark.flags.contains(*flag))
                .count();
            most = most.max(now);
            end = Some(mark.range.end);
        }
        most
    }

    /// The most characters a mark is given in the runs the tests make: up to
    /// this many, with punctuation, blanks, a line break and the characters
    /// of Markdown at its edges and inside.
    const WIDEST_MARK: usize = 16;

    /// A block with one run of touching marks of `flags` flags in all, each
    /// mark on one to `WIDEST_MARK` characters, in text of `length` bytes at
    /// least.
    fn a_run_of_marks(dice: &mut Dice, flags: usize, length: usize) -> (Block, bool) {
        let chain = a_chain_of_flags(dice, flags);
        let mut text = String::new();
        for _ in 0..dice.below(6) {
            text.push(a_character(dice));
        }
        let mut marks = Vec::new();
        for set in chain {
            let from = text.len();
            // Mostly short marks, as often as not up to the widest.
            let width = match dice.below(3) {
                0 => [1, 1, 2, 2, 3, 3, 4][dice.below(7)],
                1 => 1 + dice.below(8),
                _ => 1 + dice.below(WIDEST_MARK),
            };
            // Marks of punctuation only, or with punctuation, blanks or an
            // escape at the edges, are the ones that may be written over
            // several ranges.
            let kind = dice.below(5);
            for at in 0..width {
                let edge = at == 0 || at + 1 == width;
                text.push(match kind {
                    0 => a_punctuation(dice),
                    1 if edge => a_punctuation(dice),
                    2 if edge => [' ', '\\', '\n', '\t', '*', '_', '~', '`'][dice.below(8)],
                    3 if !edge => a_punctuation(dice),
                    _ => a_character(dice),
                });
            }
            marks.push((from..text.len(), set));
        }
        for _ in 0..dice.below(6) {
            text.push(a_character(dice));
        }
        // The rest of the length, in words around the run: before or after.
        let mut more = String::new();
        let mut words = "lorem ipsum ".chars().cycle();
        while text.len() + more.len() < length {
            more.extend(words.next());
        }
        if dice.below(2) == 0 {
            text.push_str(&more);
        } else {
            let shift = more.len();
            text.insert_str(0, &more);
            for (range, _) in &mut marks {
                *range = range.start + shift..range.end + shift;
            }
        }
        let heading = !text.contains('\n') && dice.below(4) == 0;
        (block(&text, &marks), heading)
    }

    /// The ways a complete search asks about for one block: no limit on the
    /// ways, 4096 orders as usual.
    fn tries_of_a_complete_search(block: &Block, heading: bool) -> usize {
        let search = Search::within(usize::MAX / 2, 4096);
        inline_within(block, heading, true, &Labels::default(), &search);
        search.tries.get()
    }

    /// Every sequence of the sets of flags with `flags` flags in all.
    fn every_chain(flags: usize) -> Vec<Vec<MarkFlags>> {
        let all: [MarkFlags; 7] = [
            MarkFlags::BOLD,
            MarkFlags::ITALIC,
            MarkFlags::STRIKE,
            MarkFlags::BOLD.with(MarkFlags::ITALIC),
            MarkFlags::BOLD.with(MarkFlags::STRIKE),
            MarkFlags::ITALIC.with(MarkFlags::STRIKE),
            MarkFlags::BOLD
                .with(MarkFlags::ITALIC)
                .with(MarkFlags::STRIKE),
        ];
        fn go(
            all: &[MarkFlags],
            left: usize,
            so_far: &mut Vec<MarkFlags>,
            out: &mut Vec<Vec<MarkFlags>>,
        ) {
            if left == 0 {
                out.push(so_far.clone());
                return;
            }
            for &set in all {
                let size = DELIMITERS
                    .iter()
                    .filter(|(flag, _)| set.contains(*flag))
                    .count();
                if size <= left {
                    so_far.push(set);
                    go(all, left - size, so_far, out);
                    so_far.pop();
                }
            }
        }
        let mut out = Vec::new();
        go(&all, flags, &mut Vec::new(), &mut out);
        out
    }

    /// The most ways a complete search asks about, for runs of touching marks
    /// of each number of flags, with the block it was for. Every run of marks
    /// on one character each is tried over ten texts, up to eight flags, as a
    /// paragraph and as a heading; random runs of marks of one to sixteen
    /// characters in blocks of up to 600 bytes are tried besides. `cargo test --release -p
    /// estel-core --lib the_most_tries -- --ignored --nocapture`.
    #[test]
    #[ignore = "a long measurement, for the limits the other tests name"]
    fn the_most_tries_a_complete_search_needs_by_flags() {
        use std::sync::Mutex;
        use std::sync::atomic::{AtomicUsize, Ordering};
        const TEXTS: [&str; 10] = [
            "abcdefghij",
            "مرحباسلام",
            "漢字仮名文章書物",
            "a.b(c)d,e;f:",
            "a_b*c~d_e*f~",
            "a\\b#c>d-e+f",
            "a1b2c3d4e5f6",
            "ab cd ef gh i",
            "a\nb\nc\nd\ne\nf",
            "aم漢b_c*d~e.f",
        ];
        // One job: the flags and how it is made, by number.
        let mut jobs: Vec<(usize, Vec<MarkFlags>, usize, bool)> = Vec::new();
        for flags in 1..=8 {
            for chain in every_chain(flags) {
                for text in 0..TEXTS.len() {
                    for heading in [false, true] {
                        jobs.push((flags, chain.clone(), text, heading));
                    }
                }
            }
        }
        // `ESTEL_ENUMERATE=0` leaves the enumeration out, and
        // `ESTEL_RANDOM_UP_TO` the numbers of flags above it.
        if std::env::var("ESTEL_ENUMERATE").is_ok_and(|v| v == "0") {
            jobs.clear();
        }
        let up_to: usize = std::env::var("ESTEL_RANDOM_UP_TO")
            .ok()
            .and_then(|n| n.parse().ok())
            .unwrap_or(10);
        let enumerated = jobs.len();
        // Random runs: as many for each number of flags as the search takes
        // time for, with the number of flags 1 to 10.
        let scale: usize = std::env::var("ESTEL_RANDOM_RUNS")
            .ok()
            .and_then(|n| n.parse().ok())
            .unwrap_or(10_000);
        let shares = [1, 1, 1, 1, 1, 1, 1, 1, 1, 1];
        let weights = [10, 10, 10, 10, 10, 5, 3, 2, 1, 1];
        let randoms: Vec<usize> = (0..up_to.min(10))
            .flat_map(|at| std::iter::repeat_n(at + 1, scale * weights[at] * shares[at] / 10))
            .collect();
        let random = randoms.len();
        let next = AtomicUsize::new(0);
        // Per number of flags: runs tried, the most ways, and the block.
        let found: Mutex<Vec<(usize, usize, String)>> = Mutex::new(vec![(0, 0, String::new()); 12]);
        let workers = std::thread::available_parallelism().map_or(4, usize::from);
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        let job = next.fetch_add(1, Ordering::Relaxed);
                        if job >= enumerated + random {
                            return;
                        }
                        let (flags, block, heading, how) = if job < enumerated {
                            let (flags, chain, text, heading) = &jobs[job];
                            let chars: Vec<char> = TEXTS[*text].chars().collect();
                            let mut text = String::from("x");
                            let mut marks = Vec::new();
                            for (at, set) in chain.iter().enumerate() {
                                let from = text.len();
                                text.push(chars[at % chars.len()]);
                                marks.push((from..text.len(), *set));
                            }
                            text.push('y');
                            let heading = *heading && !text.contains('\n');
                            (*flags, block(&text, &marks), heading, "enumerated")
                        } else {
                            let at = job - enumerated;
                            let flags = randoms[at];
                            let mut dice = Dice(at as u64 * 7919 + 13);
                            let length = [0, 40, 120, 300, 600][dice.below(5)];
                            let (block, heading) = a_run_of_marks(&mut dice, flags, length);
                            (flags, block, heading, "random")
                        };
                        let tries = tries_of_a_complete_search(&block, heading);
                        let mut found = found.lock().unwrap();
                        let slot = &mut found[flags_of_the_run(&block).min(11)];
                        slot.0 += 1;
                        if tries > slot.1 {
                            slot.1 = tries;
                            slot.2 = format!(
                                "{how} heading {heading} {} bytes {:?} {:?}",
                                block.text().len(),
                                block.text(),
                                block.marks()
                            );
                        }
                        let _ = flags;
                    }
                });
            }
        });
        println!("{enumerated} runs enumerated, {random} random");
        for (flags, (runs, most, block)) in found.lock().unwrap().iter().enumerate() {
            if *runs > 0 {
                println!("flags {flags}: {runs} runs, most ways asked about {most}: {block}");
            }
        }
    }

    /// The most flags in a run of touching marks for which the search must
    /// never stop on its limit, and the longest block, in bytes, for which it
    /// must not. The sequence test (`edit_sequences`) asks the writer for the
    /// best way in just these runs; the numbers are the same there. The limit
    /// is `600_000 / (length + 16)` ways asked about, and the most a complete
    /// search took for a run of 3 flags was 825 (marks of one to sixteen
    /// characters, six million random runs; 2 flags: 220, 1 flag: 55), so 347
    /// bytes is the longest block whose limit, 1650, is twice that.
    const ASKED_FLAGS: usize = 3;
    const ASKED_BYTES: usize = 347;

    /// A search for a run within the two numbers above never stops on its
    /// limit, in any paragraph or heading: it asked about no more ways than
    /// the limit allows, and the limit was not what ended it.
    #[test]
    fn the_search_for_a_run_the_test_asks_the_best_of_never_stops_on_its_limit() {
        the_search_never_stops_on_its_limit(600);
    }

    /// The same with twelve thousand random runs. `cargo test --release -p
    /// estel-core --lib the_search_for_a_run -- --ignored`.
    #[test]
    #[ignore = "a long run: the same test with many more random runs"]
    fn the_search_for_a_run_the_test_asks_the_best_of_never_stops_on_its_limit_on_many_runs() {
        the_search_never_stops_on_its_limit(12_000);
    }

    fn the_search_never_stops_on_its_limit(random_runs: u64) {
        let mut asked = 0;
        let mut most = 0;
        let mut check = |block: &Block, heading: bool| {
            let search = Search::usual_for(block.text().len());
            inline_within(block, heading, true, &Labels::default(), &search);
            most = most.max(search.tries.get());
            assert!(
                search.tries.get() <= search.most_tries,
                "{} ways asked about of {} for {:?} {:?}",
                search.tries.get(),
                search.most_tries,
                block.text(),
                block.marks()
            );
            asked += 1;
        };
        // Every run of up to three flags on one character each, in texts of
        // the longest length.
        const TEXTS: [&str; 6] = [
            "abcdefgh",
            "a.b(c)d*e_f~",
            "مرحباسلام",
            "漢字仮名文章",
            "a\\b#c>d-e+f",
            "ab cd ef gh",
        ];
        for flags in 1..=ASKED_FLAGS {
            for chain in every_chain(flags) {
                for text in TEXTS {
                    let mut body = String::from("x");
                    let mut marks = Vec::new();
                    for (at, set) in chain.iter().enumerate() {
                        let ch = text.chars().cycle().nth(at).unwrap();
                        let from = body.len();
                        body.push(ch);
                        marks.push((from..body.len(), *set));
                    }
                    let mut words = "lorem ipsum ".chars().cycle();
                    while body.len() < ASKED_BYTES {
                        body.extend(words.next());
                    }
                    assert!(body.len() <= ASKED_BYTES);
                    check(&block(&body, &marks), false);
                    if !body.contains('\n') {
                        check(&block(&body, &marks), true);
                    }
                }
            }
        }
        // The runs that took the most ways of a complete search for one, two
        // and three flags, in the longest block, the words before them and
        // after them.
        let (b, i, st) = (MarkFlags::BOLD, MarkFlags::ITALIC, MarkFlags::STRIKE);
        #[allow(clippy::type_complexity)]
        let worst: [(&str, Vec<(std::ops::Range<usize>, MarkFlags)>, bool); 4] = [
            ("%!}\"ت<漢m", vec![(0..4, b)], true),
            ("仮 \\:-$|>_} \n j", vec![(5..9, st), (9..12, b)], false),
            (",vo文,>:)*,%-", vec![(6..9, b), (9..13, i | st)], true),
            // The run that took the most with marks of up to sixteen
            // characters: three flags on ten characters of punctuation.
            ("\n#hgj/}|+}$,'}]o> ", vec![(5..15, b | i | st)], false),
        ];
        for (text, marks, heading) in worst {
            // Where the block ends changes the ways asked about, so every
            // length of the last dozen bytes is tried.
            for length in ASKED_BYTES - 12..=ASKED_BYTES {
                for before in [true, false] {
                    let mut words = "lorem ipsum ".chars().cycle();
                    let mut more = String::new();
                    while text.len() + more.len() < length {
                        more.extend(words.next());
                    }
                    let (body, marks) = if before {
                        let shifted = marks
                            .iter()
                            .map(|(r, f)| (r.start + more.len()..r.end + more.len(), *f))
                            .collect::<Vec<_>>();
                        (format!("{more}{text}"), shifted)
                    } else {
                        (format!("{text}{more}"), marks.clone())
                    };
                    check(&block(&body, &marks), heading);
                }
            }
        }
        // And runs of marks of one to sixteen characters, of punctuation,
        // blanks, escapes and letters, in blocks of every length up to the
        // longest.
        for case in 0..random_runs {
            let mut dice = Dice(case * 104_729 + 7);
            let flags = 1 + dice.below(ASKED_FLAGS);
            let length = [0, 30, 100, 200, 300, ASKED_BYTES][dice.below(6)];
            let (block, heading) = a_run_of_marks(&mut dice, flags, length);
            assert!(block.text().len() <= ASKED_BYTES, "{}", block.text().len());
            check(&block, heading);
        }
        println!("{asked} runs, the most ways asked about {most}");
        assert!(asked > random_runs, "{asked}");
        assert!(most > 0);
    }
}
