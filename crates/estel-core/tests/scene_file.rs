//! Reading a scene file and writing it back.

use estel_core::{Block, BlockId, BlockKind, Mark, MarkFlags, SceneDoc, SceneError};

fn parse(text: &str) -> SceneDoc {
    SceneDoc::parse(text).expect("a readable scene")
}

fn write(doc: &SceneDoc) -> String {
    doc.to_markdown().expect("a writable scene")
}

fn kinds(doc: &SceneDoc) -> Vec<BlockKind> {
    doc.blocks.iter().map(|block| block.kind()).collect()
}

/// Loading and saving gives `text` back, and saving again changes nothing.
fn assert_unchanged(text: &str) {
    let doc = parse(text);
    let saved = write(&doc);
    assert_eq!(saved, text, "saved text differs");
    let again = parse(&saved);
    assert_eq!(again, doc, "reading the saved text gives another scene");
    assert_eq!(write(&again), saved);
}

fn paragraph(text: &str) -> Block {
    Block::new(BlockId(0), BlockKind::Paragraph, text)
}

fn marked(text: &str, marks: &[(std::ops::Range<usize>, MarkFlags)]) -> Block {
    let mut block = paragraph(text);
    block.set_marks(
        marks
            .iter()
            .map(|(range, flags)| Mark {
                range: range.clone(),
                flags: *flags,
            })
            .collect(),
    );
    block
}

fn scene(blocks: Vec<Block>) -> SceneDoc {
    SceneDoc {
        frontmatter: None,
        blocks,
    }
}

const BOLD: MarkFlags = MarkFlags::BOLD;
const ITALIC: MarkFlags = MarkFlags::ITALIC;
const STRIKE: MarkFlags = MarkFlags::STRIKE;

// The frontmatter boundary.

#[test]
fn a_file_not_starting_with_a_fence_is_all_prose() {
    let doc = parse("Once upon a time.\n\n---\n\nThe next day.\n");
    assert!(doc.frontmatter.is_none());
    assert_eq!(
        kinds(&doc),
        [
            BlockKind::Paragraph,
            BlockKind::SceneDivider,
            BlockKind::Paragraph
        ]
    );
}

#[test]
fn a_file_with_a_blank_first_line_is_all_prose() {
    let doc = parse("\n---\nid: a\n---\n\nText\n");
    assert!(doc.frontmatter.is_none());
    assert_eq!(doc.blocks[0].kind(), BlockKind::SceneDivider);
}

#[test]
fn a_rule_in_the_body_is_a_scene_break_not_frontmatter() {
    let doc = parse("---\nid: a\n---\n\nOne\n\n---\n\nTwo\n");
    assert_eq!(doc.id(), Some("a"));
    assert_eq!(
        kinds(&doc),
        [
            BlockKind::Paragraph,
            BlockKind::SceneDivider,
            BlockKind::Paragraph
        ]
    );
}

#[test]
fn an_opening_fence_without_a_closing_fence_is_damaged() {
    assert!(matches!(
        SceneDoc::parse("---\nid: a\n\nText of the scene.\n"),
        Err(SceneError::Damaged(_))
    ));
}

#[test]
fn yaml_that_is_not_a_mapping_is_damaged() {
    assert!(matches!(
        SceneDoc::parse("---\n- one\n- two\n---\n\nText\n"),
        Err(SceneError::Damaged(_))
    ));
}

// What the serializer writes around the body.

#[test]
fn one_blank_line_follows_the_closing_fence() {
    for source in [
        "---\nid: a\n---\nText\n",
        "---\nid: a\n---\n\nText\n",
        "---\nid: a\n---\n\n\n\nText\n",
    ] {
        assert_eq!(
            write(&parse(source)),
            "---\nid: a\n---\n\nText\n",
            "{source:?}"
        );
    }
}

#[test]
fn an_empty_body_is_the_block_and_one_blank_line() {
    let doc = parse("---\nid: a\n---\n");
    assert_eq!(write(&doc), "---\nid: a\n---\n\n");
    assert_unchanged("---\nid: a\n---\n\n");
}

#[test]
fn a_scene_that_begins_with_a_scene_break_keeps_its_frontmatter_and_text() {
    let text = "---\nid: a\ntitle: Night\n---\n\n---\n\nAfter the break.\n";
    let doc = parse(text);
    assert_eq!(doc.id(), Some("a"));
    assert_eq!(doc.blocks[0].kind(), BlockKind::SceneDivider);
    assert_unchanged(text);
}

#[test]
fn without_frontmatter_a_leading_scene_break_gets_a_blank_line_first() {
    let doc = scene(vec![
        Block::new(BlockId(0), BlockKind::SceneDivider, ""),
        paragraph("Text."),
    ]);
    let saved = write(&doc);
    assert_eq!(saved, "\n---\n\nText.\n");
    let again = parse(&saved);
    assert!(again.frontmatter.is_none());
    assert_eq!(kinds(&again), kinds(&doc));
    assert_eq!(write(&again), saved);
}

#[test]
fn a_scene_break_never_makes_a_setext_heading() {
    let doc = scene(vec![
        paragraph("A line above."),
        Block::new(BlockId(1), BlockKind::SceneDivider, ""),
        paragraph("A line below."),
    ]);
    let saved = write(&doc);
    assert_eq!(saved, "A line above.\n\n---\n\nA line below.\n");
    assert_eq!(kinds(&parse(&saved)), kinds(&doc));
}

#[test]
fn files_from_another_editor_differ_only_in_blank_lines_line_endings_and_the_mark() {
    let theirs = "\u{feff}---\r\nid: a\r\n---\r\n\r\n\r\nFirst paragraph.\r\n\r\n\r\n\r\n## Heading\r\n\r\nLast one.\r\n\r\n\r\n";
    let ours = "---\nid: a\n---\n\nFirst paragraph.\n\n## Heading\n\nLast one.\n";
    assert_eq!(write(&parse(theirs)), ours);
}

#[test]
fn a_written_scene_is_a_short_yaml_block_and_plain_text() {
    let mut doc = parse("---\nid: a\ntitle: Dawn\n---\n\nThe **sun** rose.\n");
    doc.blocks.push(paragraph("Nothing else."));
    let saved = write(&doc);
    let lines: Vec<&str> = saved.lines().collect();
    assert_eq!(lines[..4], ["---", "id: a", "title: Dawn", "---"]);
    assert_eq!(lines[4], "");
    assert_eq!(&lines[5..], ["The **sun** rose.", "", "Nothing else."]);
}

// The block types.

#[test]
fn text_in_the_serializers_own_style_comes_back_byte_for_byte() {
    assert_unchanged(
        "---\nid: s1\ntitle: Test\n---\n\n\
         # Title\n\n\
         ## Smaller\n\n\
         ### Smallest\n\n\
         A paragraph with **bold**, *italic*, ~~struck~~ and ***both***.\n\
         It has a second line.\n\n\
         > A quote\n> over two lines.\n\n\
         - one\n- two\n  - inner\n    - innermost\n- three\n\n\
         3. third\n4. fourth\n\n\
         ---\n\n\
         After the break.\n",
    );
}

#[test]
fn a_list_is_one_run_of_items_with_depths() {
    let doc = parse("- a\n  - b\n    - c\n- d\n");
    let depths: Vec<u8> = doc
        .blocks
        .iter()
        .map(|block| match block.kind() {
            BlockKind::ListItem { depth, .. } => depth,
            other => panic!("not a list item: {other:?}"),
        })
        .collect();
    assert_eq!(depths, [0, 1, 2, 0]);
}

#[test]
fn marks_are_read_with_their_text_ranges() {
    let doc = parse("A **bold** and *it* ~~gone~~ ***all***\n");
    let block = &doc.blocks[0];
    assert_eq!(block.text(), "A bold and it gone all");
    let found: Vec<(&str, MarkFlags)> = block
        .marks()
        .iter()
        .map(|mark| (&block.text()[mark.range.clone()], mark.flags))
        .collect();
    assert_eq!(
        found,
        [
            ("bold", BOLD),
            ("it", ITALIC),
            ("gone", STRIKE),
            ("all", BOLD | ITALIC)
        ]
    );
}

#[test]
fn markdown_in_another_style_keeps_its_own_text_until_it_changes() {
    for text in [
        "A __bold__ word and _italic_ ones.\n",
        "Title\n=====\n",
        "Smaller\n-------\n",
        "# Title #\n",
        "***\n",
        "* star item\n* second\n",
        "+ plus item\n",
        "1) paren item\n",
        "1. one\n1. one again\n",
    ] {
        assert_unchanged(text);
    }
    let doc = parse("A __bold__ word.\n");
    assert_eq!(doc.blocks[0].marks()[0].flags, BOLD);
    assert_eq!(doc.blocks[0].text(), "A bold word.");
    let mut edited = doc.clone();
    let marks = edited.blocks[0].marks().to_vec();
    edited.blocks[0].set_text("A bold thing.", marks);
    assert_eq!(write(&edited), "A **bold** thing.\n");
}

#[test]
fn markdown_the_model_does_not_represent_is_kept_exactly() {
    for text in [
        "```rust\nlet x = 1;\n```\n",
        "    indented code\n",
        "<!-- a note to self -->\n",
        "<div>html</div>\n",
        "See [the page](http://example.com) now.\n",
        "![a picture](a.png)\n",
        "Some `code` inside.\n",
        "Line one  \nline two after a hard break.\n",
        "[a]: http://example.com\n\nText that follows.\n",
        "#### A fourth level\n",
        "> first\n>\n> second paragraph\n",
        "- loose one\n\n- loose two\n",
        "- a\n  - b\n    - c\n      - too deep\n",
        "- item\n\n  second paragraph of the item\n",
    ] {
        assert_unchanged(text);
    }
}

#[test]
fn raw_blocks_hold_their_source_and_the_blocks_around_them_stay_structured() {
    let doc = parse("Before.\n\n```\ncode\n```\n\nAfter.\n");
    assert_eq!(
        kinds(&doc),
        [
            BlockKind::Paragraph,
            BlockKind::RawPassthrough,
            BlockKind::Paragraph
        ]
    );
    assert_eq!(doc.blocks[1].text(), "```\ncode\n```");
}

#[test]
fn two_lists_in_a_row_are_not_merged() {
    assert_unchanged("- a\n- b\n\n<!-- split -->\n\n- c\n");
    let doc = parse("- a\n\n1. b\n");
    assert_eq!(write(&doc), "- a\n\n1. b\n");
}

// Text that looks like Markdown but is only text.

const TRICKY: &[&str] = &[
    "2 * 3 * 4",
    "a_b_c and _lead and trail_",
    "snake_case_name",
    "a `tick` and ``double``",
    "back\\slash and C:\\folder and end\\",
    "~wave~ and ~~two~~",
    "<b>not html</b> and <https://x.y>",
    "5 < 6 and 7 > 6",
    "Tom & Jerry and &amp; and &#35; and &copy;",
    "[TODO] a bracketed word",
    "[text](target) and [a][b] and [a]: b",
    "# not a heading",
    "#hashtag stays",
    "## two",
    "> not a quote",
    "- not a list",
    "+ not a list",
    "-5 degrees",
    "1. not a list",
    "12) not a list",
    "123456789. still a number",
    "1.5 is a number",
    "===",
    "---",
    "--",
    "***",
    "___",
    "first line\n# second line\n> third\n- fourth\n+ fifth\n1. sixth\n===\n---",
    "```fence```",
    "~~~",
    "unicode: caf\u{e9}, \u{65e5}\u{672c}\u{8a9e}, \u{1f600}",
    "ends with a hash #",
    "!not an image",
    "a | b | c",
];

#[test]
fn text_that_looks_like_markdown_survives_in_every_kind_of_block() {
    for text in TRICKY {
        let single_line = !text.contains('\n');
        let mut cases: Vec<(BlockKind, bool)> = vec![
            (BlockKind::Paragraph, true),
            (BlockKind::Blockquote, true),
            (
                BlockKind::ListItem {
                    ordered: false,
                    index: 0,
                    depth: 0,
                },
                true,
            ),
            (
                BlockKind::ListItem {
                    ordered: true,
                    index: 7,
                    depth: 0,
                },
                true,
            ),
        ];
        if single_line {
            cases.push((BlockKind::Heading(2), true));
        }
        for (kind, _) in cases {
            let doc = scene(vec![Block::new(BlockId(0), kind, *text)]);
            let saved = write(&doc);
            let back = parse(&saved);
            assert_eq!(back.blocks.len(), 1, "{kind:?} {text:?} became {saved:?}");
            assert_eq!(
                back.blocks[0].kind(),
                kind,
                "{kind:?} {text:?} in {saved:?}"
            );
            assert_eq!(back.blocks[0].text(), *text, "{kind:?} in {saved:?}");
            assert!(
                back.blocks[0].marks().is_empty(),
                "{kind:?} {text:?} in {saved:?}"
            );
            assert_eq!(write(&back), saved);
        }
    }
}

#[test]
fn marks_in_every_mix_survive_a_save() {
    let cases: Vec<Block> = vec![
        marked("bold", &[(0..4, BOLD)]),
        marked("italic", &[(0..6, ITALIC)]),
        marked("struck", &[(0..6, STRIKE)]),
        marked("all three", &[(0..9, BOLD | ITALIC | STRIKE)]),
        marked("a bold b", &[(2..6, BOLD)]),
        marked("one two", &[(0..3, BOLD), (4..7, ITALIC)]),
        marked("onetwo", &[(0..3, BOLD), (3..6, ITALIC)]),
        marked("onetwo", &[(0..3, BOLD), (3..6, BOLD | ITALIC)]),
        marked("x*y and z", &[(0..3, BOLD)]),
        marked(
            "caf\u{e9} \u{65e5}\u{672c}",
            &[(0..5, ITALIC), (6..12, BOLD)],
        ),
    ];
    for block in cases {
        let doc = scene(vec![block.clone()]);
        let saved = write(&doc);
        let back = parse(&saved);
        assert_eq!(back.blocks.len(), 1, "{saved:?}");
        assert_eq!(back.blocks[0].text(), block.text(), "{saved:?}");
        assert_eq!(back.blocks[0].marks(), block.marks(), "{saved:?}");
    }
}

#[test]
fn a_mix_markdown_cannot_write_keeps_the_words_and_drops_the_style() {
    let doc = scene(vec![marked(
        "abc",
        &[(0..1, BOLD), (1..2, BOLD | ITALIC), (2..3, ITALIC)],
    )]);
    let back = parse(&write(&doc));
    assert_eq!(back.blocks[0].text(), "abc");
}

#[test]
fn blanks_at_the_edge_of_a_marked_run_go_outside_the_delimiters() {
    let doc = scene(vec![marked("a bold  b", &[(1..7, BOLD)])]);
    let saved = write(&doc);
    assert_eq!(saved, "a **bold**  b\n");
    let back = parse(&saved);
    assert_eq!(back.blocks[0].text(), "a bold  b");
}

// Characters Markdown does not treat as blank.

/// Loading and saving twice gives `text` back both times, byte for byte.
fn survives_two_saves(text: &str) {
    let first = write(&parse(text));
    assert_eq!(first, text, "first save");
    let second = write(&parse(&first));
    assert_eq!(second, text, "second save");
}

#[test]
fn a_line_of_only_a_no_break_space_is_a_paragraph_not_a_blank_line() {
    for blank in ["\u{a0}", "\u{2003}", "\u{3000}"] {
        let text = format!("One.\n\n{blank}\n\nTwo.\n");
        let doc = parse(&text);
        assert_eq!(
            kinds(&doc),
            [
                BlockKind::Paragraph,
                BlockKind::Paragraph,
                BlockKind::Paragraph
            ],
            "{text:?}"
        );
        assert_eq!(doc.blocks[1].text(), blank);
        survives_two_saves(&text);
    }
}

#[test]
fn a_lone_no_break_space_paragraph_survives_two_saves() {
    survives_two_saves("\u{a0}\n");
    survives_two_saves("---\nid: a\n---\n\n\u{a0}\n");
}

#[test]
fn a_space_that_ends_a_paragraph_is_not_trimmed_when_markdown_keeps_it() {
    for text in [
        "Word\u{a0}\n",
        "\u{6bb5}\u{843d}\u{3002}\u{3000}\n",
        "Line one\u{a0}\nline two\u{3000}\n",
        "# Heading\u{a0}\n",
        "> Quote\u{2003}\n",
        "- item\u{a0}\n",
    ] {
        survives_two_saves(text);
    }
}

#[test]
fn a_no_break_space_after_the_opening_dashes_is_not_a_fence() {
    for text in ["---\u{a0}\nid: x\n---\n\nText\n", "---\u{2003}\nText\n"] {
        let doc = parse(text);
        assert!(doc.frontmatter.is_none(), "{text:?}");
        survives_two_saves(text);
    }
}

#[test]
fn a_no_break_space_at_the_edge_of_a_marked_run_is_kept() {
    // Markdown's flanking rules count it as a space, so it goes outside the
    // delimiters; the text itself must not change.
    let text = "x\u{a0}word\u{a0}y";
    let run = 1..text.len() - 1;
    let doc = scene(vec![marked(text, &[(run, BOLD)])]);
    let saved = write(&doc);
    let back = parse(&saved);
    assert_eq!(back.blocks[0].text(), text);
    survives_two_saves(&saved);
}

// A block that was changed is written from its new words, never from the
// source text it was read from.

#[test]
fn a_changed_block_is_written_from_its_new_words_not_its_old_source() {
    // The heading keeps its kind; the divider becomes a paragraph.
    let cases: [(&str, Option<BlockKind>, &str, &str); 3] = [
        ("Title\n=====\n", None, "New title", "# New title\n"),
        ("A __bold__ word.\n", None, "Other words.", "Other words.\n"),
        (
            "* * *\n",
            Some(BlockKind::Paragraph),
            "After the break.",
            "After the break.\n",
        ),
    ];
    for (source, new_kind, words, expected) in cases {
        let mut doc = parse(source);
        assert_eq!(write(&doc), source, "unchanged: {source:?}");
        if let Some(kind) = new_kind {
            doc.blocks[0].set_kind(kind);
        }
        doc.blocks[0].set_text(words, Vec::new());
        assert_eq!(write(&doc), expected, "changed: {source:?}");
    }
}

#[test]
fn a_block_changed_by_its_marks_or_kind_is_not_written_from_old_source() {
    let mut doc = parse("A __bold__ word.\n");
    doc.blocks[0].set_marks(Vec::new());
    assert_eq!(write(&doc), "A bold word.\n");

    let mut doc = parse("Title\n=====\n");
    doc.blocks[0].set_kind(BlockKind::Heading(2));
    assert_eq!(write(&doc), "## Title\n");
}

#[test]
fn changing_a_block_takes_a_new_larger_revision_each_time() {
    let mut doc = parse("A __bold__ word.\n");
    let block = &mut doc.blocks[0];
    assert_eq!(block.rev(), 0);
    block.set_text("New.", Vec::new());
    let after_text = block.rev();
    assert!(after_text > 0);
    block.set_marks(vec![Mark {
        range: 0..3,
        flags: BOLD,
    }]);
    let after_marks = block.rev();
    assert!(after_marks > after_text);
    block.set_kind(BlockKind::Blockquote);
    assert!(block.rev() > after_marks);
}

#[test]
fn a_clone_keeps_the_revision_and_two_edited_clones_never_share_one() {
    let mut doc = parse("One.\n");
    doc.blocks[0].set_text("Two.", Vec::new());
    let original = doc.blocks[0].clone();
    let untouched = original.clone();
    assert_eq!(untouched.rev(), original.rev());

    let mut left = original.clone();
    let mut right = original.clone();
    left.set_text("Left.", Vec::new());
    right.set_text("Right.", Vec::new());
    assert_ne!(left.rev(), right.rev());
    assert!(left.rev() > original.rev() && right.rev() > original.rev());
    assert!(!left.same_content(&right));
}

#[test]
fn blocks_changed_in_one_scene_never_share_a_revision() {
    let mut doc = parse("One.\n\nTwo.\n");
    doc.blocks[0].set_text("First.", Vec::new());
    doc.blocks[1].set_text("Second.", Vec::new());
    assert_ne!(doc.blocks[0].rev(), doc.blocks[1].rev());
}

#[test]
fn a_block_kept_from_before_an_edit_keeps_its_older_revision_and_text() {
    let mut doc = parse("Before.\n");
    let before = doc.blocks[0].clone();
    doc.blocks[0].set_text("After.", Vec::new());
    assert_eq!(before.rev(), 0);
    assert_eq!(before.text(), "Before.");
    assert!(doc.blocks[0].rev() > before.rev());
}

#[test]
fn setting_what_a_block_already_has_does_not_count_a_revision() {
    let mut doc = parse("A __bold__ word.\n");
    let block = &mut doc.blocks[0];
    let (text, marks, kind) = (
        block.text().to_owned(),
        block.marks().to_vec(),
        block.kind(),
    );
    block.set_text(text.clone(), marks.clone());
    block.set_marks(marks);
    block.set_kind(kind);
    assert_eq!(block.rev(), 0);
    // Nothing changed, so the style the file used is still written.
    assert_eq!(write(&doc), "A __bold__ word.\n");
}

#[test]
fn blocks_are_compared_by_their_content_without_the_kept_source() {
    let loaded = parse("A __bold__ word.\n");
    let built = marked("A bold word.", &[(2..6, BOLD)]);
    assert!(loaded.blocks[0].same_content(&built));
    assert_ne!(loaded.blocks[0], built, "== compares the whole block");
    let other = marked("A bold word.", &[(2..6, ITALIC)]);
    assert!(!loaded.blocks[0].same_content(&other));
    assert!(!loaded.blocks[0].same_content(&paragraph("A bold word.")));
}

// Spaces and tabs at the end of a line that carries words.

/// Loading and saving gives `expected` and saving that again changes nothing.
fn saved_as(text: &str, expected: &str) {
    let first = write(&parse(text));
    assert_eq!(first, expected, "first save of {text:?}");
    let second = write(&parse(&first));
    assert_eq!(second, expected, "second save of {text:?}");
}

#[test]
fn spaces_and_tabs_at_the_end_of_a_paragraph_are_kept() {
    for text in [
        "Para ends with one space \n\nNext.\n",
        "Para ends with two spaces  \n\nNext.\n",
        "Para ends with a tab\t\n\nNext.\n",
        "Para ends with a mix \t \n\nNext.\n",
        "Before.\n\nPara at the end  \n",
    ] {
        saved_as(text, text);
        let framed = format!("---\nid: a\n---\n\n{text}");
        saved_as(&framed, &framed);
    }
}

#[test]
fn spaces_and_tabs_at_the_end_of_a_heading_quote_or_list_item_are_kept() {
    for text in [
        "# Heading  \n\nNext.\n",
        "## Heading\t\n\nNext.\n",
        "### Heading \t\n",
        "> Quote line  \n\nNext.\n",
        "> Quote line\t\n",
        "- item  \n- item two\t\n",
        "1. one  \n2. two \n",
        "Intro.\n\n---  \n\nText.\n\n***\t\n",
    ] {
        saved_as(text, text);
        let framed = format!("---\nid: a\n---\n\n{text}");
        saved_as(&framed, &framed);
    }
}

#[test]
fn the_last_line_of_a_file_keeps_its_spaces_with_or_without_a_final_newline() {
    for line in [
        "Last line  ",
        "Last line\t",
        "# Last  ",
        "> Last \t",
        "- last  ",
    ] {
        saved_as(line, &format!("{line}\n"));
        saved_as(&format!("{line}\n"), &format!("{line}\n"));
        let framed = format!("---\nid: a\n---\n\n{line}");
        saved_as(&framed, &format!("{framed}\n"));
    }
}

#[test]
fn a_paragraph_with_a_hard_break_keeps_every_line_end() {
    for text in [
        "First line  \nsecond line  \n\nNext.\n",
        "First line  \nsecond line\t\n",
        "a  \nb \nc  \n",
    ] {
        saved_as(text, text);
        let framed = format!("---\nid: a\n---\n\n{text}");
        saved_as(&framed, &framed);
    }
    saved_as("a  \nb  ", "a  \nb  \n");
}

#[test]
fn a_block_that_was_changed_is_written_in_the_canonical_form() {
    let cases: [(&str, &str, &str); 4] = [
        ("Para  \n\nNext.\n", "Changed.", "Changed.\n\nNext.\n"),
        ("# Heading  \n", "New heading", "# New heading\n"),
        ("> Quote  \n", "New quote", "> New quote\n"),
        ("a  \nb  \n", "One line", "One line\n"),
    ];
    for (text, words, expected) in cases {
        let mut doc = parse(text);
        assert_eq!(write(&doc), text);
        doc.blocks[0].set_text(words, Vec::new());
        assert_eq!(write(&doc), expected, "{text:?}");
    }
}

#[test]
fn a_line_of_only_spaces_or_tabs_between_blocks_is_written_empty() {
    saved_as("One.\n \t \nTwo.\n", "One.\n\nTwo.\n");
    saved_as("One.\n\n   \n\t\nTwo.\n", "One.\n\nTwo.\n");
    saved_as("One.\n\nTwo.\n  \n", "One.\n\nTwo.\n");
}

#[test]
fn blanks_after_the_dashes_of_a_fence_are_written_as_plain_dashes() {
    saved_as(
        "---  \nid: x\n---\t\n\nText.\n",
        "---\nid: x\n---\n\nText.\n",
    );
}

// A byte-order mark at the start of a file, however many there are.

#[test]
fn every_mark_at_the_start_of_the_file_is_dropped_on_the_first_load() {
    saved_as("\u{feff}\u{feff}word", "word\n");
    saved_as("\n\u{feff}\u{200b}", "\u{200b}\n");
    saved_as("\u{feff}\n\u{feff}\n\u{feff}Text.\n", "Text.\n");
    // A mark anywhere else is the writer's text.
    saved_as("Text \u{feff}here.\n", "Text \u{feff}here.\n");
    saved_as(
        "---\nid: a\n---\n\n\u{feff}Text.\n",
        "---\nid: a\n---\n\n\u{feff}Text.\n",
    );
}

#[test]
fn a_scene_after_several_marks_has_its_frontmatter_on_the_first_load() {
    let text = "\u{feff}\u{feff}---\nid: x\n---\n\nText.\n";
    let doc = parse(text);
    assert_eq!(doc.id(), Some("x"));
    saved_as(text, "---\nid: x\n---\n\nText.\n");
}

#[test]
fn an_unclosed_fence_after_several_marks_is_damaged_on_the_first_load() {
    for text in ["\u{feff}\u{feff}---", "\u{feff}\u{feff}---\nid: x\n"] {
        assert!(
            matches!(SceneDoc::parse(text), Err(SceneError::Damaged(_))),
            "{text:?}"
        );
    }
}

// What follows a list: the parser's range for a list runs over blank-only
// lines and over the indentation of the next block, so the source of a list is
// cut at its last line that holds anything but spaces and tabs.

const LI: BlockKind = BlockKind::ListItem {
    ordered: false,
    index: 0,
    depth: 0,
};

fn item(ordered: bool, index: u64, depth: u8) -> BlockKind {
    BlockKind::ListItem {
        ordered,
        index,
        depth,
    }
}

#[test]
fn a_list_stays_a_list_whatever_blank_or_indented_line_follows_it() {
    let cases: [(&str, Vec<BlockKind>, &str); 8] = [
        ("- a\n\n c\n", vec![LI, BlockKind::Paragraph], "- a\n\n c\n"),
        ("- a\n\n \n", vec![LI], "- a\n"),
        (
            "- a\n\n\t\n\nnext\n",
            vec![LI, BlockKind::Paragraph],
            "- a\n\nnext\n",
        ),
        (
            "- a\n- b\n\n  \n# h\n",
            vec![LI, item(false, 1, 0), BlockKind::Heading(1)],
            "- a\n- b\n\n# h\n",
        ),
        (
            "1. a\n\n c\n",
            vec![item(true, 1, 0), BlockKind::Paragraph],
            "1. a\n\n c\n",
        ),
        (
            "1. a\n2. b\n \n\t\n  ",
            vec![item(true, 1, 0), item(true, 2, 0)],
            "1. a\n2. b\n",
        ),
        (
            "- a\n- b\n \n\t\n  ",
            vec![LI, item(false, 1, 0)],
            "- a\n- b\n",
        ),
        (
            "- a\n  - b\n\n c\n",
            vec![LI, item(false, 0, 1), BlockKind::Paragraph],
            "- a\n  - b\n\n c\n",
        ),
    ];
    for (text, expected_kinds, saved) in cases {
        let doc = parse(text);
        assert_eq!(kinds(&doc), expected_kinds, "{text:?}");
        saved_as(text, saved);
    }
}

#[test]
fn what_follows_a_list_keeps_its_own_indentation() {
    for (next, kind) in [
        (" c", BlockKind::Paragraph),
        ("  c", BlockKind::Paragraph),
        (" # h", BlockKind::Heading(1)),
        (" > q", BlockKind::Blockquote),
        (" ---", BlockKind::SceneDivider),
        (" ***", BlockKind::SceneDivider),
    ] {
        let text = format!("- a\n\n{next}\n");
        let doc = parse(&text);
        // Two spaces or more would continue the item, so that case is one list.
        if next.starts_with("  ") {
            assert_eq!(kinds(&doc), [BlockKind::RawPassthrough], "{text:?}");
        } else {
            assert_eq!(kinds(&doc), [LI, kind], "{text:?}");
        }
        saved_as(&text, &text);
    }
}

#[test]
fn a_list_that_is_not_in_the_canonical_style_is_raw_and_what_follows_is_not() {
    // Two spaces after the star: the writer puts one.
    let doc = parse("*  a\n\n c\n");
    assert_eq!(
        kinds(&doc),
        [BlockKind::RawPassthrough, BlockKind::Paragraph]
    );
    assert_eq!(doc.blocks[0].text(), "*  a");
    saved_as("*  a\n\n c\n", "*  a\n\n c\n");
    // Spaces at the end of an item's last line keep the list as it was written.
    let doc = parse("- a  \n\n c\n");
    assert_eq!(
        kinds(&doc),
        [BlockKind::RawPassthrough, BlockKind::Paragraph]
    );
    assert_eq!(doc.blocks[0].text(), "- a  ");
    saved_as("- a  \n\n c\n", "- a  \n\n c\n");
}

#[test]
fn an_item_with_a_second_paragraph_is_kept_as_one_raw_block() {
    // The model has no item with more than one paragraph.
    let text = "- a\n\n  second paragraph of the item\n\nAfter.\n";
    let doc = parse(text);
    assert_eq!(
        kinds(&doc),
        [BlockKind::RawPassthrough, BlockKind::Paragraph]
    );
    saved_as(text, text);
}

// Line endings: CRLF and a lone CR are line ends like LF.

#[test]
fn a_lone_carriage_return_is_read_as_a_line_end_and_the_first_save_is_final() {
    saved_as(
        "Line one\rline two\r\rNext.\n",
        "Line one\nline two\n\nNext.\n",
    );
    saved_as("Para a\r\rPara b\r", "Para a\n\nPara b\n");
    let framed = "---\rid: x\r---\r\rText.\r";
    assert_eq!(parse(framed).id(), Some("x"));
    saved_as(framed, "---\nid: x\n---\n\nText.\n");
    saved_as(
        "---\r\nid: x\n---\r\rOne.\r\n\n- a\r- b\r\r\n# h\n",
        "---\nid: x\n---\n\nOne.\n\n- a\n- b\n\n# h\n",
    );
}

// The start of the file.

#[test]
fn blank_lines_at_the_start_of_the_file_go_except_the_one_a_scene_break_needs() {
    saved_as("\nText.\n", "Text.\n");
    saved_as("\n\n\u{feff}Text.\n", "Text.\n");
    saved_as(" \n\t\n\nText.\n", "Text.\n");
    // A scene break on the first line would be read as frontmatter.
    saved_as("\n---\n\nText.\n", "\n---\n\nText.\n");
    saved_as("\n\n\n---\n\nText.\n", "\n---\n\nText.\n");
}

// Reserved keys.

const RESERVED: &str = "---\n\
id: s-7\n\
title: Night watch\n\
exclude_from_story: true\n\
ai_exclude: true\n\
ai_visibility: hidden\n\
known_by:\n- Mara\n- Joss\n\
observable_tells:\n  Mara: twists her ring\n\
exclude_from_recursion: false\n\
visual_caption: A harbour at dusk\n\
---\n\n\
The lamp was lit.\n";

#[test]
fn reserved_keys_survive_a_save() {
    let doc = parse(RESERVED);
    let before = doc.frontmatter.clone().expect("frontmatter").meta;
    for key in [
        "exclude_from_story",
        "ai_exclude",
        "ai_visibility",
        "known_by",
        "observable_tells",
        "exclude_from_recursion",
        "visual_caption",
    ] {
        assert!(before.extra.contains_key(key), "{key} was not read");
    }
    assert_eq!(write(&doc), RESERVED);

    // Also when the file's own keys change and the block is written afresh.
    let mut edited = doc.clone();
    edited.frontmatter.as_mut().expect("frontmatter").meta.title = Some("Late watch".into());
    let saved = write(&edited);
    let after = parse(&saved).frontmatter.expect("frontmatter").meta;
    assert_eq!(after.title.as_deref(), Some("Late watch"));
    assert_eq!(after.id, before.id);
    assert_eq!(after.extra, before.extra);
    assert!(saved.ends_with("\n\nThe lamp was lit.\n"));
}
