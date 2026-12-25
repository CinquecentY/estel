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

#[test]
fn a_bullet_list_and_a_numbered_list_with_an_empty_block_between_are_one_list() {
    let file = save(vec![
        bullet(0, 0, 0, "a"),
        block(1, BlockKind::Paragraph, ""),
        item(2, 1, 0, "b"),
        bullet(3, 0, 1, "inner"),
    ]);
    assert_eq!(file, "- a\n- b\n  - inner\n");
    assert!(
        kinds_and_texts(&file)
            .iter()
            .all(|(kind, _)| matches!(kind, BlockKind::ListItem { .. }))
    );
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
