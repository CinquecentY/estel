//! Random sequences of every editing key on generated scenes, then the scene
//! is written and read back.
//!
//! After every key the blocks the key did not touch are compared with the
//! blocks before it. After the last key the scene is written, read back and
//! written again; the second file must be the first, and the blocks read back
//! must be what the writer was asked for, except for this closed list of
//! differences, and nothing else:
//!
//! 1. blanks (space and tab) at the edge of a line or block;
//! 2. a line break at the end of a block;
//! 3. a block with nothing in it but blanks and line breaks that is not a
//!    list item (it is not written);
//! 4. source text that was edited is written as typed; where it now reads as
//!    more than one block, a blank line is put between those blocks; no
//!    character is changed or lost, and it reads back as the blocks the file
//!    makes of it (the test looks for one source text in up to 40 blocks);
//!    source text that ends in an indented code line, followed by source text
//!    whose first line is indented four columns or more (a tab counts as
//!    four), reads back as one block, the code going on over the blank line
//!    between them;
//! 5. a mark on a blank character;
//! 6. a mark on punctuation at the edge of a marked run where Markdown cannot
//!    open or close it;
//! 7. a closing line the writer adds to edited source text that would
//!    otherwise take the blocks after it into itself, judged where the text
//!    stands in the file (an indented fence after a list belongs to the list);
//! 8. two lists of the same kind with only an empty block between them, which
//!    read back as one list, an ordered one numbered on (lists of the other
//!    kind stay two lists, and no item changes between bullet and numbered);
//! 9. an empty list item that Markdown cannot write, the first item of a
//!    nested level, which is dropped like any empty block; the items nested
//!    under it read back one level up, as the list rule allows, and no other
//!    item changes its depth;
//! 10. list items directly next to list-shaped source text (nothing but empty
//!     blocks between them) may read back as part of that source text, and two
//!     list-shaped source blocks with only a blank line between them read back
//!     as one. List-shaped is source text with a list item in it or with an
//!     indented first line, which goes on with the item before it when the
//!     indent that line holds in the file reaches the column where the item's
//!     text starts (two after `- `, the width of the number and `. ` after a
//!     number; a tab counts as four). An indented block written as it was read
//!     (a paragraph, heading, quote or scene break; never edited, or edited
//!     back to what it was) goes on with a list item that is still open before
//!     it in the file when the indent its source line holds in the file reaches
//!     the column where that item's text starts (two after `- `, the width of
//!     the number and `. ` after a number; a tab counts as four). The item is
//!     still open directly after the item itself, after list-shaped source
//!     text (source text with a list item in it, or with an indented first
//!     line that goes on with the item; edited or as read) and after another
//!     block that goes on with it, with nothing but empty blocks between. The
//!     item, those blocks and the items after them in the list may then read
//!     back as one block of source text, where this entry already lets list
//!     items next to list-shaped source text do so; bytes stable, every
//!     non-blank character kept. A block with less indent (one space, or two
//!     after `1. `) stays what it is, and a typed or changed paragraph,
//!     heading, quote or scene break never falls under it. A
//!     paragraph, heading or quote written as it was read
//!     (never edited, or edited back to what it was) that holds `[` may read
//!     back as source text when a definition in another block makes a
//!     bracketed word of it a link, the writer having written it as it was
//!     read; the same bytes, every character kept. Both are judged by the
//!     block's own state (the same block as the file gave it, with the same
//!     kind, words and marks) and by the file: the first by the indent the
//!     file holds for the block, the second by the reader finding a link in the
//!     block's bytes; never by what the writer wrote for the block. A
//!     paragraph, heading, quote or scene break the writer typed or edited,
//!     and a list item, never falls under either (the writer gives a typed or
//!     edited bracketed word a backslash where a definition would make it a
//!     link). Source
//!     blocks of link reference definitions that stand together read back as
//!     one block, as they do in any file. Only such a run of blocks, never a
//!     heading, paragraph, quote, scene break or other source text, and what
//!     is in the run keeps all its characters in order, with nothing added but
//!     list markers and escapes;
//! 11. inside a word, a mark is lost on a run when no order of the marks' own
//!     delimiters, each written once where its mark starts and once where it
//!     ends, reads back with it; the run's other marks stay. The writer does
//!     not write longer runs of delimiters to force a mark through. A run of
//!     touching marks is a stretch of characters that carry marks with no
//!     unmarked character and no line break between them: it ends at the first
//!     character no mark covers (a space too) and at every line break, which
//!     is where the writer splits. The writer fits each run of touching marks
//!     on its own, after the runs before it. A mark that would read back only
//!     together with the delimiters of another run, a later one or one across
//!     a space or a line break, is lost on that run; the run's other marks
//!     stay. The test does not trust the writer: for every run that lost a
//!     mark it tries each order of that run's own delimiters, each written
//!     once where its mark starts and once where it ends, put in the line the
//!     writer wrote in place of what it wrote for the run, in two settings:
//!     with every other run left as written, and with every run after it
//!     written plain (its delimiters taken out, its text and escapes kept),
//!     which is what the writer sees when it fits the run; through the real
//!     reader, with every backslash the writer puts in front of a character
//!     followed. It fails if one of them carries all the run's marks in both
//!     settings without changing what any earlier run reads as (a mark that
//!     an order carries only in the first setting is lost on its run by the
//!     clause above), or if a run needs more orders than it tries (the test
//!     never passes a loss untried); it does not try orders across runs, and finds the runs
//!     itself from the block's marks, never from the writer. Where two marks
//!     of a run cannot both stay, the writer keeps the choice that takes a
//!     mark from the fewest characters (a tie goes to the strike first, then
//!     the italic, then the bold), and the test asks the same: no lost flag
//!     can be put back, nor put back in exchange for a flag kept on fewer
//!     characters, and be carried by the run's own delimiters. The writer's
//!     search for how to write marks that touch is bounded by a number of
//!     tries that falls with the length of the block (600,000 divided by its
//!     bytes plus 16, at least 500 and at most 30,000); when it stops it
//!     writes the best choice found by then, and the text is always whole.
//!     Three counts of flags are used, each as the code makes it. For the
//!     writer's own bound, a chain is every mark that touches the next, a line
//!     break between them or not, since the writer settles a chain whole; its
//!     flags are all the flags of its marks. The writer is held to completing
//!     for a chain of up to 3 flags in a block of up to 347 bytes (a complete
//!     search took at most 825 tries for such a chain, marks of one to sixteen
//!     characters, and a block of 347 bytes has twice that), which a test of
//!     the writer holds it to; there the test demands the best with no excuse.
//!     For any other chain of a block that is judged, the test demands the
//!     best too, and excuses a loss only when the same writer, left to search
//!     to the end (no limit on tries) by a hidden entry point that only tests
//!     call, writes the block so that it passes the same judgement; the count
//!     of such documents is printed, and the fixed seeds pin it (the default
//!     run has none, the fixed documents one). Whether a block is judged at
//!     all is counted differently: a run is a stretch of marked characters
//!     that ends at a character no mark covers and at every line break, and its
//!     flags are those of every mark that overlaps it, a mark that crosses a
//!     line break counting in each run it overlaps. A block with a run of
//!     more than 12 flags is not judged for the loss of a mark in any of its
//!     runs, only for the text being whole and no flag appearing that was not
//!     set; those documents are counted. For a block with more orders than the
//!     test can try (500,000) it fails the run with that said. The count of
//!     the orders across all the runs of a block, which decides nothing, is
//!     taken only up to 20,000 orders; the documents above that are counted
//!     as not counted.
//!
//! A list item that loses a mark is written the way the marks it keeps are
//! written, so that it reads back as an item and writing it again gives the
//! same text; the model never excuses a list item that reads back as source
//! text, but for the cases entry 10 names.
//!
//! Source text that was not edited keeps every byte of it: after an edit in
//! one block and a save, every other block of a document read from source text
//! is the bytes of that source, but for the neighbours that an entry of this
//! list names.
//!
//! Between the file the writer gives and the file it gives again from what that
//! file reads as, nothing changes but blank lines between blocks and the
//! closing line of entry 7; no character of source text is written another
//! way. `save, reload, save` writes the same bytes twice.
//!
//! The run prints how many documents used each of the entries 6 to 11.
//!
//! A document that once failed is kept by the state it prints, in
//! `FIXED_STATES`, `FIXED_WIDE_STATES`, `FIXED_TYPED_STATES` or
//! `FIXED_MARKER_STATES`, and runs again with every run of the tests.
//!
//! The generator is deterministic; a failure prints the seed and the document
//! so it can be repeated.

use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

use estel_core::edit::{self, Change, Cursor, DashFact, Edit, Point, Selection, Typing, type_char};
use estel_core::paste::{self, PasteSource, Tidy};
use estel_core::{Block, BlockId, BlockKind, MarkFlags, SceneDoc, grapheme_starts};

/// How many documents needed each of the entries 6 to 11.
static NEEDED: [AtomicUsize; 6] = [const { AtomicUsize::new(0) }; 6];

/// How many documents needed the clause of entry 11 about marks that only
/// the delimiters of several runs together could carry.
static NEEDED_ACROSS: AtomicUsize = AtomicUsize::new(0);

/// How many documents had a run of more than `MOST_FLAGS_IN_A_RUN_ASKED` flags,
/// where no loss of a mark is judged.
static ABOVE_THE_FLAGS: AtomicUsize = AtomicUsize::new(0);

/// How many documents had a loss of a mark judged where the clause about other
/// runs was not counted, for the orders of the whole block were too many.
static NOT_COUNTED_DOCS: AtomicUsize = AtomicUsize::new(0);

/// How many documents lost a mark that an order of the run's own delimiters
/// carries, where the same writer, left to search to the end, does not lose
/// it: the writer stopped searching on its limit (entry 11).
static STOPPED_SEARCHING: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// The entries the document in hand needed, 6 to 11.
    static USED: Cell<[bool; 6]> = const { Cell::new([false; 6]) };
    /// Whether the document in hand needed that clause of entry 11.
    static ACROSS: Cell<bool> = const { Cell::new(false) };
    /// Whether the document in hand was not counted for the clause about other
    /// runs.
    static NOT_COUNTED: Cell<bool> = const { Cell::new(false) };
    /// Whether the document in hand has a run above the flags that are asked.
    static ABOVE: Cell<bool> = const { Cell::new(false) };
    /// Whether the document in hand took the excuse that the writer stopped
    /// searching.
    static STOPPED: Cell<bool> = const { Cell::new(false) };
    /// How many documents this thread has seen take that excuse.
    static STOPPED_HERE: Cell<usize> = const { Cell::new(0) };
    /// Whether the output of the writer that searches to the end is being
    /// judged: that output has no such excuse.
    static JUDGING_THE_END: Cell<bool> = const { Cell::new(false) };
}

fn used(entry: usize) {
    USED.with(|used| {
        let mut all = used.get();
        all[entry - 6] = true;
        used.set(all);
    });
}

/// The most blocks one source text is looked for in, after the file reads it
/// as more than one (a long list with text between, read as items and
/// paragraphs, is some fifteen). A source text that reads as more is not found
/// and fails the run.
const MOST_BLOCKS_OF_A_SOURCE: usize = 40;

const SEEDS: [u64; 6] = [1, 2, 3, 5, 8, 13];
const DOCUMENTS_PER_SEED: usize = 120;
const STEPS: usize = 45;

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

    fn pick<'a>(&mut self, items: &'a [&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

/// Pieces of a scene file; joined with a blank line they make a document.
const FRAGMENTS: [&str; 30] = [
    "Plain words here",
    "Some **bold** and *italic* and ~~gone~~ text",
    "***both*** and **bold *and italic* mix**",
    "# Heading one",
    "## Second heading",
    "### Third *marked* heading",
    "> quoted line",
    "> quoted\n> over two lines",
    "- a\n- b\n  - c\n    - d\n- e",
    "1. one\n2. two\n   1. sub\n   2. sub two\n3. three",
    "---",
    "```\ncode here\n```",
    "| a | b |\n|---|---|\n| 1 | 2 |",
    "<div>html</div>",
    "[ref]: http://example.com",
    "* star\n* list",
    "1) paren list",
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd}",
    "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645}",
    "emoji \u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} here",
    "no\u{a0}break\u{3000}spaces",
    "tab\there",
    "line one\nline two",
    "hard  \nbreak",
    "Setext\n======",
    "- loose\n\n- list",
    "trailing blanks  ",
    "e\u{301}\u{301} cluster",
    "- [ ] task",
    "Text with a [link](http://x) in it",
];

/// More pieces that the wider generator also draws: bracketed words next to
/// something that looks like a link reference definition (a line in a code
/// block, a line that is not one) and whole words for marks to be put on.
const MORE_FRAGMENTS: [&str; 8] = [
    "Text with [ref] bracket",
    "[ref] at start",
    "```\n[ref]: http://example.com\n```",
    "[ref]:",
    "abcdefghij",
    "quoted",
    "  indented after a list",
    "Some words of a longer line to type in",
];

/// Pieces of a file that the mix with indented blocks also draws: a heading, a
/// quote and a scene break that start with blanks, which the reader still
/// takes for what they are up to three spaces, and as source text from four
/// or a tab.
const INDENTED_FRAGMENTS: [&str; 8] = [
    "  ## indented heading",
    "   ### three spaces",
    "  > indented quote",
    "   > three spaces",
    "  ---",
    "   ***",
    "\t## tab heading",
    "   indented three",
];

/// Pieces of a file that the mix with markers also draws: markers in the kinds
/// of block that hold them, escaped ones, a marker beside a definition of its
/// label (the reader matches the case-folded label), the odd twin that the
/// reader does not match, and a marker next to a link of another form.
const MARKER_FRAGMENTS: [&str; 17] = [
    "A [TODO] in a paragraph",
    "Words [Retcon: a new name] and more",
    "# A heading [todo: fix]",
    "> a quote [TODO: later] here",
    "- item one [TODO]\n- item two [RETCON: x]",
    "1. first [Todo]\n2. second",
    "Escaped \\[TODO] stays text",
    "\\[Retcon: note] first",
    "[TODO:] with an empty note",
    "[Todo : spaced] colon",
    "[todo]: http://example.com/todo",
    "[todo: note]: http://example.com/note",
    "A [TODO] and [todo: note] and [TODO: note] together",
    "A [TODO] and [TODO][ref] mixed",
    "[QUERY] and [REDACTED] and [b] stay prose",
    "**bold [TODO] bold** and ~~[Retcon: n]~~",
    "![TODO] and !![Todo: note] after a bang",
];

/// Text typed one character at a time that makes, breaks and escapes markers.
const MARKER_TYPED: [&str; 17] = [
    "[TODO]",
    "[Retcon: a note]",
    "\\[TODO]",
    "\\[todo: x]",
    "[TODO:]",
    "[Todo : x]",
    "a [todo] b",
    "[TODO",
    "TODO]",
    "[TODO: a [TODO]",
    "[QUERY]",
    "[TODO] ",
    "x [RETCON] y [TODO: z] w",
    "*a [TODO] b*",
    "[TODO ]",
    "\\x[TODO]",
    "![TODO]",
];

/// Plain text with markers that a writer pastes.
const MARKER_PASTED: [&str; 8] = [
    "[TODO]",
    "one [Retcon: x] two",
    "[TODO: a\nb]",
    "line\n[TODO]\nline",
    "\\[TODO]",
    "[TODO",
    "# [TODO]",
    "- [Retcon] item",
];

/// Frontmatter, now and then.
const HEAD: [&str; 3] = [
    "",
    "---\nid: 0194e0d5-0000-7000-8000-000000000001\ntitle: A title\n---\n\n",
    "---\nid: 0194e0d5-0000-7000-8000-000000000002\nsummary: Odd one here\n---\n\n",
];

/// Text a writer types, including everything Markdown would take for syntax.
const TYPED: [&str; 39] = [
    "a",
    "word",
    "Hello",
    " ",
    "  ",
    "\u{ea}",
    "e\u{301}",
    "\u{1f44d}",
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd}",
    "\u{645}\u{631}\u{62d}\u{628}\u{627}",
    "\u{a0}",
    "\u{3000}",
    "\u{200d}",
    "\u{200f}",
    "*",
    "**",
    "_",
    "~~",
    "#",
    "# ",
    "> ",
    "- ",
    "+ ",
    "1. ",
    "1.",
    "2)",
    "---",
    "===",
    "`",
    "```",
    "[x](y)",
    "[",
    "]",
    "<b>",
    "<",
    "&amp;",
    "&",
    "\\",
    "|",
];

/// Text typed one character at a time to meet every conversion: quotes, dashes
/// (and the third dash), dots, the forms of a block and of a mark, with the
/// spaces and words around them.
const CONVERTING: [&str; 43] = [
    "He said \"hi\" and left",
    "it's the writer's",
    "'quoted' words",
    "\"",
    "'",
    "(\"x\")",
    "a--b",
    "a---",
    "a----",
    "--",
    "---",
    "-- ",
    "a -- b",
    "wait...",
    "...",
    "a . . . b",
    "# ",
    "## title",
    "### ",
    "> ",
    "> quote",
    "- ",
    "* ",
    "+ ",
    "1. ",
    "2) ",
    "- item",
    "***",
    "___",
    "*a* b",
    "**bold** text",
    "~~gone~~ text",
    "_it_ x",
    "a **b** c",
    "**a",
    "`code` x",
    "*",
    "**",
    "# \"Head\" -- ok",
    "- 'a'... b",
    "\\* not",
    "\u{1f44d}\"",
    "e\u{301}'",
];

/// Plain text a writer pastes.
const PASTED: [&str; 24] = [
    "one line",
    "two\nlines",
    "a\r\nb\r\n\r\nc",
    "  indented\tx\t",
    "He said \"hi\" and it's 'ok' -- fine...",
    "***",
    "---",
    "- not a list\n- really",
    "# not a heading",
    "tab\tinside",
    "\u{1}ctrl\u{7f}",
    "\n\n\n",
    "   ",
    "x\u{2028}y\u{2029}z",
    "\u{e9}moji \u{1f44d} e\u{301}",
    "'90s",
    "1. one\n2. two",
    "> quoted",
    "text with | pipes |",
    "Wait... what--no",
    "a\n\n\n\nb",
    "line\u{85}next\u{b}more",
    "**bold** *it* ~~x~~",
    "\"",
];

/// Pasted text that holds Markdown the editor keeps as source text.
const PASTED_SOURCE: [&str; 12] = [
    "```\ncode\n```",
    "```rust\nfn main() {}\n```",
    "~~~\nx\n~~~",
    "```\nunclosed",
    "| a | b |\n|---|---|\n| 1 | 2 |",
    "text\n\n```\ncode\n```\n\nmore",
    "````\n```\ninner\n```\n````",
    "| h |\n|---|",
    "```\n\n\n```",
    "    indented code",
    "intro\n```\na\tb\u{1}\n```\n| x | y |\n| - | - |",
    "```\n\"q\" -- 'z'...\n```",
];

/// The HTML of a clipboard: marks, headings, quotes, lists, rules, breaks and
/// everything the reader drops.
const PASTED_HTML: [&str; 20] = [
    "<p>one <b>bold</b> and <i>italic</i> and <s>struck</s></p>",
    "<h1>Title</h1><p>text</p>",
    "<h2>a <b>b</b></h2><h3>c</h3><h4>d</h4>",
    "<blockquote><p>a</p><p>b</p></blockquote>",
    "<ul><li>a</li><li>b<ul><li>c<ul><li>d</li></ul></li></ul></li></ul>",
    "<ol><li>one</li><li>two</li></ol><p>after</p>",
    "<p>a</p><hr><p>b</p>",
    "<p>a<br>b<br><br>c</p>",
    "<p>He said \"hi\" -- 'ok'... <b>\"x\"</b></p>",
    "<ul><li><p>a</p><p>b</p></li></ul>",
    "<p><b><i>both</i></b> <span style=\"font-weight:700\">semi</span></p>",
    "<div>a<div>b</div>c</div>",
    "<p>&amp; &lt;tag&gt; &eacute; \u{1f44d}</p>",
    "<p># not a heading</p><p>- not a list</p><p>1. not numbered</p><p>***</p>",
    "<p>a</p><p>&nbsp;</p><p>b</p>",
    "<p>x<script>y</script><style>z</style><!-- c --></p>",
    "<blockquote><ul><li>q</li></ul></blockquote>",
    "<p style=\"mso-list:l0 level2 lfo1\"><span style=\"mso-list:Ignore\">1.</span>word item</p>",
    "<p>*star* _under_ `tick` [link](x) <b>**both**</b></p>",
    "<p><b>a</b><b>b</b> <i>c</i> <b>d</b></p>",
];

fn document(rng: &mut Rng, wide: bool, markers: bool, indented: bool) -> String {
    let mut text = rng.pick(&HEAD).to_owned();
    let count = 1 + rng.below(7);
    let parts: Vec<&str> = (0..count)
        .map(|_| {
            if indented {
                let at =
                    rng.below(FRAGMENTS.len() + MORE_FRAGMENTS.len() + INDENTED_FRAGMENTS.len());
                FRAGMENTS
                    .get(at)
                    .or_else(|| MORE_FRAGMENTS.get(at - FRAGMENTS.len()))
                    .unwrap_or_else(|| {
                        &INDENTED_FRAGMENTS[at - FRAGMENTS.len() - MORE_FRAGMENTS.len()]
                    })
            } else if markers {
                let at = rng.below(FRAGMENTS.len() + MORE_FRAGMENTS.len() + MARKER_FRAGMENTS.len());
                FRAGMENTS
                    .get(at)
                    .or_else(|| MORE_FRAGMENTS.get(at - FRAGMENTS.len()))
                    .unwrap_or_else(|| {
                        &MARKER_FRAGMENTS[at - FRAGMENTS.len() - MORE_FRAGMENTS.len()]
                    })
            } else if wide {
                let at = rng.below(FRAGMENTS.len() + MORE_FRAGMENTS.len());
                FRAGMENTS
                    .get(at)
                    .unwrap_or_else(|| &MORE_FRAGMENTS[at - FRAGMENTS.len()])
            } else {
                rng.pick(&FRAGMENTS)
            }
        })
        .collect();
    text.push_str(&parts.join("\n\n"));
    text.push('\n');
    text
}

/// One step of the writer: a key and where the caret or selection was.
struct Writer {
    /// Whether the step that puts marks on parts of one word is drawn.
    wide: bool,
    /// Whether the steps that type for conversions and paste are drawn.
    typed: bool,
    /// Whether the steps that type, paste and take back markers are drawn.
    markers: bool,
    /// Whether the steps of a pin's menu and of the paste toast are drawn:
    /// keep a marker as text, delete a marker, turn a break line into a
    /// scene break.
    menu: bool,
    /// The em dash the last typed character made, while it stands.
    dash: Option<DashFact>,
    /// The marks the next typed text carries, set by an inline form.
    pending: Option<MarkFlags>,
    blocks: Vec<Block>,
    selection: Selection,
    done: Vec<Change>,
    undone: Vec<Change>,
    log: String,
    /// Every key and every change so far, for a failure to print.
    trail: Vec<String>,
}

impl Writer {
    fn index_of(&self, cursor: Cursor) -> usize {
        self.blocks
            .iter()
            .position(|block| block.id == cursor.block)
            .expect("the caret is in a block")
    }

    fn apply(&mut self, edit: Edit, structural: bool) -> Result<(), String> {
        let before = self.blocks.clone();
        let wanted = self.selection;
        let summary = |blocks: &[Block]| {
            blocks
                .iter()
                .map(|b| format!("{:?}:{:?}", b.kind(), b.text()))
                .collect::<Vec<_>>()
        };
        self.log = format!(
            "{} change at {} removed {:?} inserted {:?}",
            self.log,
            edit.change.at,
            summary(&edit.change.removed),
            summary(&edit.change.inserted)
        );
        self.trail.push(format!(
            "change at {} removed {:?} inserted {:?}",
            edit.change.at,
            summary(&edit.change.removed),
            summary(&edit.change.inserted)
        ));
        edit.change
            .apply(&mut self.blocks)
            .expect("an edit applies to the blocks it was made from");
        untouched_blocks_keep_their_state(&before, &self.blocks, wanted, structural)
            .map_err(|why| format!("{why}; {}", self.log))?;
        escapes_survive(&before, &self.blocks, wanted)
            .map_err(|why| format!("{why}; {}", self.log))?;
        no_escape_on_a_retyped_bracket(&before, &self.blocks, wanted)
            .map_err(|why| format!("{why}; {}", self.log))?;
        let anchor = Point {
            index: self.index_of(edit.anchor),
            byte: edit.anchor.byte,
        };
        let head = Point {
            index: self.index_of(edit.head),
            byte: edit.head.byte,
        };
        self.selection = Selection { anchor, head };
        self.done.push(edit.change);
        self.undone.clear();
        Ok(())
    }

    /// A random place: a block and a grapheme boundary of its text.
    fn place(&self, rng: &mut Rng) -> Point {
        if self.blocks.is_empty() {
            return Point { index: 0, byte: 0 };
        }
        let index = rng.below(self.blocks.len());
        let stops = boundaries(self.blocks[index].text());
        Point {
            index,
            byte: stops[rng.below(stops.len())],
        }
    }

    /// One character typed the way the page types it: the edits it gives, each
    /// one step of the history. Returns how many edits there were.
    fn type_one(&mut self, c: char, smart: bool, rng: &mut Rng) -> Result<usize, String> {
        let typing = Typing {
            smart,
            dash: self.dash,
        };
        let armed = [None, None, Some(MarkFlags::BOLD), Some(MarkFlags::NONE)][rng.below(4)];
        let flags = self.pending.or(armed);
        let Some(typed) = type_char(&self.blocks, self.selection, c, flags, &typing) else {
            return Ok(0);
        };
        let count = typed.edits.len();
        self.dash = typed.dash;
        self.pending = typed.pending;
        for edit in typed.edits {
            self.apply(edit, true)?;
        }
        Ok(count)
    }

    /// Several characters typed one after the other.
    fn type_text(&mut self, text: &str, rng: &mut Rng) -> Result<(), String> {
        let smart = rng.below(6) != 0;
        for c in text.chars() {
            self.type_one(c, smart, rng)?;
        }
        Ok(())
    }

    /// One character typed, then taken back by undo: the blocks and the
    /// selection are what they were before it.
    fn type_and_take_back(&mut self, text: &str, rng: &mut Rng) -> Result<(), String> {
        let smart = rng.below(6) != 0;
        let mut chars = text.chars();
        let Some(last) = chars.next_back() else {
            return Ok(());
        };
        for c in chars {
            self.type_one(c, smart, rng)?;
        }
        let (blocks, selection) = (self.blocks.clone(), self.selection);
        let count = self.type_one(last, smart, rng)?;
        for _ in 0..count {
            let change = self.done.pop().expect("the edits just made");
            change
                .unapply(&mut self.blocks)
                .map_err(|_| "undo did not find the blocks of a typed character".to_owned())?;
            self.undone.push(change);
        }
        self.dash = None;
        self.pending = None;
        if self.blocks != blocks {
            return Err(format!(
                "undo after typing {last:?} did not give back the blocks; {}",
                self.log
            ));
        }
        self.selection = selection;
        Ok(())
    }

    /// Plain text or the HTML of a page put in at the selection, tidied or
    /// not.
    fn paste_text(&mut self, text: &str, tidy: bool) -> Result<(), String> {
        self.paste_source(text, tidy, false)
    }

    fn paste_source(&mut self, text: &str, tidy: bool, rich: bool) -> Result<(), String> {
        let tidy = if tidy {
            edit::tidy_at(&self.blocks, self.selection.start())
        } else {
            Tidy::Off
        };
        let source = if rich {
            PasteSource::Html(text)
        } else {
            PasteSource::Plain(text)
        };
        let pasted = paste::blocks(source, tidy);
        if pasted.is_empty() {
            return Ok(());
        }
        let verbatim = if rich {
            paste::text_of(&pasted)
        } else {
            paste::for_raw(text)
        };
        if let Some(edit) = edit::paste(&self.blocks, self.selection, &pasted, &verbatim) {
            self.apply(edit, true)?;
        }
        Ok(())
    }

    fn step(&mut self, rng: &mut Rng) -> Result<(), String> {
        let key = rng.below(match (self.wide, self.typed) {
            (_, true) if self.markers && self.menu => 34,
            (_, true) if self.markers => 31,
            (_, true) => 28,
            (true, false) => 23,
            (false, false) => 21,
        });
        if !matches!(key, 23..=30) {
            self.dash = None;
            self.pending = None;
        }
        let selection = self.selection;
        self.trail.push(format!("key {key} at {selection:?}"));
        self.log = format!(
            "key {key} at {selection:?} in {:?}",
            self.blocks
                .iter()
                .map(|b| b.text().to_owned())
                .collect::<Vec<_>>()
        );
        let edit = match key {
            0..=4 => {
                let text = rng.pick(&TYPED);
                let flags = [None, None, Some(MarkFlags::BOLD), Some(MarkFlags::NONE)];
                edit::splice(&self.blocks, selection, text, flags[rng.below(4)])
            }
            5 => edit::enter(&self.blocks, selection),
            6 => edit::soft_break(&self.blocks, selection),
            7 => edit::backspace(&self.blocks, selection),
            8 => edit::delete_forward(&self.blocks, selection),
            9 => edit::delete_word_back(&self.blocks, selection),
            10 => edit::delete_word_forward(&self.blocks, selection),
            11 => edit::indent(&self.blocks, selection),
            12 => edit::outdent(&self.blocks, selection),
            13 => {
                let flag = [MarkFlags::BOLD, MarkFlags::ITALIC, MarkFlags::STRIKE][rng.below(3)];
                edit::toggle_mark(&self.blocks, selection, flag)
            }
            14 => edit::splice(&self.blocks, selection, "", None),
            15 => {
                // Undo.
                if let Some(change) = self.done.pop() {
                    change
                        .unapply(&mut self.blocks)
                        .expect("undo finds the blocks it made");
                    self.selection = self.clamped(self.selection);
                    self.undone.push(change);
                }
                return Ok(());
            }
            16 => {
                if let Some(change) = self.undone.pop() {
                    change
                        .apply(&mut self.blocks)
                        .expect("redo finds the blocks undo made");
                    self.selection = self.clamped(self.selection);
                    self.done.push(change);
                }
                return Ok(());
            }
            21 | 22 => return self.marks_on_one_word(rng),
            23 => {
                let text = rng.pick(&CONVERTING);
                return self.type_text(text, rng);
            }
            24 => {
                let text = rng.pick(&CONVERTING);
                return self.type_and_take_back(text, rng);
            }
            25 => {
                let text = rng.pick(&PASTED);
                let tidy = rng.below(2) == 0;
                return self.paste_text(text, tidy);
            }
            26 => {
                let text = rng.pick(&PASTED_SOURCE);
                let tidy = rng.below(2) == 0;
                return self.paste_text(text, tidy);
            }
            27 => {
                let text = rng.pick(&PASTED_HTML);
                let tidy = rng.below(2) == 0;
                return self.paste_source(text, tidy, true);
            }
            28 => {
                let text = rng.pick(&MARKER_TYPED);
                return self.type_text(text, rng);
            }
            29 => {
                let text = rng.pick(&MARKER_TYPED);
                return self.type_and_take_back(text, rng);
            }
            30 => {
                let text = rng.pick(&MARKER_PASTED);
                let tidy = rng.below(2) == 0;
                return self.paste_text(text, tidy);
            }
            31 | 32 => {
                // A pin's menu: keep a marker as text, or delete it. The caret
                // goes to the marker first, as a right-click leaves it near.
                let found: Vec<(usize, usize)> = self
                    .blocks
                    .iter()
                    .enumerate()
                    .flat_map(|(index, block)| {
                        block
                            .markers()
                            .into_iter()
                            .filter(|marker| !marker.escaped)
                            .map(move |marker| (index, marker.found.range.start))
                    })
                    .collect();
                if found.is_empty() {
                    return Ok(());
                }
                let (index, start) = found[rng.below(found.len())];
                self.selection = Selection::caret(Point { index, byte: start });
                MENU_CHANGES.fetch_add(1, Ordering::Relaxed);
                if key == 31 {
                    edit::keep_as_text(&self.blocks, index, start)
                } else {
                    edit::delete_marker(&self.blocks, index, start)
                }
            }
            33 => {
                // The paste toast: one break line becomes a scene break.
                let lines = estel_core::paste::break_lines(&self.blocks);
                if lines.is_empty() {
                    return Ok(());
                }
                let index = lines[rng.below(lines.len())].index;
                self.selection = Selection::caret(Point { index, byte: 0 });
                MENU_CHANGES.fetch_add(1, Ordering::Relaxed);
                edit::make_scene_breaks(&self.blocks, &[index])
            }
            _ => {
                // Move the caret, or select.
                let head = self.place(rng);
                let anchor = if rng.below(3) == 0 {
                    self.place(rng)
                } else {
                    head
                };
                self.selection = Selection { anchor, head };
                return Ok(());
            }
        };
        if let Some(edit) = edit {
            // These keys may change how list items follow each other, or how
            // many blocks there are; the others change the blocks of the
            // selection and nothing else.
            let structural = matches!(key, 5 | 7..=12 | 33)
                || edit.change.removed.len() != edit.change.inserted.len();
            let before = self.blocks.clone();
            self.apply(edit, structural)?;
            empty_paragraph_leaves_its_neighbour(key, &before, &self.blocks, selection)
                .map_err(|why| format!("{why}; {}", self.log))?;
        }
        Ok(())
    }

    /// Two or three marks on parts of one word: the same part, parts that
    /// overlap, parts that touch; each put on by the key that toggles it.
    fn marks_on_one_word(&mut self, rng: &mut Rng) -> Result<(), String> {
        let mut words: Vec<(usize, Vec<usize>)> = Vec::new();
        for (index, block) in self.blocks.iter().enumerate() {
            if matches!(
                block.kind(),
                BlockKind::RawPassthrough | BlockKind::SceneDivider
            ) {
                continue;
            }
            let text = block.text();
            let stops = boundaries(text);
            let mut word: Vec<usize> = Vec::new();
            for pair in stops.windows(2) {
                if text[pair[0]..pair[1]].chars().all(char::is_alphanumeric) {
                    if word.is_empty() {
                        word.push(pair[0]);
                    }
                    word.push(pair[1]);
                } else {
                    if word.len() >= 5 {
                        words.push((index, std::mem::take(&mut word)));
                    }
                    word.clear();
                }
            }
            if word.len() >= 5 {
                words.push((index, word));
            }
        }
        if words.is_empty() {
            return Ok(());
        }
        let (index, stops) = words.swap_remove(rng.below(words.len()));
        let last = stops.len() - 1;
        let first = rng.below(last - 1);
        let first_end = first + 1 + rng.below(last - first - 1);
        let mut flags = [MarkFlags::BOLD, MarkFlags::ITALIC, MarkFlags::STRIKE];
        // The order the marks are put on in.
        for at in (1..3).rev() {
            flags.swap(at, rng.below(at + 1));
        }
        let count = 2 + rng.below(2);
        for (at, flag) in flags.iter().take(count).enumerate() {
            let (from, to) = match (at, rng.below(3)) {
                (0, _) => (first, first_end),
                // The same part.
                (_, 0) => (first, first_end),
                // A part that overlaps the first one and goes past its end.
                (_, 1) if first_end < last => (
                    first + rng.below(first_end - first),
                    first_end + 1 + rng.below(last - first_end),
                ),
                // A part that starts where the first one ends, or in the word.
                _ => {
                    let from = first_end.min(last - 1);
                    (from, from + 1 + rng.below(last - from))
                }
            };
            let selection = Selection {
                anchor: Point {
                    index,
                    byte: stops[from],
                },
                head: Point {
                    index,
                    byte: stops[to],
                },
            };
            self.log = format!("marks on one word: {flag:?} from {from} to {to} in {index}");
            self.selection = selection;
            if let Some(edit) = edit::toggle_mark(&self.blocks, selection, *flag) {
                self.apply(edit, false)?;
            }
        }
        Ok(())
    }

    /// A place that still exists after blocks came and went.
    fn clamped(&self, selection: Selection) -> Selection {
        let fix = |point: Point| {
            if self.blocks.is_empty() {
                return Point { index: 0, byte: 0 };
            }
            let index = point.index.min(self.blocks.len() - 1);
            let text = self.blocks[index].text();
            let mut byte = point.byte.min(text.len());
            while !text.is_char_boundary(byte) {
                byte -= 1;
            }
            let byte = boundaries(text)
                .into_iter()
                .rev()
                .find(|&stop| stop <= byte)
                .unwrap_or(0);
            Point { index, byte }
        };
        Selection {
            anchor: fix(selection.anchor),
            head: fix(selection.head),
        }
    }
}

/// The text of `blocks` as one run of bytes, a zero after each block, and the
/// ranges of the escaped markers in it.
fn flat_text(blocks: &[Block]) -> (Vec<u8>, Vec<std::ops::Range<usize>>) {
    let mut text = Vec::new();
    let mut escaped = Vec::new();
    for block in blocks {
        let start = text.len();
        text.extend_from_slice(block.text().as_bytes());
        text.push(0);
        for marker in block.markers().into_iter().filter(|m| m.escaped) {
            escaped.push(start + marker.found.range.start..start + marker.found.range.end);
        }
    }
    (text, escaped)
}

/// After a key, an escaped marker whose bytes lie outside the range the key
/// changed is still escaped. The range is found from the text before and after
/// (a block boundary counts as a byte), by lining the two up from the start
/// and from the end; a marker the two ways place differently is not asked
/// about. A key can type bytes that are the ones it took out (a `[` over a
/// `[`), and no lining up of the two texts can tell that from a marker that was
/// never touched; so a marker that touches the selection the key acted on is
/// not asked about either. An escape dropped on both sides of a reload would
/// pass the comparison with the file, so this asks memory before and after the
/// key.
fn escapes_survive(before: &[Block], after: &[Block], selection: Selection) -> Result<(), String> {
    let ((old, was), (new, now)) = (flat_text(before), flat_text(after));
    if was.is_empty() {
        return Ok(());
    }
    let flat = |point: Point| -> usize {
        before
            .iter()
            .take(point.index)
            .map(|block| block.text().len() + 1)
            .sum::<usize>()
            + point.byte
    };
    let (low, high) = (
        flat(selection.anchor).min(flat(selection.head)),
        flat(selection.anchor).max(flat(selection.head)),
    );
    let shortest = old.len().min(new.len());
    let prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let suffix = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let place = |range: &std::ops::Range<usize>, prefix: usize, suffix: usize| {
        if range.end <= prefix {
            Some(range.start)
        } else if range.start >= old.len() - suffix {
            Some(range.start + new.len() - old.len())
        } else {
            None
        }
    };
    for range in &was {
        if range.start <= high && range.end >= low {
            continue;
        }
        let one = place(range, prefix, suffix.min(shortest - prefix));
        let two = place(range, prefix.min(shortest - suffix), suffix);
        let (Some(one), Some(two)) = (one, two) else {
            continue;
        };
        if one != two {
            continue;
        }
        let moved = one..one + range.len();
        if !now.contains(&moved) {
            return Err(format!(
                "the escaped marker {:?} lies outside what the key changed and is not escaped after it",
                String::from_utf8_lossy(&old[range.clone()])
            ));
        }
    }
    Ok(())
}

/// An escape belongs to the `[` the writer escaped: when a key types a `[` over
/// the very `[` of an escaped marker (a selection that starts on it), the new
/// bracket is not escaped, so the marker it makes is a live one.
fn no_escape_on_a_retyped_bracket(
    before: &[Block],
    after: &[Block],
    selection: Selection,
) -> Result<(), String> {
    if selection.anchor == selection.head {
        return Ok(());
    }
    let ((old, was), (new, now)) = (flat_text(before), flat_text(after));
    // A key that leaves the text as it was (a mark toggled, a bracket typed
    // over itself) typed nothing over it.
    if old == new {
        return Ok(());
    }
    let flat = |point: Point| -> usize {
        before
            .iter()
            .take(point.index)
            .map(|block| block.text().len() + 1)
            .sum::<usize>()
            + point.byte
    };
    let low = flat(selection.anchor).min(flat(selection.head));
    let retyped = was.iter().any(|range| range.start == low)
        && old.get(low) == Some(&b'[')
        && new.get(low) == Some(&b'[');
    if retyped && now.iter().any(|range| range.start == low) {
        return Err(format!(
            "an escape stayed on a bracket the key typed over the escaped one at {low}"
        ));
    }
    Ok(())
}

/// What a key may change is the blocks of the selection, and for a key that
/// joins, splits, indents or removes, the block before and after them and the
/// list run they stand in. Every other block keeps its id, revision, kind,
/// depth, text and marks. This compares the blocks before the key with the
/// blocks after it, never with a reload.
fn untouched_blocks_keep_their_state(
    before: &[Block],
    after: &[Block],
    selection: Selection,
    structural: bool,
) -> Result<(), String> {
    let (first, last) = (
        selection.anchor.index.min(selection.head.index),
        selection.anchor.index.max(selection.head.index),
    );
    let is_item = |block: &Block| matches!(block.kind(), BlockKind::ListItem { .. });
    let (zone_start, zone_end) = if structural {
        // Taking a block away can make the list before it and the list after
        // it one run, so the zone reaches two blocks past the selection.
        let mut end = (last + 2).min(before.len().saturating_sub(1));
        if before.get(end).is_some_and(is_item) {
            while end + 1 < before.len() && is_item(&before[end + 1]) {
                end += 1;
            }
        }
        (first.saturating_sub(1), end)
    } else {
        (first, last)
    };
    if !structural && before.len() != after.len() {
        return Err("a key that only changes the selection changed the block count".to_owned());
    }
    for (index, block) in before.iter().enumerate() {
        if (zone_start..=zone_end).contains(&index) {
            continue;
        }
        match after.iter().find(|other| other.id == block.id) {
            Some(now) if now == block => {}
            Some(now) => {
                return Err(format!(
                    "block {index} {:?} was outside {zone_start}..={zone_end} and is now {:?}                      (kind {:?}, rev {}, was kind {:?}, rev {})",
                    block.text(),
                    now.text(),
                    now.kind(),
                    now.rev(),
                    block.kind(),
                    block.rev()
                ));
            }
            None => return Err(format!("block {index} was outside the zone and is gone")),
        }
    }
    Ok(())
}

/// A block as the key must leave it when it only stood next to the one the
/// key took away: its kind (a list item keeps its kind, not its number or
/// depth), words and marks.
fn same_block_after(was: &Block, now: &Block) -> bool {
    let kind = |block: &Block| match block.kind() {
        BlockKind::ListItem { ordered, .. } => BlockKind::ListItem {
            ordered,
            index: 0,
            depth: 0,
        },
        other => other,
    };
    kind(was) == kind(now) && was.text() == now.text() && was.marks() == now.marks()
}

/// `Delete` in an empty paragraph takes the paragraph away and leaves the
/// block after it as it is; `Backspace` there leaves the block before it as it
/// is. This is not compared with a reload but with what the key was meant to
/// do, so a model that agreed with a fault would still fail it.
fn empty_paragraph_leaves_its_neighbour(
    key: usize,
    before: &[Block],
    after: &[Block],
    selection: Selection,
) -> Result<(), String> {
    if !selection.is_caret() || !matches!(key, 7..=10) {
        return Ok(());
    }
    let at = selection.head.index;
    let Some(block) = before.get(at) else {
        return Ok(());
    };
    if block.kind() != BlockKind::Paragraph || !block.text().is_empty() {
        return Ok(());
    }
    let neighbour = if matches!(key, 8 | 10) {
        before.get(at + 1)
    } else {
        at.checked_sub(1).and_then(|index| before.get(index))
    };
    let Some(neighbour) = neighbour else {
        return Ok(());
    };
    match after.iter().find(|other| other.id == neighbour.id) {
        Some(now) if same_block_after(neighbour, now) => Ok(()),
        Some(now) => Err(format!(
            "the key in an empty paragraph changed the block next to it from {:?} {:?} to {:?} {:?}",
            neighbour.kind(),
            neighbour.text(),
            now.kind(),
            now.text()
        )),
        None => Err("the key in an empty paragraph took the block next to it away".to_owned()),
    }
}

/// Every place of a text: the start, each cluster start and the end.
fn boundaries(text: &str) -> Vec<usize> {
    let mut stops = vec![0];
    stops.extend(grapheme_starts(text));
    stops.push(text.len());
    stops.dedup();
    stops
}

fn is_blank(ch: char) -> bool {
    ch == ' ' || ch == '\t'
}

/// A block as it is compared: its kind, its text with the blanks at the edges
/// of each line gone, and the flags of every character that is not whitespace.
#[derive(Debug, Clone)]
struct Shape {
    kind: BlockKind,
    lines: Vec<String>,
    /// For each non-whitespace character, with the flags it carries and the
    /// flags it may lose (difference 6).
    marks: Vec<(char, u8, u8)>,
    /// The markers of the block as written, and whether each is escaped: the
    /// page and the file must agree on which text is a pin.
    pins: Vec<(String, bool)>,
    /// The block this is the shape of, when it came from the scene in memory.
    origin: Origin,
}

/// A block kept with a shape; it prints as nothing.
#[derive(Clone)]
struct Origin(Option<Block>);

impl std::fmt::Debug for Origin {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("..")
    }
}

fn flags_bits(flags: MarkFlags) -> u8 {
    [MarkFlags::BOLD, MarkFlags::ITALIC, MarkFlags::STRIKE]
        .iter()
        .enumerate()
        .map(|(bit, flag)| u8::from(flags.contains(*flag)) << bit)
        .sum()
}

/// Whether a cluster is punctuation or a symbol: no letter, number or blank.
fn is_punctuation(cluster: &str) -> bool {
    cluster
        .chars()
        .all(|ch| !ch.is_alphanumeric() && !ch.is_whitespace())
}

/// The byte offsets of the characters that are punctuation at the start or at
/// the end of the run of a mark, once the whitespace at its ends is taken
/// off: the characters whose mark Markdown may refuse.
fn edge_punctuation(text: &str, range: std::ops::Range<usize>) -> Vec<usize> {
    let run = &text[range.clone()];
    let lead = run.len() - run.trim_start().len();
    let trail = run.len() - run.trim_end().len();
    if lead == run.len() {
        return Vec::new();
    }
    let (start, end) = (range.start + lead, range.end - trail);
    let inner = &text[start..end];
    let stops = boundaries(inner);
    let clusters: Vec<(usize, usize)> = stops.windows(2).map(|pair| (pair[0], pair[1])).collect();
    let mut edge = Vec::new();
    for &(from, to) in &clusters {
        if !is_punctuation(&inner[from..to]) {
            break;
        }
        edge.extend(start + from..start + to);
    }
    for &(from, to) in clusters.iter().rev() {
        if !is_punctuation(&inner[from..to]) {
            break;
        }
        edge.extend(start + from..start + to);
    }
    edge
}

fn shape(block: &Block) -> Shape {
    let text = block.text();
    let mut marks = Vec::new();
    let edge: Vec<(usize, MarkFlags)> = block
        .marks()
        .iter()
        .flat_map(|mark| {
            edge_punctuation(text, mark.range.clone())
                .into_iter()
                .map(|at| (at, mark.flags))
        })
        .collect();
    for (at, ch) in text.char_indices() {
        // Markdown puts a space at the edge of a styled run outside of it, so a
        // style on a space of any kind is not compared (difference 5).
        if ch.is_whitespace() {
            continue;
        }
        let flags = block
            .marks()
            .iter()
            .find(|mark| mark.range.contains(&at))
            .map_or(MarkFlags::NONE, |mark| mark.flags);
        let loses = edge
            .iter()
            .filter(|(place, _)| *place == at)
            .fold(0, |all, (_, flags)| all | flags_bits(*flags));
        marks.push((ch, flags_bits(flags), loses));
    }
    let lines: Vec<String> = if block.kind() == BlockKind::RawPassthrough {
        // Source text is compared as it is, but for the empty lines at its ends.
        let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
        while lines.last().is_some_and(|line| line.chars().all(is_blank)) {
            lines.pop();
        }
        while lines.first().is_some_and(|line| line.chars().all(is_blank)) {
            lines.remove(0);
        }
        lines
    } else {
        let mut lines: Vec<String> = text
            .split('\n')
            .map(|line| line.trim_matches(is_blank).to_owned())
            .collect();
        lines.retain(|line| !line.is_empty());
        lines
    };
    let pins = block
        .markers()
        .into_iter()
        .map(|marker| (text[marker.found.range].to_owned(), marker.escaped))
        .collect();
    Shape {
        kind: block.kind(),
        lines,
        marks,
        pins,
        origin: Origin(Some(block.clone())),
    }
}

/// How `have` differs from `wanted` in the marks, when the two are one block
/// but for them: the flags that are lost where the closed list does not let
/// them go. `None` when the blocks differ in more than their marks.
fn mark_loss(wanted: &Shape, have: &Shape) -> Option<(Vec<(usize, u8)>, bool)> {
    if wanted.kind != have.kind
        || wanted.lines != have.lines
        || wanted.pins != have.pins
        || wanted.marks.len() != have.marks.len()
    {
        return None;
    }
    let mut lost = Vec::new();
    let mut edge = false;
    for (at, ((ch, flags, loses), (other, got, _))) in
        wanted.marks.iter().zip(&have.marks).enumerate()
    {
        if ch != other || got & !flags != 0 {
            return None;
        }
        let missing = (flags & !got) & !loses;
        if missing != 0 {
            lost.push((at, missing));
        }
        edge |= (flags & !got) & loses != 0;
    }
    Some((lost, edge))
}

fn is_empty(block: &Block) -> bool {
    block.kind() != BlockKind::SceneDivider
        && !matches!(block.kind(), BlockKind::ListItem { .. })
        && block.text().chars().all(|c| is_blank(c) || c == '\n')
}

/// What `source` reads as: the blocks of a scene file that holds only it.
fn read_as(source: &str) -> Vec<Block> {
    SceneDoc::parse(&format!("\n{source}\n"))
        .expect("a body parses")
        .blocks
}

/// The lines the writer may add to close what source text leaves open.
const CLOSERS: [&str; 8] = [
    "-->",
    "?>",
    "]]>",
    ">",
    "</pre>",
    "</script>",
    "</style>",
    "</textarea>",
];

/// Whether a block holding `source`, written after the text `before`, takes a
/// paragraph after it into itself.
fn takes_in_what_follows(before: &str, source: &str) -> bool {
    let read = if before.is_empty() {
        read_as(&format!("{source}\n\nzz"))
    } else {
        read_as(&format!("{before}\n\n{source}\n\nzz"))
    };
    !matches!(
        read.last(),
        Some(last) if last.kind() == BlockKind::Paragraph && last.text() == "zz"
    )
}

/// Whether a line is one the writer may add to close source text: a fence of
/// backticks or tildes, or the end of a comment, a declaration and the like.
fn is_closing_line(line: &str) -> bool {
    let fence = |ch: char| line.len() >= 3 && line.chars().all(|c| c == ch);
    fence('`') || fence('~') || CLOSERS.contains(&line)
}

/// Whether a line starts a list as Markdown reads it.
fn starts_a_list(line: &str) -> bool {
    let line = line.trim_start_matches(' ');
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    let rest = &line[digits..];
    let marker = if digits == 0 {
        rest.starts_with(['-', '+', '*'])
    } else {
        digits <= 9 && rest.starts_with(['.', ')'])
    };
    marker
        && rest[1.min(rest.len())..]
            .chars()
            .next()
            .is_none_or(|ch| ch == ' ' || ch == '\t')
}

/// What a reload must give in a place: a block compared as it is, or source
/// text, which reads back as whatever blocks it reads as in the file.
// A test model: the size of the blocks it holds does not matter.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
enum Item {
    Exact(Shape),
    /// Source text that was edited, with whether the writer closes it.
    Source {
        text: String,
        closes: bool,
    },
}

/// Whether the item is a list item or source text that starts as a list: the
/// reader keeps a list that comes straight after a list as source text.
/// `column` is where the text of the list item before it starts.
fn list_shaped(item: &Item, column: usize) -> bool {
    match item {
        Item::Exact(shape) => match shape {
            Shape {
                kind: BlockKind::ListItem { .. },
                ..
            } => true,
            Shape {
                kind: BlockKind::RawPassthrough,
                lines,
                ..
            } => lines
                .first()
                .is_some_and(|line| starts_a_list(line) || indent_reaches(line, column)),
            _ => false,
        },
        // Source text with a list item in it takes the list after it in, and
        // source text that is indented goes on with the item before it.
        Item::Source { text, .. } => {
            text.lines().any(starts_a_list)
                || text
                    .lines()
                    .next()
                    .is_some_and(|line| indent_reaches(line, column))
        }
    }
}

/// The text without the blank lines at its ends.
fn without_blank_lines(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let blank = |line: &&str| line.chars().all(is_blank);
    let start = lines
        .iter()
        .position(|line| !blank(line))
        .unwrap_or(lines.len());
    let end = lines
        .iter()
        .rposition(|line| !blank(line))
        .map_or(start, |at| at + 1);
    lines[start..end].join("\n")
}

/// Whether `block` is a block of `read`, the blocks as the file gave them, as
/// it was read: the same block with the same kind, words and marks, however
/// many times it was edited in between. The writer keeps the bytes of such a
/// block from the file. (A typed block, or one that now differs, is not.)
fn is_as_read(read: &[Block], block: &Block) -> bool {
    read.iter()
        .any(|was| was.id == block.id && was.same_content(block))
}

/// The file `blocks` are written to, and the bytes it holds for block `at`:
/// the lines that differ from the file written with a paragraph of one letter
/// in its place, without the blank lines around them, with where it stands in
/// the file. What the writer wrote for the block alone is not asked.
fn file_chunk(blocks: &[Block], at: usize) -> Option<(String, String, std::ops::Range<usize>)> {
    // The block is taken out and a paragraph of one letter put in its place,
    // which separates its neighbours as the block does (items of one list
    // that stand next to each other are numbered on, so taking the block out
    // would change the lines beside it).
    let mut without = blocks.to_vec();
    without[at] = Block::created(
        blocks[at].id,
        BlockKind::Paragraph,
        "X".to_owned(),
        Vec::new(),
    );
    let (file, rest) = (written(blocks), written(&without));
    let file = file.trim_matches('\n').to_owned();
    let rest = rest.trim_matches('\n').to_owned();
    let (all, other): (Vec<&str>, Vec<&str>) =
        (file.split('\n').collect(), rest.split('\n').collect());
    let first = all.iter().zip(&other).take_while(|(a, b)| a == b).count();
    let last = all[first..]
        .iter()
        .rev()
        .zip(other[first..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let mut lines = first..all.len() - last;
    while lines.start < lines.end && all[lines.start].is_empty() {
        lines.start += 1;
    }
    while lines.start < lines.end && all[lines.end - 1].is_empty() {
        lines.end -= 1;
    }
    if lines.is_empty() {
        return None;
    }
    let chunk = all[lines.clone()].join("\n");
    let from: usize = all[..lines.start].iter().map(|line| line.len() + 1).sum();
    let range = from..from + chunk.len();
    Some((file, chunk, range))
}

/// Whether the reader finds a link in the bytes the file holds for block `at`
/// of `blocks`: a bracketed word that a definition elsewhere in the file
/// defines.
fn reader_finds_a_link_in(blocks: &[Block], at: usize) -> bool {
    let Some((file, _, range)) = file_chunk(blocks, at) else {
        return false;
    };
    pulldown_cmark::Parser::new_ext(&file, pulldown_cmark::Options::ENABLE_STRIKETHROUGH)
        .into_offset_iter()
        .any(|(event, at)| {
            let pulldown_cmark::Event::Start(pulldown_cmark::Tag::Link { link_type, .. }) = event
            else {
                return false;
            };
            // A shortcut link that is only a marker as it is written is no
            // link: the marker wins over a definition of the same label.
            let marker = link_type == pulldown_cmark::LinkType::Shortcut
                && estel_core::marker::plain_source(&file[at.clone()]);
            !marker && range.start <= at.start && at.end <= range.end
        })
}

/// How many columns the blanks at the start of `line` take (a tab goes to the
/// next multiple of four).
fn indent_columns(line: &str) -> usize {
    let mut columns = 0;
    for ch in line.chars() {
        match ch {
            ' ' => columns += 1,
            '\t' => columns = (columns / 4 + 1) * 4,
            _ => break,
        }
    }
    columns
}

/// Whether the blanks at the start of `line` reach `column`, with something
/// but blanks after them: the line goes on with the list item whose text
/// starts at that column. Only a space and a tab are blank to the reader.
fn indent_reaches(line: &str, column: usize) -> bool {
    !line.chars().all(is_blank) && indent_columns(line) >= column
}

/// The column where the text of a list item starts: two after `- `, the width
/// of the number and `. ` after a number.
fn text_column(shape: &Shape) -> Option<usize> {
    match shape.kind {
        BlockKind::ListItem {
            ordered,
            index,
            depth: 0,
        } => Some(if ordered {
            index.to_string().len() + 2
        } else {
            2
        }),
        _ => None,
    }
}

/// The column where the text of the list starts after `items`, `column` being
/// where it started before them.
fn column_after(items: &[Item], column: usize) -> usize {
    items
        .iter()
        .fold(column, |column, item| item_column(item).unwrap_or(column))
}

/// The column where the text of the list an item opens starts: that of the
/// item of the first level, or of the last line of source text that opens a
/// list at the least indent.
fn item_column(item: &Item) -> Option<usize> {
    match item {
        Item::Exact(shape) => text_column(shape),
        Item::Source { text, .. } => source_column(text),
    }
}

/// The column where the text starts of the list that the last list-opening
/// line of `source` at the least indent opens: after the marker and one space.
fn source_column(source: &str) -> Option<usize> {
    let opening: Vec<&str> = source.lines().filter(|line| starts_a_list(line)).collect();
    let indent = |line: &str| indent_columns(line);
    let least = opening.iter().map(|line| indent(line)).min()?;
    let line = opening.iter().rfind(|line| indent(line) == least)?;
    let marker = line.trim_start_matches(' ');
    let digits = marker.chars().take_while(char::is_ascii_digit).count();
    Some(least + if digits == 0 { 1 } else { digits + 1 } + 1)
}

/// The column where the text starts of the list item that is open after
/// source text, `open` being the column before it: that of the list the source
/// opens, or the same one when the first line goes on with the item that was
/// open, and none when it does neither.
fn open_after(source: &str, open: Option<usize>) -> Option<usize> {
    source_column(source).or_else(|| {
        let column = open?;
        source
            .lines()
            .next()
            .is_some_and(|line| indent_reaches(line, column))
            .then_some(column)
    })
}

/// The blocks a reload must give for `blocks`, which were read as `read`:
/// nothing for an empty block that is not a list item, the source text of a
/// raw block that was edited, and list items numbered, nested and of one kind
/// as the reader finds them, with two lists of one kind that have only an
/// empty block between them as one.
fn expected(blocks: &[Block], read: &[Block]) -> Vec<Item> {
    expected_marking(blocks, read, &mut Vec::new())
}

/// As `expected`, saying too which of the blocks went on with an open list
/// item, by their places in `blocks`.
fn expected_marking(blocks: &[Block], read: &[Block], went_on: &mut Vec<usize>) -> Vec<Item> {
    let mut flat: Vec<Item> = Vec::new();
    // Whether some source text of the file holds a link reference definition.
    // (Source text is written with a blank line where it would read as two
    // blocks, so what the file defines is counted from the file.)
    let defined = blocks.iter().any(|block| {
        block.kind() == BlockKind::RawPassthrough && definitions_in(block.text()).0 > 0
    }) || (blocks
        .iter()
        .any(|block| block.kind() == BlockKind::RawPassthrough)
        && pulldown_cmark::Parser::new_ext(
            &written(blocks),
            pulldown_cmark::Options::ENABLE_STRIKETHROUGH,
        )
        .reference_definitions()
        .iter()
        .count()
            > 0);
    // Whether an empty block that is not written stands after the last item.
    let mut gap = false;
    // The column where the text starts of the list item that is still open
    // before the block at hand, if one is: directly after the item, after
    // list-shaped source text and after a block that went on with it, with
    // nothing but empty blocks between.
    let mut open: Option<usize> = None;
    // The kind and number of the last item of the list at the first level, as
    // the writer numbers it: the items of a numbered list are written one after
    // another, whatever number they were given.
    let mut numbered: Option<(bool, u64)> = None;
    for (at, block) in blocks.iter().enumerate() {
        let last_is_item = matches!(
            flat.last(),
            Some(Item::Exact(Shape {
                kind: BlockKind::ListItem { .. },
                ..
            }))
        );
        if is_empty(block) {
            gap = last_is_item;
            continue;
        }
        if gap && let BlockKind::ListItem { ordered, .. } = block.kind() {
            // Difference 8: two lists of one kind with an empty block between.
            let before = flat.iter().rev().find_map(|item| match item {
                Item::Exact(Shape {
                    kind:
                        BlockKind::ListItem {
                            ordered, depth: 0, ..
                        },
                    ..
                }) => Some(*ordered),
                _ => None,
            });
            if before == Some(ordered) {
                used(8);
            }
        }
        gap = false;
        if block.kind() != BlockKind::RawPassthrough {
            // A paragraph, heading, quote or scene break that still is what
            // the file gave (never edited, or edited back to what it was) is
            // written with the bytes of its source. When the indent its line
            // holds in the file reaches the column where the text of the list
            // item that is still open before it starts, it goes on with that
            // item and may read back as part of source text (difference 10).
            // The indent is read from the bytes the file holds for the block,
            // and only for a block in that state: a typed or changed block
            // never falls under it.
            let indented = match open {
                Some(column)
                    if matches!(
                        block.kind(),
                        BlockKind::Paragraph
                            | BlockKind::Heading(_)
                            | BlockKind::Blockquote
                            | BlockKind::SceneDivider
                    ) && is_as_read(read, block) =>
                {
                    file_chunk(blocks, at).filter(|(_, chunk, _)| indent_reaches(chunk, column))
                }
                _ => None,
            };
            if let Some((_, chunk, _)) = indented {
                // The item stays open: the block went on with it.
                went_on.push(at);
                numbered = None;
                flat.push(Item::Source {
                    text: chunk.trim_matches('\n').to_owned(),
                    closes: false,
                });
                continue;
            }
            if defined
                && block.text().contains('[')
                && matches!(
                    block.kind(),
                    BlockKind::Paragraph | BlockKind::Heading(_) | BlockKind::Blockquote
                )
                && is_as_read(read, block)
                && reader_finds_a_link_in(blocks, at)
            {
                // A block that was not edited, or was edited back to what it
                // was, is written as it was read. When
                // a definition in the file (typed in another block) makes a
                // bracketed word of it a link, it reads back as source text
                // with the same bytes, and as what it is when none does.
                flat.push(Item::Source {
                    text: written(std::slice::from_ref(block))
                        .trim_matches('\n')
                        .to_owned(),
                    closes: false,
                });
                open = None;
                numbered = None;
                continue;
            }
            let shape = shape(block);
            // An item opens its list, in the column that its number as the
            // writer numbers it gives; any other block ends it.
            match shape.kind {
                BlockKind::ListItem {
                    ordered,
                    index,
                    depth: 0,
                } => {
                    let number = match numbered {
                        Some((was_ordered, last)) if was_ordered == ordered => last + 1,
                        _ => index,
                    };
                    numbered = Some((ordered, number));
                    open = Some(if ordered {
                        number.to_string().len() + 2
                    } else {
                        2
                    });
                }
                BlockKind::ListItem { .. } => {}
                _ => {
                    numbered = None;
                    open = None;
                }
            }
            flat.push(Item::Exact(shape));
            continue;
        }
        if block.rev() != 0 {
            // Difference 4 and 7.
            let source = without_blank_lines(block.text());
            if source.is_empty() {
                continue;
            }
            let closes =
                takes_in_what_follows(written(&blocks[..at]).trim_end_matches('\n'), &source);
            if closes {
                used(7);
            }
            open = open_after(&source, open);
            numbered = None;
            flat.push(Item::Source {
                text: source,
                closes,
            });
        } else {
            let source = block.text().trim_matches('\n');
            open = open_after(source, open);
            numbered = None;
            if source.lines().next().is_some_and(starts_a_list) {
                // What a list reads as depends on the list before it.
                flat.push(Item::Source {
                    text: source.to_owned(),
                    closes: false,
                });
            } else if source.contains('[') {
                // A bracketed word reads as a link, and so as source text, when
                // a definition anywhere in the file defines it, and as what it
                // is when none does. The file keeps its bytes either way.
                flat.push(Item::Source {
                    text: source.to_owned(),
                    closes: false,
                });
            } else {
                // Source text that was read as it was because of what stood in
                // front of it reads as what it is when nothing does.
                flat.extend(read_as(source).iter().map(|b| {
                    let mut shape = shape(b);
                    shape.origin = Origin(None);
                    Item::Exact(shape)
                }));
            }
        }
    }
    let mut previous: Option<u8> = None;
    let mut ordered_at: Vec<Option<bool>> = Vec::new();
    let mut number_at: Vec<Option<u64>> = Vec::new();
    let mut kept: Vec<Item> = Vec::new();
    for item in join_indented_code(flat) {
        let Item::Exact(mut shape) = item else {
            previous = None;
            ordered_at.clear();
            number_at.clear();
            kept.push(item);
            continue;
        };
        if let BlockKind::ListItem {
            ordered,
            index,
            depth,
        } = shape.kind
        {
            let depth = depth.min(previous.map_or(0, |above| above + 1)).min(2);
            if depth > 0 && previous == Some(depth - 1) && shape.lines.is_empty() {
                // Difference 9: nothing can write an empty item as the first
                // of a nested level, so it is not written; what was nested
                // under it is one level up by the clamp above.
                used(9);
                continue;
            }
            let level = usize::from(depth);
            if level == 0
                && ordered_at
                    .first()
                    .copied()
                    .flatten()
                    .is_some_and(|kind| kind != ordered)
            {
                // A list of the other kind is a list of its own.
                ordered_at.clear();
                number_at.clear();
            }
            ordered_at.truncate(level + 1);
            number_at.truncate(level + 1);
            ordered_at.resize(level + 1, None);
            number_at.resize(level + 1, None);
            let ordered = ordered_at[level].unwrap_or(ordered);
            let index = match number_at[level] {
                Some(last) => last + 1,
                None if ordered && level == 0 => index,
                None if ordered => 1,
                None => 0,
            };
            ordered_at[level] = Some(ordered);
            number_at[level] = Some(index);
            previous = Some(depth);
            shape.kind = BlockKind::ListItem {
                ordered,
                index,
                depth,
            };
        } else {
            previous = None;
            ordered_at.clear();
            number_at.clear();
        }
        kept.push(Item::Exact(shape));
    }
    kept
}

/// The source text an item stands for, when it is source text.
fn source_text_of(item: &Item) -> Option<String> {
    match item {
        Item::Source { text, .. } => Some(text.clone()),
        Item::Exact(shape) if shape.kind == BlockKind::RawPassthrough => {
            Some(shape.lines.join("\n"))
        }
        Item::Exact(_) => None,
    }
}

/// Whether source text ends in an indented code line: the last block it reads
/// as is source text that starts with a line indented four columns or more.
fn ends_in_indented_code(source: &str) -> bool {
    read_as(source).last().is_some_and(|last| {
        last.kind() == BlockKind::RawPassthrough
            && last
                .text()
                .lines()
                .next()
                .is_some_and(|line| indent_reaches(line, 4))
    })
}

/// Source text that ends in an indented code line, followed by source text
/// whose first line is indented four columns or more, reads back as one
/// block: the code goes on over the blank line between them (difference 4).
fn join_indented_code(flat: Vec<Item>) -> Vec<Item> {
    let mut joined: Vec<Item> = Vec::new();
    for item in flat {
        let next = source_text_of(&item).filter(|text| {
            text.lines()
                .next()
                .is_some_and(|line| indent_reaches(line, 4))
        });
        let before = joined
            .last()
            .and_then(source_text_of)
            .filter(|text| ends_in_indented_code(text));
        match (before, next, &item) {
            (Some(before), Some(next), Item::Source { closes, .. }) => {
                joined.pop();
                joined.push(Item::Source {
                    text: format!("{before}\n\n{next}"),
                    closes: *closes,
                });
            }
            (Some(before), Some(next), Item::Exact(_)) => {
                joined.pop();
                joined.push(Item::Source {
                    text: format!("{before}\n\n{next}"),
                    closes: false,
                });
            }
            _ => joined.push(item),
        }
    }
    joined
}

/// The characters of a text that are not blanks or line breaks.
fn solid(text: &str) -> Vec<char> {
    text.chars()
        .filter(|&ch| !is_blank(ch) && ch != '\n')
        .collect()
}

/// What the blocks read back are written as: the text of their file.
fn written(blocks: &[Block]) -> String {
    SceneDoc {
        frontmatter: None,
        blocks: blocks.to_vec(),
    }
    .to_markdown()
    .expect("the blocks are written")
}

/// Whether `got` is source text `text` as the file has it: every character
/// of it, in order, and nothing else but the line that closes it (difference
/// 7) when it was closed.
fn is_source(text: &str, closes: bool, got: &[Block]) -> bool {
    let (have, want) = (solid(&written(got)), solid(text));
    if have == want {
        return true;
    }
    if !closes || have.len() <= want.len() || have[..want.len()] != want[..] {
        return false;
    }
    let tail: String = have[want.len()..].iter().collect();
    is_closing_line(&tail)
}

/// Whether the characters of `got`, written, are those of `wanted` with
/// nothing added but list markers and escapes (difference 10).
fn only_list_marks_added(items: &[Item], got: &[Block]) -> bool {
    let wanted: Vec<char> = items
        .iter()
        .flat_map(|item| match item {
            Item::Exact(shape) => solid(&shape.lines.join("\n")),
            Item::Source { text, .. } => solid(text),
        })
        .collect();
    let have = solid(&written(got));
    let mut next = wanted.iter().peekable();
    let mut seen = 0;
    for ch in &have {
        if next.peek().is_none() {
            break;
        }
        if next.peek() == Some(&ch) {
            next.next();
        } else if !(ch.is_ascii_digit() || "-+*.)\\_~".contains(*ch)) {
            return false;
        }
        seen += 1;
    }
    if next.peek().is_some() {
        return false;
    }
    // What is left is nothing, or the line that closes source text.
    let tail: String = have[seen..].iter().collect();
    let closes = items
        .iter()
        .any(|item| matches!(item, Item::Source { closes: true, .. }));
    tail.chars()
        .all(|ch| ch.is_ascii_digit() || "-+*.)\\_~".contains(ch))
        || (closes && is_closing_line(&tail))
}

/// The farthest the matching got, and why it stopped there.
struct Farthest {
    left: usize,
    why: String,
}

impl Farthest {
    fn note(&mut self, left: usize, why: String) {
        if left < self.left || self.why.is_empty() {
            self.left = left;
            self.why = why;
        }
    }
}

/// The entries of 6 to 11 that the match needed.
type Needed = [bool; 6];

fn merged(mut a: Needed, b: Needed) -> Needed {
    for (one, other) in a.iter_mut().zip(b) {
        *one |= other;
    }
    a
}

/// Matches what a reload must give with the blocks it gives, and says which of
/// the entries 6 to 11 that took. `after_list` is whether the block read just
/// before is a list item or the source of a list.
fn align(
    items: &[Item],
    got: &[Block],
    shapes: &[Shape],
    after_list: bool,
    column: usize,
    far: &mut Farthest,
) -> Option<Needed> {
    let Some(item) = items.first() else {
        if got.is_empty() {
            return Some([false; 6]);
        }
        far.note(
            0,
            format!("{} blocks more than were written: {:?}", got.len(), shapes),
        );
        return None;
    };
    let rest = &items[1..];
    let after = |count: usize, column: usize| shapes_list_shaped(&shapes[count - 1], column);
    match item {
        Item::Exact(want) => match shapes.first() {
            Some(have) => match compare(want, have) {
                Ok(needed) => {
                    if let Some(more) = align(
                        rest,
                        &got[1..],
                        &shapes[1..],
                        after(1, text_column(want).unwrap_or(column)),
                        text_column(want).unwrap_or(column),
                        far,
                    ) {
                        return Some(merged(needed, more));
                    }
                }
                Err(why) => far.note(items.len(), why),
            },
            None => far.note(
                items.len(),
                format!("nothing is left of what {want:?} reads as"),
            ),
        },
        Item::Source { text, closes } => {
            for count in 1..=got.len().min(MOST_BLOCKS_OF_A_SOURCE) {
                if is_source(text, *closes, &got[..count])
                    && let Some(more) = align(
                        rest,
                        &got[count..],
                        &shapes[count..],
                        after(count, column),
                        column,
                        far,
                    )
                {
                    return Some(more);
                }
            }
            // Source text of link definitions that stand together read back as
            // one block (difference 10). Every item but the last is nothing
            // but definitions; the last starts with some. The first block read
            // back is source text holding all of those and no more than what
            // the last starts with; what the last has after its definitions
            // reads back as the blocks the file makes of it, and none of it is
            // taken from anything but that text. A block that is not source
            // text, and any other item, is never part of the run.
            let mut run = 0;
            // The blocks the first item reads as before its definitions.
            let lead = match &items[0] {
                Item::Source { text, .. } => blocks_before_trailing_definitions(text),
                Item::Exact(_) => None,
            };
            for (at, item) in items.iter().enumerate() {
                match item {
                    Item::Source { .. } if at == 0 && lead.is_some() => run += 1,
                    Item::Source { text, .. } if only_definitions(text) => run += 1,
                    Item::Source { text, .. } if starts_with_definitions(text) => {
                        run += 1;
                        break;
                    }
                    _ => break,
                }
            }
            let lead = lead.unwrap_or(0);
            if run >= 2
                && got
                    .get(lead)
                    .is_some_and(|b| b.kind() == BlockKind::RawPassthrough)
            {
                for length in (2..=run).rev() {
                    let texts: Vec<&str> = items[..length]
                        .iter()
                        .filter_map(|item| match item {
                            Item::Source { text, .. } => Some(text.as_str()),
                            Item::Exact(_) => None,
                        })
                        .collect();
                    let all = solid(&texts.join("\n\n"));
                    let before_last = solid(&texts[..length - 1].join("\n\n")).len();
                    let first = solid(&written(&got[..=lead]));
                    if first.len() <= before_last || !all.starts_with(&first) {
                        continue;
                    }
                    let rest: String = all[first.len()..].iter().collect();
                    let closes = matches!(&items[length - 1], Item::Source { closes: true, .. });
                    let ends: Vec<usize> = if rest.is_empty() {
                        vec![lead + 1]
                    } else {
                        (lead + 2..=got.len().min(MOST_BLOCKS_OF_A_SOURCE))
                            .filter(|&end| is_source(&rest, closes, &got[lead + 1..end]))
                            .collect()
                    };
                    for end in ends {
                        if let Some(more) = align(
                            &items[length..],
                            &got[end..],
                            &shapes[end..],
                            after(end, column_after(&items[..length], column)),
                            column_after(&items[..length], column),
                            far,
                        ) {
                            let mut needed = [false; 6];
                            needed[4] = true;
                            return Some(merged(needed, more));
                        }
                    }
                }
            }
            far.note(
                items.len(),
                format!("source text {text:?} is not in the blocks {shapes:?}"),
            );
        }
    }
    // List items and list-shaped source text that stand next to each other may
    // read back as source text (difference 10): a run of them with source text
    // in it, or items right after the source of a list, read as one source
    // text or more, whose characters are those of the run with nothing added
    // but list markers and escapes.
    let mut at_column = column;
    let run = items
        .iter()
        .take_while(|item| {
            let shaped = list_shaped(item, at_column);
            at_column = column_after(std::slice::from_ref(*item), at_column);
            shaped
        })
        .count();
    if matches!(item, Item::Source { .. })
        || shapes
            .first()
            .is_some_and(|s| s.kind == BlockKind::RawPassthrough)
    {
        for length in (1..=run).rev() {
            let has_source = items[..length].iter().any(|item| {
                matches!(item, Item::Source { .. })
                    || matches!(item, Item::Exact(shape) if shape.kind == BlockKind::RawPassthrough)
            });
            if !(after_list || (has_source && length >= 2)) {
                continue;
            }
            // The source text may go on in blocks of its own after the first
            // one (an open fence that the merged list leaves as it was).
            for count in 1..=got.len().min(MOST_BLOCKS_OF_A_SOURCE) {
                if only_list_marks_added(&items[..length], &got[..count])
                    && let Some(more) = align(
                        &items[length..],
                        &got[count..],
                        &shapes[count..],
                        after(count, column_after(&items[..length], column)),
                        column_after(&items[..length], column),
                        far,
                    )
                {
                    let mut needed = [false; 6];
                    needed[4] = true;
                    return Some(merged(needed, more));
                }
            }
        }
    }
    None
}

/// The link reference definitions that source text starts with, as the reader
/// finds them: how many, and whether the text is nothing else.
fn definitions_in(text: &str) -> (usize, bool) {
    use pulldown_cmark::{Options, Parser};
    let text = text.trim_matches('\n');
    let count = Parser::new_ext(text, Options::ENABLE_STRIKETHROUGH)
        .reference_definitions()
        .iter()
        .count();
    let blocks = read_as(text);
    let first_is_source = blocks
        .first()
        .is_some_and(|block| block.kind() == BlockKind::RawPassthrough);
    (
        if first_is_source { count } else { 0 },
        blocks.len() == 1 && first_is_source,
    )
}

/// How many blocks source text reads as before the link reference definitions
/// it ends with (none when it does not end with any, and none for source text
/// that is nothing else).
fn blocks_before_trailing_definitions(text: &str) -> Option<usize> {
    let blocks = read_as(text.trim_matches(char::from(10)));
    let last = blocks.last()?;
    let (count, alone) = definitions_in(last.text());
    (last.kind() == BlockKind::RawPassthrough
        && count > 0
        && alone
        && last.text().trim_start().starts_with(char::from(91)))
    .then_some(blocks.len() - 1)
}

/// Whether source text starts with link reference definitions.
fn starts_with_definitions(text: &str) -> bool {
    definitions_in(text).0 > 0 && text.trim_start().starts_with('[')
}

/// Whether source text is made of link reference definitions and nothing else.
fn only_definitions(text: &str) -> bool {
    let (count, alone) = definitions_in(text);
    count > 0 && alone && text.trim_start().starts_with('[')
}

fn shapes_list_shaped(shape: &Shape, column: usize) -> bool {
    list_shaped(&Item::Exact(shape.clone()), column)
}

/// Whether a block reads back as `want`, and which of the entries 6 to 11 it
/// took.
fn compare(want: &Shape, have: &Shape) -> Result<Needed, String> {
    let Some((lost, edge)) = mark_loss(want, have) else {
        return Err(format!("block reads back as {have:?}, wanted {want:?}"));
    };
    let mut needed = [false; 6];
    needed[0] = edge;
    if lost.is_empty() {
        return Ok(needed);
    }
    // Marks were lost where the closed list lets them go only if no order of
    // delimiters carries them (difference 11).
    match inside_a_word_nothing_closes(want, have, &lost) {
        Ok(true) => {
            needed[5] = true;
            Ok(needed)
        }
        Ok(false) => Err(format!(
            "marks {lost:?} are lost although an order of delimiters carries them: \
             reads back as {have:?}, wanted {want:?}; the block {:?}",
            want.origin
                .0
                .as_ref()
                .map(|b| (b.kind(), b.text().to_owned(), b.marks().to_vec()))
        )),
        Err(why) => Err(format!("{why}: reads back as {have:?}, wanted {want:?}")),
    }
}

/// Whether `reloaded` is what `blocks` reads back as, block for block, but for
/// the differences of the closed list.
fn reads_back(blocks: &[Block], read: &[Block], reloaded: &[Block]) -> Result<(), String> {
    let items = expected(blocks, read);
    let shapes: Vec<Shape> = reloaded.iter().map(shape).collect();
    let mut far = Farthest {
        left: usize::MAX,
        why: String::new(),
    };
    match align(&items, reloaded, &shapes, false, 2, &mut far) {
        Some(needed) => {
            for (at, needed) in needed.into_iter().enumerate() {
                if needed {
                    used(6 + at);
                }
            }
            Ok(())
        }
        None => Err(far.why),
    }
}

// The oracle of difference 11 ------------------------------------------------

/// The delimiters of the marks, as flags bits: bold, italic, strike.
const BITS: [(u8, &str); 3] = [(1, "**"), (2, "*"), (4, "~~")];

/// The flags of every character of the block, whitespace of any kind taking
/// those of the characters around it when they are alike and the block marks
/// the whitespace with them too, and none otherwise: a mark never reaches over
/// a space the block leaves plain, as the writer never writes one that does.
fn flags_of_chars(block: &Block, solid_flags: &[u8]) -> Vec<u8> {
    let text = block.text();
    let chars: Vec<char> = text.chars().collect();
    let bytes: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
    let marked_with = |byte: usize| -> u8 {
        block
            .marks()
            .iter()
            .filter(|mark| mark.range.start <= byte && byte < mark.range.end)
            .fold(0, |all, mark| all | flags_bits(mark.flags))
    };
    // The flags of the solid characters, in order, spread over all.
    let mut at = 0;
    let mut flags: Vec<Option<u8>> = chars
        .iter()
        .map(|ch| {
            if ch.is_whitespace() {
                None
            } else {
                at += 1;
                Some(solid_flags[at - 1])
            }
        })
        .collect();
    for index in 0..flags.len() {
        if flags[index].is_some() {
            continue;
        }
        let before = flags[..index].iter().rev().find_map(|f| *f);
        let after = flags[index + 1..].iter().find_map(|f| *f);
        let both_alike = match (before, after) {
            (Some(a), Some(b)) => a == b && marked_with(bytes[index]) == a,
            _ => false,
        };
        flags[index] = Some(if both_alike { before.unwrap_or(0) } else { 0 });
    }
    flags.into_iter().map(|f| f.unwrap_or(0)).collect()
}

/// Every order of the items.
fn permutations(items: &[&'static str]) -> Vec<Vec<&'static str>> {
    if items.len() <= 1 {
        return vec![items.to_vec()];
    }
    let mut all = Vec::new();
    for at in 0..items.len() {
        let mut rest = items.to_vec();
        let first = rest.remove(at);
        for tail in permutations(&rest) {
            let mut order = vec![first];
            order.extend(tail);
            all.push(order);
        }
    }
    all
}

/// The text of a block as the writer writes it with no marks, with where
/// each character of the block starts (before the backslash that goes in front
/// of it) and ends in it. `Err` when the text cannot be followed.
fn plain_text_positions(block: &Block) -> Result<(String, Vec<(usize, usize)>), String> {
    let kind = match block.kind() {
        BlockKind::ListItem { ordered, index, .. } => BlockKind::ListItem {
            ordered,
            index,
            depth: 0,
        },
        other => other,
    };
    let plain = Block::created(BlockId(0), kind, block.text().to_owned(), Vec::new());
    let out = written(&[plain]);
    let out = out.trim_end_matches('\n').to_owned();
    let prefix = match kind {
        BlockKind::Heading(level) => format!("{} ", "#".repeat(usize::from(level))),
        BlockKind::Blockquote => "> ".to_owned(),
        BlockKind::ListItem {
            ordered: true,
            index,
            ..
        } => format!("{index}. "),
        BlockKind::ListItem { .. } => "- ".to_owned(),
        _ => String::new(),
    };
    let continuation = match kind {
        BlockKind::Blockquote => "> ".to_owned(),
        BlockKind::ListItem { .. } => " ".repeat(prefix.len()),
        _ => String::new(),
    };
    let bytes: Vec<char> = out.chars().collect();
    let offsets: Vec<usize> = out.char_indices().map(|(at, _)| at).collect();
    let end = out.len();
    let at_char = |index: usize| offsets.get(index).copied().unwrap_or(end);
    let mut index = 0;
    // The line prefix of the first line.
    if !prefix.is_empty() {
        if !out.starts_with(&prefix) {
            return Err(format!("the line prefix {prefix:?} is not in {out:?}"));
        }
        index += prefix.chars().count();
    }
    let mut places = Vec::new();
    let mut chars = block.text().chars().peekable();
    while let Some(ch) = chars.next() {
        let after = chars.peek().copied();
        let start = at_char(index);
        // A backslash that goes in front of a character is the writer's, and
        // a backslash of the text is written twice when something follows it
        // that it would escape.
        let escaped = bytes.get(index) == Some(&'\\')
            && bytes.get(index + 1) == Some(&ch)
            && !is_blank(ch)
            && (ch != '\\' || after.is_none_or(|next| next == '\n' || next.is_ascii_punctuation()));
        if escaped {
            index += 1;
        }
        if bytes.get(index) == Some(&ch) {
            index += 1;
            let after = at_char(index);
            places.push((start, after));
            if ch == '\n' {
                // A line prefix follows a line break.
                let rest = &out[after..];
                if !continuation.is_empty() && rest.starts_with(&continuation) {
                    index += continuation.chars().count();
                }
            }
        } else if is_blank(ch) || ch == '\n' {
            // Blanks at the edges of a line are not written.
            places.push((start, start));
        } else {
            return Err(format!("{ch:?} of {:?} is not in {out:?}", block.text()));
        }
    }
    Ok((out, places))
}

/// The most orders of delimiters the oracle goes through for one block. A case
/// with more fails the test: it is never passed untried.
const MOST_ORDERS_TRIED: usize = 500_000;

/// The most orders of the delimiters of a whole block that are tried to count
/// the documents that needed the clause about other runs; the count decides
/// nothing, so a block with more is counted as not counted.
const MOST_ORDERS_COUNTED: usize = 20_000;

/// Whether some order of delimiters, written through the writer's own
/// escapes, reads back with the flags `want` on every character that has one,
/// and no flag that was not written on the others.
/// `emit` is what is written. `None` when it cannot be tried.
fn some_order_carries(
    block: &Block,
    emit: &[u8],
    want: &[Option<u8>],
) -> Result<Option<bool>, String> {
    let (plain, places) = plain_text_positions(block)?;
    let flags = flags_of_chars(block, emit);
    // Pieces of characters with the same flags.
    let mut pieces: Vec<(usize, usize, u8)> = Vec::new();
    for (at, flag) in flags.iter().enumerate() {
        match pieces.last_mut() {
            Some(last) if last.2 == *flag => last.1 = at + 1,
            _ => pieces.push((at, at + 1, *flag)),
        }
    }
    let many: Vec<usize> = pieces
        .iter()
        .enumerate()
        .filter(|(_, piece)| piece.2.count_ones() > 1)
        .map(|(at, _)| at)
        .collect();
    let choices: Vec<Vec<Vec<&'static str>>> = many
        .iter()
        .map(|&at| {
            let names: Vec<&'static str> = BITS
                .iter()
                .filter(|(bit, _)| pieces[at].2 & bit != 0)
                .map(|(_, name)| *name)
                .collect();
            permutations(&names)
        })
        .collect();
    let total: usize = choices.iter().map(Vec::len).product();
    // Nothing depends on this count: above this many orders it is not taken.
    if total > MOST_ORDERS_COUNTED {
        return Ok(None);
    }
    for mut combo in 0..total {
        // One order for each piece with more than one flag.
        let mut order_of: Vec<Option<&Vec<&'static str>>> = vec![None; pieces.len()];
        for (slot, options) in many.iter().zip(&choices) {
            order_of[*slot] = Some(&options[combo % options.len()]);
            combo /= options.len();
        }
        let mut out = String::new();
        let mut cursor = 0;
        let mut open: Vec<&'static str> = Vec::new();
        for (index, (from, to, flag)) in pieces.iter().enumerate() {
            let wanted: Vec<&'static str> = match order_of[index] {
                Some(order) => order.clone(),
                None => BITS
                    .iter()
                    .filter(|(bit, _)| flag & bit != 0)
                    .map(|(_, name)| *name)
                    .collect(),
            };
            let kept = open.iter().zip(&wanted).take_while(|(a, b)| a == b).count();
            let start = places[*from].0;
            out.push_str(&plain[cursor..start]);
            cursor = start;
            for name in open.drain(kept..).rev() {
                out.push_str(name);
            }
            for name in &wanted[kept..] {
                out.push_str(name);
                open.push(name);
            }
            let end = if *to == places.len() {
                plain.len()
            } else {
                places[*to].0
            };
            out.push_str(&plain[cursor..end]);
            cursor = end;
        }
        for name in open.drain(..).rev() {
            out.push_str(name);
        }
        out.push_str(&plain[cursor..]);
        let Ok(doc) = SceneDoc::parse(&format!("\n{out}\n")) else {
            continue;
        };
        let [read] = doc.blocks.as_slice() else {
            continue;
        };
        if std::mem::discriminant(&read.kind()) != std::mem::discriminant(&block.kind()) {
            continue;
        }
        let got = shape(read);
        let chars: Vec<char> = block
            .text()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        if got.marks.len() != chars.len() || got.marks.iter().map(|m| m.0).ne(chars.iter().copied())
        {
            continue;
        }
        let ok = got.marks.iter().zip(want.iter().zip(emit)).all(
            |((_, flags, _), (target, emitted))| match target {
                Some(target) => *flags == *target,
                // Where nothing is asked of the reader, no flag may appear
                // that was not written.
                None => *flags & !*emitted == 0,
            },
        );
        if ok {
            return Ok(Some(true));
        }
    }
    Ok(Some(false))
}

/// The runs of a block, as character ranges: a run is a stretch of characters
/// that carry marks with no unmarked character and no line break between
/// them. The writer fits each run on its own, after the runs before it; a run
/// ends at the first character no mark covers and at every line break (a mark
/// that crosses a line break is written on each line). Found here from the
/// block's marks, not from the writer.
fn runs_of(block: &Block) -> Vec<std::ops::Range<usize>> {
    let covered: Vec<bool> = block
        .text()
        .char_indices()
        .map(|(at, ch)| {
            ch != '\n'
                && block
                    .marks()
                    .iter()
                    .any(|mark| mark.range.start <= at && at < mark.range.end)
        })
        .collect();
    let mut runs = Vec::new();
    let mut start = None;
    for (at, covered) in covered.iter().enumerate() {
        match (covered, start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                runs.push(from..at);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        runs.push(from..covered.len());
    }
    runs
}

/// The most flags the marks over one run carry together.
fn most_flags_in_a_run(block: &Block) -> usize {
    let text = block.text();
    let starts: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
    runs_of(block)
        .iter()
        .map(|run| {
            let from = starts[run.start];
            let to = starts.get(run.end).copied().unwrap_or(text.len());
            block
                .marks()
                .iter()
                .filter(|mark| mark.range.start < to && from < mark.range.end)
                .map(|mark| usize::try_from(flags_bits(mark.flags).count_ones()).unwrap_or(0))
                .sum()
        })
        .max()
        .unwrap_or(0)
}

/// The most flags a run of marks has where the oracle judges a loss at all: it
/// tries the orders of the run's own delimiters, and for more flags there are
/// more orders than it can try.
const MOST_FLAGS_IN_A_RUN_ASKED: usize = 12;

/// The most flags, in a chain of touching marks, for which the writer is asked
/// for the best way with no excuse. A complete search took at most 825 ways
/// asked about for a chain of 3 flags and 1651 for 4 (marks of one to sixteen
/// characters, measured over millions of runs by
/// `the_most_tries_a_complete_search_needs_by_flags` in the writer's module),
/// and the writer allows `600_000 / (length + 16)` ways for a block: a block
/// has twice 825 only up to the length below, and one with 4 flags has twice
/// 1651 only up to 165 bytes, which is less than a paragraph.
const MOST_FLAGS_ASKED: usize = 3;

/// The longest block, in bytes, in which a run of at most `MOST_FLAGS_ASKED`
/// flags is asked for the best way: the longest for which the ways the writer
/// allows, 1650, are twice the most a complete search took (825). A test in the
/// writer's module, `the_search_for_a_run_the_test_asks_the_best_of_never_stops_on_its_limit`,
/// holds the writer to both numbers.
const LONGEST_BLOCK_ASKED: usize = 347;

/// The two numbers are the ones the writer's own test holds it to.
#[test]
fn the_demand_is_the_one_the_writer_is_held_to() {
    let writer = include_str!("../src/markdown/write.rs");
    for line in [
        format!("const ASKED_FLAGS: usize = {MOST_FLAGS_ASKED};"),
        format!("const ASKED_BYTES: usize = {LONGEST_BLOCK_ASKED};"),
    ] {
        assert!(writer.contains(&line), "{line}");
    }
}

/// The flags of the run of touching marks that holds a run of characters,
/// counted over the whole chain of marks that touch, a line break between
/// them or not: the writer settles a chain whole.
fn flags_in_the_chain(block: &Block, run: &std::ops::Range<usize>) -> usize {
    let text = block.text();
    let starts: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
    let from = starts[run.start];
    let to = starts.get(run.end).copied().unwrap_or(text.len());
    let marks = block.marks();
    let Some(first) = marks
        .iter()
        .position(|mark| mark.range.start < to && from < mark.range.end)
    else {
        return 0;
    };
    let (mut low, mut high) = (first, first);
    while low > 0 && marks[low - 1].range.end == marks[low].range.start {
        low -= 1;
    }
    while high + 1 < marks.len() && marks[high].range.end == marks[high + 1].range.start {
        high += 1;
    }
    marks[low..=high]
        .iter()
        .map(|mark| usize::try_from(flags_bits(mark.flags).count_ones()).unwrap_or(0))
        .sum()
}

/// Whether the writer is held to the best way for a run, with no excuse of any
/// kind: it has at most `MOST_FLAGS_ASKED` flags and the block is at most
/// `LONGEST_BLOCK_ASKED` bytes, so that the writer's search for it never stops
/// on its limit. For any other run of at most `MOST_FLAGS_IN_A_RUN_ASKED`
/// flags the best is asked for too, but a loss is excused when the same writer,
/// left to search to the end, does not make it.
fn best_is_asked_for(block: &Block, run: &std::ops::Range<usize>) -> bool {
    block.text().len() <= LONGEST_BLOCK_ASKED && flags_in_the_chain(block, run) <= MOST_FLAGS_ASKED
}

/// Whether the loss in `have` was the writer stopping on its limit and nothing
/// else: the block written alone by the writer as it is reads back with the
/// marks of `have`, and written alone by the same writer left to search to the
/// end it reads back as `want` by the judgement of the oracle.
fn the_end_of_the_search_keeps_it(want: &Shape, have: &Shape, block: &Block) -> bool {
    let kind = match block.kind() {
        BlockKind::ListItem { ordered, index, .. } => BlockKind::ListItem {
            ordered,
            index,
            depth: 0,
        },
        other => other,
    };
    let own = SceneDoc {
        frontmatter: None,
        blocks: vec![Block::created(
            BlockId(0),
            kind,
            block.text().to_owned(),
            block.marks().to_vec(),
        )],
    };
    let reads = |text: Result<String, _>| -> Option<Shape> {
        let back = SceneDoc::parse(&text.ok()?).ok()?;
        let [only] = back.blocks.as_slice() else {
            return None;
        };
        Some(shape(only))
    };
    let Some(limited) = reads(own.to_markdown()) else {
        return false;
    };
    if limited.marks != have.marks {
        return false;
    }
    let Some(to_the_end) = reads(own.to_markdown_searching_to_the_end()) else {
        return false;
    };
    let before = JUDGING_THE_END.with(|on| on.replace(true));
    let kept = compare(want, &to_the_end).is_ok();
    JUDGING_THE_END.with(|on| on.set(before));
    kept
}

/// The block as the writer writes it, with where each character of the block
/// is in the text: the first line's prefix and what follows a line break are
/// not the block's, and nor are the delimiters.
struct Written {
    line: String,
    /// For each character of the block, where it starts in `line` (after the
    /// delimiters in front of it and the backslash that escapes it) and ends.
    places: Vec<(usize, usize)>,
    /// For each character, where what stands in front of it starts: the
    /// delimiters that open a run are there.
    before: Vec<usize>,
    /// Where the text of the block ends in `line`.
    end: usize,
    /// What stands in front of the first line (`- `, `> `, `# `) and of every
    /// line after it (the indent of an item, `> `).
    prefix: String,
    continuation: String,
}

fn written_places(block: &Block) -> Result<Written, String> {
    let kind = match block.kind() {
        BlockKind::ListItem { ordered, index, .. } => BlockKind::ListItem {
            ordered,
            index,
            depth: 0,
        },
        other => other,
    };
    let own = Block::created(
        BlockId(0),
        kind,
        block.text().to_owned(),
        block.marks().to_vec(),
    );
    let line = written(&[own]).trim_end_matches('\n').to_owned();
    let prefix = match kind {
        BlockKind::Heading(level) => format!("{} ", "#".repeat(usize::from(level))),
        BlockKind::Blockquote => "> ".to_owned(),
        BlockKind::ListItem {
            ordered: true,
            index,
            ..
        } => format!("{index}. "),
        BlockKind::ListItem { .. } => "- ".to_owned(),
        _ => String::new(),
    };
    let continuation = match kind {
        BlockKind::Blockquote => "> ".to_owned(),
        BlockKind::ListItem { .. } => " ".repeat(prefix.len()),
        _ => String::new(),
    };
    if !line.starts_with(&prefix) {
        return Err(format!("the line prefix {prefix:?} is not in {line:?}"));
    }
    let chars: Vec<char> = line.chars().collect();
    let offsets: Vec<usize> = line.char_indices().map(|(at, _)| at).collect();
    let at_char = |index: usize| offsets.get(index).copied().unwrap_or(line.len());
    let mut index = prefix.chars().count();
    let mut places = Vec::new();
    let mut before = Vec::new();
    let mut text = block.text().chars().peekable();
    let mut previous = ' ';
    while let Some(ch) = text.next() {
        let after = text.peek().copied();
        before.push(at_char(index));
        // Delimiters in front of the character, and a backslash the writer
        // puts in front of a delimiter that a backslash of the text would
        // escape.
        loop {
            match chars.get(index) {
                Some('*' | '~') => index += 1,
                Some('\\')
                    if previous == '\\'
                        && matches!(chars.get(index + 1), Some('*' | '~'))
                        && chars.get(index + 1) != Some(&ch) =>
                {
                    index += 1;
                }
                _ => break,
            }
        }
        let start = at_char(index);
        let escaped = chars.get(index) == Some(&'\\')
            && chars.get(index + 1) == Some(&ch)
            && !is_blank(ch)
            && (ch != '\\' || after.is_none_or(|next| next == '\n' || next.is_ascii_punctuation()));
        if escaped {
            index += 1;
        }
        if chars.get(index) == Some(&ch) {
            index += 1;
            let end = at_char(index);
            places.push((start, end));
            previous = ch;
            if ch == '\n' {
                let rest = &line[end..];
                if !continuation.is_empty() && rest.starts_with(&continuation) {
                    index += continuation.chars().count();
                }
            }
        } else if is_blank(ch) || ch == '\n' {
            // Blanks at the edges of a line are not written.
            places.push((start, start));
            previous = ch;
        } else {
            return Err(format!("{ch:?} of {:?} is not in {line:?}", block.text()));
        }
    }
    // Delimiters that close the last run stand after the last character.
    let end = line.len();
    Ok(Written {
        line,
        places,
        before,
        end,
        prefix,
        continuation,
    })
}

/// What a reader makes of a line, as the flags of each character that is not
/// whitespace, when it is read as the block it is written as; `None` when it
/// is not read as one block of the same kind and text.
fn flags_read(block: &Block, line: &str) -> Option<Vec<u8>> {
    match flags_read_as(block, line, std::mem::discriminant(&block.kind())) {
        Read::Flags(flags) => Some(flags),
        _ => None,
    }
}

/// What the reader makes of a line that was written for a block.
enum Read {
    /// Not one block of the kind asked for.
    NotOne,
    /// One block of that kind, with other characters than the block's.
    Other,
    /// One block of that kind with the block's characters, and the flags it
    /// gives each of the non-blank ones.
    Flags(Vec<u8>),
}

/// What the reader makes of `line` read as one block of the kind `kind`.
fn flags_read_as(block: &Block, line: &str, kind: std::mem::Discriminant<BlockKind>) -> Read {
    let Ok(doc) = SceneDoc::parse(&format!("\n{line}\n")) else {
        return Read::NotOne;
    };
    let [read] = doc.blocks.as_slice() else {
        return Read::NotOne;
    };
    if std::mem::discriminant(&read.kind()) != kind {
        return Read::NotOne;
    }
    let got = shape(read);
    let chars = block.text().chars().filter(|c| !c.is_whitespace());
    if got.marks.len() != chars.clone().count() || got.marks.iter().map(|m| m.0).ne(chars) {
        return Read::Other;
    }
    Read::Flags(got.marks.iter().map(|m| m.1).collect())
}

/// What a run is asked: the block, where it stands in what the writer wrote,
/// the run, and what is wanted of a reader.
struct Asked<'a> {
    block: &'a Block,
    written: &'a Written,
    run: std::ops::Range<usize>,
    /// The flags of the solid characters after the reload of the writer's file:
    /// every other run must read as this.
    reload: &'a [u8],
    /// For each solid character, what the reader must give; none where
    /// nothing is asked of it (difference 6).
    check: &'a [Option<u8>],
}

/// The lines of a written block without what stands in front of them: the
/// prefix of the first line, and the indent or quote mark of the others.
fn without_prefixes(line: &str, prefix: &str, continuation: &str) -> String {
    line.split('\n')
        .enumerate()
        .map(|(at, text)| {
            let strip = if at == 0 { prefix } else { continuation };
            text.strip_prefix(strip).unwrap_or(text)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// What the orders of the delimiters of a run do.
#[derive(PartialEq, Eq, Clone, Copy, Debug)]
enum Carry {
    /// No order carries the flags.
    No,
    /// Some order carries them with every other run as written, and none with
    /// the runs after this one written plain: they read back only with the
    /// delimiters of a later run (the clause of difference 11).
    OnlyWithLater,
    /// Some order carries them in both settings.
    Yes,
}

/// Whether some order of the delimiters of this run alone, each written once
/// where its mark starts and once where it ends, put in the line the writer
/// wrote in place of what the writer wrote for this run, reads back with the
/// flags `emit` has on the run and with no earlier run read as anything else
/// than the reload of the writer's file, in two settings: (i) with every other
/// run left as written, and (ii) with every run after this one written plain,
/// its delimiters taken out of the line by the places the oracle keeps and its
/// text and escapes kept. An order that carries in (i) and not in (ii) is not
/// a carry: the run's own delimiters do not do it. `Carry::OnlyWithLater` says
/// that some order carried in (i) and none in both.
fn run_carries(asked: &Asked, emit: &[u8]) -> Result<Carry, String> {
    let Asked {
        block,
        written,
        run,
        reload,
        check,
    } = asked;
    let flags = flags_of_chars(block, emit);
    let chars: Vec<char> = block.text().chars().collect();
    let solid_before = chars[..run.start]
        .iter()
        .filter(|c| !c.is_whitespace())
        .count();
    let solid_in = chars[run.clone()]
        .iter()
        .filter(|c| !c.is_whitespace())
        .count();
    // Pieces of characters with the same flags.
    let mut pieces: Vec<(usize, usize, u8)> = Vec::new();
    for at in run.clone() {
        match pieces.last_mut() {
            Some(last) if last.2 == flags[at] => last.1 = at + 1,
            _ => pieces.push((at, at + 1, flags[at])),
        }
    }
    let many: Vec<usize> = pieces
        .iter()
        .enumerate()
        .filter(|(_, piece)| piece.2.count_ones() > 1)
        .map(|(at, _)| at)
        .collect();
    let choices: Vec<Vec<Vec<&'static str>>> = many
        .iter()
        .map(|&at| {
            let names: Vec<&'static str> = BITS
                .iter()
                .filter(|(bit, _)| pieces[at].2 & bit != 0)
                .map(|(_, name)| *name)
                .collect();
            permutations(&names)
        })
        .collect();
    let total: usize = choices.iter().map(Vec::len).product();
    if total > MOST_ORDERS_TRIED {
        return Err(format!(
            "{total} orders of delimiters are more than the test tries; the generator must not make this"
        ));
    }
    let first = run.start;
    let last = run.end - 1;
    let from = written.before[first];
    let to = written.places.get(last + 1).map_or(written.end, |p| p.0);
    // The line after the run with the runs after it written plain: each
    // character as the writer wrote it (with its escape), and what stands
    // between two characters that is not a delimiter, a line's prefix.
    let mut plain_tail = String::new();
    for at in run.end..written.places.len() {
        plain_tail.push_str(&written.line[written.places[at - 1].1..written.before[at]]);
        let (start, end) = written.places[at];
        plain_tail.push_str(&written.line[start..end]);
    }
    let mut only_with_later = false;
    for mut combo in 0..total {
        let mut order_of: Vec<Option<&Vec<&'static str>>> = vec![None; pieces.len()];
        for (slot, options) in many.iter().zip(&choices) {
            order_of[*slot] = Some(&options[combo % options.len()]);
            combo /= options.len();
        }
        let mut made = String::new();
        let mut open: Vec<&'static str> = Vec::new();
        for (index, (a, b, flag)) in pieces.iter().enumerate() {
            let wanted: Vec<&'static str> = match order_of[index] {
                Some(order) => order.clone(),
                None => BITS
                    .iter()
                    .filter(|(bit, _)| flag & bit != 0)
                    .map(|(_, name)| *name)
                    .collect(),
            };
            let kept = open.iter().zip(&wanted).take_while(|(x, y)| x == y).count();
            for name in open.drain(kept..).rev() {
                made.push_str(name);
            }
            for name in &wanted[kept..] {
                made.push_str(name);
                open.push(name);
            }
            // The text of the characters, with the backslashes the writer put
            // in front of them.
            for place in &written.places[*a..*b] {
                made.push_str(&written.line[place.0..place.1]);
            }
        }
        for name in open.drain(..).rev() {
            made.push_str(name);
        }
        let line = format!("{}{made}{}", &written.line[..from], &written.line[to..]);
        let plain = format!("{}{made}{plain_tail}", &written.line[..from]);
        let inside = solid_before..solid_before + solid_in;
        let judged = |got: &[u8], later_read: bool| -> bool {
            got.iter().enumerate().all(|(at, flags)| {
                if inside.contains(&at) {
                    match check[at] {
                        Some(target) => *flags == target,
                        // Where nothing is asked of the reader, no flag may
                        // appear that was not written.
                        None => *flags & !emit[at] == 0,
                    }
                } else if at < inside.start || later_read {
                    *flags == reload[at]
                } else {
                    // A run after this one is written plain.
                    true
                }
            })
        };
        if flags_read(block, &line).is_some_and(|got| judged(&got, true)) {
            // The second setting is read as the run's own lines, without the
            // prefix of an item or a quote, as a paragraph: whether the
            // synthetic line is still an item or a quote is not what is asked.
            // A line that cannot be read as one block of that kind says
            // nothing, and counts as carrying.
            let (kept_line, kind) = match block.kind() {
                BlockKind::ListItem { .. } | BlockKind::Blockquote => (
                    without_prefixes(&plain, &written.prefix, &written.continuation),
                    std::mem::discriminant(&BlockKind::Paragraph),
                ),
                other => (plain.clone(), std::mem::discriminant(&other)),
            };
            let in_plain = match flags_read_as(block, &kept_line, kind) {
                Read::Flags(got) => judged(&got, false),
                // Read with other characters than the block's: its delimiters
                // are not read as delimiters, and nothing is carried.
                Read::Other => false,
                Read::NotOne => true,
            };
            if in_plain {
                return Ok(Carry::Yes);
            }
            only_with_later = true;
        }
    }
    Ok(if only_with_later {
        Carry::OnlyWithLater
    } else {
        Carry::No
    })
}

/// Whether a reload lost marks where no order of the delimiters of their own
/// run could have kept them: the writer lost them, and not one more than it
/// had to (difference 11). `Err` when the blocks cannot be tried.
fn inside_a_word_nothing_closes(
    want: &Shape,
    have: &Shape,
    lost: &[(usize, u8)],
) -> Result<bool, String> {
    let Some(block) = want.origin.0.as_ref() else {
        return Err("marks are lost in a block that does not come from the scene".to_owned());
    };
    // A run of marks with more flags than the oracle can try the orders of
    // is not judged: the loss is excused, and the document is counted.
    if most_flags_in_a_run(block) > MOST_FLAGS_IN_A_RUN_ASKED {
        ABOVE.with(|above| above.set(true));
        return Ok(true);
    }
    // What is carried in every solid character: wanted flags, and the flags
    // the reload has.
    let wanted: Vec<u8> = want.marks.iter().map(|m| m.1).collect();
    let got: Vec<u8> = have.marks.iter().map(|m| m.1).collect();
    // Where the closed list lets a mark go (punctuation at the edge of a run)
    // nothing is asked of the reader.
    let free = |at: usize| want.marks[at].2 != 0;
    let check_all: Vec<Option<u8>> = (0..wanted.len())
        .map(|at| if free(at) { None } else { Some(wanted[at]) })
        .collect();
    let written = written_places(block)?;
    let runs = runs_of(block);
    // Which run each solid character is in.
    let chars: Vec<char> = block.text().chars().collect();
    let mut run_of_solid: Vec<Option<usize>> = Vec::new();
    for (at, ch) in chars.iter().enumerate() {
        if !ch.is_whitespace() {
            run_of_solid.push(runs.iter().position(|run| run.contains(&at)));
        }
    }
    // Where each non-blank character stands among all characters.
    let solid_chars: Vec<usize> = chars
        .iter()
        .enumerate()
        .filter(|(_, ch)| !ch.is_whitespace())
        .map(|(at, _)| at)
        .collect();
    let mut lost_runs: Vec<usize> = Vec::new();
    for &(at, _) in lost {
        let Some(run) = run_of_solid.get(at).copied().flatten() else {
            return Err(format!("a mark is lost on a character no run holds: {at}"));
        };
        if !lost_runs.contains(&run) {
            lost_runs.push(run);
        }
    }
    // The best is demanded of every run that lost a mark. Where the writer is
    // held to search to the end, a loss that an order carries is a fault;
    // elsewhere it is one only if the same writer, left to search to the end,
    // does not make it.
    let asked = lost_runs.clone();
    // Whether some order carried a mark only with the delimiters of a later run.
    let mut later_runs_needed = false;
    let carried = |run: usize| -> Result<bool, String> {
        if best_is_asked_for(block, &runs[run]) || JUDGING_THE_END.with(Cell::get) {
            return Ok(false);
        }
        if the_end_of_the_search_keeps_it(want, have, block) {
            STOPPED.with(|stopped| stopped.set(true));
            return Ok(true);
        }
        Ok(false)
    };
    for &run in &asked {
        let ask = Asked {
            block,
            written: &written,
            run: runs[run].clone(),
            reload: &got,
            check: &check_all,
        };
        match run_carries(&ask, &wanted)? {
            Carry::Yes => return carried(run),
            Carry::OnlyWithLater => later_runs_needed = true,
            Carry::No => {}
        }
    }
    // Not more than had to be lost: each flag that was lost, put back alone on
    // the run it was lost on, cannot be carried either.
    let mut tried = std::collections::HashSet::new();
    for &(at, missing) in lost {
        for bit in [1u8, 2, 4] {
            if missing & bit == 0 {
                continue;
            }
            let mark = block
                .marks()
                .iter()
                .find(|mark| {
                    let solid_before = block.text()[..mark.range.start]
                        .chars()
                        .filter(|c| !c.is_whitespace())
                        .count();
                    let solid_in = block.text()[mark.range.clone()]
                        .chars()
                        .filter(|c| !c.is_whitespace())
                        .count();
                    (solid_before..solid_before + solid_in).contains(&at)
                })
                .cloned();
            let Some(mark) = mark else { continue };
            // A run that was looked at for this flag is not looked at again.
            if !tried.insert((mark.range.start, bit)) {
                continue;
            }
            let Some(run) = run_of_solid.get(at).copied().flatten() else {
                continue;
            };
            if !asked.contains(&run) {
                continue;
            }
            let solid_before = block.text()[..mark.range.start]
                .chars()
                .filter(|c| !c.is_whitespace())
                .count();
            let solid_in = block.text()[mark.range.clone()]
                .chars()
                .filter(|c| !c.is_whitespace())
                .count();
            let mut emit = got.clone();
            // The characters of the run that the flag is put back on: those
            // that lost it. (A mark that crosses a line break reaches into
            // the next run; that part is not this run's to carry.)
            let (run_from, run_to) = (
                chars[..runs[run].start]
                    .iter()
                    .filter(|c| !c.is_whitespace())
                    .count(),
                chars[..runs[run].end]
                    .iter()
                    .filter(|c| !c.is_whitespace())
                    .count(),
            );
            let put_from = solid_before.max(run_from);
            let put_to = (solid_before + solid_in).min(run_to);
            // How many characters the flag is put back on, a blank between
            // two of them counted as the writer counts it.
            let restored_at: Vec<usize> = (put_from..put_to)
                .filter(|&solid| emit[solid] & bit == 0)
                .collect();
            let restored = restored_at.len()
                + restored_at
                    .windows(2)
                    .filter(|pair| pair[1] == pair[0] + 1)
                    .map(|pair| solid_chars[pair[1]] - solid_chars[pair[0]] - 1)
                    .sum::<usize>();
            for slot in &mut emit[put_from..put_to] {
                *slot |= bit;
            }
            let check: Vec<Option<u8>> = (0..emit.len())
                .map(|at| if free(at) { None } else { Some(emit[at]) })
                .collect();
            let ask = Asked {
                block,
                written: &written,
                run: runs[run].clone(),
                reload: &got,
                check: &check,
            };
            match run_carries(&ask, &emit)? {
                Carry::Yes => return carried(run),
                Carry::OnlyWithLater => later_runs_needed = true,
                Carry::No => {}
            }
            // Where two marks cannot both stay, the one that goes is the one
            // on fewer characters: the flag put back, and a flag kept on a
            // shorter mark of the same run taken away instead, cannot be
            // carried either.
            for other in block.marks() {
                let before = block.text()[..other.range.start]
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .count();
                let inside = block.text()[other.range.clone()]
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .count();
                // The writer counts every character of the mark, blanks too.
                let on_characters = block.text()[other.range.clone()].chars().count();
                if inside == 0
                    || on_characters >= restored
                    || before == solid_before
                    || before < run_from
                    || before + inside > run_to
                {
                    continue;
                }
                for other_bit in [1u8, 2, 4] {
                    if emit[before..before + inside]
                        .iter()
                        .any(|flags| flags & other_bit == 0)
                    {
                        continue;
                    }
                    let mut swapped = emit.clone();
                    for slot in &mut swapped[before..before + inside] {
                        *slot &= !other_bit;
                    }
                    let check: Vec<Option<u8>> = (0..swapped.len())
                        .map(|at| if free(at) { None } else { Some(swapped[at]) })
                        .collect();
                    let ask = Asked {
                        block,
                        written: &written,
                        run: runs[run].clone(),
                        reload: &got,
                        check: &check,
                    };
                    match run_carries(&ask, &swapped)? {
                        Carry::Yes => return carried(run),
                        Carry::OnlyWithLater => later_runs_needed = true,
                        Carry::No => {}
                    }
                }
            }
        }
    }
    // The loss is excused because the run's own delimiters cannot carry it. It
    // is the new clause of difference 11 when delimiters of several runs
    // together could.
    if later_runs_needed {
        ACROSS.with(|across| across.set(true));
    } else {
        match some_order_carries(block, &wanted, &check_all) {
            Ok(Some(true)) => ACROSS.with(|across| across.set(true)),
            Ok(None) => NOT_COUNTED.with(|not| not.set(true)),
            _ => {}
        }
    }
    Ok(true)
}

/// In the file, every unescaped marker of a block that was edited stands as
/// its own characters in one piece: nothing the writer puts for a mark sits
/// between its brackets. Only a backslash before a punctuation character
/// (what the writer puts on note characters) may be there.
fn markers_stand_in_one_piece(blocks: &[Block], read: &[Block], file: &str) -> Result<(), String> {
    let mut plain = String::with_capacity(file.len());
    let mut chars = file.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\'
            && let Some(next) = chars.next_if(char::is_ascii_punctuation)
        {
            plain.push(next);
            continue;
        }
        plain.push(c);
    }
    for block in blocks {
        if is_as_read(read, block) {
            continue;
        }
        for marker in block.markers().iter().filter(|marker| !marker.escaped) {
            let text = &block.text()[marker.found.range.clone()];
            let wanted = blocks
                .iter()
                .filter(|other| !is_as_read(read, other))
                .flat_map(|other| {
                    other
                        .markers()
                        .into_iter()
                        .filter(|marker| !marker.escaped)
                        .map(|marker| other.text()[marker.found.range].to_owned())
                        .collect::<Vec<_>>()
                })
                .filter(|other| other == text)
                .count();
            if plain.matches(text).count() < wanted {
                return Err(format!(
                    "the marker {text:?} of block {:?} (marks {:?}) does not stand in the file as its own characters in one piece",
                    block.text(),
                    block.marks()
                ));
            }
        }
    }
    Ok(())
}

/// Every non-blank character of the blocks, in order, is in the file in order.
fn all_words_in_file(blocks: &[Block], file: &str) -> Result<(), String> {
    let mut chars = file.chars().filter(|&c| !is_blank(c) && c != '\n');
    for block in blocks {
        for ch in block.text().chars().filter(|&c| !is_blank(c) && c != '\n') {
            if !chars.any(|c| c == ch) {
                return Err(format!("{ch:?} of the text is not in the file in order"));
            }
        }
    }
    Ok(())
}

fn check_normal_form(blocks: &[Block]) -> Result<(), String> {
    let mut previous: Option<&Block> = None;
    let mut depth: Option<u8> = None;
    for block in blocks {
        let text = block.text();
        let raw = block.kind() == BlockKind::RawPassthrough;
        if !raw {
            if text.starts_with('\n') || text.contains("\n\n") || text.ends_with("\n\n") {
                return Err(format!("breaks in {text:?}"));
            }
            if matches!(block.kind(), BlockKind::Heading(_)) && text.contains('\n') {
                return Err(format!("a break in the heading {text:?}"));
            }
        }
        if let Some(previous) = previous
            && block.kind() == BlockKind::Paragraph
            && previous.kind() == BlockKind::Paragraph
            && text.is_empty()
            && previous.text().is_empty()
        {
            return Err("two empty paragraphs next to each other".to_owned());
        }
        if let BlockKind::ListItem { depth: own, .. } = block.kind() {
            if own > depth.map_or(0, |above| above + 1) {
                return Err(format!("list item {text:?} is too deep"));
            }
            depth = Some(own);
        } else {
            depth = None;
        }
        for mark in block.marks() {
            if !(text.is_char_boundary(mark.range.start) && text.is_char_boundary(mark.range.end))
                || mark.range.end > text.len()
                || mark.range.is_empty()
            {
                return Err(format!("a mark {:?} in {text:?}", mark.range));
            }
        }
        if block
            .marks()
            .windows(2)
            .any(|pair| pair[0].range.end > pair[1].range.start)
        {
            return Err(format!("marks overlap in {text:?}"));
        }
        previous = Some(block);
    }
    Ok(())
}

/// A document read from source text and saved with no edit is the source. The
/// lines that hold something are the same, byte for byte, and in the same
/// order; and inside every block of source text (a fence, an HTML block, a
/// list the reader keeps whole) every byte, the blank lines included, is the
/// source's, in the file at the place its block has. Whole-file equality is
/// not asked: the writer sets one blank line between blocks and writes the
/// frontmatter its own way, and a source file may have more blank lines
/// there.
fn an_unedited_save_is_the_source(source: &str, doc: &SceneDoc) -> Result<(), String> {
    let saved = doc.to_markdown().map_err(|error| error.to_string())?;
    let body = |text: &str| -> Vec<String> {
        let text = text.replace("\r\n", "\n");
        let text = match text.strip_prefix("---\n") {
            Some(rest) if rest.contains("\n---\n") => rest
                .split_once("\n---\n")
                .map_or("", |(_, body)| body)
                .to_owned(),
            _ => text,
        };
        text.lines()
            .filter(|line| !line.trim().is_empty())
            .map(str::to_owned)
            .collect()
    };
    // Every block of source text is in the saved file as it is in the source,
    // blank lines inside it included, one after the other.
    let (mut in_source, mut in_saved) = (0, 0);
    for block in &doc.blocks {
        if block.kind() != BlockKind::RawPassthrough {
            continue;
        }
        let text = block.text();
        let at = |haystack: &str, from: usize| haystack[from..].find(text).map(|at| from + at);
        match (
            at(&source.replace("\r\n", "\n"), in_source),
            at(&saved, in_saved),
        ) {
            (Some(a), Some(b)) => {
                in_source = a + text.len();
                in_saved = b + text.len();
            }
            (None, _) => {
                return Err(format!(
                    "source text {text:?} is not in the source\nsource {source:?}"
                ));
            }
            (_, None) => {
                return Err(format!(
                    "source text {text:?} is not in the saved file as it is\nsource {source:?}\nsaved {saved:?}"
                ));
            }
        }
    }
    if body(source) == body(&saved) {
        return Ok(());
    }
    Err(format!(
        "a save with no edit changed lines of the file\nsource {source:?}\nsaved {saved:?}"
    ))
}

/// A document read from source text, one block edited, and saved: every other
/// block is written as the source has it, byte for byte. The edit puts a word
/// at the end of the text of one block that holds a single line; the only line
/// of the file that may change is the one of that block (a block read from a
/// setext heading or with trailing blanks is written in its own form).
fn one_edit_leaves_the_other_blocks_alone(doc: &SceneDoc, mut rng: Rng) -> Result<(), String> {
    const WORD: &str = "Qzq";
    let candidates: Vec<usize> = doc
        .blocks
        .iter()
        .enumerate()
        .filter(|(_, block)| {
            !matches!(
                block.kind(),
                BlockKind::RawPassthrough | BlockKind::SceneDivider
            ) && !block.text().is_empty()
                && !block.text().contains('\n')
        })
        .map(|(index, _)| index)
        .collect();
    if candidates.is_empty() {
        return Ok(());
    }
    let before = doc.to_markdown().map_err(|error| error.to_string())?;
    let at = candidates[rng.below(candidates.len())];
    let mut edited = doc.clone();
    let text = format!("{}{WORD}", edited.blocks[at].text());
    let marks = edited.blocks[at].marks().to_vec();
    edited.blocks[at].set_text(&text, marks);
    let after = edited.to_markdown().map_err(|error| error.to_string())?;
    let (old, new): (Vec<&str>, Vec<&str>) =
        (before.split('\n').collect(), after.split('\n').collect());
    let same_at_start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let same_at_end = old[same_at_start..]
        .iter()
        .rev()
        .zip(new[same_at_start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let changed_old = &old[same_at_start..old.len() - same_at_end];
    let changed_new = &new[same_at_start..new.len() - same_at_end];
    let own = matches!(doc.blocks[at].kind(), BlockKind::ListItem { .. });
    let fine = changed_new.iter().any(|line| line.contains(WORD))
        && if own {
            changed_old.len() == 1
        } else {
            !changed_old.iter().any(|line| line.trim().is_empty())
        };
    if fine {
        return Ok(());
    }
    Err(format!(
        "editing block {at} ({:?}) changed other lines of the file\nbefore {changed_old:?}\nafter {changed_new:?}\nfile {before:?}",
        doc.blocks[at].text()
    ))
}

fn run(rng: &mut Rng) -> Result<(), String> {
    run_with(rng, true, false, false, false)
}

/// The wide generator with the keys of the typed one and the keys that type,
/// paste and take back markers, on files that hold markers.
fn run_markers(rng: &mut Rng) -> Result<(), String> {
    run_with(rng, true, true, true, false)
}

/// The wide generator with the keys that type for conversions and paste.
fn run_typed(rng: &mut Rng) -> Result<(), String> {
    run_with(rng, true, true, false, false)
}

/// The typed generator on files that also hold indented headings, quotes and
/// scene breaks.
fn run_indented(rng: &mut Rng) -> Result<(), String> {
    run_with(rng, true, true, false, true)
}

/// A document of the generator as it was when the fixed ones failed.
fn run_old(rng: &mut Rng) -> Result<(), String> {
    run_with(rng, false, false, false, false)
}

thread_local! {
    /// Whether the sequences draw the steps of a pin's menu and the paste
    /// toast.
    static MENU: Cell<bool> = const { Cell::new(false) };
}

/// How many of the menu's and the toast's steps made a change.
static MENU_CHANGES: AtomicUsize = AtomicUsize::new(0);

/// The marker sequences with the steps of a pin's menu and of the paste
/// toast as well.
fn run_menu(rng: &mut Rng) -> Result<(), String> {
    MENU.with(|menu| menu.set(true));
    let outcome = run_with(rng, true, true, true, false);
    MENU.with(|menu| menu.set(false));
    outcome
}

fn run_with(
    rng: &mut Rng,
    wide: bool,
    typed: bool,
    markers: bool,
    indented: bool,
) -> Result<(), String> {
    USED.with(|used| used.set([false; 6]));
    ACROSS.with(|across| across.set(false));
    ABOVE.with(|above| above.set(false));
    NOT_COUNTED.with(|not| not.set(false));
    STOPPED.with(|stopped| stopped.set(false));
    let outcome = generated_document(rng, wide, typed, markers, indented);
    if outcome.is_ok() {
        USED.with(|used| {
            for (count, used) in NEEDED.iter().zip(used.get()) {
                count.fetch_add(usize::from(used), Ordering::Relaxed);
            }
        });
        NEEDED_ACROSS.fetch_add(usize::from(ACROSS.with(Cell::get)), Ordering::Relaxed);
        ABOVE_THE_FLAGS.fetch_add(usize::from(ABOVE.with(Cell::get)), Ordering::Relaxed);
        NOT_COUNTED_DOCS.fetch_add(usize::from(NOT_COUNTED.with(Cell::get)), Ordering::Relaxed);
        let stopped = STOPPED.with(Cell::get);
        STOPPED_SEARCHING.fetch_add(usize::from(stopped), Ordering::Relaxed);
        STOPPED_HERE.with(|here| here.set(here.get() + usize::from(stopped)));
    }
    outcome
}

fn generated_document(
    rng: &mut Rng,
    wide: bool,
    typed: bool,
    markers: bool,
    indented: bool,
) -> Result<(), String> {
    let source = document(rng, wide, markers, indented);
    // A generated file that is not a scene file (a first line of dashes with no
    // end) is not a case.
    let Ok(doc) = SceneDoc::parse(&source) else {
        return Ok(());
    };
    an_unedited_save_is_the_source(&source, &doc)?;
    one_edit_leaves_the_other_blocks_alone(&doc, Rng(rng.0 ^ 0x5DEE_CE66_D1CE_4E5B))?;
    let start = doc.blocks.clone();
    let mut writer = Writer {
        wide,
        typed,
        markers,
        menu: MENU.with(Cell::get),
        dash: None,
        pending: None,
        blocks: doc.blocks.clone(),
        selection: Selection::caret(Point { index: 0, byte: 0 }),
        done: Vec::new(),
        undone: Vec::new(),
        log: String::new(),
        trail: Vec::new(),
    };
    for step in 0..STEPS {
        writer
            .step(rng)
            .map_err(|why| format!("after step {step}: {why}"))?;
        check_normal_form(&writer.blocks).map_err(|why| format!("after step {step}: {why}"))?;
        let head = writer.selection.head;
        if let Some(block) = writer.blocks.get(head.index)
            && !boundaries(block.text()).contains(&head.byte)
        {
            return Err(format!(
                "after step {step}: caret {head:?} is inside a cluster; {}",
                writer.log
            ));
        }
    }
    let edited = SceneDoc {
        frontmatter: doc.frontmatter.clone(),
        blocks: writer.blocks.clone(),
    };
    let file = edited.to_markdown().map_err(|error| error.to_string())?;
    let reloaded = SceneDoc::parse(&file).map_err(|error| format!("reload: {error}"))?;
    let second = reloaded.to_markdown().map_err(|error| error.to_string())?;
    if second != file {
        let blocks: Vec<String> = edited
            .blocks
            .iter()
            .map(|b| format!("{:?} {:?} rev {}", b.kind(), b.text(), b.rev()))
            .collect();
        let again: Vec<String> = reloaded
            .blocks
            .iter()
            .map(|b| format!("{:?} {:?}", b.kind(), b.text()))
            .collect();
        return Err(format!(
            "the second save differs:\n{file:?}\n{second:?}\nblocks {blocks:#?}\nreloaded {again:#?}"
        ));
    }
    all_words_in_file(&edited.blocks, &file).map_err(|why| {
        let blocks: Vec<String> = edited
            .blocks
            .iter()
            .map(|b| format!("{:?} {:?} rev {}", b.kind(), b.text(), b.rev()))
            .collect();
        format!("{why}\nfile {file:?}\nblocks {blocks:#?}")
    })?;
    if markers {
        markers_stand_in_one_piece(&edited.blocks, &start, &file)
            .map_err(|why| format!("{why}\nfile {file:?}\nkeys {:#?}", writer.trail))?;
    }
    reads_back(&edited.blocks, &start, &reloaded.blocks).map_err(|why| {
        let blocks: Vec<String> = edited
            .blocks
            .iter()
            .map(|b| format!("{:?} {:?} rev {}", b.kind(), b.text(), b.rev()))
            .collect();
        let start: Vec<String> = start
            .iter()
            .map(|b| format!("{:?} {:?}", b.kind(), b.text()))
            .collect();
        format!(
            "{why}\nfile {file:?}\nblocks {blocks:#?}\nstarted from {start:#?}\nkeys {:#?}",
            writer.trail
        )
    })?;
    if reloaded.frontmatter.as_ref().map(|f| &f.meta) != doc.frontmatter.as_ref().map(|f| &f.meta) {
        return Err("the frontmatter changed".to_owned());
    }
    // Undo of every step gives back the start.
    while let Some(change) = writer.done.pop() {
        change
            .unapply(&mut writer.blocks)
            .map_err(|_| "an undo did not find its blocks".to_owned())?;
    }
    if writer.blocks != start {
        return Err("undoing every step does not give the starting blocks".to_owned());
    }
    Ok(())
}

/// Runs `documents` generated documents for each seed and returns what failed,
/// stopping a seed after `cap` failures.
fn sweep(seeds: &[u64], documents: usize, cap: usize) -> Vec<String> {
    sweep_with(seeds, documents, cap, run)
}

fn sweep_with(
    seeds: &[u64],
    documents: usize,
    cap: usize,
    run: fn(&mut Rng) -> Result<(), String>,
) -> Vec<String> {
    let mut failures = Vec::new();
    for &seed in seeds {
        let mut rng = Rng(seed);
        let mut failed = 0;
        for case in 0..documents {
            let before = Rng(rng.0);
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&mut rng)));
            let why = match outcome {
                Ok(Ok(())) => continue,
                Ok(Err(why)) => why,
                Err(_) => "panic".to_owned(),
            };
            failures.push(format!(
                "seed {seed} case {case} (state {}): {why}",
                before.0
            ));
            failed += 1;
            if failed >= cap {
                break;
            }
        }
    }
    failures
}

/// How many documents this thread has seen where the writer stopped searching.
fn stopped_here() -> usize {
    STOPPED_HERE.with(Cell::get)
}

/// The one typed document in the fixed states that takes the excuse that the
/// writer stopped searching: a block of more than the longest asked for, in
/// which the search stops on its limit before the best way.
const THE_ONE_THAT_STOPPED: u64 = 5_232_526_018_996_900_196;

fn print_needed(documents: usize) {
    let needed: Vec<usize> = NEEDED.iter().map(|n| n.load(Ordering::Relaxed)).collect();
    println!(
        "{documents} documents; needing difference 6: {}, 7: {}, 8: {}, 9: {}, 10: {}, 11: {} (of them, by the clause about delimiters of other runs: {}); lost a mark in a run above {MOST_FLAGS_IN_A_RUN_ASKED} flags: {}; stopped searching: {}; not counted for the clause about other runs: {}",
        needed[0],
        needed[1],
        needed[2],
        needed[3],
        needed[4],
        needed[5],
        NEEDED_ACROSS.load(Ordering::Relaxed),
        ABOVE_THE_FLAGS.load(Ordering::Relaxed),
        STOPPED_SEARCHING.load(Ordering::Relaxed),
        NOT_COUNTED_DOCS.load(Ordering::Relaxed)
    );
}

/// The same sequences with typing that converts, undo right after it, and
/// pastes of plain text and of Markdown kept as source text.
#[test]
fn typed_conversions_and_pastes_write_and_read_back_as_the_same_words() {
    let before = stopped_here();
    let failures = sweep_with(&SEEDS, DOCUMENTS_PER_SEED, 8, run_typed);
    print_needed(SEEDS.len() * DOCUMENTS_PER_SEED);
    assert_eq!(
        stopped_here() - before,
        0,
        "documents where the writer stopped searching"
    );
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The same sequences on files that hold markers, with keys that type, paste
/// and take back markers; page and file agree on which text is a pin, and an
/// escaped marker the key did not touch is still escaped after it.
#[test]
fn markers_typed_pasted_and_read_stay_as_the_page_has_them_after_a_save() {
    let before = stopped_here();
    let failures = sweep_with(&SEEDS, DOCUMENTS_PER_SEED, 8, run_markers);
    print_needed(SEEDS.len() * DOCUMENTS_PER_SEED);
    assert_eq!(
        stopped_here() - before,
        0,
        "documents where the writer stopped searching"
    );
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The marker sequences with a pin's menu (keep as text, delete) and the
/// paste toast's scene breaks among the keys: each changes only its own
/// block, and the scene still writes and reads back as the page has it.
#[test]
fn a_pins_menu_and_the_paste_toasts_breaks_keep_the_words_through_a_save() {
    let before = stopped_here();
    let failures = sweep_with(&SEEDS, DOCUMENTS_PER_SEED, 8, run_menu);
    let changes = MENU_CHANGES.load(Ordering::Relaxed);
    println!("steps of the menu and the toast: {changes}");
    assert!(changes > 100, "the menu's steps ran: {changes}");
    assert_eq!(
        stopped_here() - before,
        0,
        "documents where the writer stopped searching"
    );
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn random_edit_sequences_write_and_read_back_as_the_same_words() {
    let before = stopped_here();
    let failures = sweep(&SEEDS, DOCUMENTS_PER_SEED, 8);
    print_needed(SEEDS.len() * DOCUMENTS_PER_SEED);
    assert_eq!(
        stopped_here() - before,
        0,
        "documents where the writer stopped searching"
    );
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The states of generated documents that failed while the writer and the
/// model were built, each a failure that was fixed on one side or the other.
const FIXED_STATES: [u64; 100] = [
    34940496546193547,
    361489588960482405,
    373794129413043540,
    543398862399775773,
    750958758388439692,
    1012326773947256502,
    1215652545282626594,
    1380845237062757861,
    1649639960283913848,
    2200355571869022319,
    2597717240542939818,
    2679614899057574096,
    2694824147488867067,
    3055560069835414782,
    3483340235371918253,
    3560072186066016952,
    3716152920402632575,
    3851680781934112443,
    3977520935961449292,
    4214101954061836494,
    4215787203843012891,
    4442968389469570792,
    4462411762554157503,
    4652967201853345626,
    4765859107291193253,
    4779095230910996184,
    4833191225511462645,
    5096066574298149021,
    5096066574298149021,
    5258532474652855166,
    5355173590015161531,
    5704070763492768981,
    5901765035423982701,
    5996898817558419954,
    6192619964678143600,
    6522361640101477992,
    6870505146965150892,
    7183530240729323142,
    7221841236837869281,
    7335952600473272339,
    7368632097177662045,
    7385636553867137859,
    7428181674628977754,
    7430154799440467758,
    7947725122737565673,
    8414104159412928954,
    8524735065008972824,
    9088043092076956144,
    9118571547416548542,
    9279817989573699727,
    9806966061897934304,
    9831109351219435532,
    9865761972735315271,
    9962403088097621659,
    10020623248874375443,
    10129568904689242962,
    10137173528904889453,
    10451705955896930840,
    10871881497217787783,
    11134468970974159993,
    11221532337309329814,
    11321543952233988948,
    11430023816465235556,
    11683033541194471230,
    11783333031149444115,
    12047139963103371638,
    12288598813993980734,
    12314427353096658488,
    12327951351746775122,
    12512587416611493129,
    12602089699341773915,
    12717886312758353342,
    12813773761506725127,
    12844302216846317552,
    13005548659003468736,
    13151873727759640704,
    13161917268370398003,
    13177702266862318336,
    13347129083295743412,
    13461706238514767334,
    13588300059156038776,
    13790406372293853513,
    14342629317106831099,
    14690307032386883092,
    14851087682960413343,
    15013375666761812765,
    15167305359733631127,
    15172936859137787578,
    15217455104711117537,
    16086361517880933805,
    16178124800453018298,
    16431600316765874877,
    16561674595446505494,
    17094742042205210022,
    17117843789882463338,
    17380143388608521717,
    17989476994477704088,
    18328796418928175040,
    18373492581054812194,
    18403733161364090924,
];

#[test]
fn documents_that_failed_before_stay_fixed() {
    let mut stopped = Vec::new();
    let failures: Vec<String> = FIXED_STATES
        .iter()
        .filter_map(|&state| {
            let before = stopped_here();
            let outcome = run_old(&mut Rng(state));
            if stopped_here() > before {
                stopped.push(state);
            }
            outcome.err().map(|why| format!("state {state}: {why}"))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(
        stopped,
        Vec::<u64>::new(),
        "the fixed documents where the writer stopped searching"
    );
}

/// States of the wider generator (marks on one word, bracketed words, a
/// definition inside a code block) that once failed, kept like the others.
const FIXED_WIDE_STATES: [u64; 27] = [
    8_357_857_123_447_666_016,
    17_231_201_486_903_931_680,
    10_644_234_520_007_608_994,
    8_637_161_178_863_199_515,
    11_701_723_247_665_123_379,
    1_942_180_139_319_251_123,
    2_889_791_627_994_656_203,
    10_020_623_248_874_375_318,
    10_980_539_278_002_342_350,
    5_065_825_993_988_870_483,
    12_064_144_419_792_848_174,
    6_650_928_585_554_240_588,
    14_968_857_421_188_484_159,
    1_356_524_031_187_951_152,
    1_552_245_178_307_674_841,
    294_157_470_740_214_943,
    7_131_407_370_940_348_620,
    176_565_649_065_452_678,
    5_910_411_201_283_880_358,
    2_028_024_047_456_867_646,
    2_541_182_329_547_362_611,
    1_876_533_270_880_160_295,
    6_064_053_019_225_391_704,
    15_166_085_901_536_085_388,
    10_985_704_985_822_909_169,
    600_975_315_039_696_756,
    9_459_110_430_064_775_021,
];

#[test]
fn wide_documents_that_failed_before_stay_fixed() {
    let mut stopped = Vec::new();
    let failures: Vec<String> = FIXED_WIDE_STATES
        .iter()
        .filter_map(|&state| {
            let before = stopped_here();
            let outcome = run(&mut Rng(state));
            if stopped_here() > before {
                stopped.push(state);
            }
            outcome.err().map(|why| format!("state {state}: {why}"))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(
        stopped,
        Vec::<u64>::new(),
        "the fixed documents where the writer stopped searching"
    );
}

/// States of the generator with the keys that type and paste that once failed.
const FIXED_TYPED_STATES: [u64; 15] = [
    12_521_987_249_085_323_589,
    682_119_306_940_301_380,
    590_178_107_814_918_593,
    8_185_237_724_005_203_864,
    2_076_954_334_236_805_596,
    12_943_848_040_187_360_734,
    7_658_267_568_234_276_697,
    11_698_996_456_239_710_687,
    344_773_007_301_332_194,
    2_697_550_938_914_303_657,
    15_043_616_247_071_133_168,
    9_422_662_600_290_542_507,
    5_232_526_018_996_900_196,
    10_970_207_862_361_400_826,
    5_628_846_146_026_546_305,
];

#[test]
fn typed_documents_that_failed_before_stay_fixed() {
    let mut stopped = Vec::new();
    let failures: Vec<String> = FIXED_TYPED_STATES
        .iter()
        .filter_map(|&state| {
            let before = stopped_here();
            let outcome = run_typed(&mut Rng(state));
            if stopped_here() > before {
                stopped.push(state);
            }
            outcome.err().map(|why| format!("state {state}: {why}"))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(
        stopped,
        [THE_ONE_THAT_STOPPED],
        "the fixed documents where the writer stopped searching"
    );
}

/// States of the generator with markers that once failed.
const FIXED_MARKER_STATES: [u64; 19] = [
    15_144_669_403_639_999_766,
    6_854_542_231_919_924_222,
    5_691_588_306_486_901_511,
    1_657_244_584_499_561_248,
    12_614_106_364_764_022_279,
    12_756_307_267_343_906_803,
    11_493_985_435_123_153_111,
    468_927_911_547_481_694,
    5_572_023_360_000_649_373,
    5_074_650_076_402_072_819,
    1_120_984_554_731_811_403,
    7_013_925_507_742_592_105,
    744_861_467_400_670_443,
    2_421_905_258_091_431_963,
    2_154_439_951_544_839_395,
    3_800_023_703_728_766_643,
    4_061_679_594_317_897_138,
    10_680_860_266_334_988_624,
    6_867_134_647_402_808_255,
];

#[test]
fn marker_documents_that_failed_before_stay_fixed() {
    let failures: Vec<String> = FIXED_MARKER_STATES
        .iter()
        .filter_map(|&state| {
            run_markers(&mut Rng(state))
                .err()
                .map(|why| format!("state {state}: {why}"))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// States of the generator with indented headings, quotes and scene breaks
/// that once failed.
const FIXED_INDENTED_STATES: [u64; 7] = [
    10_486_824_368_996_452_495,
    12_825_612_510_375_685_350,
    13_898_132_569_911_185_926,
    5_408_050_126_418_092_570,
    9_138_946_503_668_396_978,
    13_207_477_055_587_996_566,
    8_159_409_184_902_537_403,
];

#[test]
fn indented_documents_that_failed_before_stay_fixed() {
    let failures: Vec<String> = FIXED_INDENTED_STATES
        .iter()
        .filter_map(|&state| {
            run_indented(&mut Rng(state))
                .err()
                .map(|why| format!("state {state}: {why}"))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The column where the text of a list starts is also known from source text
/// that holds a list: an indented first line after it goes on by that column,
/// not by the one of an item before it.
#[test]
fn source_text_that_holds_a_list_sets_the_column_of_the_lines_after_it() {
    assert_eq!(source_column("- a"), Some(2));
    assert_eq!(source_column("1. a"), Some(3));
    assert_eq!(source_column("10. a"), Some(4));
    assert_eq!(source_column("x\n- a\n  1. b"), Some(2));
    assert_eq!(source_column("  - a"), Some(4));
    assert_eq!(source_column("plain"), None);
    let source = |text: &str| Item::Source {
        text: text.to_owned(),
        closes: false,
    };
    // After an ordered item (text from column 3) and source text that opens a
    // bullet list (text from column 2), two spaces go on with the bullet.
    let before = column_after(&[source("- [ ] task\n\n  ## h")], 3);
    assert_eq!(before, 2);
    assert!(list_shaped(&source("  indented"), before));
    assert!(!list_shaped(&source("  indented"), 3));
}

/// Definitions standing together read as one block of source text, but only
/// source text is ever part of that block: a block of another kind that the
/// writer wrote is never counted as part of it.
#[test]
fn only_source_text_merges_into_a_block_of_definitions() {
    let source = |id: u64, text: &str| {
        Block::created(
            BlockId(id),
            BlockKind::RawPassthrough,
            text.to_owned(),
            Vec::new(),
        )
    };
    let quote = |id: u64, text: &str| {
        Block::created(
            BlockId(id),
            BlockKind::Blockquote,
            text.to_owned(),
            Vec::new(),
        )
    };
    let read = |file: &str| SceneDoc::parse(file).unwrap().blocks;
    // Two source blocks of definitions, the first with a label over two lines,
    // the second with a quote typed after its definition.
    let typed = [
        source(1, "[a\nb]: http://x"),
        source(2, "[c]: http://y\n\n\n> q"),
    ];
    let file = written(&typed);
    assert_eq!(read(&file).len(), 2, "{file:?}");
    assert!(reads_back(&typed, &[], &read(&file)).is_ok(), "{file:?}");
    // A quote that the writer wrote is a quote after the definitions, and a
    // block of source text that holds it is a failure.
    let typed = [source(1, "[a]: http://x"), quote(2, "q")];
    let merged = read("[a]: http://x\n\n> q");
    assert!(reads_back(&typed, &[], &merged).is_ok());
    let wrong = [Block::new(
        BlockId(1),
        BlockKind::RawPassthrough,
        "[a]: http://x\n\n> q",
    )];
    assert!(reads_back(&typed, &[], &wrong).is_err());
    // The same for a paragraph, a heading and a list item.
    for other in [
        Block::created(BlockId(2), BlockKind::Paragraph, "p".to_owned(), Vec::new()),
        Block::created(
            BlockId(2),
            BlockKind::Heading(2),
            "h".to_owned(),
            Vec::new(),
        ),
        Block::created(
            BlockId(2),
            BlockKind::ListItem {
                ordered: false,
                index: 0,
                depth: 0,
            },
            "i".to_owned(),
            Vec::new(),
        ),
    ] {
        let typed = [source(1, "[a]: http://x"), other.clone()];
        let wrong = [Block::new(
            BlockId(1),
            BlockKind::RawPassthrough,
            format!("[a]: http://x\n\n{}", other.text()),
        )];
        assert!(
            reads_back(&typed, &[], &wrong).is_err(),
            "{:?}",
            other.kind()
        );
    }
}

/// An unedited paragraph indented two spaces or a tab, directly after edited
/// source text with a list-opening line, may read back as part of that text.
/// Nothing else is excused by it: a paragraph that was typed or edited, a
/// heading, a quote, a list item, source text that was not edited, edited
/// source text without a list-opening line, and a paragraph with one space.
#[test]
fn an_indented_paragraph_after_edited_list_source_is_excused_and_nothing_wider() {
    let edited_source = |text: &str| {
        Block::created(
            BlockId(1),
            BlockKind::RawPassthrough,
            text.to_owned(),
            Vec::new(),
        )
    };
    let typed = |kind: BlockKind, text: &str| {
        Block::created(BlockId(9_002), kind, text.to_owned(), Vec::new())
    };
    let unedited = |file: &str| SceneDoc::parse(file).unwrap().blocks.remove(0);
    let list_source = "| a | b |\n|---|---|\n| 1 | 2 |\n+ a\nb\nc";
    let indented = unedited("  indented after a list\n");
    let plain = unedited("+ a\nb\nc\n");
    let one_space = unedited(" indented after a list\n");
    let read_blocks = [indented.clone(), plain.clone(), one_space.clone()];
    assert_eq!(indented.rev(), 0);
    assert_eq!(indented.kind(), BlockKind::Paragraph);

    let second_is_source = |blocks: &[Block]| {
        matches!(
            expected(blocks, &read_blocks).get(1),
            Some(Item::Source { .. })
        )
    };
    // The class: it is excused, and the file reads back as one source block
    // with the paragraph in it, and writes the same bytes again.
    let blocks = [edited_source(list_source), indented.clone()];
    assert!(second_is_source(&blocks));
    let file = written(&blocks);
    let back = SceneDoc::parse(&file).unwrap().blocks;
    // (a blank line goes between the table and the list the source holds.)
    assert_eq!(back.len(), 2, "{file:?}");
    assert_eq!(back[1].kind(), BlockKind::RawPassthrough);
    assert!(
        back[1].text().ends_with("  indented after a list"),
        "{file:?}"
    );
    assert!(reads_back(&blocks, &read_blocks, &back).is_ok(), "{file:?}");
    assert_eq!(written(&back), file);
    // Nothing wider: each of these is an exact block, and the merged read-back
    // is refused for it.
    let refused = |second: Block, first: Block| {
        let blocks = [first, second];
        assert!(!second_is_source(&blocks), "{blocks:?}");
        assert!(
            reads_back(&blocks, &read_blocks, &back).is_err(),
            "{blocks:?}"
        );
    };
    // A list item is not made source text by this rule. (A list item next to
    // list-shaped source text has its own allowance, further up, so the merged
    // read-back is not refused for it.)
    let item = typed(
        BlockKind::ListItem {
            ordered: false,
            index: 0,
            depth: 0,
        },
        "indented after a list",
    );
    assert!(!second_is_source(&[edited_source(list_source), item]));
    // Typed or edited paragraph.
    refused(
        typed(BlockKind::Paragraph, "indented after a list"),
        edited_source(list_source),
    );
    // Heading, quote and list item.
    refused(
        typed(BlockKind::Heading(1), "indented after a list"),
        edited_source(list_source),
    );
    refused(
        typed(BlockKind::Blockquote, "indented after a list"),
        edited_source(list_source),
    );
    // Edited source text with no list-opening line.
    refused(
        indented.clone(),
        edited_source("| a | b |\n|---|---|\n| 1 | 2 |"),
    );
    // Source text that was not edited holds the same list-opening line, and
    // the paragraph goes on with it as well.
    assert_eq!(plain.rev(), 0);
    let blocks = [plain.clone(), indented.clone()];
    assert!(second_is_source(&blocks));
    let file = written(&blocks);
    let back = SceneDoc::parse(&file).unwrap().blocks;
    assert_eq!(back.len(), 1, "{file:?}");
    assert!(reads_back(&blocks, &read_blocks, &back).is_ok(), "{file:?}");
    // One space is not an indent that goes on with a list.
    refused(one_space, edited_source(list_source));
    // A typed paragraph that starts with blanks is not what the file gave,
    // whatever the writer wrote for it.
    refused(
        typed(BlockKind::Paragraph, "  indented after a list"),
        edited_source(list_source),
    );
    refused(
        typed(BlockKind::Paragraph, "\tindented after a list"),
        edited_source(list_source),
    );
    // Read, edited and edited back to what it was: excused, as the writer
    // keeps its source bytes.
    let mut back_again = indented.clone();
    back_again.set_text("changed", Vec::new());
    back_again.set_text(indented.text(), indented.marks().to_vec());
    assert!(back_again.rev() > 0);
    assert!(second_is_source(&[edited_source(list_source), back_again]));
}

/// A paragraph written as it was read, indented to where the text of the item
/// before it starts, goes on with that item: the item, the paragraph and the
/// items after them in the list may read back as one block of source text. The
/// task item after them is not needed for it, and nothing wider is excused.
#[test]
fn an_indented_paragraph_after_a_list_item_goes_on_with_it_and_nothing_wider() {
    let item = |ordered: bool, index: u64, text: &str| {
        Block::created(
            BlockId(7_001 + index),
            BlockKind::ListItem {
                ordered,
                index,
                depth: 0,
            },
            text.to_owned(),
            Vec::new(),
        )
    };
    let unedited = |file: &str| SceneDoc::parse(file).unwrap().blocks.remove(0);
    let reads_as_source = |blocks: &[Block], read: &[Block]| -> bool {
        let file = written(blocks);
        let back = SceneDoc::parse(&file).unwrap().blocks;
        let merged = back
            .iter()
            .any(|block| block.kind() == BlockKind::RawPassthrough);
        if merged {
            assert!(reads_back(blocks, read, &back).is_ok(), "{file:?}");
            assert_eq!(written(&back), file, "a second save");
        } else {
            assert!(reads_back(blocks, read, &back).is_ok(), "{file:?}");
        }
        merged
    };
    let indented = unedited("  indented after a list\n");
    let read = [indented.clone()];
    assert_eq!(indented.rev(), 0);

    // The item and the paragraph alone, then with the items after them, task
    // items among them: the same.
    let first = item(false, 0, "item");
    let task = item(false, 0, "[ ] task");
    let nested = Block::created(
        BlockId(7_900),
        BlockKind::ListItem {
            ordered: false,
            index: 0,
            depth: 1,
        },
        "nested".to_owned(),
        Vec::new(),
    );
    for blocks in [
        vec![first.clone(), indented.clone()],
        vec![first.clone(), indented.clone(), task.clone()],
        vec![first.clone(), indented.clone(), item(false, 0, "next")],
        vec![first.clone(), nested.clone(), indented.clone()],
    ] {
        assert!(
            expected(&blocks, &read)
                .iter()
                .any(|item| matches!(item, Item::Source { .. })),
            "{blocks:?}"
        );
        assert!(reads_as_source(&blocks, &read), "{blocks:?}");
    }
    // A second paragraph indented as well goes on with them.
    let second = unedited("  second indented\n");
    let two = [indented.clone(), second.clone()];
    let blocks = [first.clone(), indented.clone(), second.clone()];
    assert!(reads_as_source(&blocks, &two));

    // An ordered item: the paragraph goes on from the column its text starts
    // in (three after `1. `), not before.
    let three = unedited("   three\n");
    let two_spaces = unedited("  two\n");
    let ordered = item(true, 1, "item");
    assert!(reads_as_source(
        &[ordered.clone(), three.clone()],
        std::slice::from_ref(&three)
    ));
    assert!(!reads_as_source(
        &[ordered.clone(), two_spaces.clone()],
        std::slice::from_ref(&two_spaces)
    ));
    assert!(matches!(
        expected(&[ordered.clone(), two_spaces.clone()], &[two_spaces])[1],
        Item::Exact(_)
    ));

    // Nothing wider.
    let not_excused = |blocks: &[Block], read: &[Block]| {
        assert!(
            matches!(expected(blocks, read).get(1), Some(Item::Exact(_))),
            "{blocks:?}"
        );
    };
    // One space is not an indent that goes on with a bullet item.
    let one_space = unedited(" indented after a list\n");
    assert!(!reads_as_source(
        &[first.clone(), one_space.clone()],
        std::slice::from_ref(&one_space)
    ));
    not_excused(
        &[first.clone(), one_space.clone()],
        std::slice::from_ref(&one_space),
    );
    // A paragraph that is not indented stays a paragraph.
    let flush = unedited("flush after a list\n");
    assert!(!reads_as_source(
        &[first.clone(), flush.clone(), task.clone()],
        std::slice::from_ref(&flush)
    ));
    // A paragraph that was typed or edited never falls under it, whatever it
    // starts with.
    for text in ["indented after a list", "  indented after a list"] {
        let typed = Block::created(
            BlockId(9_002),
            BlockKind::Paragraph,
            text.to_owned(),
            Vec::new(),
        );
        not_excused(&[first.clone(), typed], &read);
    }
    // Read, edited and edited back to what it was: excused, as the writer
    // keeps its source bytes.
    let mut back_again = indented.clone();
    back_again.set_text("changed", Vec::new());
    back_again.set_text(indented.text(), indented.marks().to_vec());
    assert!(back_again.rev() > 0);
    assert!(matches!(
        expected(&[first.clone(), back_again], &read).get(1),
        Some(Item::Source { .. })
    ));
    // A heading, a quote and a list item after the item are not excused.
    for kind in [BlockKind::Heading(1), BlockKind::Blockquote] {
        let other = Block::created(
            BlockId(9_003),
            kind,
            "indented after a list".to_owned(),
            Vec::new(),
        );
        not_excused(&[first.clone(), other], &read);
    }
}

/// A heading, a quote or a scene break written as it was read, with the indent
/// that the reader still takes it for (up to three spaces), goes on with the
/// list item before it by the same columns as a paragraph does, and the model
/// excuses it exactly where the reader does.
#[test]
fn an_indented_heading_quote_or_break_after_a_list_item_goes_on_by_columns() {
    let item = |ordered: bool, index: u64| {
        Block::created(
            BlockId(7_100 + index),
            BlockKind::ListItem {
                ordered,
                index,
                depth: 0,
            },
            "item".to_owned(),
            Vec::new(),
        )
    };
    let reads_as_source = |blocks: &[Block], read: &[Block]| -> bool {
        let file = written(blocks);
        let back = SceneDoc::parse(&file).unwrap().blocks;
        assert!(reads_back(blocks, read, &back).is_ok(), "{file:?}");
        back.iter()
            .any(|block| block.kind() == BlockKind::RawPassthrough)
    };
    let mut met = 0;
    for (what, line, kind) in [
        ("heading", "## h", BlockKind::Heading(2)),
        ("quote", "> q", BlockKind::Blockquote),
        ("break", "---", BlockKind::SceneDivider),
        ("break", "* * *", BlockKind::SceneDivider),
    ] {
        for (ordered, index, column) in [(false, 0, 2), (true, 1, 3), (true, 10, 4)] {
            for indent in ["", " ", "  ", "   "] {
                let block = SceneDoc::parse(&format!("\n{indent}{line}\n"))
                    .unwrap()
                    .blocks
                    .remove(0);
                assert_eq!(block.kind(), kind, "{indent:?}{line:?}");
                assert_eq!(block.rev(), 0);
                let read = [block.clone()];
                let blocks = [item(ordered, index), block.clone()];
                let goes_on = reads_as_source(&blocks, &read);
                assert_eq!(
                    goes_on,
                    indent.len() >= column,
                    "{what} {line:?} after item {index}, indent {indent:?}"
                );
                assert_eq!(
                    matches!(expected(&blocks, &read).get(1), Some(Item::Source { .. })),
                    goes_on,
                    "the model for {what} {line:?}, item {index}, indent {indent:?}"
                );
                met += usize::from(goes_on);
                // One more such block goes on with them.
                let blocks = [item(ordered, index), block.clone(), block.clone()];
                assert!(
                    goes_on == reads_as_source(&blocks, &[block.clone(), block.clone()]),
                    "{what} twice"
                );
            }
        }
    }
    assert!(met > 0);

    // A file with a heading read with two spaces, the paragraph before it
    // turned into a bullet item.
    let mut blocks = SceneDoc::parse("\nemoji here\n\n  ## h\n").unwrap().blocks;
    let read = blocks.clone();
    blocks[0] = Block::created(
        BlockId(7_200),
        BlockKind::ListItem {
            ordered: false,
            index: 0,
            depth: 0,
        },
        "emoji here".to_owned(),
        Vec::new(),
    );
    assert_eq!(written(&blocks), "- emoji here\n\n  ## h\n");
    assert!(reads_as_source(&blocks, &read));
    assert!(
        matches!(expected(&blocks, &read).get(1), Some(Item::Source { .. })),
        "the model excuses it"
    );

    // Nothing wider: a block that was typed or changed, or that is read with
    // less indent, stays what it is.
    let heading = SceneDoc::parse("\n  ## h\n").unwrap().blocks.remove(0);
    let read = [heading.clone()];
    let typed = |kind: BlockKind, text: &str| {
        Block::created(BlockId(9_100), kind, text.to_owned(), Vec::new())
    };
    for other in [
        typed(BlockKind::Heading(2), "h"),
        typed(BlockKind::Blockquote, "q"),
        typed(BlockKind::SceneDivider, ""),
        typed(BlockKind::Heading(2), "  ## h"),
    ] {
        let blocks = [item(false, 0), other];
        assert!(
            matches!(expected(&blocks, &read).get(1), Some(Item::Exact(_))),
            "{blocks:?}"
        );
    }
    let mut changed = heading.clone();
    changed.set_text("other", Vec::new());
    assert!(matches!(
        expected(&[item(false, 0), changed.clone()], &read).get(1),
        Some(Item::Exact(_))
    ));
    // Edited back to what it was, it is written as it was read again.
    changed.set_text(heading.text(), heading.marks().to_vec());
    assert!(changed.rev() > 0);
    assert!(matches!(
        expected(&[item(false, 0), changed], &read).get(1),
        Some(Item::Source { .. })
    ));
    // A block read with one space is not indented enough for a bullet item.
    let one = SceneDoc::parse("\n ## h\n").unwrap().blocks.remove(0);
    assert!(matches!(
        expected(&[item(false, 0), one.clone()], &[one]).get(1),
        Some(Item::Exact(_))
    ));
}

// Every short run of blocks against the reader ------------------------------

/// The kinds of block that can be written with a few spaces before them and
/// still be read as what they are.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shaped {
    Paragraph,
    Heading,
    Quote,
    Break,
}

/// What became of a block since the file gave it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    AsRead,
    EditedBack,
    Changed,
}

/// One letter of the alphabet of runs of blocks that is tried against the
/// reader.
#[derive(Clone, Copy, Debug)]
enum Letter {
    /// A list item the writer typed.
    Item { ordered: bool, index: u64 },
    /// Source text with a list-opening line, as read or edited.
    RawOpening { read: bool, ordered: bool },
    /// Source text with an indented first line, as read or edited.
    RawIndented { read: bool, indent: &'static str },
    /// Source text that was edited, with a line of its own before an indented
    /// code line that ends it.
    RawEndsInCode { indent: &'static str },
    /// A block that the reader takes for what it is with `spaces` before it.
    Indented {
        shaped: Shaped,
        spaces: usize,
        state: State,
    },
    /// A paragraph with no indent, as read or typed.
    Plain { read: bool },
    /// An empty block.
    Empty,
}

/// The block of a letter at place `pos` of a run, and the block as the file
/// gave it, when it was read from one.
fn built(letter: Letter, pos: usize) -> (Block, Option<Block>) {
    let id = BlockId(8_000 + pos as u64);
    let parsed = |file: &str| {
        let mut block = SceneDoc::parse(file).unwrap().blocks.remove(0);
        block.id = id;
        block
    };
    let created = |kind: BlockKind, text: String| Block::created(id, kind, text, Vec::new());
    let opening = |ordered: bool| if ordered { "1. " } else { "- " };
    match letter {
        Letter::Item { ordered, index } => (
            created(
                BlockKind::ListItem {
                    ordered,
                    index,
                    depth: 0,
                },
                format!("item{pos}"),
            ),
            None,
        ),
        Letter::RawOpening {
            read: true,
            ordered,
        } => {
            let block = parsed(&format!("\n{}a{pos}\n\n\tb\n", opening(ordered)));
            assert_eq!(block.kind(), BlockKind::RawPassthrough);
            (block.clone(), Some(block))
        }
        Letter::RawOpening {
            read: false,
            ordered,
        } => (
            created(
                BlockKind::RawPassthrough,
                format!("{}z{pos}", opening(ordered)),
            ),
            None,
        ),
        Letter::RawIndented { read: true, indent } => {
            let block = parsed(&format!("\n{indent}t{pos}\n"));
            assert_eq!(block.kind(), BlockKind::RawPassthrough);
            (block.clone(), Some(block))
        }
        Letter::RawIndented {
            read: false,
            indent,
        } => (
            created(BlockKind::RawPassthrough, format!("{indent}t{pos}")),
            None,
        ),
        Letter::RawEndsInCode { indent } => (
            created(
                BlockKind::RawPassthrough,
                format!("c{pos}\n\n{indent}d{pos}"),
            ),
            None,
        ),
        Letter::Indented {
            shaped,
            spaces,
            state,
        } => {
            let indent = " ".repeat(spaces);
            let line = match shaped {
                Shaped::Paragraph => format!("{indent}p{pos}"),
                Shaped::Heading => format!("{indent}## h{pos}"),
                Shaped::Quote => format!("{indent}> q{pos}"),
                // Each break is written differently, so that the one that
                // read back as part of source text can be told.
                Shaped::Break => format!("{indent}{}", ["---", "***", "___", "* * *"][pos % 4]),
            };
            let read = parsed(&format!("\n{line}\n"));
            let block = match state {
                State::AsRead => read.clone(),
                State::EditedBack => {
                    let mut block = read.clone();
                    block.set_text("changed", Vec::new());
                    block.set_text(read.text(), read.marks().to_vec());
                    block
                }
                State::Changed if shaped == Shaped::Break => {
                    created(BlockKind::SceneDivider, String::new())
                }
                State::Changed => {
                    let mut block = read.clone();
                    // Changed, and still starting with the blanks it had.
                    block.set_text(format!("{indent}c{pos}"), Vec::new());
                    block
                }
            };
            (block, Some(read))
        }
        Letter::Plain { read: true } => {
            let block = parsed(&format!("\np{pos}\n"));
            (block.clone(), Some(block))
        }
        Letter::Plain { read: false } => (created(BlockKind::Paragraph, format!("t{pos}")), None),
        Letter::Empty => (created(BlockKind::Paragraph, String::new()), None),
    }
}

/// What the model and the reader say of one run of blocks: `Err` when they
/// disagree. The model must allow what the reader gives, and it must excuse an
/// indented block exactly when the reader takes it into source text.
fn run_agrees(run: &[Letter]) -> Result<usize, String> {
    let made: Vec<(Block, Option<Block>)> = run
        .iter()
        .enumerate()
        .map(|(pos, letter)| built(*letter, pos))
        .collect();
    let blocks: Vec<Block> = made.iter().map(|(block, _)| block.clone()).collect();
    let read: Vec<Block> = made.iter().filter_map(|(_, read)| read.clone()).collect();
    let file = written(&blocks);
    let back = SceneDoc::parse(&file)
        .map_err(|why| format!("the file is not read: {why}"))?
        .blocks;
    reads_back(&blocks, &read, &back)
        .map_err(|why| format!("the model refuses what the reader gives: {why}"))?;
    let mut went_on = Vec::new();
    expected_marking(&blocks, &read, &mut went_on);
    let mut merged_blocks = 0;
    for (at, letter) in run.iter().enumerate() {
        let Letter::Indented { state, .. } = letter else {
            continue;
        };
        let Some((_, chunk, _)) = file_chunk(&blocks, at) else {
            continue;
        };
        let merged = back.iter().any(|block| {
            block.kind() == BlockKind::RawPassthrough && block.text().contains(chunk.trim())
        });
        let said = went_on.contains(&at);
        if said != merged {
            return Err(format!(
                "block {at} ({state:?}): the model says {said}, the reader {merged}"
            ));
        }
        merged_blocks += usize::from(merged);
    }
    Ok(merged_blocks)
}

/// Every run of up to `depth` letters of `alphabet`.
fn letter_runs(
    alphabet: &[Letter],
    depth: usize,
    run: &mut Vec<Letter>,
    each: &mut dyn FnMut(&[Letter]),
) {
    if !run.is_empty() {
        each(run);
    }
    if run.len() == depth {
        return;
    }
    for letter in alphabet {
        run.push(*letter);
        letter_runs(alphabet, depth, run, each);
        run.pop();
    }
}

/// The letters: every kind, indent and state.
fn full_alphabet() -> Vec<Letter> {
    let mut letters = vec![
        Letter::Item {
            ordered: false,
            index: 0,
        },
        Letter::Item {
            ordered: true,
            index: 1,
        },
        Letter::Item {
            ordered: true,
            index: 10,
        },
    ];
    for read in [true, false] {
        for ordered in [false, true] {
            letters.push(Letter::RawOpening { read, ordered });
        }
    }
    for indent in ["\t", "    "] {
        letters.push(Letter::RawIndented { read: true, indent });
    }
    for indent in ["\t", "  ", "   ", "    "] {
        letters.push(Letter::RawIndented {
            read: false,
            indent,
        });
    }
    for indent in ["\t", "    "] {
        letters.push(Letter::RawEndsInCode { indent });
    }
    for shaped in [
        Shaped::Paragraph,
        Shaped::Heading,
        Shaped::Quote,
        Shaped::Break,
    ] {
        for spaces in 1..=3 {
            for state in [State::AsRead, State::EditedBack, State::Changed] {
                letters.push(Letter::Indented {
                    shaped,
                    spaces,
                    state,
                });
            }
        }
    }
    letters.push(Letter::Plain { read: true });
    letters.push(Letter::Plain { read: false });
    letters.push(Letter::Empty);
    letters
}

/// The letters of the runs of three: one or two of each class.
fn medium_alphabet(full: &[Letter]) -> Vec<Letter> {
    full.iter()
        .copied()
        .filter(|letter| match letter {
            Letter::Item { .. } | Letter::Empty => true,
            Letter::Plain { read } => !read,
            Letter::RawOpening { read, ordered } => !(*read && *ordered),
            Letter::RawIndented { read, indent } => match *indent {
                "\t" => true,
                "  " => !read,
                _ => false,
            },
            Letter::RawEndsInCode { indent } => *indent == "\t",
            Letter::Indented {
                shaped,
                spaces,
                state,
            } => match state {
                State::AsRead => {
                    matches!(
                        (shaped, spaces),
                        (Shaped::Paragraph | Shaped::Quote, 2)
                            | (Shaped::Heading | Shaped::Break, 3)
                    )
                }
                State::EditedBack => *shaped == Shaped::Paragraph && *spaces == 2,
                State::Changed => *shaped == Shaped::Heading && *spaces == 2,
            },
        })
        .collect()
}

/// The letters of the runs of four: one of each class that can open, go on
/// or end a list.
fn short_alphabet(full: &[Letter]) -> Vec<Letter> {
    medium_alphabet(full)
        .into_iter()
        .filter(|letter| match letter {
            Letter::Item { ordered, index } => !*ordered || *index == 1,
            Letter::RawOpening { read, ordered } => !*read && !*ordered,
            Letter::RawIndented { read, indent } => !*read && *indent == "\t",
            Letter::RawEndsInCode { .. } => true,
            Letter::Indented { shaped, state, .. } => {
                *state == State::AsRead && *shaped != Shaped::Quote
            }
            Letter::Plain { .. } | Letter::Empty => true,
        })
        .collect()
}

fn run_name(run: &[Letter]) -> String {
    run.iter()
        .map(|letter| format!("{letter:?}"))
        .collect::<Vec<_>>()
        .join(" / ")
}

/// The model's answer ("this block may read back as part of source text") is
/// the reader's, for every run of up to four blocks of the alphabet above:
/// every letter up to two blocks, a medium alphabet to three, the short one to
/// four. The one rule the model holds for them is the reader's: a block whose
/// indent reaches the column where the text of a list item that is still open
/// starts goes on with it.
#[test]
fn the_model_and_the_reader_agree_on_every_short_run_of_blocks() {
    let full = full_alphabet();
    let (medium, short) = (medium_alphabet(&full), short_alphabet(&full));
    // `ESTEL_ENUMERATE_ALL=1` tries the whole alphabet to the longer runs.
    let all = std::env::var("ESTEL_ENUMERATE_ALL").is_ok();
    let tries: Vec<(&Vec<Letter>, usize)> = if all {
        vec![(&full, 3), (&medium, 4)]
    } else {
        vec![(&full, 2), (&medium, 3), (&short, 4)]
    };
    let started = std::time::Instant::now();
    let mut count = 0;
    let mut merged_blocks = 0;
    let mut disagreements: Vec<(usize, String)> = Vec::new();
    for (pass, (alphabet, depth)) in tries.into_iter().enumerate() {
        let mut run = Vec::new();
        letter_runs(alphabet, depth, &mut run, &mut |run| {
            // The shorter runs of a longer alphabet were tried by the first.
            if pass > 0 && run.len() < depth {
                return;
            }
            count += 1;
            match run_agrees(run) {
                Ok(merged) => merged_blocks += merged,
                Err(why) => disagreements.push((run.len(), format!("{}: {why}", run_name(run)))),
            }
        });
    }
    disagreements.sort();
    let shown: Vec<String> = disagreements
        .iter()
        .take(12)
        .map(|(_, why)| why.clone())
        .collect();
    eprintln!(
        "{count} runs of blocks in {:?}: {} disagreements, {merged_blocks} blocks that read back as source text",
        started.elapsed(),
        disagreements.len()
    );
    // The reader does take such blocks into source text in these runs, so the
    // agreement is not an empty one.
    assert!(merged_blocks > 100, "{merged_blocks}");
    assert!(
        disagreements.is_empty(),
        "{} of {count} runs:\n{}",
        disagreements.len(),
        shown.join("\n")
    );
}

/// The text of a numbered item starts one column further when its number gets
/// a second digit, and the number is the one the writer gives the item, not
/// the one it was typed with: after nine items an indent of three goes on with
/// the last, after ten one of four does, and a list that starts at nine
/// reaches ten with its second item. The model and the reader agree on each.
#[test]
fn a_numbered_list_that_reaches_ten_moves_the_column_the_indent_must_reach() {
    let item = |index: u64| Letter::Item {
        ordered: true,
        index,
    };
    let after = |spaces: usize| Letter::Indented {
        shaped: Shaped::Paragraph,
        spaces,
        state: State::AsRead,
    };
    let cases: [(Vec<Letter>, usize); 3] = [
        ((0..9).map(|_| item(1)).collect(), 3),
        ((0..10).map(|_| item(1)).collect(), 4),
        (vec![item(9), item(9)], 4),
    ];
    for (items, column) in cases {
        for spaces in 1..=3 {
            let mut run = items.clone();
            run.push(after(spaces));
            let merged = run_agrees(&run)
                .unwrap_or_else(|why| panic!("{} items, {spaces} spaces: {why}", items.len()));
            assert_eq!(
                merged,
                usize::from(spaces >= column),
                "{} items, {spaces} spaces",
                items.len()
            );
        }
    }
}

/// Source text with an indented first line goes on with the list item before
/// it when the indent reaches the column where the item's text starts, counted
/// as the reader counts: a tab goes to the next multiple of four. The model and
/// the reader agree on the same files.
#[test]
fn an_indented_first_line_goes_on_with_the_item_before_it_by_columns() {
    let source = |text: &str| Item::Source {
        text: text.to_owned(),
        closes: false,
    };
    // (how the item opens, where its text starts, the indents that go on)
    let items: [(&str, usize, &[&str]); 3] = [
        ("- ", 2, &["  ", "   ", " \t", "\t", "\t "]),
        ("1. ", 3, &["   ", "    ", " \t", "\t"]),
        ("10. ", 4, &["    ", "     ", " \t", "\t"]),
    ];
    let apart = ["", " ", "  ", "   "];
    for (opening, column, goes_on) in items {
        let indents = goes_on.iter().map(|indent| (*indent, true)).chain(
            apart
                .iter()
                .filter(|a| a.len() < column)
                .map(|a| (*a, false)),
        );
        for (indent, expected) in indents {
            let line = format!("{indent}x y");
            assert_eq!(
                indent_columns(&line) >= column,
                expected,
                "{opening:?} {indent:?}"
            );
            assert_eq!(
                list_shaped(&source(&line), column),
                expected,
                "{opening:?} {indent:?}: the model"
            );
            // What the reader makes of the file: one source block, or the
            // item and a paragraph.
            let doc = SceneDoc::parse(&format!("\n{opening}a\n\n{line}\n")).unwrap();
            let one = doc.blocks.len() == 1 && doc.blocks[0].kind() == BlockKind::RawPassthrough;
            assert_eq!(one, expected, "{opening:?} {indent:?}: the reader");
        }
    }
    // A line of blanks only is no indent at all.
    assert!(!list_shaped(&source("  "), 2));
    assert!(!list_shaped(&source(" \t"), 2));
}

/// Source text that ends in an indented code line, followed by source text
/// whose first line is indented four columns or more, reads back as one
/// block, and the model joins exactly those and no other pair: a first line
/// indented less, and a line that is no indented code (a paragraph's own
/// line, a line inside a fence) are not joined; a list that goes on with the
/// source after it is the rule of the list, not this one.
#[test]
fn indented_code_goes_on_over_a_blank_line_into_source_text_indented_four_columns() {
    let source = |text: &str| Item::Source {
        text: text.to_owned(),
        closes: false,
    };
    let joined = |before: &str, after: &str| {
        let items = join_indented_code(vec![source(before), source(after)]);
        let one = items.len() == 1;
        let doc = SceneDoc::parse(&format!("\n{before}\n\n{after}\n")).unwrap();
        let last = doc.blocks.last().unwrap();
        // The reader's last block holds the first line of the second text
        // and the last line of the first, or neither of them.
        let reader = last.kind() == BlockKind::RawPassthrough
            && last.text().contains(before.lines().last().unwrap())
            && last.text().contains(after.lines().next().unwrap().trim());
        assert_eq!(one, reader, "{before:?} then {after:?}");
        one
    };
    for before in ["a\n\n    c", "a\n\n\tc", "    c", "a\n\n    c\n\n\td"] {
        for after in ["\tm", "    m", "     m", " \tm", "\t m"] {
            assert!(joined(before, after), "{before:?} then {after:?}");
        }
        for after in ["   m", "  m", " m", "m"] {
            assert!(!joined(before, after), "{before:?} then {after:?}");
        }
    }
    for before in ["a", "a\n    b", "```\n    c\n```"] {
        assert!(!joined(before, "\tm"), "{before:?}");
    }
}

/// The reader counts only a space and a tab as blank: a line of two spaces and
/// a no-break space is content, and goes on with the list item before it as
/// `  x` does, so the model calls the source text list-shaped.
#[test]
fn source_text_indented_before_a_no_break_space_goes_on_with_the_item_before_it() {
    let source = |text: &str| Item::Source {
        text: text.to_owned(),
        closes: false,
    };
    for text in ["  x", "  \u{a0}", "\t\u{a0}", "  \u{3000}"] {
        assert!(list_shaped(&source(text), 2), "{text:?}");
    }
    for text in ["  ", "\t ", " \u{a0}", "\u{a0}"] {
        assert!(!list_shaped(&source(text), 2), "{text:?}");
    }
    // The file the reader makes of it: one source block with the item.
    for text in ["- a\n\n  x\n", "- a\n\n  \u{a0}\n"] {
        let doc = SceneDoc::parse(&format!("\n{text}")).unwrap();
        assert_eq!(doc.blocks.len(), 1, "{text:?}");
        assert_eq!(doc.blocks[0].kind(), BlockKind::RawPassthrough, "{text:?}");
    }
}

/// The wide run: many more seeds than the test above, with no limit on the
/// failures it lists. `ESTEL_WIDE_SEEDS=100-140 ESTEL_WIDE_DOCUMENTS=500
/// cargo test --release --test edit_sequences -- --ignored --nocapture`.
#[test]
#[ignore = "a long run, for looking for new failures"]
fn the_wide_run() {
    let var = |name: &str, default: u64| {
        std::env::var(name)
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(default)
    };
    let (from, to) = std::env::var("ESTEL_WIDE_SEEDS")
        .ok()
        .and_then(|range| {
            let (from, to) = range.split_once('-')?;
            Some((from.parse().ok()?, to.parse().ok()?))
        })
        .unwrap_or((100, 140));
    let documents = var("ESTEL_WIDE_DOCUMENTS", 500) as usize;
    let seeds: Vec<u64> = (from..to).collect();
    let run = if std::env::var("ESTEL_WIDE_INDENTED").is_ok() {
        run_indented
    } else if std::env::var("ESTEL_WIDE_MARKERS").is_ok() {
        run_markers
    } else if std::env::var("ESTEL_WIDE_TYPED").is_ok() {
        run_typed
    } else {
        run
    };
    let failures = sweep_with(&seeds, documents, usize::MAX, run);
    print_needed(seeds.len() * documents);
    println!("{} failures", failures.len());
    for failure in &failures {
        println!("{}", failure.lines().next().unwrap_or_default());
    }
    assert!(failures.is_empty(), "{} failures", failures.len());
}

/// One generated document again, from the state a failure printed:
/// `ESTEL_CASE_STATE=123 cargo test --test edit_sequences -- --ignored one_case --nocapture`.
#[test]
#[ignore = "a tool for looking at one failure"]
fn one_case() {
    let state: u64 = std::env::var("ESTEL_CASE_STATE")
        .expect("the state of a failure")
        .parse()
        .expect("a number");
    let outcome = if std::env::var("ESTEL_CASE_OLD").is_ok() {
        run_old(&mut Rng(state))
    } else if std::env::var("ESTEL_CASE_INDENTED").is_ok() {
        run_indented(&mut Rng(state))
    } else if std::env::var("ESTEL_CASE_MARKERS").is_ok() {
        run_markers(&mut Rng(state))
    } else if std::env::var("ESTEL_CASE_TYPED").is_ok() {
        run_typed(&mut Rng(state))
    } else {
        run(&mut Rng(state))
    };
    println!("{outcome:#?}");
}

/// The oracle agrees with the hand-written cases of the writing tests: a mark
/// it calls lost is lost, and one it does not is carried. The second field is
/// whether some mark is lost for want of delimiters.
#[test]
fn the_oracle_tries_what_the_writer_may_write() {
    use estel_core::Mark;
    let (b, i, s) = (MarkFlags::BOLD, MarkFlags::ITALIC, MarkFlags::STRIKE);
    #[allow(clippy::type_complexity)]
    let cases: Vec<(&str, Vec<(std::ops::Range<usize>, MarkFlags)>, bool)> = vec![
        ("quoted", vec![(0..3, i | s)], true),
        ("abcdefghij", vec![(0..3, b | s)], true),
        ("abcdefghij", vec![(3..6, b | s)], true),
        ("abcdefghij", vec![(3..6, b | i | s)], true),
        ("abcdefghij", vec![(7..10, b | s)], false),
        ("x.y(z)w", vec![(1..2, b | s), (2..3, i | s)], false),
        ("abcdefghij", vec![(0..3, b | s), (3..6, i | s)], true),
        // A bold that a plain space parts is two marks: the oracle does not
        // let one bold run over the space to carry what the marks cannot.
        (
            "Some bold",
            vec![
                (1..2, i),
                (2..3, b | i),
                (3..4, b),
                (5..6, b),
                (6..7, i),
                (7..8, i | s),
                (8..9, b | s),
            ],
            true,
        ),
        // Marks of runs that are parted by a space or a line break: only the
        // delimiters of two runs together carry them, which the oracle does
        // not ask of the writer (difference 11).
        (
            "wrd\nc",
            vec![(0..1, i), (1..2, b | i), (2..4, b), (4..5, b | i)],
            true,
        ),
        (
            "abc\nde",
            vec![(0..1, b), (1..2, b | i), (2..5, i), (5..6, b)],
            true,
        ),
        (
            "abcd ef",
            vec![
                (0..1, i),
                (1..2, b | i),
                (2..3, b),
                (3..4, b | i),
                (5..6, b),
                (6..7, b | i),
            ],
            true,
        ),
        // Two marks of three characters, one of them holding a blank, cannot
        // both stay: the writer counts the blank as a character, so it is a
        // tie, and the italic goes before the bold. Without the blank the
        // bold is on fewer characters and goes.
        (
            "+ HelloHea",
            vec![(0..3, b), (3..7, b | i), (7..10, i)],
            true,
        ),
        ("+HelloHea", vec![(0..2, b), (2..6, b | i), (6..9, i)], true),
        // Overlapping bold 0 to 6 and italic 3 to 9: only longer runs of
        // delimiters than the marks have carry it, and they are not tried.
        (
            "abcdefghij",
            vec![(0..3, b), (3..6, b | i), (6..9, i)],
            true,
        ),
    ];
    for (text, marks, lost) in cases {
        let marks = marks
            .into_iter()
            .map(|(range, flags)| Mark { range, flags })
            .collect();
        let block = Block::created(BlockId(1), BlockKind::Paragraph, text.to_owned(), marks);
        let file = written(std::slice::from_ref(&block));
        let back = SceneDoc::parse(&file).unwrap();
        let needed = compare(&shape(&block), &shape(&back.blocks[0]))
            .unwrap_or_else(|why| panic!("{file:?}: {why}"));
        assert_eq!(needed[5], lost, "{file:?}");
    }
}

/// The oracle asks for the best way in a run of at most `MOST_FLAGS_ASKED`
/// flags in a block of at most `LONGEST_BLOCK_ASKED` bytes, and past that asks
/// only that the text is whole and that no flag appears that was not set.
#[test]
fn the_oracle_asks_the_best_up_to_the_demand_and_only_the_text_beyond_it() {
    use estel_core::Mark;
    let (b, i, s) = (MarkFlags::BOLD, MarkFlags::ITALIC, MarkFlags::STRIKE);
    // The run of 3 flags and the run of 4 flags that took the most ways of a
    // complete search, with words after them up to `length` bytes.
    let three = |length: usize| {
        let mut text = String::from(",vo文,>:)*,%-");
        let mut words = "lorem ipsum ".chars().cycle();
        while text.len() < length {
            text.extend(words.next());
        }
        // (Blanks at the end of a block are not written.)
        (text.trim_end().to_owned(), vec![(6..9, b), (9..13, i | s)])
    };
    let four = |length: usize| {
        let mut text = String::from("fا $(@;/.`<");
        let mut words = "lorem ipsum ".chars().cycle();
        while text.len() < length {
            text.extend(words.next());
        }
        (
            text.trim_end().to_owned(),
            vec![(4..8, b | i | s), (8..11, i)],
        )
    };
    let block = |(text, marks): (String, Vec<(std::ops::Range<usize>, MarkFlags)>)| {
        let marks = marks
            .into_iter()
            .map(|(range, flags)| Mark { range, flags })
            .collect();
        Block::created(BlockId(1), BlockKind::Paragraph, text, marks)
    };
    let back_of = |block: &Block| {
        let file = written(std::slice::from_ref(block));
        let back = SceneDoc::parse(&file).unwrap();
        assert_eq!(back.blocks.len(), 1, "{file:?}");
        assert_eq!(back.blocks[0].text(), block.text(), "{file:?}");
        // No flag that was not set.
        for mark in back.blocks[0].marks() {
            for at in mark.range.clone() {
                let wanted = block
                    .marks()
                    .iter()
                    .find(|m| m.range.contains(&at))
                    .map_or(MarkFlags::NONE, |m| m.flags);
                for flag in [b, i, s] {
                    assert!(
                        !mark.flags.contains(flag) || wanted.contains(flag),
                        "{file:?}"
                    );
                }
            }
        }
        back
    };
    let judged = |block: &Block, have: &Block| {
        STOPPED.with(|stopped| stopped.set(false));
        let outcome = compare(&shape(block), &shape(have));
        (outcome, STOPPED.with(Cell::get))
    };
    // Up to the demand: every mark that a run's own delimiters carry is kept,
    // whichever way the block ends, and no excuse is taken for it.
    for length in LONGEST_BLOCK_ASKED - 12..=LONGEST_BLOCK_ASKED {
        let block = block(three(length));
        assert!(block.text().len() <= LONGEST_BLOCK_ASKED);
        let back = back_of(&block);
        let (outcome, stopped) = judged(&block, &back.blocks[0]);
        outcome.unwrap_or_else(|why| panic!("{length}: {why}"));
        assert!(!stopped, "{length}");
    }
    // Beyond it, in flags or in bytes, the best is asked for again, and a
    // loss is excused only where the writer, left to search to the end, does
    // not make it.
    let mut excused = 0;
    for length in [
        LONGEST_BLOCK_ASKED - 12,
        LONGEST_BLOCK_ASKED,
        LONGEST_BLOCK_ASKED + 1,
    ] {
        let block = block(four(length));
        let back = back_of(&block);
        let (outcome, stopped) = judged(&block, &back.blocks[0]);
        outcome.unwrap_or_else(|why| panic!("four flags, {length}: {why}"));
        excused += usize::from(stopped);
    }
    println!("four flags, excused as stopped searching: {excused}");
    // Letters, where the delimiters of the run carry every mark: a reload that
    // lost the marks is refused in the proved length whatever the writer left
    // to search to the end would write, and beyond it too, in bytes and in
    // flags, because it is not what the writer writes either.
    let padded = |length: usize| {
        let mut text = String::from("abcdefghij ");
        let mut words = "lorem ipsum ".chars().cycle();
        while text.len() < length {
            text.extend(words.next());
        }
        text.trim_end().to_owned()
    };
    for (length, marks) in [
        (LONGEST_BLOCK_ASKED, vec![(7..10, b | s)]),
        (LONGEST_BLOCK_ASKED + 100, vec![(7..10, b | s)]),
        (300, vec![(2..6, b | i | s), (6..10, i)]),
    ] {
        let wanted = block((padded(length), marks));
        let lost = Block::created(
            BlockId(1),
            BlockKind::Paragraph,
            wanted.text().to_owned(),
            vec![],
        );
        let (outcome, stopped) = judged(&wanted, &lost);
        let why = outcome.expect_err("a loss the writer does not make is refused");
        assert!(why.contains("carries") && !stopped, "{length}: {why}");
        // And what the writer writes is accepted, with no excuse needed.
        let back = back_of(&wanted);
        let (outcome, stopped) = judged(&wanted, &back.blocks[0]);
        outcome.unwrap_or_else(|why| panic!("{length}: {why}"));
        assert!(!stopped, "{length}");
    }
    // A short block with ten flags in one chain of marks, which the writer's
    // search stops on before the best way: the loss is the writer's limit and
    // is excused, and counted; the same loss in the proved tier would not be.
    let ten = block((
        "\u{3000}| b |\n|---|---|\n| 1 |it\u{2019}s the wr\u{200d}\n*He |+ HelloHellod \u{201c}hi\u{201d} and it\u{2019}s \u{2018}ok\u{2019} \u{2014} fine...\u{2019} 2 |"
            .to_owned(),
        vec![
            (0..24, i | s),
            (24..25, b | i | s),
            (25..26, i | s),
            (26..36, b | i | s),
            (46..58, b),
            (58..59, i),
        ],
    ));
    let back = back_of(&ten);
    let (outcome, stopped) = judged(&ten, &back.blocks[0]);
    outcome.unwrap_or_else(|why| panic!("ten flags: {why}"));
    assert!(stopped, "the loss is the writer's limit");
    let block = block(three(LONGEST_BLOCK_ASKED + 1));
    let back = back_of(&block);
    let (outcome, _) = judged(&block, &back.blocks[0]);
    outcome.unwrap_or_else(|why| panic!("beyond: {why}"));
}

/// A bracketed paragraph that still is what the file gave (edited back to what
/// it was) reads back as source text when another block defines its label, and
/// only such a paragraph is excused: one that is typed, or whose text or marks
/// differ from what was read, is exact. The model decides from the block's own
/// state and the reader's verdict on the file, never from the writer's bytes.
#[test]
fn a_bracketed_paragraph_edited_back_is_excused_by_its_own_state_and_nothing_wider() {
    let definition = |text: &str| {
        Block::created(
            BlockId(9),
            BlockKind::RawPassthrough,
            text.to_owned(),
            Vec::new(),
        )
    };
    let read_blocks = SceneDoc::parse("[ref]:\n\nplain\n").unwrap().blocks;
    let read = || read_blocks[0].clone();
    let first_is_source = |blocks: &[Block]| {
        matches!(
            expected(blocks, &read_blocks).first(),
            Some(Item::Source { .. })
        )
    };
    // Read, edited, and edited back to what it was.
    let mut back_again = read();
    assert_eq!(back_again.rev(), 0);
    back_again.set_text("changed", Vec::new());
    back_again.set_text("[ref]:", Vec::new());
    assert!(back_again.rev() > 1);
    let blocks = [back_again, definition("[ref]: http://example.com")];
    assert!(first_is_source(&blocks));
    let file = written(&blocks);
    let reloaded = SceneDoc::parse(&file).unwrap().blocks;
    assert_eq!(reloaded[0].kind(), BlockKind::RawPassthrough, "{file:?}");
    assert!(
        reads_back(&blocks, &read_blocks, &reloaded).is_ok(),
        "{file:?}"
    );
    assert_eq!(written(&reloaded), file);
    // Typed, or read and then changed: the paragraph is exact, and a reload
    // that read it as source text is refused.
    let mut typed = read();
    typed.set_text("[ref]: typed", Vec::new());
    let mut with_marks = read();
    with_marks.set_marks(vec![estel_core::Mark {
        range: 1..4,
        flags: MarkFlags::BOLD,
    }]);
    // A paragraph that was never read: the same words under another id.
    let strange = Block::created(
        BlockId(read().id.0 + 1000),
        BlockKind::Paragraph,
        "[ref]:".to_owned(),
        Vec::new(),
    );
    for paragraph in [typed, with_marks, strange] {
        let blocks = [paragraph, definition("[ref]: http://example.com")];
        assert!(!first_is_source(&blocks), "{blocks:?}");
        let file = written(&blocks);
        let own = SceneDoc::parse(&file).unwrap().blocks;
        assert_eq!(own[0].kind(), BlockKind::Paragraph, "{file:?}");
        assert!(reads_back(&blocks, &read_blocks, &own).is_ok(), "{file:?}");
        assert!(
            reads_back(&blocks, &read_blocks, &reloaded).is_err(),
            "{blocks:?}"
        );
    }
    // The model does not ask the writer: a file in which the typed paragraph
    // has no backslash, so that the reader links it, is read by the reader and
    // the paragraph is still exact, so the reload that read it as source text
    // is refused.
    let blocks = [
        Block::created(
            BlockId(read().id.0),
            BlockKind::Paragraph,
            "[ref]: typed".to_owned(),
            Vec::new(),
        ),
        definition("[ref]: http://example.com"),
    ];
    let unescaped = "[ref]: typed\n\n[ref]: http://example.com\n";
    let unescaped = SceneDoc::parse(unescaped).unwrap().blocks;
    assert_eq!(unescaped[0].kind(), BlockKind::RawPassthrough);
    assert!(reads_back(&blocks, &read_blocks, &unescaped).is_err());
}

/// A mark that reads back only with the delimiters of a later run is lost on
/// its run (the clause of difference 11), and a loss that the run's own
/// delimiters carry is still refused, with a marked run after it or not.
#[test]
fn a_mark_only_a_later_runs_delimiters_carry_is_excused_and_nothing_wider() {
    use estel_core::Mark;
    let (b, i, s) = (MarkFlags::BOLD, MarkFlags::ITALIC, MarkFlags::STRIKE);
    let make = |kind: BlockKind, text: &str, marks: &[(std::ops::Range<usize>, MarkFlags)]| {
        let marks = marks
            .iter()
            .map(|(range, flags)| Mark {
                range: range.clone(),
                flags: *flags,
            })
            .collect();
        Block::created(BlockId(1), kind, text.to_owned(), marks)
    };
    let first_line = [
        (0..1, b),
        (1..3, b | i),
        (3..4, i),
        (4..5, b | i | s),
        (5..6, i | s),
    ];
    let second_line = [(7..9, i), (9..10, b | i)];
    let both: Vec<_> = first_line.iter().chain(&second_line).cloned().collect();
    let alone = make(BlockKind::Paragraph, "quoted", &first_line);
    let back_alone = SceneDoc::parse(&written(std::slice::from_ref(&alone))).unwrap();
    // The same loss with nothing after it is one no order carries.
    compare(&shape(&alone), &shape(&back_alone.blocks[0])).expect("lost with nothing after it");
    let item = BlockKind::ListItem {
        ordered: false,
        index: 0,
        depth: 0,
    };
    // The block with the second line after the first, as a quote, as a list
    // item and as a paragraph: the writer's reload loses the italic of `t`,
    // since only a delimiter of the second line could carry it, and that is
    // excused and counted; one more flag lost on the run, which the run's own
    // delimiters carry, is refused, with the second line after it or not.
    let mut cases = vec![(alone.clone(), back_alone)];
    for kind in [BlockKind::Blockquote, item, BlockKind::Paragraph] {
        let block = make(kind, "quoted\noveline", &both);
        let back = SceneDoc::parse(&written(std::slice::from_ref(&block))).unwrap();
        assert_eq!(back.blocks.len(), 1);
        assert_eq!(back.blocks[0].kind(), kind);
        ACROSS.with(|across| across.set(false));
        compare(&shape(&block), &shape(&back.blocks[0]))
            .unwrap_or_else(|why| panic!("{kind:?}: a loss that needs a later run: {why}"));
        // (Counted as the clause about other runs where an order carries it
        // with the second line as written, as in a quote and a paragraph.)
        assert!(
            ACROSS.with(Cell::get) || kind == item,
            "{kind:?}: counted as the clause about other runs"
        );
        cases.push((block, back));
    }
    for (block, back) in &cases {
        let worse: Vec<Mark> = back.blocks[0]
            .marks()
            .iter()
            .map(|mark| {
                let flags = if mark.range.start == 4 {
                    b | i
                } else {
                    mark.flags
                };
                Mark {
                    range: mark.range.clone(),
                    flags,
                }
            })
            .collect();
        let lost = Block::created(BlockId(1), block.kind(), block.text().to_owned(), worse);
        let why = compare(&shape(block), &shape(&lost)).expect_err("a carried flag is refused");
        assert!(why.contains("carries"), "{why}");
    }
    // A list item whose second setting cannot be read as an item: the strike
    // on `o` dropped from what the writer's reload carries is a loss that the
    // run's own delimiters carry, and is refused, not excused.
    let long = make(
        item,
        "gkhf\nio\nuab",
        &[
            (0..2, b | i),
            (2..3, b),
            (3..4, b | i),
            (5..6, i),
            (6..7, s),
            (9..10, b | s),
            (10..11, s),
        ],
    );
    let back_long = SceneDoc::parse(&written(std::slice::from_ref(&long))).unwrap();
    compare(&shape(&long), &shape(&back_long.blocks[0])).expect("the writer's reload");
    let without_strike: Vec<Mark> = back_long.blocks[0]
        .marks()
        .iter()
        .filter(|mark| mark.range.start != 6)
        .cloned()
        .collect();
    assert!(without_strike.len() < back_long.blocks[0].marks().len());
    let lost = Block::created(BlockId(1), item, long.text().to_owned(), without_strike);
    let why = compare(&shape(&long), &shape(&lost)).expect_err("refused");
    assert!(why.contains("carries"), "{why}");
    // The italic of a bold and italic mark dropped, and the mark next to a
    // soft break dropped, each with a marked run after it.
    for (text, marks, lost) in [
        (
            "hello world",
            vec![(0..5, b | i), (6..11, b)],
            vec![(0..5, b), (6..11, b)],
        ),
        (
            "hello\nworld",
            vec![(0..5, b), (6..11, i)],
            vec![(6..11, i)],
        ),
        ("hello\nworld", vec![(0..5, b), (6..11, i)], vec![(0..5, b)]),
    ] {
        let want = make(BlockKind::Paragraph, text, &marks);
        let have = make(BlockKind::Paragraph, text, &lost);
        let why = compare(&shape(&want), &shape(&have)).expect_err("refused");
        assert!(why.contains("carries"), "{text:?}: {why}");
    }
}

/// The oracle still fails a loss that the delimiters of the run itself carry:
/// bold and strike on the end of `abcdefghij` are carried, so a reload that
/// lost them is refused; and a loss in a run is refused when its own
/// delimiters carry it although another run stands beside it.
#[test]
fn the_oracle_refuses_a_loss_that_the_runs_own_delimiters_carry() {
    use estel_core::Mark;
    let (b, i, s) = (MarkFlags::BOLD, MarkFlags::ITALIC, MarkFlags::STRIKE);
    let block = |text: &str, marks: &[(std::ops::Range<usize>, MarkFlags)]| {
        let marks = marks
            .iter()
            .map(|(range, flags)| Mark {
                range: range.clone(),
                flags: *flags,
            })
            .collect();
        Block::created(BlockId(1), BlockKind::Paragraph, text.to_owned(), marks)
    };
    let whole = block("abcdefghij", &[(7..10, b | s)]);
    let lost = block("abcdefghij", &[]);
    let why = compare(&shape(&whole), &shape(&lost)).expect_err("a carried mark is not excused");
    assert!(why.contains("carries"), "{why}");
    // The same run, with another run standing after a space.
    let with_other = block("abcdefghij kl", &[(7..10, b | s), (11..12, b), (12..13, i)]);
    let lost = block("abcdefghij kl", &[(11..12, b), (12..13, i)]);
    let why = compare(&shape(&with_other), &shape(&lost))
        .expect_err("a carried mark is not excused beside another run");
    assert!(why.contains("carries"), "{why}");
}
