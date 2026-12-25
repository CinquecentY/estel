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

#[test]
fn a_mark_that_markdown_cannot_carry_is_left_out_and_the_words_stay() {
    use estel_core::{Mark, MarkFlags};
    let mut text = block(0, BlockKind::Paragraph, "x");
    text.set_text(
        "a bold]word",
        vec![Mark {
            range: 2..7,
            flags: MarkFlags::BOLD,
        }],
    );
    let file = save(vec![text]);
    let back = SceneDoc::parse(&file).unwrap();
    assert_eq!(back.blocks[0].text(), "a bold]word");
}
