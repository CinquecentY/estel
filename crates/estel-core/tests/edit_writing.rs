//! Scenes that were edited are written in a form that reads back.

use estel_core::{Block, BlockId, BlockKind, Mark, MarkFlags, SceneDoc};

fn save(blocks: Vec<Block>) -> String {
    SceneDoc {
        frontmatter: None,
        blocks,
    }
    .to_markdown()
    .expect("the scene is written")
}

fn block(id: u64, kind: BlockKind, text: &str) -> Block {
    Block::created(BlockId(id), kind, text.to_owned(), Vec::new())
}

fn item(id: u64, index: u64, depth: u8, text: &str) -> Block {
    block(
        id,
        BlockKind::ListItem {
            ordered: true,
            index,
            depth,
        },
        text,
    )
}

#[test]
fn a_scene_break_under_a_paragraph_stays_a_break() {
    let file = save(vec![
        block(0, BlockKind::Paragraph, "words"),
        block(1, BlockKind::SceneDivider, ""),
        block(2, BlockKind::Paragraph, "more"),
    ]);
    assert_eq!(file, "words\n\n---\n\nmore\n");
    let back = SceneDoc::parse(&file).unwrap();
    let kinds: Vec<BlockKind> = back.blocks.iter().map(Block::kind).collect();
    assert_eq!(
        kinds,
        [
            BlockKind::Paragraph,
            BlockKind::SceneDivider,
            BlockKind::Paragraph
        ]
    );
}

#[test]
fn an_empty_block_is_not_written() {
    let file = save(vec![
        block(0, BlockKind::Paragraph, "one"),
        block(1, BlockKind::Paragraph, ""),
        block(2, BlockKind::Paragraph, "two"),
    ]);
    assert_eq!(file, "one\n\ntwo\n");
}

#[test]
fn blanks_at_the_edges_of_a_line_are_not_written() {
    let file = save(vec![block(0, BlockKind::Paragraph, "  one \n  two  \n")]);
    assert_eq!(file, "one\ntwo\n");
}

#[test]
fn a_list_inside_an_item_starts_at_one_so_that_it_reads_as_a_list() {
    let file = save(vec![
        item(0, 1, 0, "top"),
        item(1, 2, 1, "inner"),
        item(2, 3, 1, "next"),
    ]);
    assert_eq!(file, "1. top\n   1. inner\n   2. next\n");
    let back = SceneDoc::parse(&file).unwrap();
    assert!(
        back.blocks
            .iter()
            .all(|b| matches!(b.kind(), BlockKind::ListItem { .. }))
    );
    assert_eq!(back.to_markdown().unwrap(), file);
}

#[test]
fn list_items_are_numbered_the_way_a_reader_numbers_them() {
    let file = save(vec![
        item(0, 4, 0, "four"),
        item(1, 9, 0, "five"),
        item(2, 1, 0, "six"),
    ]);
    assert_eq!(file, "4. four\n5. five\n6. six\n");
}

/// A paragraph whose text has `bold` marked.
fn bold(text: &str, bold: std::ops::Range<usize>) -> Block {
    use estel_core::{Mark, MarkFlags};
    let mut paragraph = block(0, BlockKind::Paragraph, "x");
    paragraph.set_text(
        text,
        vec![Mark {
            range: bold,
            flags: MarkFlags::BOLD,
        }],
    );
    paragraph
}

/// The bold text of a paragraph, as the file reads back.
fn bold_after_reload(file: &str) -> String {
    use estel_core::MarkFlags;
    let back = SceneDoc::parse(file).unwrap();
    let paragraph = &back.blocks[0];
    paragraph
        .marks()
        .iter()
        .filter(|mark| mark.flags.contains(MarkFlags::BOLD))
        .map(|mark| &paragraph.text()[mark.range.clone()])
        .collect()
}

#[test]
fn bold_that_ends_in_punctuation_before_a_letter_keeps_its_letters_bold() {
    let file = save(vec![bold("Wait!Then", 0..5)]);
    assert_eq!(file, "**Wait**!Then\n");
    assert_eq!(bold_after_reload(&file), "Wait");
}

#[test]
fn bold_that_starts_in_punctuation_after_a_letter_moves_only_its_start() {
    let file = save(vec![bold("x(note)", 1..7)]);
    assert_eq!(file, "x(**note)**\n");
    assert_eq!(bold_after_reload(&file), "note)");
}

#[test]
fn bold_in_brackets_between_letters_moves_both_edges() {
    let file = save(vec![bold("x(note)y", 1..7)]);
    assert_eq!(file, "x(**note**)y\n");
    assert_eq!(bold_after_reload(&file), "note");
}

#[test]
fn bold_in_brackets_before_a_letter_moves_only_as_far_as_it_must() {
    let file = save(vec![bold("(note)x", 0..6)]);
    assert_eq!(file, "**(note**)x\n");
    assert_eq!(bold_after_reload(&file), "(note");
}

#[test]
fn bold_in_quotes_before_a_letter_moves_only_as_far_as_it_must() {
    let file = save(vec![bold("He said \"stop\"now", 8..14)]);
    assert_eq!(file, "He said **\"stop**\"now\n");
    assert_eq!(bold_after_reload(&file), "\"stop");
}

#[test]
fn bold_that_is_nothing_but_punctuation_inside_a_word_is_lost() {
    let file = save(vec![bold("a!!b", 1..3)]);
    assert_eq!(file, "a!!b\n");
    assert_eq!(bold_after_reload(&file), "");
}

#[test]
fn a_backslash_in_the_text_before_a_mark_does_not_escape_its_delimiter() {
    let file = save(vec![bold("a\\b", 2..3)]);
    assert_eq!(bold_after_reload(&file), "b");
    assert_eq!(SceneDoc::parse(&file).unwrap().blocks[0].text(), "a\\b");
}

/// A scene of an edited raw block and a heading, a list item and a scene break
/// after it, as it reads back.
fn after_raw(source: &str) -> (String, Vec<Block>) {
    let file = save(vec![
        block(0, BlockKind::RawPassthrough, source),
        block(1, BlockKind::Heading(2), "After"),
        item(2, 1, 0, "item"),
        block(3, BlockKind::SceneDivider, ""),
        block(4, BlockKind::Paragraph, "end"),
    ]);
    let back = SceneDoc::parse(&file).unwrap().blocks;
    (file, back)
}

fn the_blocks_after_stay_what_they_were(source: &str) {
    let (file, back) = after_raw(source);
    let kinds: Vec<BlockKind> = back.iter().map(Block::kind).collect();
    let n = kinds.len();
    assert!(n >= 5, "{source:?} gives {kinds:?} in {file:?}");
    assert_eq!(
        kinds[n - 4..],
        [
            BlockKind::Heading(2),
            BlockKind::ListItem {
                ordered: true,
                index: 1,
                depth: 0
            },
            BlockKind::SceneDivider,
            BlockKind::Paragraph
        ],
        "{source:?} gives {file:?}"
    );
    assert!(
        back[0].text().starts_with(source.trim()),
        "the text stays: {source:?} gives {file:?}"
    );
}

#[test]
fn an_unclosed_fence_in_an_edited_raw_block_does_not_take_the_blocks_after_it() {
    the_blocks_after_stay_what_they_were("```\ncode");
    the_blocks_after_stay_what_they_were("~~~\ncode");
    the_blocks_after_stay_what_they_were("````\ncode\n```");
    the_blocks_after_stay_what_they_were("```\ncode\n``");
    the_blocks_after_stay_what_they_were("``` rust\n\nmore code");
    let (_, back) = after_raw("```\ncode");
    assert_eq!(back[0].text(), "```\ncode\n```");
}

#[test]
fn an_unclosed_html_block_that_runs_past_a_blank_line_is_closed() {
    for source in [
        "<!-- a note",
        "<!--\nnote\n\nmore",
        "<?x",
        "<![CDATA[ data",
        "<!DOCTYPE html",
        "<pre>\ntext",
        "<script>\nlet a",
        "<style>\nb {",
        "<textarea>\nfield",
    ] {
        the_blocks_after_stay_what_they_were(source);
    }
}

#[test]
fn a_raw_block_that_is_closed_gets_no_line_added() {
    let (file, back) = after_raw("```\ncode\n```");
    assert_eq!(back[0].text(), "```\ncode\n```", "{file:?}");
    let (_, back) = after_raw("<div>html</div>");
    assert_eq!(back[0].text(), "<div>html</div>");
}

#[test]
fn a_raw_block_that_was_not_edited_is_written_as_it_was() {
    let raw = Block::new(BlockId(0), BlockKind::RawPassthrough, "```\ncode");
    let file = save(vec![raw]);
    assert_eq!(file, "```\ncode\n");
}

fn bullet(id: u64, index: u64, depth: u8, text: &str) -> Block {
    block(
        id,
        BlockKind::ListItem {
            ordered: false,
            index,
            depth,
        },
        text,
    )
}

fn kinds_and_texts(file: &str) -> Vec<(BlockKind, String)> {
    SceneDoc::parse(file)
        .unwrap()
        .blocks
        .iter()
        .map(|b| (b.kind(), b.text().to_owned()))
        .collect()
}

#[test]
fn two_lists_with_an_empty_block_between_are_written_as_one_tight_list() {
    let file = save(vec![
        bullet(0, 0, 0, "a"),
        bullet(1, 1, 0, "b"),
        block(2, BlockKind::Paragraph, ""),
        bullet(3, 0, 0, "c"),
    ]);
    assert_eq!(file, "- a\n- b\n- c\n");
    assert!(
        kinds_and_texts(&file)
            .iter()
            .all(|(kind, _)| matches!(kind, BlockKind::ListItem { .. }))
    );
}

#[test]
fn two_numbered_lists_with_an_empty_block_between_are_numbered_on() {
    let file = save(vec![
        item(0, 1, 0, "a"),
        item(1, 2, 0, "b"),
        block(2, BlockKind::Paragraph, "  "),
        item(3, 1, 0, "c"),
    ]);
    assert_eq!(file, "1. a\n2. b\n3. c\n");
}

fn list_kinds(file: &str) -> Vec<(bool, u8, String)> {
    SceneDoc::parse(file)
        .unwrap()
        .blocks
        .iter()
        .map(|b| match b.kind() {
            BlockKind::ListItem { ordered, depth, .. } => (ordered, depth, b.text().to_owned()),
            other => panic!("{other:?} is not a list item in {file:?}"),
        })
        .collect()
}

#[test]
fn a_bullet_list_and_a_numbered_list_with_an_empty_block_between_stay_two_lists() {
    let file = save(vec![
        bullet(0, 0, 0, "a"),
        block(1, BlockKind::Paragraph, ""),
        item(2, 1, 0, "b"),
        bullet(3, 0, 1, "inner"),
    ]);
    assert_eq!(file, "- a\n\n1. b\n   - inner\n");
    assert_eq!(
        list_kinds(&file),
        [
            (false, 0, "a".to_owned()),
            (true, 0, "b".to_owned()),
            (false, 1, "inner".to_owned())
        ]
    );
}

#[test]
fn a_numbered_list_and_a_bullet_list_with_an_empty_block_between_stay_two_lists() {
    let file = save(vec![
        item(0, 3, 0, "a"),
        item(1, 4, 0, "b"),
        block(2, BlockKind::Paragraph, ""),
        bullet(3, 0, 0, "c"),
        bullet(4, 1, 0, "d"),
    ]);
    assert_eq!(file, "3. a\n4. b\n\n- c\n- d\n");
    assert_eq!(list_kinds(&file).len(), 4);
    assert!(
        list_kinds(&file)
            .iter()
            .take(2)
            .all(|(ordered, ..)| *ordered)
    );
    assert!(
        list_kinds(&file)
            .iter()
            .skip(2)
            .all(|(ordered, ..)| !*ordered)
    );
    // The same bytes again after a reload.
    assert_eq!(save(SceneDoc::parse(&file).unwrap().blocks), file);
}

#[test]
fn a_list_of_the_other_kind_straight_after_a_list_is_read_as_items() {
    for file in [
        "- a\n- b\n\n1. c\n2. d\n",
        "1. a\n2. b\n\n- c\n- d\n",
        "- a\n\n1. b\n\n- c\n",
        "5. a\n\n- b\n\n7. c\n",
    ] {
        let blocks = SceneDoc::parse(file).unwrap().blocks;
        assert!(
            blocks
                .iter()
                .all(|b| matches!(b.kind(), BlockKind::ListItem { .. })),
            "{file:?} gives {blocks:?}"
        );
        assert_eq!(save(blocks), file);
    }
}

#[test]
fn lists_of_the_same_kind_stay_source_text() {
    for file in ["- a\n\n- b\n", "- a\n\n* b\n", "1. a\n\n1) b\n"] {
        let blocks = SceneDoc::parse(file).unwrap().blocks;
        assert!(
            blocks.iter().any(|b| b.kind() == BlockKind::RawPassthrough),
            "{file:?} gives {blocks:?}"
        );
        assert_eq!(save(blocks), file);
    }
}

#[test]
fn a_list_of_the_other_kind_in_another_style_is_a_list_of_its_own() {
    for file in ["- a\n\n1) b\n", "* a\n\n1. b\n", "+ a\n\n1) b\n"] {
        let blocks = SceneDoc::parse(file).unwrap().blocks;
        assert!(
            blocks
                .iter()
                .all(|b| matches!(b.kind(), BlockKind::ListItem { .. })),
            "{file:?} gives {blocks:?}"
        );
        assert_eq!(save(blocks), file);
    }
}

#[test]
fn lists_with_a_block_that_has_words_between_stay_two_lists() {
    let file = save(vec![
        bullet(0, 0, 0, "a"),
        block(1, BlockKind::Paragraph, "words"),
        bullet(2, 0, 0, "b"),
    ]);
    assert_eq!(file, "- a\n\nwords\n\n- b\n");
}

#[test]
fn an_empty_list_item_is_written_as_an_item_and_keeps_the_depth_of_what_follows() {
    let file = save(vec![
        bullet(0, 0, 0, "a"),
        bullet(1, 1, 0, ""),
        bullet(2, 2, 0, "b"),
    ]);
    assert_eq!(file, "- a\n-\n- b\n");
    let back = kinds_and_texts(&file);
    assert_eq!(back.len(), 3);
    assert_eq!(back[1].1, "");

    let file = save(vec![
        bullet(0, 0, 0, "a"),
        bullet(1, 1, 0, ""),
        bullet(2, 0, 1, "child"),
    ]);
    assert_eq!(file, "- a\n-\n  - child\n");
    let back = kinds_and_texts(&file);
    assert_eq!(
        back[2].0,
        BlockKind::ListItem {
            ordered: false,
            index: 0,
            depth: 1
        }
    );

    let file = save(vec![item(0, 1, 0, ""), item(1, 2, 0, "b")]);
    assert_eq!(file, "1.\n2. b\n");
    assert_eq!(kinds_and_texts(&file).len(), 2);
}

#[test]
fn an_empty_item_right_under_its_parent_cannot_be_written_as_an_item() {
    // Its marker alone under the parent's line is read as part of that line.
    let file = save(vec![
        bullet(0, 0, 0, "a"),
        bullet(1, 0, 1, ""),
        bullet(2, 1, 1, "y"),
    ]);
    assert_eq!(file, "- a\n  - y\n");
}

fn saved_twice(blocks: Vec<Block>) -> (String, String) {
    let first = save(blocks);
    let second = save(SceneDoc::parse(&first).unwrap().blocks);
    (first, second)
}

#[test]
fn source_text_that_runs_on_into_the_source_before_it_is_written_the_same_twice() {
    // The second block starts with an indented line, which goes on with the
    // list above once a blank line is all that parts them.
    let (first, second) = saved_twice(vec![
        block(
            0,
            BlockKind::RawPassthrough,
            "1. one\n2. two\n   1. sub\n3```. <",
        ),
        block(1, BlockKind::RawPassthrough, "   - d\n- e"),
        block(2, BlockKind::Heading(1), "After"),
    ]);
    assert_eq!(first, second);
    assert!(first.ends_with("# After\n"), "{first:?}");
}

#[test]
fn a_scene_read_from_a_file_is_written_back_as_it_was_read() {
    let file = "1. one\n2. two\n   - d\n\n- e\n\n# After\n";
    assert_eq!(save(SceneDoc::parse(file).unwrap().blocks), file);
}

#[test]
fn what_stood_under_a_dropped_first_item_comes_one_level_up_and_nothing_else_moves() {
    let file = save(vec![
        bullet(0, 0, 0, "a"),
        bullet(1, 0, 1, ""),
        bullet(2, 0, 2, "y"),
        bullet(3, 1, 2, "w"),
        bullet(4, 1, 1, "z"),
        bullet(5, 1, 0, "b"),
    ]);
    assert_eq!(file, "- a\n  - y\n    - w\n  - z\n- b\n");
}

/// A paragraph with marks: each is a range of bytes and its flags (`b`, `i`,
/// `s` in any number).
fn marked(text: &str, marks: &[(std::ops::Range<usize>, &str)]) -> Block {
    use estel_core::{Mark, MarkFlags};
    let marks = marks
        .iter()
        .map(|(range, letters)| Mark {
            range: range.clone(),
            flags: letters
                .chars()
                .map(|letter| match letter {
                    'b' => MarkFlags::BOLD,
                    'i' => MarkFlags::ITALIC,
                    's' => MarkFlags::STRIKE,
                    other => panic!("no flag {other}"),
                })
                .fold(MarkFlags::NONE, |all, flag| all | flag),
        })
        .collect();
    let mut paragraph = block(0, BlockKind::Paragraph, "x");
    paragraph.set_text(text, marks);
    paragraph
}

/// What the file gives back as the flags of each character of the first block.
fn flags_after_reload(file: &str) -> Vec<(char, String)> {
    use estel_core::MarkFlags;
    let back = SceneDoc::parse(file).unwrap();
    let paragraph = &back.blocks[0];
    paragraph
        .text()
        .char_indices()
        .map(|(at, ch)| {
            let flags = paragraph
                .marks()
                .iter()
                .find(|mark| mark.range.contains(&at))
                .map_or(MarkFlags::NONE, |mark| mark.flags);
            let letters: String = [
                (MarkFlags::BOLD, 'b'),
                (MarkFlags::ITALIC, 'i'),
                (MarkFlags::STRIKE, 's'),
            ]
            .iter()
            .filter(|(flag, _)| flags.contains(*flag))
            .map(|(_, letter)| *letter)
            .collect();
            (ch, letters)
        })
        .collect()
}

fn letters(file: &str) -> String {
    flags_after_reload(file)
        .iter()
        .map(|(ch, flags)| format!("{ch}{flags}|"))
        .collect()
}

#[test]
fn two_marks_that_cannot_both_be_closed_keep_the_one_that_can() {
    // Italic and strike on the start of a word: `~~*quo*~~ted` cannot close
    // the strike and `*~~quo~~*ted` cannot close the italic.
    let file = save(vec![marked("quoted", &[(0..3, "is")])]);
    assert_eq!(file, "*quo*ted\n");
    assert_eq!(letters(&file), "qi|ui|oi|t|e|d|");
    // The same for bold and strike: the bold stays.
    let file = save(vec![marked("quoted", &[(0..3, "bs")])]);
    assert_eq!(letters(&file), "qb|ub|ob|t|e|d|");
}

#[test]
fn a_mark_is_kept_whole_when_some_order_of_delimiters_closes_it() {
    // Bold and italic over the start, bold over a word, then both again:
    // `***bo*word*th***` reads as something else, and so does the plain
    // order of the last run, but italic opened before bold carries all three.
    let file = save(vec![marked(
        "bowordth",
        &[(0..2, "bi"), (2..6, "b"), (6..8, "bi")],
    )]);
    assert_eq!(file, "***bo*word*****th***\n");
    assert_eq!(letters(&file), "bbi|obi|wb|ob|rb|db|tbi|hbi|");
    // Where the other order carries both, both stay.
    let file = save(vec![marked("abc", &[(0..3, "bi")])]);
    assert_eq!(file, "***abc***\n");
}

#[test]
fn marks_are_never_dropped_whole_when_one_of_them_can_be_written() {
    for flags in ["bi", "bs", "is", "bis"] {
        let file = save(vec![marked("quoted", &[(0..3, flags)])]);
        let kept: usize = flags_after_reload(&file)
            .iter()
            .filter(|(_, got)| !got.is_empty())
            .count();
        assert_eq!(kept, 3, "{flags}: {file:?}");
    }
}

#[test]
fn a_mark_is_not_narrowed_over_letters_to_keep_all_its_flags() {
    // Bold and strike on `ab c` of `ab cd`: the strike cannot close before a
    // letter, so it is the one that goes. The bold keeps every letter it had;
    // narrowing it to `ab` would keep both flags and lose the `c`.
    let file = save(vec![marked("ab cd", &[(0..4, "bs")])]);
    assert_eq!(file, "**ab c**d\n");
    assert_eq!(letters(&file), "ab|bb| b|cb|d|");
}

fn report(blocks: Vec<Block>) -> estel_core::Written {
    SceneDoc {
        frontmatter: None,
        blocks,
    }
    .to_markdown_report()
    .expect("the scene is written")
}

#[test]
fn a_text_that_needs_two_rounds_is_written_as_the_last_one_and_settles() {
    // A definition, then an indented line that is code after it and a
    // paragraph: reading the first round gives blocks that part differently.
    let source = "[r]: http://x\n    code\na";
    let written = report(vec![block(0, BlockKind::RawPassthrough, source)]);
    assert!(written.settled);
    assert_eq!(written.rounds, 2);
    assert_eq!(written.text, "[r]: http://x\n\n    code\n\na\n");
    // What it wrote is what a read and a write give again, in no round.
    let again = report(SceneDoc::parse(&written.text).unwrap().blocks);
    assert_eq!((again.rounds, again.text), (0, written.text));
}

#[test]
fn a_text_that_needs_more_rounds_than_it_is_given_says_it_did_not_settle() {
    let source = "[r]: http://x\n    code\na";
    let scene = SceneDoc {
        frontmatter: None,
        blocks: vec![block(0, BlockKind::RawPassthrough, source)],
    };
    // One round is not enough: the text is the one of the last round, and it
    // is not the text a second save writes.
    let short = scene.to_markdown_report_within(1).unwrap();
    assert!(!short.settled);
    assert_eq!(short.rounds, 1);
    let next = report(SceneDoc::parse(&short.text).unwrap().blocks);
    assert_ne!(next.text, short.text);
    // Two are, and then no round is left over to write.
    let enough = scene.to_markdown_report_within(2).unwrap();
    assert!(enough.settled);
    assert_eq!(enough.rounds, 2);
    assert_eq!(enough.text, next.text);
    // A scene that needs no round is settled with none allowed.
    let plain = SceneDoc {
        frontmatter: None,
        blocks: vec![block(0, BlockKind::Paragraph, "a")],
    };
    let none = plain.to_markdown_report_within(0).unwrap();
    assert!(none.settled);
    assert_eq!(none.rounds, 0);
}

#[test]
fn an_unedited_scene_and_a_scene_edited_in_ordinary_blocks_are_written_in_one_pass() {
    let file = "# Title\n\nA paragraph with *marks*.\n\n- a\n- b\n\n```\ncode\n```\n";
    let scene = SceneDoc::parse(file).unwrap();
    let unedited = report(scene.blocks.clone());
    assert_eq!((unedited.rounds, unedited.text.as_str()), (0, file));
    let edited = report(vec![
        block(0, BlockKind::Heading(2), "Edited"),
        block(1, BlockKind::Paragraph, "words & [brackets] here"),
        bullet(2, 0, 0, "item"),
        bullet(3, 0, 0, "item two"),
        block(4, BlockKind::Blockquote, "quoted"),
    ]);
    assert_eq!(edited.rounds, 0);
    assert!(edited.settled);
    // A raw block that was not edited stays out of the loop too.
    let mixed = report(
        SceneDoc::parse("```\ncode\n```\n\n[r]: http://x\n")
            .unwrap()
            .blocks,
    );
    assert_eq!(mixed.rounds, 0);
}

#[test]
fn an_edited_raw_block_is_written_character_for_character() {
    // A numbered list straight after bullets is read as items when it comes
    // out of a file, but source text that was typed is not turned into items
    // or numbered again: the writer keeps every character of it.
    let blocks = vec![
        bullet(0, 0, 0, "a"),
        bullet(1, 0, 0, "b"),
        block(2, BlockKind::RawPassthrough, "1. one\n2. two"),
    ];
    let file = save(blocks.clone());
    assert_eq!(file, "- a\n- b\n\n1. one\n2. two\n");
    // Saved again from what the file reads as, the bytes do not move.
    let again = save(SceneDoc::parse(&file).unwrap().blocks);
    assert_eq!(again, file);
}

#[test]
fn a_bracketed_word_that_a_definition_makes_a_link_is_written_as_text() {
    let file = save(vec![
        block(0, BlockKind::Paragraph, "see [ref] there"),
        block(1, BlockKind::RawPassthrough, "[ref]: http://example.com"),
        block(2, BlockKind::Paragraph, "see [other] too"),
    ]);
    assert_eq!(
        file,
        "see \\[ref] there\n\n[ref]: http://example.com\n\nsee [other] too\n"
    );
    let reread = SceneDoc::parse(&file).unwrap();
    assert_eq!(reread.blocks[0].kind(), BlockKind::Paragraph);
    assert_eq!(reread.blocks[0].text(), "see [ref] there");
    assert_eq!(save(reread.blocks), file);
}

#[test]
fn an_item_with_an_escaped_label_in_a_file_with_definitions_stays_an_item() {
    let file = "- \\[ref] task\n\n[ref]: http://example.com\n";
    let scene = SceneDoc::parse(file).unwrap();
    assert!(matches!(scene.blocks[0].kind(), BlockKind::ListItem { .. }));
    assert_eq!(scene.blocks[0].text(), "[ref] task");
    assert_eq!(save(scene.blocks), file);
    // A definition with no label defines nothing.
    let file = save(vec![
        bullet(0, 0, 0, "[ ] open"),
        block(1, BlockKind::RawPassthrough, "[]: http://example.com"),
    ]);
    assert!(file.starts_with("- [ ] open\n"), "{file:?}");
}

/// Whether the reader makes `typed` (a bracketed word) a link next to the
/// definition: asked of the reader itself.
fn the_reader_links(typed: &str, definition: &str) -> bool {
    use pulldown_cmark::{Event, Options, Parser, Tag};
    let source = format!("{typed}\n\n{definition}\n");
    Parser::new_ext(&source, Options::ENABLE_STRIKETHROUGH)
        .any(|event| matches!(event, Event::Start(Tag::Link { .. })))
}

/// Bracketed words and the definition they are set against: the reader
/// matches the label with white space and line breaks folded to one space,
/// trimmed at both ends, and the case folded.
const LABELS: [(&str, &str); 16] = [
    ("[\nref]", "[ref]: http://example.com"),
    ("[ref\n]", "[ref]: http://example.com"),
    ("[ref\nx]", "[ref x]: http://example.com"),
    ("[ref  \t  x]", "[ref x]: http://example.com"),
    ("[ ref ]", "[ref]: http://example.com"),
    ("[ref x]", "[ref \t\n x]: http://example.com"),
    ("[REF]", "[ref]: http://example.com"),
    ("[Ref]", "[ref]: http://example.com"),
    ("[ref]", "[REF]: http://example.com"),
    ("[\u{c4}rger]", "[\u{e4}rger]: http://example.com"),
    ("[STRASSE]", "[stra\u{df}e]: http://example.com"),
    ("[stra\u{df}e]", "[STRASSE]: http://example.com"),
    (
        "[\u{3a3}\u{391}\u{3a3}]",
        "[\u{3c3}\u{3b1}\u{3c2}]: http://example.com",
    ),
    // Not the same label for the reader.
    ("[refs]", "[ref]: http://example.com"),
    ("[ref\u{a0}x]", "[ref x]: http://example.com"),
    ("[ref\n\n x]", "[ref x]: http://example.com"),
];

#[test]
fn a_bracketed_word_is_compared_with_the_definitions_as_the_reader_matches_labels() {
    let mut escaped = 0;
    for (typed, definition) in LABELS {
        let links = the_reader_links(typed, definition);
        // The text of a block never holds a blank line.
        if typed.contains("\n\n") {
            continue;
        }
        let file = save(vec![
            block(0, BlockKind::Paragraph, typed),
            block(1, BlockKind::RawPassthrough, definition),
        ]);
        let want = if links {
            escaped += 1;
            format!("\\{typed}\n\n{definition}\n")
        } else {
            format!("{typed}\n\n{definition}\n")
        };
        assert_eq!(file, want, "{typed:?} against {definition:?}");
        let again = SceneDoc::parse(&file).unwrap();
        assert_eq!(again.blocks.len(), 2, "{file:?}");
        assert_eq!(again.blocks[0].kind(), BlockKind::Paragraph, "{file:?}");
        assert_eq!(again.blocks[0].text(), typed, "{file:?}");
        assert_eq!(save(again.blocks), file, "{file:?}");
    }
    assert!(escaped >= 12, "{escaped}");
}

/// What is compared with the definitions is the word as it is written, with
/// the delimiters of its marks and the backslashes before its characters, not
/// the word as it was typed.
#[test]
fn a_bracketed_word_is_compared_with_the_definitions_as_it_is_written() {
    // Bold over `ref` is written `[**ref**]`, which is a definition's label.
    let typed = block_with_marks(BlockKind::Paragraph, "[ref] x", &[(1..4, 1)]);
    let file = save(vec![
        typed,
        block(
            1,
            BlockKind::RawPassthrough,
            "[**ref**]: http://example.com",
        ),
    ]);
    let again = SceneDoc::parse(&file).unwrap();
    assert_eq!(again.blocks.len(), 2, "{file:?}");
    assert_eq!(again.blocks[0].kind(), BlockKind::Paragraph, "{file:?}");
    assert_eq!(again.blocks[0].text(), "[ref] x", "{file:?}");
    assert_eq!(again.blocks[0].marks().len(), 1, "{file:?}");
    assert_eq!(save(again.blocks), file, "{file:?}");
    // A backslash of the text is written twice, and the label has both.
    let file = save(vec![
        block(0, BlockKind::Paragraph, "[a\\]"),
        block(1, BlockKind::RawPassthrough, "[a\\\\]: http://example.com"),
    ]);
    let again = SceneDoc::parse(&file).unwrap();
    assert_eq!(again.blocks[0].kind(), BlockKind::Paragraph, "{file:?}");
    assert_eq!(again.blocks[0].text(), "[a\\]", "{file:?}");
    assert_eq!(save(again.blocks), file, "{file:?}");
}

#[test]
fn a_paragraph_that_was_not_edited_is_source_text_only_where_the_reader_makes_it_a_link() {
    for (typed, definition) in LABELS {
        if typed.contains("\n\n") {
            continue;
        }
        let file = format!("{typed}\n\n{definition}\n");
        let scene = SceneDoc::parse(&file).unwrap();
        let kind = if the_reader_links(typed, definition) {
            BlockKind::RawPassthrough
        } else {
            BlockKind::Paragraph
        };
        assert_eq!(scene.blocks[0].kind(), kind, "{file:?}");
        assert_eq!(save(scene.blocks), file, "{file:?}");
    }
}

const HEAD: &str = "---\nid: 0194e0d5-0000-7000-8000-000000000001\ntitle: T\n---\n\n";

/// The scene file of `body`, read, with the text of the block whose text is
/// `at` replaced by `with`, and written.
fn saved_after_editing(body: &str, at: &str, with: &str) -> String {
    let mut scene = SceneDoc::parse(&format!("{HEAD}{body}")).unwrap();
    let block = scene
        .blocks
        .iter_mut()
        .find(|block| block.text() == at)
        .unwrap_or_else(|| panic!("no block {at:?}"));
    block.set_text(with, Vec::new());
    scene.to_markdown().unwrap()
}

#[test]
fn a_line_in_a_code_block_that_looks_like_a_definition_defines_nothing() {
    // The two paragraphs are not edited, so they are written byte for byte.
    let body = "Text with [ref] bracket\n\n```\n[ref]: http://example.com\n```\n\n[ref] at start\n\nother\n";
    assert_eq!(
        saved_after_editing(body, "other", "other words"),
        format!("{HEAD}{}", body.replace("other\n", "other words\n"))
    );
}

#[test]
fn a_definition_that_is_not_one_for_the_reader_leaves_bracketed_words_alone() {
    let body = "[ref] at start\n\n[ref]:\n\nText with [ref] bracket\n\nother\n";
    assert_eq!(
        saved_after_editing(body, "other", "other words"),
        format!("{HEAD}{}", body.replace("other\n", "other words\n"))
    );
}

#[test]
fn bracketed_paragraphs_next_to_a_real_definition_keep_their_bytes_when_another_block_is_edited() {
    // The file defines `[ref]`, so the two paragraphs read as links and stay
    // source text: no backslash goes in front of their brackets.
    let body = "Text with [ref] bracket\n\n[ref]: http://example.com\n\n[ref] at start\n\nother\n";
    assert_eq!(
        saved_after_editing(body, "other", "other words"),
        format!("{HEAD}{}", body.replace("other\n", "other words\n"))
    );
    // And so does a bracketed paragraph that is edited itself nowhere near.
    let body = "[ref] at start\n\n[ref]: http://example.com\n\nplain\n\nText with [ref] bracket\n";
    assert_eq!(
        saved_after_editing(body, "plain", "plain words"),
        format!("{HEAD}{}", body.replace("plain\n", "plain words\n"))
    );
}

#[test]
fn a_paragraph_typed_with_a_bracketed_word_a_loaded_definition_defines_reads_back_as_typed() {
    let file = saved_after_editing(
        "[ref]: http://example.com\n\nother\n",
        "other",
        "see [ref] there",
    );
    assert_eq!(
        file,
        format!("{HEAD}[ref]: http://example.com\n\nsee \\[ref] there\n")
    );
    let reread = SceneDoc::parse(&file).unwrap();
    assert_eq!(reread.blocks[1].kind(), BlockKind::Paragraph);
    assert_eq!(reread.blocks[1].text(), "see [ref] there");
}

#[test]
fn a_paragraph_that_was_not_edited_keeps_its_bytes_when_a_definition_is_typed_elsewhere() {
    let mut scene = SceneDoc::parse(&format!("{HEAD}plain [ref] text\n\nother\n")).unwrap();
    scene.blocks[1] = block(7, BlockKind::RawPassthrough, "[ref]: http://example.com");
    let file = scene.to_markdown().unwrap();
    assert_eq!(
        file,
        format!("{HEAD}plain [ref] text\n\n[ref]: http://example.com\n")
    );
    // Read again, the file reads that paragraph as a link and keeps it as
    // source text: the same bytes, and nothing lost.
    assert_eq!(
        save(SceneDoc::parse(&file).unwrap().blocks),
        file[HEAD.len()..]
    );
}

#[test]
fn a_paragraph_that_was_not_edited_keeps_its_bytes_when_the_definition_is_deleted() {
    let body = "\\[ref] x\n\n[ref]: http://example.com\n\nother\n";
    let mut scene = SceneDoc::parse(&format!("{HEAD}{body}")).unwrap();
    assert_eq!(scene.blocks[0].kind(), BlockKind::Paragraph);
    scene.blocks.remove(1);
    assert_eq!(
        scene.to_markdown().unwrap(),
        format!("{HEAD}\\[ref] x\n\nother\n")
    );
}

fn kinds_read(file: &str) -> Vec<String> {
    SceneDoc::parse(file)
        .unwrap()
        .blocks
        .iter()
        .map(|b| match b.kind() {
            BlockKind::ListItem { ordered: true, .. } => "numbered".to_owned(),
            BlockKind::ListItem { .. } => "bullet".to_owned(),
            BlockKind::RawPassthrough => "source".to_owned(),
            other => format!("{other:?}"),
        })
        .collect()
}

#[test]
fn a_list_straight_after_a_list_that_was_source_text_is_source_text_too() {
    // The first list has blank lines between its items, which the writer
    // does not write, so it stays source text; the one after it is written
    // the writer's way but follows a list straight, and the writer would run
    // the two together if it turned this one into items.
    assert_eq!(kinds_read("* a\n\n* b\n\n- c\n- d\n"), ["source", "source"]);
    assert_eq!(
        kinds_read("1) a\n\n2) b\n\n1. c\n2. d\n"),
        ["source", "source"]
    );
}

#[test]
fn a_list_straight_after_a_list_of_the_same_kind_is_source_text() {
    for (file, kinds) in [
        ("- a\n- b\n\n+ c\n+ d\n", ["bullet", "bullet", "source"]),
        (
            "1. a\n2. b\n\n1) c\n2) d\n",
            ["numbered", "numbered", "source"],
        ),
        ("* a\n* b\n\n- c\n- d\n", ["bullet", "bullet", "source"]),
    ] {
        assert_eq!(kinds_read(file), kinds);
        assert_eq!(save(SceneDoc::parse(file).unwrap().blocks), file);
    }
}

#[test]
fn a_list_of_the_other_kind_straight_after_a_list_is_a_list_of_its_own() {
    assert_eq!(
        kinds_read("- a\n- b\n\n1. c\n2. d\n"),
        ["bullet", "bullet", "numbered", "numbered"]
    );
    assert_eq!(
        kinds_read("1. a\n2. b\n\n- c\n"),
        ["numbered", "numbered", "bullet"]
    );
}

#[test]
fn a_list_whose_marks_need_the_reader_to_be_written_is_still_a_list() {
    // Bold across a full stop that Markdown refuses to close after: the way
    // this is written is the one the writer finds with the reader, and a list
    // in that form is items, not source text.
    for file in ["- ***ac**.*\n", "- ***a**.*.\n"] {
        assert_eq!(kinds_read(file), ["bullet"], "{file:?}");
        assert_eq!(save(SceneDoc::parse(file).unwrap().blocks), file);
    }
}

// Marks inside a word, each case with the exact bytes and what reads back.

#[test]
fn italic_and_strike_on_the_start_of_a_word_keep_the_italic() {
    let file = save(vec![marked("quoted", &[(0..3, "is")])]);
    assert_eq!(file, "*quo*ted\n");
    assert_eq!(letters(&file), "qi|ui|oi|t|e|d|");
}

#[test]
fn bold_and_strike_on_the_start_of_a_word_keep_the_bold() {
    let file = save(vec![marked("abcdefghij", &[(0..3, "bs")])]);
    assert_eq!(file, "**abc**defghij\n");
    assert_eq!(letters(&file), "ab|bb|cb|d|e|f|g|h|i|j|");
}

#[test]
fn bold_and_strike_in_the_middle_of_a_word_keep_the_bold() {
    let file = save(vec![marked("abcdefghij", &[(3..6, "bs")])]);
    assert_eq!(file, "abc**def**ghij\n");
    assert_eq!(letters(&file), "a|b|c|db|eb|fb|g|h|i|j|");
}

#[test]
fn all_three_marks_in_the_middle_of_a_word_keep_bold_and_italic() {
    let file = save(vec![marked("abcdefghij", &[(3..6, "bis")])]);
    assert_eq!(file, "abc***def***ghij\n");
    assert_eq!(letters(&file), "a|b|c|dbi|ebi|fbi|g|h|i|j|");
}

#[test]
fn bold_and_strike_at_the_end_of_a_word_keep_both() {
    // The strike can close at the end of the word, after the bold.
    let file = save(vec![marked("abcdefghij", &[(7..10, "bs")])]);
    assert_eq!(file, "abcdefg~~**hij**~~\n");
    assert_eq!(letters(&file), "a|b|c|d|e|f|g|hbs|ibs|jbs|");
}

#[test]
fn bold_and_strike_then_italic_and_strike_keep_what_can_be_closed() {
    // The strike of the first run closes between the two runs; the strike of
    // the second has nothing to close before a letter.
    let file = save(vec![marked("abcdefghij", &[(0..3, "bs"), (3..6, "is")])]);
    assert_eq!(file, "~~**abc**~~*def*ghij\n");
    assert_eq!(letters(&file), "abs|bbs|cbs|di|ei|fi|g|h|i|j|");
}

#[test]
fn overlapping_bold_and_italic_lose_the_italic_that_no_delimiters_can_carry() {
    // Bold over 0 to 6 and italic over 3 to 9. The only text that reads back
    // with all of it needs runs of delimiters longer than the marks have, and
    // the writer does not write those: the italic of `ghi` goes, the rest
    // stays.
    let file = save(vec![marked(
        "abcdefghij",
        &[(0..3, "b"), (3..6, "bi"), (6..9, "i")],
    )]);
    assert_eq!(file, "**abc*def***ghij\n");
    assert_eq!(letters(&file), "ab|bb|cb|dbi|ebi|fbi|g|h|i|j|");
    assert!(!file.contains("****"), "{file:?}");
}

#[test]
fn the_writer_never_writes_more_delimiters_than_marks_have() {
    // A block with a hand's worth of touching marks: no run of delimiters is
    // longer than the delimiters of the marks that meet there.
    let file = save(vec![marked(
        "abcdefghij",
        &[
            (0..2, "bs"),
            (2..4, "is"),
            (4..6, "bi"),
            (6..8, "s"),
            (8..10, "bis"),
        ],
    )]);
    let longest = file
        .split(|ch| ch != '*' && ch != '~')
        .map(str::len)
        .max()
        .unwrap();
    assert!(longest <= 6, "{file:?}");
    // Every letter is in the file in its order.
    let word: String = file.chars().filter(char::is_ascii_alphabetic).collect();
    assert_eq!(word, "abcdefghij");
}

// Edited source text next to a list: every character of it is kept, and the
// digits and markers of the list and of the source are all still in the file.

fn count(file: &str, ch: char) -> usize {
    file.matches(ch).count()
}

#[test]
fn a_numbered_list_typed_after_bullets_keeps_its_numbers() {
    let file = save(vec![
        bullet(0, 0, 0, "a"),
        bullet(1, 1, 0, "b"),
        block(2, BlockKind::RawPassthrough, "2. two\n3. three"),
        block(3, BlockKind::Paragraph, "after"),
    ]);
    assert_eq!(file, "- a\n- b\n\n2. two\n3. three\n\nafter\n");
    // The digits 2 and 3 and the two markers of numbers are all there.
    assert_eq!((count(&file, '2'), count(&file, '3')), (1, 1));
    assert_eq!(count(&file, '.'), 2);
    assert_eq!(
        kinds_and_texts(&file)
            .iter()
            .map(|(_, text)| text.as_str())
            .collect::<Vec<_>>(),
        ["a", "b", "two", "three", "after"]
    );
}

#[test]
fn source_text_of_a_list_numbered_with_a_parenthesis_between_two_items_reads_as_a_list() {
    let file = save(vec![
        bullet(0, 0, 0, "a"),
        block(1, BlockKind::RawPassthrough, "1) x\n2) y"),
        bullet(2, 0, 0, "b"),
    ]);
    assert_eq!(file, "- a\n\n1) x\n2) y\n\n- b\n");
    assert_eq!((count(&file, ')'), count(&file, '-')), (2, 2));
    // The source text is a list of the other kind, and reads as one; the
    // items around it stay items.
    assert_eq!(
        kinds_read(&file),
        ["bullet", "numbered", "numbered", "bullet"]
    );
    let back = SceneDoc::parse(&file).unwrap();
    let texts: Vec<&str> = back.blocks.iter().map(Block::text).collect();
    assert_eq!(texts, ["a", "x", "y", "b"]);
    assert_eq!(save(back.blocks), file);
}

#[test]
fn an_indented_line_typed_after_a_list_goes_on_with_the_list() {
    let file = save(vec![
        bullet(0, 0, 0, "a"),
        block(1, BlockKind::RawPassthrough, "  indented"),
        block(2, BlockKind::Paragraph, "after"),
    ]);
    assert_eq!(file, "- a\n\n  indented\n\nafter\n");
    assert_eq!(count(&file, '-'), 1);
    let back = SceneDoc::parse(&file).unwrap();
    let texts: Vec<&str> = back.blocks.iter().map(Block::text).collect();
    assert_eq!(texts, ["- a\n\n  indented", "after"]);
}

#[test]
fn star_lists_typed_one_after_another_keep_every_star() {
    let file = save(vec![
        bullet(0, 0, 0, "a"),
        block(1, BlockKind::RawPassthrough, "* c\n* d"),
        block(2, BlockKind::RawPassthrough, "* e"),
    ]);
    assert_eq!(file, "- a\n\n* c\n* d\n\n* e\n");
    assert_eq!((count(&file, '*'), count(&file, '-')), (3, 1));
}

// A blank line where edited source text now reads as more than one block.

#[test]
fn source_text_that_reads_as_two_blocks_after_an_edit_gets_a_blank_line_between() {
    // `* c` and `* d` with a Y typed in front of the first.
    let file = save(vec![block(0, BlockKind::RawPassthrough, "Y* c\n* d")]);
    assert_eq!(file, "Y* c\n\n* d\n");
    // No character is changed or lost: only the blank line is new.
    assert_eq!(file.replace("\n\n", "\n"), "Y* c\n* d\n");
    let back = SceneDoc::parse(&file).unwrap();
    assert_eq!(back.blocks.len(), 2);
    assert_eq!(back.blocks[0].text(), "Y* c");
}

#[test]
fn no_blank_line_goes_inside_source_text_that_is_still_one_block() {
    for source in [
        // A fenced code block.
        "```\nY* c\n* d\n```",
        // An HTML block.
        "<div>\nY* c\n* d\n</div>",
        // A comment, whatever is inside it.
        "<!--\nY* c\n\n* d\n-->",
        // A table.
        "| a | b |\n|---|---|\n| Y* c | * d |",
    ] {
        let file = save(vec![block(0, BlockKind::RawPassthrough, source)]);
        assert_eq!(file, format!("{source}\n"), "{source:?}");
        assert_eq!(
            SceneDoc::parse(&file).unwrap().blocks.len(),
            1,
            "{source:?}"
        );
    }
}

#[test]
fn a_mark_that_needs_the_delimiters_in_the_other_order_is_carried_by_it() {
    // The strike of `y` closes only inside the italic: `*~~y~~*`. The first
    // order of its delimiters, `~~*y*~~`, does not read back, so the second
    // order is tried; and the bold and strike of the full stop go before it.
    let file = save(vec![marked("x.y(z)w", &[(1..2, "bs"), (2..3, "is")])]);
    assert_eq!(file, "x~~**.**~~*~~y~~*(z)w\n");
    assert_eq!(letters(&file), "x|.bs|yis|(|z|)|w|");
    let file = save(vec![marked("x.y(z)w", &[(1..2, "is"), (2..3, "bs")])]);
    assert_eq!(file, "x~~*.*~~**~~y~~**(z)w\n");
    assert_eq!(letters(&file), "x|.is|ybs|(|z|)|w|");
}

/// A word of 72 letters made of 36 pieces that overlap by one letter and carry
/// two marks each (bold and italic, italic and strike, strike and bold, in
/// turn), as a person can build it by keyboard.
fn a_word_of_overlapping_pieces() -> (String, Vec<(std::ops::Range<usize>, String)>) {
    let text: String = ('a'..='z').cycle().take(72).collect();
    let pair = |piece: usize| match piece % 3 {
        0 => "bi",
        1 => "is",
        _ => "sb",
    };
    let mut per: Vec<String> = vec![String::new(); 72];
    for piece in 0..36 {
        for letters in &mut per[2 * piece..(2 * piece + 3).min(72)] {
            for flag in pair(piece).chars() {
                if !letters.contains(flag) {
                    letters.push(flag);
                }
            }
        }
    }
    let mut runs: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    for (letter, flags) in per.iter().enumerate() {
        let mut sorted: Vec<char> = flags.chars().collect();
        sorted.sort_unstable();
        let flags: String = sorted.into_iter().collect();
        match runs.last_mut() {
            Some(last) if last.1 == flags => last.0.end = letter + 1,
            _ => runs.push((letter..letter + 1, flags)),
        }
    }
    (text, runs)
}

#[test]
fn a_word_of_many_overlapping_pieces_is_written_whole_with_the_best_found() {
    let (text, runs) = a_word_of_overlapping_pieces();
    let marks: Vec<(std::ops::Range<usize>, &str)> = runs
        .iter()
        .map(|(range, flags)| (range.clone(), flags.as_str()))
        .collect();
    let file = save(vec![marked(&text, &marks)]);
    // The writer stops asking the reader before it has the best choice for
    // all 36 pieces (up to 8 pieces every mark stays, from 9 one flag goes,
    // from 12 it stops searching): this is the choice it has when it stops.
    // It is not the best there is, and a person who sees it may ask for a
    // better one.
    assert_eq!(file, FILE_OF_OVERLAPPING_PIECES);
    // The text is whole, in order, and reads back as one paragraph.
    let back = SceneDoc::parse(&file).unwrap();
    assert_eq!(back.blocks.len(), 1);
    assert_eq!(back.blocks[0].text(), text);
    // Nothing appears that was not set: no letter has a flag it was not given,
    // and what is lost is only flags (58 of them).
    let set: Vec<String> = {
        let mut per = vec![String::new(); 72];
        for (range, flags) in &runs {
            for letter in range.clone() {
                per[letter] = flags.clone();
            }
        }
        per
    };
    let mut lost = 0;
    for (letter, wanted) in set.iter().enumerate() {
        let got = back.blocks[0]
            .marks()
            .iter()
            .find(|mark| mark.range.contains(&letter))
            .map_or(estel_core::MarkFlags::NONE, |mark| mark.flags);
        for (flag, name) in [
            (estel_core::MarkFlags::BOLD, 'b'),
            (estel_core::MarkFlags::ITALIC, 'i'),
            (estel_core::MarkFlags::STRIKE, 's'),
        ] {
            if got.contains(flag) {
                assert!(wanted.contains(name), "letter {letter} has {name}");
            } else if wanted.contains(name) {
                lost += 1;
            }
        }
    }
    assert_eq!(lost, 58);
    // A second save writes the same bytes.
    assert_eq!(save(back.blocks), file);
}
const FILE_OF_OVERLAPPING_PIECES: &str = "***abc****d****e***~~f~~***ghi****j****k***~~l~~***mno****p****q***~~r~~***stu****v****w***~~x~~***yza****b****c***~~d~~***efg****h****i***~~j~~***klm****n****o***~~p~~***qrs****t****u***~~v~~***wxy****z****a***~~b~~***cde****f****g***~~h~~***ijk****l****m***~~n~~***opq****r****s***~~**t**~~\n";

#[test]
fn a_heading_with_many_touching_marks_tries_every_edge_of_the_marks_it_has_to_narrow() {
    // Eight marks in a row, the last ones on punctuation: the ways to pull
    // their edges in are many, and the strike on the Arabic letter is one
    // that no pulling in is needed for.
    let text = " hea\u{645}\u{631}\u{62d}\u{628}\u{627}in**=1```[x](y)\u{1f44d}<. ==";
    let mut heading = Block::created(
        BlockId(1),
        BlockKind::Heading(2),
        text.to_owned(),
        marked(
            text,
            &[
                (4..10, "i"),
                (10..12, "is"),
                (12..14, "i"),
                (14..15, "bi"),
                (15..18, "is"),
                (18..20, "i"),
                (20..27, "bi"),
                (27..34, "b"),
            ],
        )
        .marks()
        .to_vec(),
    );
    heading.set_text(text, heading.marks().to_vec());
    let file = save(vec![heading]);
    let flags = letters(&file);
    assert!(flags.contains("\u{628}is|"), "{file:?} {flags}");
}

/// Marks for the tests below: a bit mask of bold, italic and strike.
fn flags(bits: u8) -> MarkFlags {
    let mut flags = MarkFlags::NONE;
    for (bit, flag) in [
        (1, MarkFlags::BOLD),
        (2, MarkFlags::ITALIC),
        (4, MarkFlags::STRIKE),
    ] {
        if bits & bit != 0 {
            flags = flags | flag;
        }
    }
    flags
}

fn block_with_marks(kind: BlockKind, text: &str, marks: &[(std::ops::Range<usize>, u8)]) -> Block {
    let marks = marks
        .iter()
        .map(|(range, bits)| Mark {
            range: range.clone(),
            flags: flags(*bits),
        })
        .collect();
    Block::created(BlockId(1), kind, text.to_owned(), marks)
}

/// A list item whose marks cannot all be written is still a list item after a
/// reload, and the second save is the first: what is written is the way the
/// marks that are carried are written, so that a reader writing them again
/// gives the same text (a list that is not written as it reads is source text).
#[test]
fn a_list_item_that_loses_a_mark_stays_a_list_item_and_writes_the_same_again() {
    let text = "a\nb# not a headingboth sem_\na----~~";
    let marks = [
        (12..13, 2),
        (13..14, 3),
        (14..18, 1),
        (18..22, 3),
        (23..27, 1),
    ];
    let kind = BlockKind::ListItem {
        ordered: false,
        index: 0,
        depth: 0,
    };
    let file = save(vec![block_with_marks(kind, text, &marks)]);
    assert_eq!(
        file,
        "- a\n  b# not a he***a*ding*****both*** **sem\\_**\n  a----\\~\\~\n"
    );
    let back = SceneDoc::parse(&file).unwrap();
    assert_eq!(back.blocks.len(), 1);
    assert_eq!(back.blocks[0].kind(), kind);
    assert_eq!(back.blocks[0].text(), text);
    // The italic of the first marked letter is the loss; the rest stay.
    let kept: Vec<(std::ops::Range<usize>, MarkFlags)> = back.blocks[0]
        .marks()
        .iter()
        .map(|m| (m.range.clone(), m.flags))
        .collect();
    let wanted: Vec<(std::ops::Range<usize>, MarkFlags)> = marks[1..]
        .iter()
        .map(|(range, bits)| (range.clone(), flags(*bits)))
        .collect();
    assert_eq!(kept, wanted);
    assert_eq!(back.to_markdown().unwrap(), file);
    // The same words as a paragraph.
    let file = save(vec![block_with_marks(BlockKind::Paragraph, text, &marks)]);
    assert_eq!(
        file,
        "a\nb# not a he***a*ding*****both*** **sem\\_**\na----\\~\\~\n"
    );
}

/// The writer fits each run of touching marks on its own, after the runs
/// before it. A mark that would read back only together with the delimiters of
/// another run (a later one, or one across a space or a line break) is lost on
/// its run, and the run's other marks stay. These three blocks are the
/// smallest known: each is written as below today, and a writer that carries
/// every mark makes these fail, which is the day to change them.
#[test]
fn a_mark_that_only_the_delimiters_of_another_run_could_carry_is_lost() {
    // (text, marks, the file, the marks read back)
    #[allow(clippy::type_complexity)]
    let cases: [(
        &str,
        &[(std::ops::Range<usize>, u8)],
        &str,
        &[(std::ops::Range<usize>, u8)],
    ); 3] = [
        // Bold on `d` is lost; `*w****r*d\n*c***` would carry all.
        (
            "wrd\nc",
            &[(0..1, 2), (1..2, 3), (2..4, 1), (4..5, 3)],
            "*w****r***d\n***c***\n",
            &[(0..1, 2), (1..2, 3), (4..5, 3)],
        ),
        // Italic on `c` is lost.
        (
            "abc\nde",
            &[(0..1, 1), (1..2, 3), (2..5, 2), (5..6, 1)],
            "**a*b***c\n*d***e**\n",
            &[(0..1, 1), (1..2, 3), (4..5, 2), (5..6, 1)],
        ),
        // No line break at all: bold on `c` is lost;
        // `*a****b*c*****d*** **e*****f***` would carry all.
        (
            "abcd ef",
            &[
                (0..1, 2),
                (1..2, 3),
                (2..3, 1),
                (3..4, 3),
                (5..6, 1),
                (6..7, 3),
            ],
            "*a****b***c***d*** **e*f***\n",
            &[(0..1, 2), (1..2, 3), (3..4, 3), (5..6, 1), (6..7, 3)],
        ),
    ];
    for (text, marks, file, kept) in cases {
        let written = save(vec![block_with_marks(BlockKind::Paragraph, text, marks)]);
        assert_eq!(written, file, "{text:?}");
        let back = SceneDoc::parse(&written).unwrap();
        assert_eq!(back.blocks.len(), 1, "{text:?}");
        assert_eq!(back.blocks[0].text(), text, "{text:?}");
        let read: Vec<(std::ops::Range<usize>, MarkFlags)> = back.blocks[0]
            .marks()
            .iter()
            .map(|m| (m.range.clone(), m.flags))
            .collect();
        let wanted: Vec<(std::ops::Range<usize>, MarkFlags)> = kept
            .iter()
            .map(|(range, bits)| (range.clone(), flags(*bits)))
            .collect();
        assert_eq!(read, wanted, "{text:?}");
        assert_eq!(back.to_markdown().unwrap(), written, "{text:?}");
    }
}

/// Five marks on one line whose italic on `t` could be read only with the
/// delimiters of the line after it: the writer does not write longer
/// delimiters to force it, writes what carries the other marks, and the text
/// is whole.
#[test]
fn a_mark_that_only_a_later_lines_delimiters_could_carry_is_lost_on_its_run() {
    // Flags: bold 1, italic 2, strike 4.
    let marks = [
        (0..1, 1),
        (1..3, 3),
        (3..4, 2),
        (4..5, 7),
        (5..6, 6),
        (7..9, 2),
        (9..10, 3),
    ];
    let quote = block_with_marks(BlockKind::Blockquote, "quoted\noveline", &marks);
    let file = save(vec![quote]);
    assert_eq!(file, "> **q*uo***t~~***e****d*~~\n> *ov****e***line\n");
    let again = SceneDoc::parse(&file).unwrap();
    assert_eq!(again.blocks.len(), 1);
    assert_eq!(again.blocks[0].kind(), BlockKind::Blockquote);
    assert_eq!(again.blocks[0].text(), "quoted\noveline");
    // The italic of `t` is the loss; every other mark is kept.
    let kept: Vec<(std::ops::Range<usize>, u8)> = vec![
        (0..1, 1),
        (1..3, 3),
        (4..5, 7),
        (5..6, 6),
        (7..9, 2),
        (9..10, 3),
    ];
    let got: Vec<(std::ops::Range<usize>, u8)> = again.blocks[0]
        .marks()
        .iter()
        .map(|mark| {
            let bits = [
                (MarkFlags::BOLD, 1),
                (MarkFlags::ITALIC, 2),
                (MarkFlags::STRIKE, 4),
            ]
            .iter()
            .filter(|(flag, _)| mark.flags.contains(*flag))
            .map(|(_, bit)| bit)
            .sum();
            (mark.range.clone(), bits)
        })
        .collect();
    assert_eq!(got, kept);
    // Saved again from what the file reads as, the bytes do not move.
    assert_eq!(save(again.blocks), file);
}

// Lists written with a star, a plus or a number and a parenthesis.

/// Each block read from `file` as its kind, depth and text.
fn items_read(file: &str) -> Vec<String> {
    SceneDoc::parse(file)
        .unwrap()
        .blocks
        .iter()
        .map(|b| match b.kind() {
            BlockKind::ListItem {
                ordered: true,
                depth,
                ..
            } => format!("numbered {depth} {}", b.text()),
            BlockKind::ListItem { depth, .. } => format!("bullet {depth} {}", b.text()),
            BlockKind::RawPassthrough => format!("source {}", b.text()),
            other => format!("{other:?} {}", b.text()),
        })
        .collect()
}

/// `blocks` with the edit applied.
fn edited(mut blocks: Vec<Block>, edit: Option<estel_core::edit::Edit>) -> Vec<Block> {
    edit.expect("an edit")
        .change
        .apply(&mut blocks)
        .expect("the edit applies");
    blocks
}

fn caret(index: usize, byte: usize) -> estel_core::edit::Selection {
    estel_core::edit::Selection::caret(estel_core::edit::Point { index, byte })
}

/// Writes `blocks`, reads the file and writes it again: both files must be
/// the same bytes.
fn save_twice(blocks: Vec<Block>) -> String {
    let file = save(blocks);
    let again = save(SceneDoc::parse(&file).unwrap().blocks);
    assert_eq!(again, file, "save, reload, save");
    file
}

#[test]
fn lists_written_with_a_star_a_plus_or_a_parenthesis_load_as_lists() {
    for (file, read) in [
        ("* a\n* b\n", vec!["bullet 0 a", "bullet 0 b"]),
        ("+ a\n+ b\n", vec!["bullet 0 a", "bullet 0 b"]),
        ("1) a\n2) b\n", vec!["numbered 0 a", "numbered 0 b"]),
        (
            "* a\n  + b\n    * c\n* d\n",
            vec!["bullet 0 a", "bullet 1 b", "bullet 2 c", "bullet 0 d"],
        ),
        (
            "1) a\n   * b\n2) c\n",
            vec!["numbered 0 a", "bullet 1 b", "numbered 0 c"],
        ),
        ("- a\n  * b\n", vec!["bullet 0 a", "bullet 1 b"]),
        (
            "Before.\n\n* a **bold** word\n* b\n\nAfter.\n",
            vec![
                "Paragraph Before.",
                "bullet 0 a bold word",
                "bullet 0 b",
                "Paragraph After.",
            ],
        ),
    ] {
        assert_eq!(items_read(file), read, "{file:?}");
        // Unedited, the list is written back byte for byte.
        assert_eq!(save(SceneDoc::parse(file).unwrap().blocks), file);
    }
}

#[test]
fn a_list_of_the_same_kind_with_another_sign_after_a_list_stays_source_text() {
    for (file, read) in [
        ("* a\n\n+ b\n", vec!["bullet 0 a", "source + b"]),
        ("* a\n+ b\n", vec!["bullet 0 a", "source + b"]),
        ("1) a\n\n1. b\n", vec!["numbered 0 a", "source 1. b"]),
        (
            "* a\n* b\n\n1) c\n2) d\n",
            vec!["bullet 0 a", "bullet 0 b", "numbered 0 c", "numbered 0 d"],
        ),
    ] {
        assert_eq!(items_read(file), read, "{file:?}");
        let blocks = SceneDoc::parse(file).unwrap().blocks;
        // Written again, no character goes, and the bytes settle.
        let written = save_twice(blocks);
        assert_eq!(written.replace("\n\n", "\n"), file.replace("\n\n", "\n"));
    }
}

#[test]
fn an_edited_list_keeps_its_own_sign() {
    let file = "Intro.\n\n* a\n* b\n\nEnd.\n";
    let blocks = SceneDoc::parse(file).unwrap().blocks;
    // Words typed at the end of the second item, then a new item after it.
    let blocks = edited(
        blocks.clone(),
        estel_core::edit::splice(&blocks, caret(2, 1), "ee", None),
    );
    assert_eq!(save_twice(blocks.clone()), "Intro.\n\n* a\n* bee\n\nEnd.\n");
    let blocks = edited(
        blocks.clone(),
        estel_core::edit::enter(&blocks, caret(2, 3)),
    );
    let blocks = edited(
        blocks.clone(),
        estel_core::edit::splice(&blocks, caret(3, 0), "c", None),
    );
    assert_eq!(
        save_twice(blocks.clone()),
        "Intro.\n\n* a\n* bee\n* c\n\nEnd.\n"
    );
    // Nested one level down, the new item takes the sign of the list it
    // joins at its depth.
    let blocks = edited(
        blocks.clone(),
        estel_core::edit::indent(&blocks, caret(3, 0)),
    );
    assert_eq!(save_twice(blocks), "Intro.\n\n* a\n* bee\n  * c\n\nEnd.\n");

    let file = "1) one\n2) two\n";
    let blocks = SceneDoc::parse(file).unwrap().blocks;
    let blocks = edited(
        blocks.clone(),
        estel_core::edit::enter(&blocks, caret(1, 3)),
    );
    let blocks = edited(
        blocks.clone(),
        estel_core::edit::splice(&blocks, caret(2, 0), "three", None),
    );
    assert_eq!(save_twice(blocks), "1) one\n2) two\n3) three\n");

    let file = "+ plus\n";
    let blocks = SceneDoc::parse(file).unwrap().blocks;
    let blocks = edited(
        blocks.clone(),
        estel_core::edit::splice(&blocks, caret(0, 0), "a ", None),
    );
    assert_eq!(save_twice(blocks), "+ a plus\n");
}

#[test]
fn a_new_list_typed_in_estel_uses_a_hyphen_and_a_full_stop() {
    let mut blocks = SceneDoc::parse("* a\n\nwords\n").unwrap().blocks;
    blocks.push(bullet(10, 0, 0, "new"));
    blocks.push(block(11, BlockKind::Paragraph, "more"));
    blocks.push(item(12, 1, 0, "first"));
    assert_eq!(
        save_twice(blocks),
        "* a\n\nwords\n\n- new\n\nmore\n\n1. first\n"
    );
}

#[test]
fn lists_with_an_emptied_block_between_are_one_list_with_the_first_sign() {
    let file = "* a\n\nmid\n\n+ b\n";
    let blocks = SceneDoc::parse(file).unwrap().blocks;
    let blocks = edited(
        blocks.clone(),
        estel_core::edit::splice(
            &blocks,
            estel_core::edit::Selection {
                anchor: estel_core::edit::Point { index: 1, byte: 0 },
                head: estel_core::edit::Point { index: 1, byte: 3 },
            },
            "",
            None,
        ),
    );
    // They are one list now, as two lists of Estel's are, and the list is
    // written with the sign of its first item.
    assert_eq!(save_twice(blocks), "* a\n* b\n");
    // With the same sign too.
    let file = "* a\n\nmid\n\n* b\n";
    let blocks = SceneDoc::parse(file).unwrap().blocks;
    let blocks = edited(
        blocks.clone(),
        estel_core::edit::splice(
            &blocks,
            estel_core::edit::Selection {
                anchor: estel_core::edit::Point { index: 1, byte: 0 },
                head: estel_core::edit::Point { index: 1, byte: 3 },
            },
            "",
            None,
        ),
    );
    assert_eq!(save_twice(blocks), "* a\n* b\n");
}

#[test]
fn a_list_with_blank_lines_between_its_items_stays_source_text() {
    for file in ["* a\n\n* b\n", "- a\n\n- b\n", "1) a\n\n2) b\n"] {
        assert!(
            items_read(file)
                .iter()
                .all(|read| read.starts_with("source")),
            "{file:?}"
        );
        assert_eq!(save(SceneDoc::parse(file).unwrap().blocks), file);
    }
}

#[test]
fn an_item_that_leaves_its_list_forgets_the_sign() {
    let bullet_kind = BlockKind::ListItem {
        ordered: false,
        index: 0,
        depth: 0,
    };
    let mut block = SceneDoc::parse("* a\n").unwrap().blocks.remove(0);
    assert_eq!(block.list_sign(), Some('*'));
    block.set_kind(BlockKind::ListItem {
        ordered: false,
        index: 0,
        depth: 1,
    });
    assert_eq!(
        block.list_sign(),
        Some('*'),
        "indented, it is still an item"
    );
    block.set_kind(BlockKind::Paragraph);
    block.set_kind(bullet_kind);
    assert_eq!(block.list_sign(), None);
    assert_eq!(save(vec![block]), "- a\n");
}

#[test]
fn a_new_bullet_list_before_lists_of_other_signs_is_written_with_a_hyphen() {
    let mut blocks = SceneDoc::parse("1) b\n\n* c\n").unwrap().blocks;
    blocks.insert(0, bullet(10, 0, 0, "a"));
    assert_eq!(save_twice(blocks), "- a\n\n1) b\n\n* c\n");
}

#[test]
fn a_bullet_toggled_inside_a_nested_numbered_list_never_mixes_the_signs() {
    let file = "1. a\n   1) b\n   2) c\n2. d\n";
    for toggled in [1, 2] {
        let mut blocks = SceneDoc::parse(file).unwrap().blocks;
        blocks[toggled].set_kind(BlockKind::ListItem {
            ordered: false,
            index: 0,
            depth: 1,
        });
        let written = save_twice(blocks);
        for mixed in ["1* ", "1- ", "2* ", "2- ", ".) ", ")) "] {
            assert!(!written.contains(mixed), "{written:?}");
        }
        for word in ['a', 'b', 'c', 'd'] {
            assert_eq!(count(&written, word), 1, "{written:?}");
        }
    }
}

#[test]
fn an_item_flipped_between_bullet_and_numbered_has_no_sign() {
    let mut bullet = SceneDoc::parse("* a\n").unwrap().blocks.remove(0);
    bullet.set_kind(BlockKind::ListItem {
        ordered: true,
        index: 1,
        depth: 0,
    });
    assert_eq!(bullet.list_sign(), None);
    assert_eq!(save(vec![bullet]), "1. a\n");

    let mut numbered = SceneDoc::parse("1) a\n").unwrap().blocks.remove(0);
    numbered.set_kind(BlockKind::ListItem {
        ordered: false,
        index: 0,
        depth: 0,
    });
    assert_eq!(numbered.list_sign(), None);
    assert_eq!(save(vec![numbered.clone()]), "- a\n");
    // Flipped back, it is an item an edit made.
    numbered.set_kind(BlockKind::ListItem {
        ordered: true,
        index: 1,
        depth: 0,
    });
    assert_eq!(numbered.list_sign(), None);
    assert_eq!(save(vec![numbered]), "1. a\n");
}

#[test]
fn a_nested_numbered_list_keeps_its_sign_when_the_item_above_it_is_deleted() {
    let mut blocks = SceneDoc::parse("* a\n  1) b\n  2) c\n* d\n")
        .unwrap()
        .blocks;
    blocks.remove(0);
    let written = save_twice(blocks);
    assert_eq!(count(&written, ')'), 2, "{written:?}");
    assert!(!written.contains('.'), "{written:?}");
    for word in ['b', 'c', 'd'] {
        assert_eq!(count(&written, word), 1, "{written:?}");
    }
}
