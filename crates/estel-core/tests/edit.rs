//! What each editing key does to blocks, on plain data.

use estel_core::edit::{
    self, Change, Cursor, Edit, Point, Selection, map_cursor, map_cursor_at, sanitize, splice,
};
use estel_core::{Block, BlockId, BlockKind, Mark, MarkFlags};

/// Blocks from short descriptions: `p:text`, `h2:text`, `q:text`, `ul1:text`
/// (a bullet at depth 1), `ol0:3:text` (an ordered item numbered 3), `hr:`,
/// `raw:text`. Ids count from 0.
fn doc(spec: &[&str]) -> Vec<Block> {
    spec.iter()
        .enumerate()
        .map(|(id, line)| {
            let (head, text) = line.split_once(':').expect("a description has a colon");
            let (kind, text) = if let Some(depth) = head.strip_prefix("ul") {
                let kind = BlockKind::ListItem {
                    ordered: false,
                    index: 0,
                    depth: depth.parse().unwrap(),
                };
                (kind, text)
            } else if let Some(depth) = head.strip_prefix("ol") {
                let (number, text) = text.split_once(':').unwrap();
                let kind = BlockKind::ListItem {
                    ordered: true,
                    index: number.parse().unwrap(),
                    depth: depth.parse().unwrap(),
                };
                (kind, text)
            } else if let Some(level) = head
                .strip_prefix('h')
                .filter(|rest| rest.parse::<u8>().is_ok())
            {
                (BlockKind::Heading(level.parse().unwrap()), text)
            } else {
                let kind = match head {
                    "p" => BlockKind::Paragraph,
                    "q" => BlockKind::Blockquote,
                    "hr" => BlockKind::SceneDivider,
                    "raw" => BlockKind::RawPassthrough,
                    other => panic!("unknown kind {other}"),
                };
                (kind, text)
            };
            Block::new(BlockId(id as u64), kind, text)
        })
        .collect()
}

/// A block as a short description again. A list item shows its number.
fn show(block: &Block) -> String {
    let head = match block.kind() {
        BlockKind::Paragraph => "p".to_owned(),
        BlockKind::Heading(level) => format!("h{level}"),
        BlockKind::Blockquote => "q".to_owned(),
        BlockKind::SceneDivider => "hr".to_owned(),
        BlockKind::RawPassthrough => "raw".to_owned(),
        BlockKind::ListItem {
            ordered: false,
            depth,
            ..
        } => format!("ul{depth}"),
        BlockKind::ListItem {
            ordered: true,
            index,
            depth,
        } => format!("ol{depth}:{index}"),
    };
    format!("{head}:{}", block.text())
}

fn shown(blocks: &[Block]) -> Vec<String> {
    blocks.iter().map(show).collect()
}

fn at(index: usize, byte: usize) -> Point {
    Point { index, byte }
}

/// A caret.
fn cs(index: usize, byte: usize) -> Selection {
    Selection::caret(at(index, byte))
}

fn span(from: (usize, usize), to: (usize, usize)) -> Selection {
    Selection {
        anchor: at(from.0, from.1),
        head: at(to.0, to.1),
    }
}

/// The blocks after the edit and where the caret is, as an index and a byte.
/// Takes the edit back and checks the blocks are as they were.
fn run(blocks: &[Block], edit: Option<Edit>) -> (Vec<String>, (usize, usize)) {
    let edit = edit.expect("the key changes something");
    let mut after = blocks.to_vec();
    edit.change.apply(&mut after).expect("the change applies");
    let place = position(&after, edit.head);
    let mut back = after.clone();
    edit.change
        .unapply(&mut back)
        .expect("the change is taken back");
    assert_eq!(back, blocks, "undo gives the blocks back exactly");
    (shown(&after), place)
}

fn applied(blocks: &[Block], edit: Option<Edit>) -> Vec<Block> {
    let mut after = blocks.to_vec();
    edit.expect("the key changes something")
        .change
        .apply(&mut after)
        .unwrap();
    after
}

fn position(blocks: &[Block], cursor: Cursor) -> (usize, usize) {
    let index = blocks
        .iter()
        .position(|block| block.id == cursor.block)
        .expect("the caret is in a block");
    (index, cursor.byte)
}

fn nothing(edit: Option<Edit>) {
    assert!(edit.is_none(), "the key changes nothing");
}

fn marks(range: std::ops::Range<usize>, flags: MarkFlags) -> Mark {
    Mark { range, flags }
}

// Typing

#[test]
fn typing_goes_in_at_the_caret() {
    let blocks = doc(&["p:good morning"]);
    let (after, place) = run(&blocks, splice(&blocks, cs(0, 4), " big", None));
    assert_eq!(after, ["p:good big morning"]);
    assert_eq!(place, (0, 8));
}

#[test]
fn typing_over_a_selection_replaces_it_in_one_change() {
    let blocks = doc(&["p:good morning"]);
    let edit = splice(&blocks, span((0, 5), (0, 12)), "day", None);
    assert_eq!(edit.as_ref().unwrap().change.removed.len(), 1);
    let (after, place) = run(&blocks, edit);
    assert_eq!(after, ["p:good day"]);
    assert_eq!(place, (0, 8));
}

#[test]
fn typing_over_a_selection_across_blocks_joins_them() {
    let blocks = doc(&["h1:Title", "p:first", "q:second", "p:third"]);
    let (after, place) = run(&blocks, splice(&blocks, span((1, 2), (3, 2)), "X", None));
    assert_eq!(after, ["h1:Title", "p:fiXird"]);
    assert_eq!(place, (1, 3));
}

#[test]
fn a_selection_across_raw_blocks_joins_only_text_blocks() {
    let blocks = doc(&["p:alpha", "raw:<b>x</b>", "p:omega"]);
    let (after, _) = run(&blocks, splice(&blocks, span((0, 2), (2, 2)), "", None));
    assert_eq!(after, ["p:alega"]);
    let blocks = doc(&["raw:abcdef", "p:omega"]);
    let (after, _) = run(&blocks, splice(&blocks, span((0, 3), (1, 2)), "", None));
    assert_eq!(after, ["raw:abc", "p:ega"]);
}

#[test]
fn control_characters_are_dropped_and_format_characters_stay() {
    assert_eq!(sanitize("a\r\nb\tc\u{7}"), "abc");
    let joiners = "\u{200d}\u{200c}\u{200f}\u{fe0f}";
    assert_eq!(sanitize(joiners), joiners);
    let blocks = doc(&["p:ab"]);
    nothing(splice(&blocks, cs(0, 1), "\n\r\t", None));
}

#[test]
fn typed_text_carries_the_marks_of_the_character_before_the_caret() {
    let mut blocks = doc(&["p:a bold word"]);
    blocks[0].set_marks(vec![marks(2..6, MarkFlags::BOLD)]);
    let after = applied(&blocks, splice(&blocks, cs(0, 6), "er", None));
    assert_eq!(after[0].marks(), [marks(2..8, MarkFlags::BOLD)]);
    // At the start of a block there is no character before the caret.
    let after = applied(&blocks, splice(&blocks, cs(0, 0), "x", None));
    assert_eq!(after[0].marks()[0].range, 3..7);
    // A given format wins over the character before.
    let after = applied(
        &blocks,
        splice(&blocks, cs(0, 6), "er", Some(MarkFlags::NONE)),
    );
    assert_eq!(after[0].marks()[0].range, 2..6);
}

#[test]
fn typing_in_a_scene_with_no_block_makes_the_first_paragraph() {
    let blocks: Vec<Block> = Vec::new();
    let edit = splice(&blocks, cs(0, 0), "hello", None);
    assert!(edit.as_ref().unwrap().change.removed.is_empty());
    let after = applied(&blocks, edit);
    assert_eq!(shown(&after), ["p:hello"]);
    assert_ne!(after[0].id, BlockId::VIRTUAL);
    nothing(edit::enter(&blocks, cs(0, 0)));
    nothing(edit::backspace(&blocks, cs(0, 0)));
    nothing(edit::delete_forward(&blocks, cs(0, 0)));
}

#[test]
fn no_key_makes_a_block_in_a_scene_with_none_unless_it_puts_something_in_it() {
    let blocks: Vec<Block> = Vec::new();
    nothing(splice(&blocks, cs(0, 0), "", None));
    nothing(edit::delete_word_back(&blocks, cs(0, 0)));
    nothing(edit::delete_word_forward(&blocks, cs(0, 0)));
    nothing(edit::soft_break(&blocks, cs(0, 0)));
    nothing(edit::indent(&blocks, cs(0, 0)));
    nothing(edit::outdent(&blocks, cs(0, 0)));
    nothing(edit::toggle_mark(&blocks, cs(0, 0), MarkFlags::BOLD));
}

#[test]
fn typing_on_a_scene_break_starts_a_paragraph_after_it() {
    let blocks = doc(&["p:a", "hr:", "p:b"]);
    let (after, place) = run(&blocks, splice(&blocks, cs(1, 0), "x", None));
    assert_eq!(after, ["p:a", "hr:", "p:x", "p:b"]);
    assert_eq!(place, (2, 1));
}

#[test]
fn an_emptied_raw_block_becomes_an_empty_paragraph() {
    let blocks = doc(&["p:a", "raw:xy"]);
    let (after, _) = run(&blocks, splice(&blocks, span((1, 0), (1, 2)), "", None));
    assert_eq!(after, ["p:a", "p:"]);
}

#[test]
fn a_place_inside_a_cluster_is_not_a_place() {
    let blocks = doc(&["p:e\u{301}x"]);
    // Byte 2 is inside the e with its accent.
    let (after, _) = run(&blocks, splice(&blocks, cs(0, 2), "Z", None));
    assert_eq!(after, ["p:Ze\u{301}x"]);
}

// Enter

#[test]
fn enter_splits_a_paragraph_and_keeps_the_marks_with_their_words() {
    let mut blocks = doc(&["p:one two"]);
    blocks[0].set_marks(vec![marks(4..7, MarkFlags::ITALIC)]);
    let after = applied(&blocks, edit::enter(&blocks, cs(0, 4)));
    assert_eq!(shown(&after), ["p:one ", "p:two"]);
    assert_eq!(after[1].marks(), [marks(0..3, MarkFlags::ITALIC)]);
    assert!(after[0].marks().is_empty());
}

#[test]
fn enter_at_the_edges_of_a_paragraph() {
    let blocks = doc(&["p:ab"]);
    let (after, place) = run(&blocks, edit::enter(&blocks, cs(0, 0)));
    assert_eq!((after, place), (vec!["p:".into(), "p:ab".into()], (1, 0)));
    let (after, place) = run(&blocks, edit::enter(&blocks, cs(0, 2)));
    assert_eq!((after, place), (vec!["p:ab".into(), "p:".into()], (1, 0)));
}

#[test]
fn enter_on_an_empty_paragraph_does_nothing() {
    let blocks = doc(&["p:a", "p:", "p:b"]);
    nothing(edit::enter(&blocks, cs(1, 0)));
}

#[test]
fn enter_never_puts_an_empty_paragraph_next_to_an_empty_one() {
    let blocks = doc(&["p:", "p:ab"]);
    nothing(edit::enter(&blocks, cs(1, 0)));
    let blocks = doc(&["p:ab", "p:"]);
    nothing(edit::enter(&blocks, cs(0, 2)));
}

#[test]
fn enter_in_a_heading_gives_a_paragraph() {
    let blocks = doc(&["h2:Heading"]);
    let (after, place) = run(&blocks, edit::enter(&blocks, cs(0, 4)));
    assert_eq!(after, ["h2:Head", "p:ing"]);
    assert_eq!(place, (1, 0));
    let (after, _) = run(&blocks, edit::enter(&blocks, cs(0, 7)));
    assert_eq!(after, ["h2:Heading", "p:"]);
    let (after, place) = run(&blocks, edit::enter(&blocks, cs(0, 0)));
    assert_eq!(after, ["p:", "h2:Heading"]);
    assert_eq!(place, (1, 0));
}

#[test]
fn enter_on_an_empty_heading_makes_it_a_paragraph() {
    let blocks = doc(&["p:a", "h1:"]);
    let (after, _) = run(&blocks, edit::enter(&blocks, cs(1, 0)));
    assert_eq!(after, ["p:a", "p:"]);
}

#[test]
fn enter_in_a_quote_continues_it_and_an_empty_quote_line_leaves_it() {
    let blocks = doc(&["q:ab"]);
    let (after, _) = run(&blocks, edit::enter(&blocks, cs(0, 1)));
    assert_eq!(after, ["q:a", "q:b"]);
    let (after, _) = run(&blocks, edit::enter(&blocks, cs(0, 2)));
    assert_eq!(after, ["q:ab", "q:"]);
    let (after, _) = run(&blocks, edit::enter(&blocks, cs(0, 0)));
    assert_eq!(after, ["q:", "q:ab"]);
    let blocks = doc(&["q:ab", "q:"]);
    let (after, _) = run(&blocks, edit::enter(&blocks, cs(1, 0)));
    assert_eq!(after, ["q:ab", "p:"]);
}

#[test]
fn enter_in_a_list_continues_it_and_numbers_the_rest() {
    let blocks = doc(&["ol0:1:a", "ol0:2:b", "ol0:3:c"]);
    let (after, place) = run(&blocks, edit::enter(&blocks, cs(0, 1)));
    assert_eq!(after, ["ol0:1:a", "ol0:2:", "ol0:3:b", "ol0:4:c"]);
    assert_eq!(place, (1, 0));
    let (after, place) = run(&blocks, edit::enter(&blocks, cs(1, 0)));
    assert_eq!(after, ["ol0:1:a", "ol0:2:", "ol0:3:b", "ol0:4:c"]);
    assert_eq!(place, (2, 0));
}

#[test]
fn enter_in_the_middle_of_a_list_item_splits_it() {
    let blocks = doc(&["ul0:ab", "ul1:cd"]);
    let (after, _) = run(&blocks, edit::enter(&blocks, cs(1, 1)));
    assert_eq!(after, ["ul0:ab", "ul1:c", "ul1:d"]);
}

#[test]
fn enter_on_an_empty_list_item_makes_it_a_paragraph() {
    let blocks = doc(&["ul0:a", "ul0:"]);
    let (after, _) = run(&blocks, edit::enter(&blocks, cs(1, 0)));
    assert_eq!(after, ["ul0:a", "p:"]);
}

#[test]
fn enter_on_a_scene_break_makes_an_empty_paragraph_after_it() {
    let blocks = doc(&["p:a", "hr:", "p:b"]);
    let (after, place) = run(&blocks, edit::enter(&blocks, cs(1, 0)));
    assert_eq!(after, ["p:a", "hr:", "p:", "p:b"]);
    assert_eq!(place, (2, 0));
    let blocks = doc(&["p:a", "hr:", "p:"]);
    nothing(edit::enter(&blocks, cs(1, 0)));
}

#[test]
fn enter_in_a_raw_block_inserts_a_line_feed_also_doubled() {
    let blocks = doc(&["raw:ab"]);
    let (after, place) = run(&blocks, edit::enter(&blocks, cs(0, 1)));
    assert_eq!(after, ["raw:a\nb"]);
    assert_eq!(place, (0, 2));
    let blocks = doc(&["raw:a\nb"]);
    let (after, _) = run(&blocks, edit::enter(&blocks, cs(0, 2)));
    assert_eq!(after, ["raw:a\n\nb"]);
}

#[test]
fn enter_over_a_selection_deletes_it_first() {
    let blocks = doc(&["p:abcdef"]);
    let (after, place) = run(&blocks, edit::enter(&blocks, span((0, 2), (0, 4))));
    assert_eq!(after, ["p:ab", "p:ef"]);
    assert_eq!(place, (1, 0));
}

// Soft break

#[test]
fn a_soft_break_goes_inside_a_paragraph_quote_and_list_item() {
    for kind in ["p", "q", "ul0"] {
        let blocks = doc(&[&format!("{kind}:abcd")]);
        let (after, place) = run(&blocks, edit::soft_break(&blocks, cs(0, 2)));
        assert_eq!(after, [format!("{kind}:ab\ncd")]);
        assert_eq!(place, (0, 3));
        // At the end once.
        let (after, _) = run(&blocks, edit::soft_break(&blocks, cs(0, 4)));
        assert_eq!(after, [format!("{kind}:abcd\n")]);
    }
}

#[test]
fn a_soft_break_does_nothing_where_it_would_be_doubled_leading_or_in_a_heading() {
    let blocks = doc(&["p:ab\ncd"]);
    nothing(edit::soft_break(&blocks, cs(0, 3)));
    nothing(edit::soft_break(&blocks, cs(0, 2)));
    let blocks = doc(&["p:abcd"]);
    nothing(edit::soft_break(&blocks, cs(0, 0)));
    let blocks = doc(&["p:abcd\n"]);
    nothing(edit::soft_break(&blocks, cs(0, 5)));
    let blocks = doc(&["h1:abcd", "hr:"]);
    nothing(edit::soft_break(&blocks, cs(0, 2)));
    nothing(edit::soft_break(&blocks, cs(1, 0)));
}

#[test]
fn a_soft_break_in_a_raw_block_is_a_line_feed() {
    let blocks = doc(&["raw:a\nb"]);
    let (after, _) = run(&blocks, edit::soft_break(&blocks, cs(0, 2)));
    assert_eq!(after, ["raw:a\n\nb"]);
}

// Backspace and Delete

#[test]
fn backspace_and_delete_remove_one_whole_grapheme() {
    let family = "\u{1f468}\u{200d}\u{1f469}";
    let blocks = doc(&[&format!("p:ae\u{301}{family}z")]);
    let before_z = 1 + "e\u{301}".len() + family.len();
    let (after, place) = run(&blocks, edit::backspace(&blocks, cs(0, before_z)));
    assert_eq!(after, ["p:ae\u{301}z"]);
    assert_eq!(place, (0, 1 + "e\u{301}".len()));
    let (after, _) = run(&blocks, edit::delete_forward(&blocks, cs(0, 1)));
    assert_eq!(after, [format!("p:a{family}z")]);
}

#[test]
fn backspace_and_delete_remove_a_selection_as_typing_does() {
    let blocks = doc(&["p:abcdef"]);
    let (after, place) = run(&blocks, edit::backspace(&blocks, span((0, 1), (0, 4))));
    assert_eq!((after, place), (vec!["p:aef".into()], (0, 1)));
    let (after, _) = run(&blocks, edit::delete_forward(&blocks, span((0, 4), (0, 1))));
    assert_eq!(after, ["p:aef"]);
}

#[test]
fn nothing_happens_at_the_first_and_last_place_of_a_scene() {
    for kind in ["p:a", "h1:a", "q:a", "ul0:a", "raw:a", "hr:"] {
        let blocks = doc(&[kind, "p:z"]);
        nothing(edit::backspace(&blocks, cs(0, 0)));
        nothing(edit::delete_word_back(&blocks, cs(0, 0)));
        let blocks = doc(&["p:z", kind]);
        let end = blocks[1].text().len();
        nothing(edit::delete_forward(&blocks, cs(1, end)));
        nothing(edit::delete_word_forward(&blocks, cs(1, end)));
    }
}

#[test]
fn backspace_at_the_start_of_a_heading_or_quote_makes_a_paragraph() {
    let blocks = doc(&["p:x", "h2:ab"]);
    let (after, place) = run(&blocks, edit::backspace(&blocks, cs(1, 0)));
    assert_eq!((after, place), (vec!["p:x".into(), "p:ab".into()], (1, 0)));
    let blocks = doc(&["p:x", "q:ab"]);
    let (after, _) = run(&blocks, edit::backspace(&blocks, cs(1, 0)));
    assert_eq!(after, ["p:x", "p:ab"]);
}

#[test]
fn backspace_at_the_start_of_a_list_item_goes_a_level_out_then_to_a_paragraph() {
    let blocks = doc(&["ul0:a", "ul1:b", "ul2:c"]);
    let (after, _) = run(&blocks, edit::backspace(&blocks, cs(1, 0)));
    assert_eq!(after, ["ul0:a", "ul0:b", "ul1:c"]);
    let blocks = doc(&["p:x", "ul0:b"]);
    let (after, place) = run(&blocks, edit::backspace(&blocks, cs(1, 0)));
    assert_eq!((after, place), (vec!["p:x".into(), "p:b".into()], (1, 0)));
}

#[test]
fn backspace_at_the_start_of_a_paragraph_joins_it_to_the_text_block_before() {
    let blocks = doc(&["h1:Head", "p:tail"]);
    let (after, place) = run(&blocks, edit::backspace(&blocks, cs(1, 0)));
    assert_eq!((after, place), (vec!["h1:Headtail".into()], (0, 4)));
    let blocks = doc(&["q:ab", "p:cd"]);
    let (after, _) = run(&blocks, edit::backspace(&blocks, cs(1, 0)));
    assert_eq!(after, ["q:abcd"]);
}

#[test]
fn backspace_never_joins_with_a_raw_block_or_a_scene_break() {
    let blocks = doc(&["raw:ab", "p:cd"]);
    nothing(edit::backspace(&blocks, cs(1, 0)));
    let blocks = doc(&["p:a", "hr:", "p:cd"]);
    nothing(edit::backspace(&blocks, cs(2, 0)));
}

#[test]
fn an_empty_paragraph_next_to_a_raw_block_or_scene_break_is_removed() {
    let blocks = doc(&["raw:ab", "p:"]);
    let (after, place) = run(&blocks, edit::backspace(&blocks, cs(1, 0)));
    assert_eq!((after, place), (vec!["raw:ab".into()], (0, 2)));
    let blocks = doc(&["p:a", "hr:", "p:"]);
    let (after, place) = run(&blocks, edit::backspace(&blocks, cs(2, 0)));
    assert_eq!((after, place), (vec!["p:a".into(), "hr:".into()], (1, 0)));
    let blocks = doc(&["p:", "raw:ab"]);
    let (after, place) = run(&blocks, edit::delete_forward(&blocks, cs(0, 0)));
    assert_eq!((after, place), (vec!["raw:ab".into()], (0, 0)));
}

#[test]
fn a_scene_break_is_removed_with_the_caret_on_it() {
    let blocks = doc(&["p:a", "hr:", "p:b"]);
    let (after, place) = run(&blocks, edit::backspace(&blocks, cs(1, 0)));
    assert_eq!((after, place), (vec!["p:a".into(), "p:b".into()], (0, 1)));
    let (after, place) = run(&blocks, edit::delete_forward(&blocks, cs(1, 0)));
    assert_eq!((after, place), (vec!["p:a".into(), "p:b".into()], (1, 0)));
}

#[test]
fn delete_at_the_end_of_a_block_joins_the_next_text_block_onto_it() {
    let blocks = doc(&["h1:Head", "p:tail"]);
    let (after, place) = run(&blocks, edit::delete_forward(&blocks, cs(0, 4)));
    assert_eq!((after, place), (vec!["h1:Headtail".into()], (0, 4)));
    let blocks = doc(&["p:a", "h1:B"]);
    let (after, _) = run(&blocks, edit::delete_forward(&blocks, cs(0, 1)));
    assert_eq!(after, ["p:aB"]);
}

/// An empty paragraph between a paragraph and `next`, with the caret in it:
/// the key removes the paragraph, leaves `next` as it is with the caret at its
/// start, and one undo brings the paragraph back.
fn removing_an_empty_paragraph_leaves(next: &str, key: fn(&[Block], Selection) -> Option<Edit>) {
    let blocks = doc(&["p:Para", "p:", next]);
    let (after, place) = run(&blocks, key(&blocks, cs(1, 0)));
    assert_eq!(
        after,
        ["p:Para", next],
        "the block after the paragraph is as it was"
    );
    assert_eq!(place, (1, 0), "the caret is at its start");
}

const AFTER_AN_EMPTY_PARAGRAPH: [&str; 13] = [
    "h1:Head",
    "h2:Head",
    "h3:Head",
    "h4:Head",
    "h5:Head",
    "h6:Head",
    "q:Quote",
    "ul0:item",
    "ol0:3:item",
    "hr:",
    "raw:<div>x</div>",
    "raw:```\ncode\n```",
    "raw:[ref]: http://example.com",
];

#[test]
fn delete_in_an_empty_paragraph_leaves_the_next_block_as_it_is() {
    for next in AFTER_AN_EMPTY_PARAGRAPH {
        removing_an_empty_paragraph_leaves(next, edit::delete_forward);
        removing_an_empty_paragraph_leaves(next, edit::delete_word_forward);
    }
}

#[test]
fn delete_in_an_empty_paragraph_keeps_a_nested_item_and_the_items_around_it() {
    let blocks = doc(&["ul0:a", "p:", "ul0:b", "ul1:c", "ul0:d"]);
    let (after, place) = run(&blocks, edit::delete_forward(&blocks, cs(1, 0)));
    assert_eq!(after, ["ul0:a", "ul0:b", "ul1:c", "ul0:d"]);
    assert_eq!(place, (1, 0));
    // Between two lists of one kind it joins them; the items keep their kind.
    let blocks = doc(&["ol0:1:a", "p:", "ol0:1:b"]);
    let (after, _) = run(&blocks, edit::delete_forward(&blocks, cs(1, 0)));
    assert_eq!(after, ["ol0:1:a", "ol0:2:b"]);
    let blocks = doc(&["ul0:a", "ul1:b", "p:", "ul0:c"]);
    let (after, _) = run(&blocks, edit::delete_forward(&blocks, cs(2, 0)));
    assert_eq!(after, ["ul0:a", "ul1:b", "ul0:c"]);
}

#[test]
fn delete_in_an_empty_paragraph_keeps_the_marks_of_the_next_block() {
    let mut blocks = doc(&["p:Para", "p:", "q:a bold word"]);
    blocks[2].set_marks(vec![marks(2..6, MarkFlags::BOLD)]);
    let after = applied(&blocks, edit::delete_forward(&blocks, cs(1, 0)));
    assert_eq!(after[1].kind(), BlockKind::Blockquote);
    assert_eq!(after[1].marks(), [marks(2..6, MarkFlags::BOLD)]);
    assert_eq!(after[1].id, blocks[2].id);
}

#[test]
fn backspace_and_word_backspace_in_an_empty_paragraph_leave_the_block_before_it() {
    for before in [
        "h2:Head",
        "q:Quote",
        "ul0:item",
        "ol0:3:item",
        "p:text",
        "hr:",
        "raw:<b>x</b>",
    ] {
        for key in [
            edit::backspace as fn(&[Block], Selection) -> Option<Edit>,
            edit::delete_word_back,
        ] {
            let blocks = doc(&[before, "p:", "p:after"]);
            let (after, place) = run(&blocks, key(&blocks, cs(1, 0)));
            let head = shown(&blocks[..1]);
            assert_eq!(after[..1], head[..], "the block before is as it was");
            assert_eq!(after.len(), 2, "{before}: only the empty paragraph goes");
            assert_eq!(after[1], "p:after");
            assert_eq!(place.0, 0);
        }
    }
}

#[test]
fn backspace_at_the_start_of_a_block_after_an_empty_paragraph_follows_the_table() {
    // A block that is not a paragraph becomes one; a paragraph joins the
    // empty one and the result is a paragraph.
    for (next, wanted) in [
        ("h2:Head", "p:Head"),
        ("q:Quote", "p:Quote"),
        ("ul0:item", "p:item"),
        ("p:text", "p:text"),
    ] {
        for key in [
            edit::backspace as fn(&[Block], Selection) -> Option<Edit>,
            edit::delete_word_back,
        ] {
            let blocks = doc(&["p:Para", "p:", next]);
            let (after, _) = run(&blocks, key(&blocks, cs(2, 0)));
            assert_eq!(after.last().unwrap(), wanted, "{next}");
        }
    }
}

#[test]
fn delete_does_not_join_a_raw_block_or_a_scene_break() {
    let blocks = doc(&["p:ab", "raw:cd"]);
    nothing(edit::delete_forward(&blocks, cs(0, 2)));
    let blocks = doc(&["raw:ab", "p:cd"]);
    nothing(edit::delete_forward(&blocks, cs(0, 2)));
    let blocks = doc(&["p:ab", "hr:", "p:c"]);
    nothing(edit::delete_forward(&blocks, cs(0, 2)));
}

#[test]
fn raw_blocks_delete_inside_and_do_nothing_at_their_edges() {
    let blocks = doc(&["p:x", "raw:a\nb", "p:y"]);
    let (after, _) = run(&blocks, edit::backspace(&blocks, cs(1, 2)));
    assert_eq!(after, ["p:x", "raw:ab", "p:y"]);
    nothing(edit::backspace(&blocks, cs(1, 0)));
    nothing(edit::delete_forward(&blocks, cs(1, 3)));
}

#[test]
fn a_deletion_that_leaves_a_doubled_or_leading_break_removes_the_surplus() {
    let blocks = doc(&["p:a\nb\nc"]);
    let (after, _) = run(&blocks, edit::delete_forward(&blocks, span((0, 2), (0, 3))));
    assert_eq!(after, ["p:a\nc"]);
    let blocks = doc(&["p:ab\ncd"]);
    let (after, _) = run(&blocks, edit::backspace(&blocks, span((0, 0), (0, 2))));
    assert_eq!(after, ["p:cd"]);
}

#[test]
fn two_empty_paragraphs_are_never_adjacent_after_a_deletion() {
    let blocks = doc(&["p:", "p:x"]);
    let (after, place) = run(&blocks, edit::backspace(&blocks, cs(1, 1)));
    assert_eq!((after, place), (vec!["p:".into()], (0, 0)));
    let blocks = doc(&["p:a", "p:", "p:b"]);
    let (after, _) = run(&blocks, edit::backspace(&blocks, span((0, 1), (2, 0))));
    assert_eq!(after, ["p:ab"]);
}

#[test]
fn a_whole_scene_can_be_backspaced_away_without_a_panic() {
    let mut blocks = doc(&[
        "h1:Title",
        "p:one two",
        "ul0:a",
        "ul1:b",
        "hr:",
        "q:last",
        "raw:r",
    ]);
    let mut place = (6, 1);
    for _ in 0..200 {
        let Some(edit) = edit::backspace(&blocks, cs(place.0, place.1)) else {
            break;
        };
        edit.change.apply(&mut blocks).unwrap();
        let index = blocks.iter().position(|b| b.id == edit.head.block).unwrap();
        assert!(blocks[index].text().is_char_boundary(edit.head.byte));
        place = (index, edit.head.byte);
    }
}

// Word deletion: the text with the caret shown as a bar.

fn bar(blocks: &[Block], edit: Option<Edit>) -> String {
    let (after, place) = run(blocks, edit);
    let text = after[place.0].split_once(':').unwrap().1.to_owned();
    format!("{}|{}", &text[..place.1], &text[place.1..])
}

fn word_back(text: &str, caret_after: &str) -> String {
    let blocks = doc(&[&format!("p:{text}")]);
    let at = text.find(caret_after).unwrap();
    bar(&blocks, edit::delete_word_back(&blocks, cs(0, at)))
}

fn word_ahead(text: &str, caret_before: &str) -> String {
    let blocks = doc(&[&format!("p:{text}")]);
    let at = text.find(caret_before).unwrap() + caret_before.len();
    bar(&blocks, edit::delete_word_forward(&blocks, cs(0, at)))
}

#[test]
fn word_deletion_takes_the_punctuation_and_the_space_with_the_word() {
    // The caret is before "friend".
    assert_eq!(word_back("good morning, friend", "friend"), "good |friend");
    // The caret is after "good".
    assert_eq!(word_ahead("good morning, friend", "good"), "good|, friend");
}

#[test]
fn word_deletion_inside_quotes_stops_at_the_words() {
    // The caret is before "ld".
    assert_eq!(
        word_back("she said \"hello world\"", "ld\""),
        "she said \"hello |ld\""
    );
    assert_eq!(word_ahead("\"hello world\"", "\"hel"), "\"hel| world\"");
}

#[test]
fn word_deletion_inside_a_word_takes_the_part_of_the_word_on_one_side() {
    assert_eq!(word_back("morning", "ing"), "|ing");
    assert_eq!(word_ahead("morning", "morn"), "morn|");
}

#[test]
fn word_deletion_follows_the_logical_order_of_right_to_left_text() {
    let text = "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd}";
    let blocks = doc(&[&format!("p:{text}")]);
    let end = text.len();
    let kept = bar(&blocks, edit::delete_word_back(&blocks, cs(0, end)));
    assert_eq!(kept, "\u{5e9}\u{5dc}\u{5d5}\u{5dd} |");
    let kept = bar(&blocks, edit::delete_word_forward(&blocks, cs(0, 0)));
    assert_eq!(kept, "| \u{5e2}\u{5d5}\u{5dc}\u{5dd}");
}

#[test]
fn word_deletion_with_a_selection_deletes_the_selection() {
    let blocks = doc(&["p:abc def ghi"]);
    let (after, _) = run(
        &blocks,
        edit::delete_word_back(&blocks, span((0, 1), (0, 5))),
    );
    assert_eq!(after, ["p:aef ghi"]);
}

#[test]
fn word_deletion_at_a_block_edge_does_what_the_plain_key_does() {
    let blocks = doc(&["p:ab", "p:cd"]);
    let plain = edit::backspace(&blocks, cs(1, 0)).unwrap();
    let word = edit::delete_word_back(&blocks, cs(1, 0)).unwrap();
    assert_eq!(shown(&applied(&blocks, Some(plain))), ["p:abcd"]);
    assert_eq!(shown(&applied(&blocks, Some(word))), ["p:abcd"]);
    let plain = edit::delete_forward(&blocks, cs(0, 2)).unwrap();
    let word = edit::delete_word_forward(&blocks, cs(0, 2)).unwrap();
    assert_eq!(shown(&applied(&blocks, Some(plain))), ["p:abcd"]);
    assert_eq!(shown(&applied(&blocks, Some(word))), ["p:abcd"]);
    let blocks = doc(&["raw:ab", "p:cd"]);
    nothing(edit::delete_word_forward(&blocks, cs(0, 2)));
}

// Indent and outdent

#[test]
fn tab_moves_an_item_and_the_items_under_it_one_level_in() {
    let blocks = doc(&["ul0:a", "ul0:b", "ul1:c", "ul0:d"]);
    let (after, _) = run(&blocks, edit::indent(&blocks, cs(1, 0)));
    assert_eq!(after, ["ul0:a", "ul1:b", "ul2:c", "ul0:d"]);
}

#[test]
fn tab_stops_at_depth_two_and_does_nothing_on_the_first_item() {
    let blocks = doc(&["ul0:a", "ul1:b", "ul2:c"]);
    nothing(edit::indent(&blocks, cs(2, 0)));
    let blocks = doc(&["ul0:a", "ul0:b"]);
    nothing(edit::indent(&blocks, cs(0, 0)));
    let blocks = doc(&["ul0:a", "ul1:b", "ul1:c"]);
    let (after, _) = run(&blocks, edit::indent(&blocks, cs(2, 0)));
    assert_eq!(after, ["ul0:a", "ul1:b", "ul2:c"]);
    // An item whose items under it would pass depth two.
    let blocks = doc(&["ul0:a", "ul0:b", "ul1:c", "ul2:d"]);
    nothing(edit::indent(&blocks, cs(1, 0)));
}

#[test]
fn shift_tab_moves_out_and_does_nothing_at_depth_zero() {
    let blocks = doc(&["ul0:a", "ul1:b", "ul2:c"]);
    let (after, _) = run(&blocks, edit::outdent(&blocks, cs(1, 0)));
    assert_eq!(after, ["ul0:a", "ul0:b", "ul1:c"]);
    nothing(edit::outdent(&blocks, cs(0, 0)));
    nothing(edit::outdent(&blocks, span((0, 0), (1, 0))));
}

#[test]
fn tab_acts_only_when_every_block_of_the_selection_is_a_list_item() {
    let blocks = doc(&["p:x", "ul0:a", "ul0:b", "p:y"]);
    nothing(edit::indent(&blocks, cs(0, 0)));
    nothing(edit::indent(&blocks, span((0, 0), (2, 1))));
    nothing(edit::indent(&blocks, span((1, 0), (3, 0))));
    let (after, _) = run(&blocks, edit::indent(&blocks, span((2, 0), (2, 1))));
    assert_eq!(after[2], "ul1:b");
    nothing(edit::indent(&doc(&["hr:"]), cs(0, 0)));
}

#[test]
fn moving_an_ordered_item_numbers_the_lists_it_leaves_and_joins() {
    let blocks = doc(&["ol0:1:a", "ol0:2:b", "ol0:3:c"]);
    let (after, _) = run(&blocks, edit::indent(&blocks, cs(1, 0)));
    assert_eq!(after, ["ol0:1:a", "ol1:2:b", "ol0:2:c"]);
    let blocks = doc(&["ol0:1:a", "ol1:1:b", "ol0:2:c"]);
    let (after, _) = run(&blocks, edit::outdent(&blocks, cs(1, 0)));
    assert_eq!(after, ["ol0:1:a", "ol0:2:b", "ol0:3:c"]);
}

#[test]
fn a_moved_item_keeps_its_kind_and_a_list_of_the_other_kind_is_a_list_of_its_own() {
    let blocks = doc(&["ul0:a", "ol1:1:b", "ul0:c"]);
    let (after, _) = run(&blocks, edit::outdent(&blocks, cs(1, 0)));
    assert_eq!(after, ["ul0:a", "ol0:1:b", "ul0:c"]);
    // Two lists of different kinds that meet are two lists, whatever the
    // block between them was, and the second starts again.
    let blocks = doc(&["ul0:a", "ul0:b", "p:", "ol0:5:c", "ol0:6:d"]);
    let (after, _) = run(&blocks, edit::delete_forward(&blocks, cs(2, 0)));
    assert_eq!(after, ["ul0:a", "ul0:b", "ol0:5:c", "ol0:6:d"]);
    let blocks = doc(&["ol0:3:a", "ol0:4:b", "p:", "ul0:c", "ul0:d"]);
    let (after, _) = run(&blocks, edit::delete_forward(&blocks, cs(2, 0)));
    assert_eq!(after, ["ol0:3:a", "ol0:4:b", "ul0:c", "ul0:d"]);
}

// Marks

#[test]
fn a_mark_is_added_to_a_selection_and_taken_off_again() {
    let blocks = doc(&["p:one two three"]);
    let edit = edit::toggle_mark(&blocks, span((0, 4), (0, 7)), MarkFlags::BOLD).unwrap();
    assert_eq!((edit.anchor.byte, edit.head.byte), (4, 7));
    let mut after = blocks.clone();
    edit.change.apply(&mut after).unwrap();
    assert_eq!(after[0].marks(), [marks(4..7, MarkFlags::BOLD)]);
    let again = edit::toggle_mark(&after, span((0, 4), (0, 7)), MarkFlags::BOLD).unwrap();
    again.change.apply(&mut after).unwrap();
    assert!(after[0].marks().is_empty());
}

#[test]
fn a_selection_that_is_partly_marked_gets_the_mark_everywhere() {
    let mut blocks = doc(&["p:abcdef"]);
    blocks[0].set_marks(vec![marks(0..3, MarkFlags::BOLD)]);
    let after = applied(
        &blocks,
        edit::toggle_mark(&blocks, span((0, 0), (0, 6)), MarkFlags::BOLD),
    );
    assert_eq!(after[0].marks(), [marks(0..6, MarkFlags::BOLD)]);
}

#[test]
fn marks_go_over_every_block_of_the_selection_but_not_raw_blocks_or_scene_breaks() {
    let blocks = doc(&["p:abc", "raw:xyz", "hr:", "q:def"]);
    let after = applied(
        &blocks,
        edit::toggle_mark(&blocks, span((0, 1), (3, 2)), MarkFlags::ITALIC),
    );
    assert_eq!(after[0].marks()[0].range, 1..3);
    assert!(after[1].marks().is_empty());
    assert_eq!(after[3].marks()[0].range, 0..2);
    nothing(edit::toggle_mark(
        &blocks,
        span((1, 0), (2, 0)),
        MarkFlags::BOLD,
    ));
    nothing(edit::toggle_mark(&blocks, cs(0, 1), MarkFlags::BOLD));
}

// Changes

#[test]
fn a_change_that_finds_other_blocks_than_it_expects_is_not_applied() {
    let blocks = doc(&["p:ab"]);
    let edit = splice(&blocks, cs(0, 1), "x", None).unwrap();
    let mut other = doc(&["p:ab"]);
    other[0].set_text("zz", vec![]);
    let before = other.clone();
    assert_eq!(edit.change.apply(&mut other), Err(edit::Mismatch));
    assert_eq!(other, before);
    assert_eq!(edit.change.unapply(&mut other), Err(edit::Mismatch));
}

#[test]
fn two_changes_of_one_block_make_one() {
    let mut blocks = doc(&["p:ab"]);
    let first = splice(&blocks, cs(0, 2), "c", None).unwrap().change;
    let original = blocks.clone();
    first.apply(&mut blocks).unwrap();
    let second = splice(&blocks, cs(0, 3), "d", None).unwrap().change;
    assert!(first.is_followed_by(&second));
    let merged: Change = first.then(second);
    let mut again = original.clone();
    merged.apply(&mut again).unwrap();
    assert_eq!(shown(&again), ["p:abcd"]);
    merged.unapply(&mut again).unwrap();
    assert_eq!(again, original);
}

#[test]
fn the_size_of_a_change_grows_with_the_text_it_stores() {
    let small = doc(&["p:a"]);
    let big = doc(&[&format!("p:{}", "a".repeat(1000))]);
    let a = splice(&small, cs(0, 0), "x", None).unwrap().change.size();
    let b = splice(&big, cs(0, 0), "x", None).unwrap().change.size();
    assert!(b >= a + 1990);
}

#[test]
fn a_new_block_never_shares_an_id_and_revision_with_an_older_one() {
    let blocks = doc(&["p:ab"]);
    let split = edit::enter(&blocks, cs(0, 1)).unwrap();
    let mut after = blocks.clone();
    split.change.apply(&mut after).unwrap();
    let (new_id, new_rev) = (after[1].id, after[1].rev());
    // Take the split back and make another one: the id comes again, the
    // revision does not.
    split.change.unapply(&mut after).unwrap();
    let second = applied(&after, edit::enter(&after, cs(0, 1)));
    assert_eq!(second[1].id, new_id);
    assert!(second[1].rev() > new_rev);
}

#[test]
fn an_edited_block_takes_a_revision_it_never_had() {
    let blocks = doc(&["p:ab"]);
    let first = splice(&blocks, cs(0, 1), "x", None).unwrap();
    let second = splice(&blocks, cs(0, 1), "y", None).unwrap();
    let revs = [
        blocks[0].rev(),
        first.change.inserted[0].rev(),
        second.change.inserted[0].rev(),
    ];
    assert!(revs[0] < revs[1] && revs[1] != revs[2] && revs[2] > 0);
}

// Following a change from another view

#[test]
fn a_place_after_the_changed_text_moves_with_it_and_one_before_stays() {
    let blocks = doc(&["p:hello world"]);
    let edit = splice(&blocks, cs(0, 5), ", dear", None).unwrap();
    let id = blocks[0].id;
    let map = |byte| {
        map_cursor(&edit.change, Cursor { block: id, byte })
            .unwrap()
            .byte
    };
    assert_eq!(map(2), 2);
    assert_eq!(map(5), 5);
    assert_eq!(map(8), 14);
    assert_eq!(map(11), 17);
}

#[test]
fn a_place_inside_deleted_text_goes_to_where_the_text_was() {
    let blocks = doc(&["p:hello world"]);
    let edit = splice(&blocks, span((0, 2), (0, 8)), "", None).unwrap();
    let map = |byte| {
        map_cursor(
            &edit.change,
            Cursor {
                block: blocks[0].id,
                byte,
            },
        )
        .unwrap()
        .byte
    };
    assert_eq!(map(5), 2);
    assert_eq!(map(10), 4);
}

#[test]
fn a_place_in_a_block_that_was_joined_keeps_its_place_in_the_joined_text() {
    let blocks = doc(&["p:ab", "p:cd"]);
    let edit = edit::backspace(&blocks, cs(1, 0)).unwrap();
    let cursor = map_cursor(
        &edit.change,
        Cursor {
            block: blocks[1].id,
            byte: 1,
        },
    )
    .unwrap();
    // Between "c" and "d", now in the first block.
    assert_eq!((cursor.block, cursor.byte), (blocks[0].id, 3));
}

#[test]
fn a_place_in_another_block_is_not_touched() {
    let blocks = doc(&["p:a", "hr:", "p:b"]);
    let edit = edit::backspace(&blocks, cs(1, 0)).unwrap();
    let elsewhere = Cursor {
        block: BlockId(77),
        byte: 3,
    };
    assert_eq!(map_cursor(&edit.change, elsewhere), Some(elsewhere));
    let gone = Cursor {
        block: blocks[1].id,
        byte: 0,
    };
    assert_eq!(map_cursor(&edit.change, gone).unwrap().block, blocks[0].id);
}

/// Where `(block, byte)` of `blocks` goes when another view makes `edit`
/// from `selection`, by the edit's real place; and where it goes when the
/// edit is taken back, by the same rule.
fn follow(
    blocks: &[Block],
    selection: Selection,
    edit: &Edit,
    place: (usize, usize),
) -> (Cursor, Cursor) {
    let cursor = |p: Point| Cursor {
        block: blocks[p.index].id,
        byte: p.byte,
    };
    let points = [
        cursor(selection.anchor),
        cursor(selection.head),
        edit.anchor,
        edit.head,
    ];
    let at = edit.change.place_of(&points);
    let other = cursor(Point {
        index: place.0,
        byte: place.1,
    });
    let after = map_cursor_at(&edit.change, other, at).unwrap();
    let back = Change {
        at: edit.change.at,
        removed: edit.change.inserted.clone(),
        inserted: edit.change.removed.clone(),
    };
    let undone = map_cursor_at(&back, after, back.place_of(&points)).unwrap();
    (after, undone)
}

#[test]
fn typing_a_word_before_the_same_word_moves_the_other_place_past_both() {
    let blocks = doc(&["p:no no"]);
    let edit = splice(&blocks, cs(0, 0), "no ", None).unwrap();
    let (after, undone) = follow(&blocks, cs(0, 0), &edit, (0, 3));
    assert_eq!(after.byte, 6);
    assert_eq!(undone.byte, 3);
    // From the texts alone the copy is taken for the other one.
    let guessed = map_cursor(
        &edit.change,
        Cursor {
            block: blocks[0].id,
            byte: 3,
        },
    )
    .unwrap();
    assert_eq!(guessed.byte, 3);
}

#[test]
fn deleting_the_first_of_two_equal_words_keeps_the_other_place_in_the_second() {
    let blocks = doc(&["p:no no"]);
    let edit = splice(&blocks, span((0, 0), (0, 3)), "", None).unwrap();
    let (after, undone) = follow(&blocks, span((0, 0), (0, 3)), &edit, (0, 4));
    assert_eq!(after.byte, 1, "still between the n and the o");
    assert_eq!(undone.byte, 4);
}

#[test]
fn a_doubled_letter_typed_beside_the_other_place_leaves_it_before_the_typing() {
    let blocks = doc(&["p:ab"]);
    let edit = splice(&blocks, cs(0, 1), "a", None).unwrap();
    // The other place is where the letter goes in: it stays before it.
    let (after, undone) = follow(&blocks, cs(0, 1), &edit, (0, 1));
    assert_eq!(after.byte, 1);
    assert_eq!(undone.byte, 1);
    // One letter on, it moves with the text.
    let (after, _) = follow(&blocks, cs(0, 1), &edit, (0, 2));
    assert_eq!(after.byte, 3);
    // A doubled letter typed before the other place moves it.
    let blocks = doc(&["p:aab"]);
    let edit = splice(&blocks, cs(0, 0), "a", None).unwrap();
    let (after, _) = follow(&blocks, cs(0, 0), &edit, (0, 2));
    assert_eq!(after.byte, 3);
}

#[test]
fn a_split_and_a_join_carry_the_other_place_into_the_right_block() {
    let blocks = doc(&["p:no no", "p:after"]);
    let edit = edit::enter(&blocks, cs(0, 3)).unwrap();
    // The place after the split point goes into the new second block.
    let (after, undone) = follow(&blocks, cs(0, 3), &edit, (0, 4));
    let second = edit.change.inserted[1].id;
    assert_eq!((after.block, after.byte), (second, 1));
    assert_eq!((undone.block, undone.byte), (blocks[0].id, 4));
    // A place in a block below the change is not touched.
    let (below, _) = follow(&blocks, cs(0, 3), &edit, (1, 2));
    assert_eq!((below.block, below.byte), (blocks[1].id, 2));
    // Joining two blocks of the same text.
    let blocks = doc(&["p:no", "p:no", "p:after"]);
    let edit = edit::backspace(&blocks, cs(1, 0)).unwrap();
    let (after, undone) = follow(&blocks, cs(1, 0), &edit, (1, 1));
    assert_eq!((after.block, after.byte), (blocks[0].id, 3));
    assert_eq!((undone.block, undone.byte), (blocks[1].id, 1));
}

#[test]
fn deleting_a_word_keeps_the_marks_of_the_other_words() {
    let mut blocks = doc(&["p:aa bb cc"]);
    blocks[0].set_marks(vec![
        marks(0..2, MarkFlags::BOLD),
        marks(6..8, MarkFlags::ITALIC),
    ]);
    let after = applied(&blocks, edit::delete_word_back(&blocks, cs(0, 8)));
    assert_eq!(shown(&after), ["p:aa bb "]);
    assert_eq!(after[0].marks(), [marks(0..2, MarkFlags::BOLD)]);
}

#[test]
fn a_created_block_never_has_the_revision_of_a_loaded_one_nor_of_another_created_block() {
    let loaded = Block::new(BlockId(1), BlockKind::Paragraph, "Text");
    assert_eq!(loaded.rev(), 0);
    let first = Block::created(BlockId(1), BlockKind::Paragraph, "Text".into(), Vec::new());
    let second = Block::created(BlockId(1), BlockKind::Paragraph, "Text".into(), Vec::new());
    assert_ne!(first.rev(), 0);
    assert_ne!(second.rev(), 0);
    assert_ne!(first.rev(), second.rev());
    assert_eq!(
        first.text(),
        loaded.text(),
        "the text is the same, the name is not"
    );
}

#[test]
fn the_virtual_block_has_an_id_no_document_hands_out() {
    assert_eq!(BlockId::VIRTUAL, BlockId(u64::MAX));
    let blocks = doc(&["p:a", "p:b"]);
    assert!(blocks.iter().all(|block| block.id != BlockId::VIRTUAL));
    // Typing into a scene with no block hands out a real id.
    let none: Vec<Block> = Vec::new();
    let after = applied(&none, splice(&none, cs(0, 0), "x", None));
    assert!(after.iter().all(|block| block.id != BlockId::VIRTUAL));
}

/// The bullets numbered the way a file is read: from 0 within one list, and a
/// nested list starts again.
fn numbered(blocks: Vec<Block>) -> Vec<Block> {
    let mut counts: Vec<u64> = Vec::new();
    blocks
        .into_iter()
        .map(|block| {
            let BlockKind::ListItem {
                ordered,
                index,
                depth,
            } = block.kind()
            else {
                counts.clear();
                return block;
            };
            let level = usize::from(depth);
            counts.truncate(level + 1);
            counts.resize(level + 1, 0);
            let index = if ordered { index } else { counts[level] };
            counts[level] += 1;
            Block::new(
                block.id,
                BlockKind::ListItem {
                    ordered,
                    index,
                    depth,
                },
                block.text(),
            )
        })
        .collect()
}

/// Typing `!` at the end of block `target` leaves every other block exactly as
/// it was: id, revision, kind, depth, text and marks.
fn typing_leaves_the_others(spec: &[&str], target: usize) {
    let blocks = numbered(doc(spec));
    let end = blocks[target].text().len();
    let after = applied(&blocks, splice(&blocks, cs(target, end), "!", None));
    assert_eq!(after.len(), blocks.len(), "{spec:?}");
    for (index, (before, now)) in blocks.iter().zip(&after).enumerate() {
        if index != target {
            assert_eq!(before, now, "block {index} of {spec:?} is left alone");
        }
    }
    assert_eq!(after[target].text(), format!("{}!", blocks[target].text()));
}

#[test]
fn typing_in_a_nested_item_keeps_the_depth_of_the_items_around_it() {
    typing_leaves_the_others(&["ul0:a", "ul1:x", "ul1:y", "ul0:b"], 2);
}

#[test]
fn typing_in_a_paragraph_after_a_nested_list_keeps_the_depths_of_the_list() {
    typing_leaves_the_others(&["ul0:a", "ul1:x", "p:", "p:mid"], 3);
    typing_leaves_the_others(&["ul0:a", "ul1:x", "p:mid"], 2);
    typing_leaves_the_others(&["ul0:a", "ul1:x", "ul2:z", "p:after"], 3);
    typing_leaves_the_others(&["ol0:1:a", "ol1:1:x", "ol2:1:z", "p:after"], 3);
}

#[test]
fn typing_in_a_deep_item_keeps_the_parents_and_the_numbers_above_it() {
    typing_leaves_the_others(&["ol0:1:a", "ol1:1:x", "ol1:2:y", "ol0:2:b"], 2);
    typing_leaves_the_others(&["ul0:a", "ul1:x", "ul2:z", "ul2:w", "ul1:y", "ul0:b"], 3);
}
