//! Scene to Markdown: one canonical form.
//!
//! Blocks are separated by one blank line, so a scene break is always
//! `\n\n---\n\n` and can never turn the paragraph above it into a heading.

use estel_io::frontmatter::is_fence;
use estel_io::text::is_blank;

use crate::scene::{Block, BlockKind, Mark, MarkFlags, SceneDoc, SceneError, Written};

thread_local! {
    /// The labels the scene being written defines for link references, in the
    /// form a reader compares them (lower case, blanks as one space).
    static DEFINED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Holds the labels of a scene's link reference definitions while it is
/// written, and gives the earlier ones back after.
pub(super) struct Defined(Vec<String>);

impl Defined {
    /// The labels that the source text of `blocks` defines. A bracketed word
    /// that is one of them reads as a link in the same file, so its bracket is
    /// written with a backslash.
    pub(super) fn of(blocks: &[Block]) -> Self {
        let mut labels = Vec::new();
        for block in blocks
            .iter()
            .filter(|b| b.kind() == BlockKind::RawPassthrough)
        {
            for line in block.text().split('\n') {
                let line = line.trim_start_matches(' ');
                let Some(rest) = line.strip_prefix('[') else {
                    continue;
                };
                if let Some((label, after)) = rest.split_once(']')
                    && after.starts_with(':')
                    && !label.contains('[')
                {
                    let label = normal_label(label);
                    // A label with nothing in it defines nothing.
                    if !label.is_empty() {
                        labels.push(label);
                    }
                }
            }
        }
        Self(DEFINED.replace(labels))
    }

    /// Nothing defined: what the reader does while it compares what it reads
    /// with how a block is written.
    pub(super) fn none() -> Self {
        Self(DEFINED.replace(Vec::new()))
    }

    /// Whether no label is defined.
    pub(super) fn is_empty(&self) -> bool {
        DEFINED.with(|defined| defined.borrow().is_empty())
    }
}

impl Drop for Defined {
    fn drop(&mut self) {
        DEFINED.replace(std::mem::take(&mut self.0));
    }
}

fn normal_label(label: &str) -> String {
    label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Whether the `[` at `at` opens a bracketed word that is a defined label.
fn opens_defined_label(text: &str, at: usize) -> bool {
    let rest = &text[at + 1..];
    let Some(end) = rest.find([']', '[', '\n']) else {
        return false;
    };
    rest[end..].starts_with(']')
        && DEFINED.with(|defined| defined.borrow().contains(&normal_label(&rest[..end])))
}

/// How many times the body is written again at most, each time from what a
/// reader makes of the text before.
const MOST_ROUNDS: usize = 4;

pub(crate) fn document(doc: &SceneDoc) -> Result<Written, SceneError> {
    let (body, rounds, settled) = settled(&doc.blocks);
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
fn settled(blocks: &[Block]) -> (String, usize, bool) {
    let mut text = body(blocks);
    if !blocks
        .iter()
        .any(|block| block.kind() == BlockKind::RawPassthrough && block.rev() != 0)
    {
        return (text, 0, true);
    }
    for rounds in 0..MOST_ROUNDS {
        let again = body(&super::load::body_blocks(&text));
        if again == text {
            return (text, rounds, true);
        }
        text = again;
    }
    // One more look: the text of the last round may be the settled one.
    let settled = body(&super::load::body_blocks(&text)) == text;
    (text, MOST_ROUNDS, settled)
}

/// The blocks as text, separated by blank lines. Items of a list are only
/// separated by a line break.
///
/// What is not written (a block an edit left empty) does not part two lists:
/// two lists with nothing between them are one list, which is also how a
/// reader finds them.
fn body(blocks: &[Block]) -> String {
    let _defined = Defined::of(blocks);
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
/// out. A raw block that was edited and leaves something open (a fence, a
/// comment) is closed, so that it cannot take the blocks after it into
/// itself.
fn flatten(blocks: &[Block]) -> Vec<std::borrow::Cow<'_, Block>> {
    use std::borrow::Cow;
    let mut flat: Vec<Cow<Block>> = Vec::new();
    for block in blocks {
        if block.kind() == BlockKind::RawPassthrough && block.rev() != 0 {
            // Source text is written as it is: nothing but the blank lines
            // at its ends goes, and a line that closes what it leaves open
            // comes after it. It is never turned into other blocks, which
            // would write it in another form.
            let source = super::load::trim_blank_lines(block.text());
            if !source.is_empty() {
                let text = close_open_constructs(source);
                flat.push(Cow::Owned(Block::from_parts(
                    block.id,
                    BlockKind::RawPassthrough,
                    text,
                    Vec::new(),
                )));
            }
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

/// A block in the serializer's own style. With `check` off, or while the
/// reader is trying a form of writing, the inline text is not tried against
/// the reader.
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
    let all: Vec<Placed> = block.marks().iter().cloned().map(Placed::plain).collect();
    let out = inline_with_marks(block.text(), &all, heading);
    // While the reader tries a form of writing it does not try another inside.
    if !check || super::load::trying() || super::load::reads_back(&out, block, heading) {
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
        if let Some(fitted) = fit(block, &kept, mark, heading) {
            kept.push(fitted);
        }
    }
    // When the one-by-one way lost something, the marks are tried again as a
    // whole with all their delimiters in view: what is lost is then no more
    // than what no order of delimiters can carry.
    let marks: Vec<Mark> = kept.iter().map(|p| p.mark.clone()).collect();
    let lost = lost_bits(block, &marks);
    if lost > 0
        && let Some(whole) = marks_as_a_whole(block, heading, lost)
    {
        return whole;
    }
    inline_with_marks(block.text(), &kept, heading)
}

/// The most ways of writing the marks of a block as a whole that are tried.
const MOST_TRIES: usize = 20_000;

/// How many flags the characters of the block lose when it has `marks` and
/// not the marks it has.
fn lost_bits(block: &Block, marks: &[Mark]) -> usize {
    let mut lost = 0;
    for mark in block.marks() {
        for at in mark.range.clone() {
            if !block.text().is_char_boundary(at) {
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
fn marks_as_a_whole(block: &Block, heading: bool, than: usize) -> Option<String> {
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
    for group in &groups {
        decided.extend(the_best_way_to_write(block, heading, &decided, group)?);
    }
    let chosen: Vec<Mark> = decided.iter().map(|p| p.mark.clone()).collect();
    (lost_bits(block, &chosen) < than).then(|| inline_with_marks(block.text(), &decided, heading))
}

/// How `group`, marks that touch, is written after the marks `decided`: the
/// first way that reads back, with the least left out.
fn the_best_way_to_write(
    block: &Block,
    heading: bool,
    decided: &[Placed],
    group: &[Mark],
) -> Option<Vec<Placed>> {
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
    // The sets of flags to leave out: none, then one, two and three.
    let many = pairs.len().min(16);
    let mut sets: Vec<Vec<usize>> = vec![Vec::new()];
    for size in 1..=many.min(3) {
        let mut of_size: Vec<Vec<usize>> = Vec::new();
        let mut pick: Vec<usize> = (0..size).collect();
        loop {
            of_size.push(pick.clone());
            let Some(at) = (0..size).rev().find(|&at| pick[at] != many - size + at) else {
                break;
            };
            pick[at] += 1;
            for next in at + 1..size {
                pick[next] = pick[next - 1] + 1;
            }
        }
        of_size.sort_by_key(|set| set.iter().map(|&at| weight(pairs[at].1)).sum::<usize>());
        sets.extend(of_size);
    }
    let mut tries = 0;
    for set in sets {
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
            );
            let choices: Vec<Vec<Vec<usize>>> = narrowed_marks
                .iter()
                .map(|mark| orders(&delimiters_of(mark.flags)))
                .collect();
            let total = choices
                .iter()
                .fold(1usize, |all, options| all.saturating_mul(options.len()));
            for mut combo in 0..total.min(MOST_ORDERS) {
                tries += 1;
                if tries > MOST_TRIES {
                    return None;
                }
                // The last mark changes first.
                let mut picks = vec![0; choices.len()];
                for (slot, options) in picks.iter_mut().zip(&choices).rev() {
                    *slot = combo % options.len();
                    combo /= options.len();
                }
                let mut placed: Vec<Placed> = decided.to_vec();
                placed.extend(narrowed_marks.iter().zip(choices.iter().zip(&picks)).map(
                    |(mark, (options, pick))| Placed {
                        mark: mark.clone(),
                        order: options[*pick].clone(),
                    },
                ));
                let out = inline_with_marks(block.text(), &placed, heading);
                if super::load::reads_back(&out, &trial, heading) {
                    return Some(placed.split_off(decided.len()));
                }
            }
        }
    }
    None
}

/// The most orders of delimiters tried for one set of marks.
const MOST_ORDERS: usize = 4096;

/// The most ways of narrowing the marks of a block that are tried together.
const MOST_NARROWINGS: usize = 64;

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
fn fit(block: &Block, kept: &[Placed], mark: &Mark, heading: bool) -> Option<Placed> {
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
                );
                let written = inline_with_marks(text, &placed, heading);
                if super::load::reads_back(&written, &trial, heading) {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn inline_with_marks(text: &str, marks: &[Placed], heading: bool) -> String {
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
            '[' => opens_defined_label(text, at),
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
