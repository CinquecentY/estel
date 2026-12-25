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
const PLAIN: [&str; 12] = [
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

// Fragments: the blocks a document is built from.

struct Fragment {
    /// The fragment as written, lines joined by `\n`.
    text: String,
    is_list: bool,
    /// The number of list items the loader must read as items.
    canonical_items: usize,
}

struct Style {
    /// The previous fragment is a list of any kind: what follows may be
    /// indented by one space at most, or it would continue the last item and
    /// become part of that block (which keeps its own blank lines as written).
    after_list: bool,
    /// Dividers made of dashes would close a fence that was left open.
    dash_dividers: bool,
}

fn indent(rng: &mut Rng, style: &Style) -> String {
    let most = if style.after_list { 1 } else { 3 };
    spaces(rng.below(most + 1))
}

fn paragraph(rng: &mut Rng, style: &Style) -> Fragment {
    let count = 1 + rng.below(3);
    let mut lines = Vec::new();
    for at in 0..count {
        let lead = if at == 0 {
            indent(rng, style)
        } else {
            spaces(rng.below(3))
        };
        let end = if at + 1 == count {
            rng.pick(&ENDINGS)
        } else {
            rng.pick(&["", "", "  ", " "])
        };
        lines.push(format!("{lead}{}{end}", words(rng, true)));
    }
    Fragment {
        text: lines.join("\n"),
        is_list: false,
        canonical_items: 0,
    }
}

fn heading(rng: &mut Rng, style: &Style) -> Fragment {
    let level = "#".repeat(1 + rng.below(3));
    Fragment {
        text: format!(
            "{}{level} {}{}",
            indent(rng, style),
            words(rng, true),
            rng.pick(&ENDINGS)
        ),
        is_list: false,
        canonical_items: 0,
    }
}

fn quote(rng: &mut Rng, style: &Style) -> Fragment {
    let count = 1 + rng.below(2);
    let mut lines = Vec::new();
    for at in 0..count {
        let lead = if at == 0 {
            indent(rng, style)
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
    Fragment {
        text: lines.join("\n"),
        is_list: false,
        canonical_items: 0,
    }
}

fn divider(rng: &mut Rng, style: &Style) -> Fragment {
    let mut choices: Vec<&str> = vec!["***", "___", "* * *", "___\t", "- - -"];
    if style.dash_dividers {
        choices.extend(["---", "---", "---  ", "-----"]);
    }
    if style.after_list {
        // A marker that could start an item of the list before it.
        choices.retain(|choice| !choice.starts_with("- -") && !choice.starts_with("* *"));
    }
    let choice = choices[rng.below(choices.len())];
    Fragment {
        text: format!("{}{choice}", indent(rng, style)),
        is_list: false,
        canonical_items: 0,
    }
}

/// A list in the serializer's own style, or one written another way.
fn list(rng: &mut Rng, style: &Style) -> Fragment {
    let items = 1 + rng.below(3);
    if rng.chance(65) {
        let ordered = rng.chance(40);
        let nested = !ordered && rng.chance(25);
        let mut lines = Vec::new();
        for at in 0..items {
            let marker = if ordered {
                format!("{}. ", at + 1)
            } else {
                "- ".to_owned()
            };
            lines.push(format!("{marker}{}", words(rng, false)));
        }
        if nested {
            let at = 1 + rng.below(lines.len());
            lines.insert(at, format!("  - {}", words(rng, false)));
        }
        return Fragment {
            canonical_items: lines.len(),
            text: lines.join("\n"),
            is_list: true,
        };
    }
    // Other styles: the loader keeps the whole list as it was written.
    let mut lines = Vec::new();
    let marker = rng.pick(&["* ", "+ ", "1) ", "1. "]);
    for _ in 0..items {
        let end = rng.pick(&ENDINGS);
        lines.push(format!("{marker}{}{end}", words(rng, true)));
    }
    let lead = indent(rng, style);
    Fragment {
        text: format!("{lead}{}", lines.join("\n")),
        is_list: true,
        canonical_items: 0,
    }
}

fn fragment(rng: &mut Rng, previous: Option<&Fragment>, dash_dividers: bool) -> Fragment {
    let style = Style {
        after_list: previous.is_some_and(|last| last.is_list),
        dash_dividers,
    };
    loop {
        let fragment = match rng.below(10) {
            0..=2 => paragraph(rng, &style),
            3 => heading(rng, &style),
            4 | 5 => quote(rng, &style),
            6 | 7 => list(rng, &style),
            _ => divider(rng, &style),
        };
        // Two lists in a row would be read as one loose list.
        if !(fragment.is_list && style.after_list) {
            return fragment;
        }
    }
}

// Documents.

enum Expect {
    /// The file is read and saved as this text.
    Saved(String),
    /// The frontmatter is damaged: the file is reported and never written.
    Damaged,
}

struct Case {
    input: String,
    expect: Expect,
    canonical_items: usize,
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
    // 0: no frontmatter, 1: frontmatter, 2: an unclosed fence, 3: not a mapping.
    let kind = match rng.below(20) {
        0..=9 => 0,
        10..=16 => 1,
        17 | 18 => 2,
        _ => 3,
    };
    let has_fence = kind != 0;
    let dash_dividers = kind != 2;

    let mut fragments: Vec<Fragment> = Vec::new();
    let count = if rng.chance(5) { 0 } else { 1 + rng.below(6) };
    for _ in 0..count {
        let next = fragment(rng, fragments.last(), dash_dividers);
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
        1 | 2 => {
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
        if kind != 2 {
            logical.push_str(&fence(rng));
            logical.push('\n');
        }
        for _ in 0..rng.below(3) {
            logical.push_str(&blank_line(rng));
            logical.push('\n');
        }
        expected.push_str("---\n");
        expected.push_str(&yaml);
        expected.push_str("---\n\n");
    }

    // The fragments, one or more blank-only lines between them.
    let mut body = String::new();
    for (at, fragment) in fragments.iter().enumerate() {
        if at > 0 {
            logical.push('\n');
            for _ in 0..1 + rng.below(3) {
                logical.push_str(&blank_line(rng));
                logical.push('\n');
            }
            body.push_str("\n\n");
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

    Case {
        input: with_line_ends(rng, &logical),
        expect: if kind >= 2 {
            Expect::Damaged
        } else {
            Expect::Saved(expected)
        },
        canonical_items: fragments.iter().map(|f| f.canonical_items).sum(),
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
        (Err(error), Expect::Saved(_)) => return Err(format!("reported damaged: {error}")),
        (Ok(_), Expect::Damaged) => return Err("read, but its frontmatter is damaged".into()),
        (Ok(doc), Expect::Saved(_)) => doc,
    };
    let Expect::Saved(expected) = &case.expect else {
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
    let items = doc
        .blocks
        .iter()
        .filter(|block| matches!(block.kind(), BlockKind::ListItem { .. }))
        .count();
    if items < case.canonical_items {
        return Err(format!(
            "{} canonical list items were written, {items} were read as items: {:?}",
            case.canonical_items,
            blocks_of(&doc)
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
