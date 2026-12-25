//! Scenes that were edited are written in a form that reads back.

use estel_core::{Block, BlockId, BlockKind, SceneDoc};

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
fn lists_of_the_same_kind_and_lists_in_other_styles_stay_source_text() {
    for file in [
        "- a\n\n- b\n",
        "- a\n\n* b\n",
        "1. a\n\n1) b\n",
        "- a\n\n1) b\n",
        "* a\n\n1. b\n",
    ] {
        let blocks = SceneDoc::parse(file).unwrap().blocks;
        assert!(
            blocks.iter().any(|b| b.kind() == BlockKind::RawPassthrough),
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
