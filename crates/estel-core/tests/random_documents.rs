//! Many generated scene files, loaded and saved, against a small oracle.
//!
//! The oracle below knows how each document was built and what a save may
//! change in a file Estel did not write. It never calls the loader or the
//! serializer. The generator is deterministic: a fixed list of seeds, so a
//! failure prints the seed and the input and can be repeated.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

use estel_core::{BlockKind, SceneDoc, SceneError};

const SEEDS: [u64; 8] = [1, 2, 3, 5, 8, 13, 21, 34];
const DOCUMENTS_PER_SEED: usize = 4_000;

// A small deterministic random source (splitmix64).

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

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<'a>(&mut self, items: &'a [&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

// Pieces of text.

/// Words that may start a line.
const PLAIN: [&str; 17] = [
    "moon",
    "tide",
    "Mara",
    "a",
    "I",
    "caf\u{e9}",
    "\u{6bb5}\u{843d}",
    "x\u{a0}y",
    "wait\u{3000}now",
    "k\u{feff}z",
    "\u{feff}k",
    "a\u{2028}b",
    "n\u{85}l",
    "\u{2028}",
    "\u{85}",
    "\u{a0}",
    "\u{3000}",
];

/// Words that look like Markdown, never placed first on a line.
const SPECIAL: [&str; 16] = [
    "*star*", "__b__", "~~s~~", "a_b", "1.", "\\*", "[TODO]", "[l](u)", "&amp;", "<i>", "`c`",
    "#tag", "2>1", "a-b", "=", "+",
];

/// What may follow the last word of a line.
const ENDINGS: [&str; 10] = [
    "", "", "", " ", "  ", "\t", " \t", "\u{a0}", "\u{3000}", "   ",
];

/// A line that holds only blanks.
const BLANK_LINES: [&str; 7] = ["", "", " ", "\t", "  ", " \t", "    "];

/// Space characters that are not blanks to Markdown, put after dashes.
const UNICODE_SPACES: [&str; 3] = ["\u{a0}", "\u{2003}", "\u{3000}"];

fn words(rng: &mut Rng, specials: bool) -> String {
    let mut line = rng.pick(&PLAIN).to_owned();
    for _ in 0..rng.below(4) {
        line.push_str(if rng.chance(15) { "  " } else { " " });
        if specials && rng.chance(40) {
            line.push_str(rng.pick(&SPECIAL));
        } else {
            line.push_str(rng.pick(&PLAIN));
        }
    }
    line
}

fn spaces(n: usize) -> String {
    " ".repeat(n)
}

/// Inline Markdown the model does not represent: the block is kept raw.
fn needs_raw(text: &str) -> bool {
    ["[l](u)", "`c`", "<i>"]
        .iter()
        .any(|inline| text.contains(inline))
}

// Fragments: the blocks a document is built from.

struct Fragment {
    /// The fragment as written, lines joined by `\n`.
    text: String,
    /// The kinds of the blocks the loader must read it as, on its own.
    kinds: Vec<BlockKind>,
    /// Spaces in front of its first line.
    indent: usize,
    /// For a list: the column its items' content starts at. A later block
    /// indented at least that far continues the list (see `case`).
    list_offset: Option<usize>,
}

struct Style {
    /// The column of the list the previous fragments left open, if any.
    open_list: Option<usize>,
    /// Dividers and underlines made of dashes would close a fence that was
    /// left open.
    dash_dividers: bool,
}

/// An indentation for a block that is one line, or whose later lines the
/// list item above would take along anyway.
fn indent_wide(rng: &mut Rng) -> usize {
    rng.below(4)
}

/// An indentation for a block that must not be taken into an open list:
/// its later lines start blocks of their own.
fn indent_narrow(rng: &mut Rng, style: &Style) -> usize {
    rng.below(if style.open_list.is_some() { 2 } else { 4 })
}

fn paragraph(rng: &mut Rng) -> Fragment {
    let count = 1 + rng.below(3);
    let indent = indent_wide(rng);
    let mut lines = Vec::new();
    let mut hard_break = false;
    for at in 0..count {
        let lead = if at == 0 {
            spaces(indent)
        } else {
            spaces(rng.below(3))
        };
        let end = if at + 1 == count {
            rng.pick(&ENDINGS)
        } else {
            let end = rng.pick(&["", "", "  ", " "]);
            hard_break |= end == "  ";
            end
        };
        lines.push(format!("{lead}{}{end}", words(rng, true)));
    }
    let text = lines.join("\n");
    // A line that ends in two spaces is a hard break, which the model lacks.
    let kind = if hard_break || needs_raw(&text) {
        BlockKind::RawPassthrough
    } else {
        BlockKind::Paragraph
    };
    Fragment {
        text,
        kinds: vec![kind],
        indent,
        list_offset: None,
    }
}

fn heading(rng: &mut Rng) -> Fragment {
    let level = 1 + rng.below(3);
    let indent = indent_wide(rng);
    let text = format!(
        "{}{} {}{}",
        spaces(indent),
        "#".repeat(level),
        words(rng, true),
        rng.pick(&ENDINGS)
    );
    let kind = if needs_raw(&text) {
        BlockKind::RawPassthrough
    } else {
        BlockKind::Heading(level as u8)
    };
    Fragment {
        text,
        kinds: vec![kind],
        indent,
        list_offset: None,
    }
}

/// A heading written as a line of words with a line of `=` or `-` under it.
fn setext_heading(rng: &mut Rng, style: &Style) -> Fragment {
    let indent = indent_narrow(rng, style);
    let title = format!(
        "{}{}{}",
        spaces(indent),
        words(rng, true),
        rng.pick(&ENDINGS)
    );
    let (underline, level) = if style.dash_dividers && rng.chance(50) {
        ("-".repeat(2 + rng.below(3)), 2)
    } else {
        ("=".repeat(1 + rng.below(4)), 1)
    };
    let text = format!(
        "{title}\n{}{underline}{}",
        spaces(rng.below(4)),
        rng.pick(&["", "", "  ", "\t"])
    );
    let kind = if needs_raw(&title) {
        BlockKind::RawPassthrough
    } else {
        BlockKind::Heading(level)
    };
    Fragment {
        text,
        kinds: vec![kind],
        indent,
        list_offset: None,
    }
}

fn quote(rng: &mut Rng, style: &Style) -> Fragment {
    let count = 1 + rng.below(2);
    // A second line starts a block of its own, so it must not sit in a list.
    let indent = if count > 1 {
        indent_narrow(rng, style)
    } else {
        indent_wide(rng)
    };
    let mut lines = Vec::new();
    for at in 0..count {
        let lead = if at == 0 {
            spaces(indent)
        } else {
            String::new()
        };
        let marker = if at == 0 {
            "> "
        } else {
            rng.pick(&["> ", ">", ""])
        };
        let end = if at + 1 == count {
            rng.pick(&ENDINGS)
        } else {
            ""
        };
        lines.push(format!("{lead}{marker}{}{end}", words(rng, true)));
    }
    let text = lines.join("\n");
    let kind = if needs_raw(&text) {
        BlockKind::RawPassthrough
    } else {
        BlockKind::Blockquote
    };
    Fragment {
        text,
        kinds: vec![kind],
        indent,
        list_offset: None,
    }
}

fn divider(rng: &mut Rng, style: &Style) -> Fragment {
    let mut choices: Vec<&str> = vec!["***", "___", "* * *", "___\t", "- - -"];
    if style.dash_dividers {
        choices.extend(["---", "---", "---  ", "-----"]);
    }
    if style.open_list.is_some() {
        // A marker that could start an item of the list before it.
        choices.retain(|choice| !choice.starts_with("- -") && !choice.starts_with("* *"));
    }
    let choice = choices[rng.below(choices.len())];
    let indent = indent_wide(rng);
    Fragment {
        text: format!("{}{choice}", spaces(indent)),
        kinds: vec![BlockKind::SceneDivider],
        indent,
        list_offset: None,
    }
}

/// A line of dashes followed by a space character that is not a blank: not a
/// fence and not a scene break, just words.
fn dashes_and_a_space(rng: &mut Rng) -> Fragment {
    let indent = indent_wide(rng);
    let mut text = format!(
        "{}---{}{}",
        spaces(indent),
        rng.pick(&["", "", " "]),
        rng.pick(&UNICODE_SPACES)
    );
    if rng.chance(40) {
        text.push('\n');
        text.push_str(&words(rng, false));
    }
    Fragment {
        text,
        kinds: vec![BlockKind::Paragraph],
        indent,
        list_offset: None,
    }
}

fn fenced_code(rng: &mut Rng, style: &Style) -> Fragment {
    let marker = rng.pick(&["```", "~~~"]);
    let indent = indent_narrow(rng, style);
    let mut lines = vec![format!(
        "{}{marker}{}",
        spaces(indent),
        rng.pick(&["", "rust", " x"])
    )];
    for _ in 0..1 + rng.below(2) {
        lines.push(words(rng, true));
    }
    if rng.chance(30) {
        lines.insert(2, rng.pick(&BLANK_LINES).to_owned());
    }
    lines.push(format!("{}{marker}", spaces(rng.below(4))));
    Fragment {
        text: lines.join("\n"),
        kinds: vec![BlockKind::RawPassthrough],
        indent,
        list_offset: None,
    }
}

fn html_block(rng: &mut Rng, style: &Style) -> Fragment {
    let indent = indent_narrow(rng, style);
    let body = words(rng, false);
    let text = if rng.chance(50) {
        format!("{}<div>{body}</div>{}", spaces(indent), rng.pick(&ENDINGS))
    } else {
        format!("{}<!-- {body} -->{}", spaces(indent), rng.pick(&ENDINGS))
    };
    Fragment {
        text,
        kinds: vec![BlockKind::RawPassthrough],
        indent,
        list_offset: None,
    }
}

/// A list in the serializer's own style, or one written another way.
fn list(rng: &mut Rng) -> Fragment {
    let items = 1 + rng.below(3);
    if rng.chance(65) {
        let ordered = rng.chance(40);
        let nested_after = (!ordered && rng.chance(25)).then(|| rng.below(items));
        let mut lines = Vec::new();
        let mut kinds = Vec::new();
        for at in 0..items {
            let marker = if ordered {
                format!("{}. ", at + 1)
            } else {
                "- ".to_owned()
            };
            lines.push(format!("{marker}{}", words(rng, false)));
            kinds.push(BlockKind::ListItem {
                ordered,
                // A bullet list counts from 0, a numbered one from its first number.
                index: if ordered { at as u64 + 1 } else { at as u64 },
                depth: 0,
            });
            if nested_after == Some(at) {
                lines.push(format!("  - {}", words(rng, false)));
                kinds.push(BlockKind::ListItem {
                    ordered: false,
                    index: 0,
                    depth: 1,
                });
            }
        }
        return Fragment {
            text: lines.join("\n"),
            kinds,
            indent: 0,
            list_offset: Some(if ordered { 3 } else { 2 }),
        };
    }
    // Another sign, written the way the writer writes a list with that sign:
    // the loader reads it as items, and they keep the sign.
    if rng.chance(50) {
        let marker = rng.pick(&["*", "+", ")"]);
        let ordered = marker == ")";
        let mut lines = Vec::new();
        let mut kinds = Vec::new();
        for at in 0..items {
            let sign = if ordered {
                format!("{}) ", at + 1)
            } else {
                format!("{marker} ")
            };
            lines.push(format!("{sign}{}", words(rng, false)));
            kinds.push(BlockKind::ListItem {
                ordered,
                index: if ordered { at as u64 + 1 } else { at as u64 },
                depth: 0,
            });
        }
        return Fragment {
            text: lines.join("\n"),
            kinds,
            indent: 0,
            list_offset: Some(if ordered { 3 } else { 2 }),
        };
    }
    // Written another way: the loader keeps the whole list as it was written.
    // An indented list is not how the writer writes one, and a `1.` list
    // needs a second item to differ from the canonical numbering.
    let marker = rng.pick(&["* ", "+ ", "1) ", "1. "]);
    let items = if marker == "1. " { items.max(2) } else { items };
    let lead = if marker == "1. " {
        rng.below(4)
    } else {
        1 + rng.below(3)
    };
    let mut lines = Vec::new();
    for _ in 0..items {
        let end = rng.pick(&ENDINGS);
        lines.push(format!("{}{marker}{}{end}", spaces(lead), words(rng, true)));
    }
    Fragment {
        text: lines.join("\n"),
        kinds: vec![BlockKind::RawPassthrough],
        indent: lead,
        list_offset: Some(lead + marker.len()),
    }
}

fn fragment(rng: &mut Rng, style: &Style) -> Fragment {
    loop {
        let fragment = match rng.below(14) {
            0..=2 => paragraph(rng),
            3 => heading(rng),
            4 => setext_heading(rng, style),
            5 | 6 => quote(rng, style),
            7 | 8 => list(rng),
            9 => divider(rng, style),
            10 => fenced_code(rng, style),
            11 => html_block(rng, style),
            _ => dashes_and_a_space(rng),
        };
        // A list right after a list would be read as one loose list.
        if !(fragment.list_offset.is_some() && style.open_list.is_some()) {
            return fragment;
        }
    }
}

// Documents.

enum Expect {
    /// The file is read and saved as this text, in blocks of these kinds.
    Saved(String, Vec<BlockKind>),
    /// The frontmatter is damaged: the file is reported and never written.
    Damaged,
}

struct Case {
    input: String,
    expect: Expect,
}

fn blank_line(rng: &mut Rng) -> String {
    rng.pick(&BLANK_LINES).to_owned()
}

/// Line endings of the whole file: all alike or mixed.
fn with_line_ends(rng: &mut Rng, logical: &str) -> String {
    let mode = rng.below(4);
    let chars: Vec<char> = logical.chars().collect();
    let mut out = String::new();
    for (at, ch) in chars.iter().enumerate() {
        if *ch != '\n' {
            out.push(*ch);
            continue;
        }
        let next_is_line_end = chars.get(at + 1) == Some(&'\n');
        out.push_str(match mode {
            0 => "\n",
            1 => "\r\n",
            2 => "\r",
            // A CR followed by an empty line's LF would read as one CRLF.
            _ if next_is_line_end => rng.pick(&["\n", "\r\n"]),
            _ => rng.pick(&["\n", "\r\n", "\r"]),
        });
    }
    out
}

fn case(rng: &mut Rng) -> Case {
    // 0: no frontmatter, 1: frontmatter, 2: an unclosed fence, 3: not a
    // mapping, 4: no frontmatter, a first line of dashes and a space that is
    // no blank, 5: a closing line of dashes and a space that is no blank.
    let kind = match rng.below(24) {
        0..=9 => 0,
        10..=16 => 1,
        17 | 18 => 2,
        19 => 3,
        20 | 21 => 4,
        _ => 5,
    };
    let has_fence = matches!(kind, 1..=3 | 5);
    let dash_dividers = !matches!(kind, 2 | 5);

    let mut fragments: Vec<Fragment> = Vec::new();
    let mut joins_list: Vec<bool> = Vec::new();
    let count = if rng.chance(5) { 0 } else { 1 + rng.below(6) };
    let mut open_list: Option<usize> = None;
    for at in 0..count {
        let style = Style {
            open_list,
            dash_dividers,
        };
        let mut next = if at == 0 && kind == 4 {
            dashes_and_a_space(rng)
        } else {
            fragment(rng, &style)
        };
        if at == 0 && !has_fence {
            // A mark in front of the first character is a byte-order mark.
            while next
                .text
                .trim_start_matches([' ', '\t'])
                .starts_with('\u{feff}')
            {
                next = fragment(rng, &style);
            }
        }
        // A block indented as far as the list's content continues the list.
        let joins =
            open_list.is_some_and(|offset| next.list_offset.is_none() && next.indent >= offset);
        open_list = match next.list_offset {
            Some(offset) => Some(offset),
            None if joins => open_list,
            None => None,
        };
        joins_list.push(joins);
        fragments.push(next);
    }

    let mut logical = String::new();
    // Byte-order marks, and blank lines in front of a file with no fence.
    let mut prefix_needs_blank_line = false;
    if !has_fence {
        prefix_needs_blank_line = fragments.first().is_some_and(|first| {
            first
                .text
                .lines()
                .next()
                .is_some_and(|line| line.trim_end_matches([' ', '\t']) == "---")
        });
    }
    let mut blank_in_prefix = false;
    if rng.chance(35) {
        for _ in 0..1 + rng.below(3) {
            logical.push('\u{feff}');
            if !has_fence && rng.chance(40) {
                logical.push_str(&blank_line(rng));
                logical.push('\n');
                blank_in_prefix = true;
            }
        }
    }
    if !has_fence && (rng.chance(25) || (prefix_needs_blank_line && !blank_in_prefix)) {
        for _ in 0..1 + rng.below(3) {
            logical.push_str(&blank_line(rng));
            logical.push('\n');
        }
    }

    let mut yaml = String::new();
    let mut expected = String::new();
    match kind {
        1 | 2 | 5 => {
            let lines: [&str; 8] = [
                "id: s-1",
                "title: A title",
                "summary: some words here",
                "pov: Mara",
                "# a comment",
                "ai_exclude: true",
                "known_by:\n  - Mara\n  - Joss",
                "empty:",
            ];
            // Each key once: a repeated key would make the file damaged.
            let count = if rng.chance(10) { 0 } else { 1 + rng.below(4) };
            let mut chosen: Vec<&str> = Vec::new();
            while chosen.len() < count {
                let line = rng.pick(&lines);
                if !chosen.contains(&line) {
                    chosen.push(line);
                }
            }
            for line in chosen {
                yaml.push_str(line);
                yaml.push('\n');
            }
        }
        3 => yaml.push_str(rng.pick(&["- a\n- b\n", "just some text\n"])),
        _ => {}
    }
    if has_fence {
        let fence = |rng: &mut Rng| format!("---{}", rng.pick(&["", "", " ", "\t", "  "]));
        logical.push_str(&fence(rng));
        logical.push('\n');
        logical.push_str(&yaml);
        match kind {
            2 => {}
            5 => {
                logical.push_str(&format!(
                    "---{}{}\n",
                    rng.pick(&["", " "]),
                    rng.pick(&UNICODE_SPACES)
                ));
            }
            _ => {
                logical.push_str(&fence(rng));
                logical.push('\n');
            }
        }
        for _ in 0..rng.below(3) {
            logical.push_str(&blank_line(rng));
            logical.push('\n');
        }
        expected.push_str("---\n");
        expected.push_str(&yaml);
        expected.push_str("---\n\n");
    }

    // The fragments, one or more blank-only lines between them. A block that
    // continues a list is part of the list's block, which keeps its own blank
    // lines as they were written; between other blocks they become one.
    let mut body = String::new();
    for (at, fragment) in fragments.iter().enumerate() {
        if at > 0 {
            logical.push('\n');
            body.push('\n');
            let gap: Vec<String> = (0..1 + rng.below(3)).map(|_| blank_line(rng)).collect();
            for line in &gap {
                logical.push_str(line);
                logical.push('\n');
                if joins_list[at] {
                    body.push_str(line);
                    body.push('\n');
                }
            }
            if !joins_list[at] {
                body.push('\n');
            }
        }
        logical.push_str(&fragment.text);
        body.push_str(&fragment.text);
    }
    // The end of the file: no newline, one, or blank-only lines after it.
    if rng.chance(75) {
        logical.push('\n');
        if rng.chance(30) {
            for _ in 0..1 + rng.below(3) {
                logical.push_str(&blank_line(rng));
                logical.push('\n');
            }
        }
    }
    // A last line of blanks with no line end, on a line of its own.
    if logical.ends_with('\n') && rng.chance(20) {
        logical.push_str(rng.pick(&[" ", "\t", "  "]));
    }

    if !fragments.is_empty() {
        body.push('\n');
        // A first line of dashes would be read as frontmatter.
        if !has_fence && prefix_needs_blank_line {
            expected.push('\n');
        }
    }
    expected.push_str(&body);

    // The blocks: one per fragment, except that a list and what continues it
    // are one raw block.
    let mut kinds = Vec::new();
    let mut at = 0;
    while at < fragments.len() {
        let mut end = at + 1;
        while end < fragments.len() && joins_list[end] {
            end += 1;
        }
        if end - at == 1 {
            kinds.extend(fragments[at].kinds.iter().copied());
        } else {
            kinds.push(BlockKind::RawPassthrough);
        }
        at = end;
    }

    Case {
        input: with_line_ends(rng, &logical),
        expect: if matches!(kind, 2 | 3 | 5) {
            Expect::Damaged
        } else {
            Expect::Saved(expected, kinds)
        },
    }
}

// The checks.

fn blocks_of(doc: &SceneDoc) -> Vec<String> {
    doc.blocks
        .iter()
        .map(|block| format!("{:?}|{:?}|{:?}", block.kind(), block.text(), block.marks()))
        .collect()
}

fn check(case: &Case) -> Result<(), String> {
    let doc = match (SceneDoc::parse(&case.input), &case.expect) {
        (Err(SceneError::Damaged(_)), Expect::Damaged) => return Ok(()),
        (Err(error), Expect::Saved(..)) => return Err(format!("reported damaged: {error}")),
        (Ok(_), Expect::Damaged) => return Err("read, but its frontmatter is damaged".into()),
        (Ok(doc), Expect::Saved(..)) => doc,
    };
    let Expect::Saved(expected, kinds) = &case.expect else {
        unreachable!()
    };
    let saved = doc
        .to_markdown()
        .map_err(|error| format!("not written: {error}"))?;
    if &saved != expected {
        return Err(format!(
            "first save differs\n  saved:    {saved:?}\n  expected: {expected:?}"
        ));
    }
    let again = SceneDoc::parse(&saved).map_err(|error| format!("saved text damaged: {error}"))?;
    let saved_again = again
        .to_markdown()
        .map_err(|error| format!("second save: {error}"))?;
    if saved_again != saved {
        return Err(format!("second save differs: {saved_again:?}"));
    }
    if blocks_of(&doc) != blocks_of(&again) {
        return Err(format!(
            "blocks differ between the loads\n  first:  {:?}\n  second: {:?}",
            blocks_of(&doc),
            blocks_of(&again)
        ));
    }
    let read: Vec<BlockKind> = doc.blocks.iter().map(|block| block.kind()).collect();
    if &read != kinds {
        return Err(format!(
            "blocks read as {read:?}, expected {kinds:?}\n  texts: {:?}",
            doc.blocks
                .iter()
                .map(|block| block.text())
                .collect::<Vec<_>>()
        ));
    }
    Ok(())
}

#[test]
fn generated_scene_files_come_back_as_the_oracle_says() {
    let started = Instant::now();
    let mut documents = 0;
    let mut damaged = 0;
    for seed in SEEDS {
        let mut rng = Rng(seed);
        for index in 0..DOCUMENTS_PER_SEED {
            let case = case(&mut rng);
            documents += 1;
            if matches!(case.expect, Expect::Damaged) {
                damaged += 1;
            }
            let outcome = catch_unwind(AssertUnwindSafe(|| check(&case)));
            let failure = match outcome {
                Ok(Ok(())) => continue,
                Ok(Err(why)) => why,
                Err(_) => "panicked".to_owned(),
            };
            panic!(
                "seed {seed}, document {index}: {failure}\n  input: {:?}",
                case.input
            );
        }
    }
    println!(
        "{documents} generated documents ({damaged} with damaged frontmatter) checked in {:.2?}",
        started.elapsed()
    );
}
