//! Markers in the file: what a scene file says about `[TODO]`, `\[TODO]` and
//! `[Retcon: note]` is read, written, read again and written again with the
//! same bytes, beside a definition of the same label or not.

mod common;

use common::Page;
use estel_core::edit::Conversion;
use estel_core::{Block, BlockId, BlockKind, SceneDoc};

fn read(file: &str) -> Vec<Block> {
    SceneDoc::parse(file).expect("the file is read").blocks
}

fn write(blocks: Vec<Block>) -> String {
    SceneDoc {
        frontmatter: None,
        blocks,
    }
    .to_markdown()
    .expect("the scene is written")
}

/// Loads, saves, reloads and saves again; the two saves are one text.
fn round(file: &str) -> (Vec<Block>, String) {
    let blocks = read(file);
    let first = write(blocks.clone());
    let again = write(read(&first));
    assert_eq!(
        first, again,
        "a second save writes the same bytes: {file:?}"
    );
    (blocks, first)
}

fn sources(block: &Block) -> Vec<(String, bool)> {
    block
        .markers()
        .into_iter()
        .map(|m| (block.text()[m.found.range].to_owned(), m.escaped))
        .collect()
}

/// The first block with a letter typed at its very start, so the writer has to
/// write the block and cannot keep its bytes.
fn edited(blocks: &[Block]) -> Vec<Block> {
    let mut blocks = blocks.to_vec();
    let first = &mut blocks[0];
    let text = format!("x{}", first.text());
    let marks = first.marks().to_vec();
    first.set_text_at(text, marks, 0..0, 1);
    blocks
}

const NO_DEFINITIONS: &str = "";
const DEFINITIONS: &str = "\n[todo]: http://example.com\n\n[todo: note]: http://example.com\n\n[retcon]: /r\n\n[retcon: new name]: /r\n";
const SHELLS: [(&str, &str); 4] = [("", ""), ("# ", ""), ("> ", ""), ("- ", "")];
const BODIES: [&str; 5] = [
    "a [TODO] b",
    "a [Retcon: new name] b",
    "a [TODO:] b",
    "a [todo: note] b",
    "a [Todo : note] b",
];

fn shelled(prefix: &str, body: &str, definitions: &str) -> String {
    format!("{prefix}{body}\n{definitions}")
}

#[test]
fn an_unedited_marker_keeps_its_bytes_and_is_a_marker_in_every_block_kind() {
    for definitions in [NO_DEFINITIONS, DEFINITIONS] {
        for (prefix, _) in SHELLS {
            for body in BODIES {
                let file = shelled(prefix, body, definitions);
                let (blocks, saved) = round(&file);
                assert!(
                    saved.starts_with(&format!("{prefix}{body}\n")),
                    "{file:?} saved as {saved:?}"
                );
                assert_ne!(blocks[0].kind(), BlockKind::RawPassthrough, "{file:?}");
                let found = sources(&blocks[0]);
                assert_eq!(found.len(), 1, "{file:?}");
                assert!(!found[0].1, "{file:?}");
            }
        }
    }
}

#[test]
fn an_edit_elsewhere_writes_the_marker_as_typed_never_with_a_backslash() {
    for definitions in [NO_DEFINITIONS, DEFINITIONS] {
        for (prefix, _) in SHELLS {
            for body in BODIES {
                let file = shelled(prefix, body, definitions);
                let blocks = read(&file);
                let saved = write(edited(&blocks));
                assert!(
                    saved.starts_with(&format!("{prefix}x{body}\n")),
                    "{file:?} saved as {saved:?}"
                );
                let back = read(&saved);
                assert_eq!(sources(&back[0]), sources(&edited(&blocks)[0]), "{file:?}");
                assert_eq!(write(back), saved, "{file:?}");
            }
        }
    }
}

#[test]
fn a_marker_wins_over_a_definition_with_a_label_that_differs_in_case() {
    let (blocks, saved) = round("a [TODO] b\n\n[todo]: /u\n");
    assert_eq!(sources(&blocks[0]), [("[TODO]".to_owned(), false)]);
    assert_eq!(saved, "a [TODO] b\n\n[todo]: /u\n");
}

#[test]
fn a_blank_before_the_colon_is_not_a_label_match_and_is_a_marker_with_no_link() {
    let (blocks, saved) = round("[Todo : note] x\n\n[todo: note]: /u\n");
    assert_eq!(sources(&blocks[0]), [("[Todo : note]".to_owned(), false)]);
    assert_eq!(saved, "[Todo : note] x\n\n[todo: note]: /u\n");
}

#[test]
fn an_escaped_marker_is_plain_text_that_keeps_its_escape_through_an_edit_elsewhere() {
    for definitions in [NO_DEFINITIONS, DEFINITIONS] {
        for (prefix, _) in SHELLS {
            let file = shelled(prefix, "a \\[TODO] b", definitions);
            let (blocks, saved) = round(&file);
            assert_eq!(saved, file.replace("\n\n\n", "\n\n"), "{file:?}");
            assert_eq!(blocks[0].text(), "a [TODO] b");
            assert_eq!(sources(&blocks[0]), [("[TODO]".to_owned(), true)]);
            let again = write(edited(&blocks));
            assert!(
                again.starts_with(&format!("{prefix}xa \\[TODO] b\n")),
                "{again:?}"
            );
            assert_eq!(sources(&read(&again)[0]), [("[TODO]".to_owned(), true)]);
        }
    }
}

#[test]
fn a_backslash_before_a_backslash_does_not_escape_the_marker() {
    let (blocks, saved) = round("a \\\\[TODO] b\n");
    assert_eq!(blocks[0].text(), "a \\[TODO] b");
    assert_eq!(sources(&blocks[0]), [("[TODO]".to_owned(), false)]);
    assert_eq!(saved, "a \\\\[TODO] b\n");
}

#[test]
fn a_link_of_another_form_keeps_the_whole_block_as_source_text() {
    for file in [
        "a [TODO] and [TODO][x]\n\n[x]: /u\n",
        "a [TODO](http://x) b\n",
        "a [TODO] [text][todo]\n\n[todo]: /u\n",
        "[TODO: a*b]\n\n[todo: a*b]: /u\n",
    ] {
        let (blocks, saved) = round(file);
        assert_eq!(blocks[0].kind(), BlockKind::RawPassthrough, "{file:?}");
        assert_eq!(saved, file, "{file:?}");
    }
}

#[test]
fn a_marker_with_markdown_in_it_beside_a_definition_of_exactly_that_label_is_written_with_a_backslash()
 {
    // The known limit: the marker is a pin in memory and, once saved and
    // read, the backslash makes it plain text. (An asterisk in the note moves
    // the label out of a match, so the corner needs a character that stays.)
    let file = "x\n\n[TODO: a_b]: /u\n";
    let mut blocks = read(file);
    let mut note = Block::created(
        BlockId(50),
        BlockKind::Paragraph,
        "[TODO: a_b]".to_owned(),
        vec![],
    );
    note.set_escaped(vec![]);
    blocks.insert(0, note);
    let saved = write(blocks);
    assert!(saved.starts_with("\\[TODO: a_b]\n"), "{saved:?}");
}

#[test]
fn a_marker_only_the_note_of_which_differs_is_never_a_link() {
    let (blocks, _) = round("[TODO: one] and [TODO: two]\n\n[todo: one]: /u\n");
    assert_eq!(
        sources(&blocks[0]),
        [
            ("[TODO: one]".to_owned(), false),
            ("[TODO: two]".to_owned(), false)
        ]
    );
}

#[test]
fn unregistered_names_stay_prose() {
    for body in [
        "[QUERY] x",
        "[REDACTED] x",
        "[b] x",
        "[TODO2] x",
        "[to do] x",
        "[TODO ] x",
        "[ TODO] x",
    ] {
        let (blocks, saved) = round(&format!("{body}\n"));
        assert!(blocks[0].markers().is_empty(), "{body}");
        assert_eq!(saved, format!("{body}\n"), "{body}");
    }
}

#[test]
fn a_marker_in_source_text_and_in_a_scene_break_is_not_a_marker() {
    let blocks = read("```\n[TODO]\n```\n");
    assert_eq!(blocks[0].kind(), BlockKind::RawPassthrough);
    assert!(blocks[0].markers().is_empty());
}

#[test]
fn typing_a_backslash_then_a_marker_makes_an_escaped_marker_on_the_closing_bracket() {
    let mut page = Page::empty();
    page.type_str("\\[TODO");
    assert!(page.blocks[0].markers().is_empty());
    page.key(']');
    assert_eq!(page.text(), "[TODO]");
    assert_eq!(page.blocks[0].escaped(), &[0]);
    assert_eq!(
        page.last.as_ref().map(|typed| typed.kinds.clone()),
        Some(vec![Conversion::EscapeMarker])
    );
    assert_eq!(write(page.blocks.clone()), "\\[TODO]\n");
    // The caret is after the closing bracket.
    assert_eq!(page.selection.head.byte, 6);
}

#[test]
fn undo_of_a_typed_escape_gives_the_literal_characters_then_the_text_before() {
    let mut page = Page::empty();
    page.type_str("\\[TODO]");
    page.undo();
    assert_eq!(page.text(), "\\[TODO]");
    assert!(page.blocks[0].escaped().is_empty());
    assert_eq!(page.blocks[0].markers().len(), 1);
    page.undo();
    assert_eq!(page.text(), "\\[TODO");
}

#[test]
fn an_edit_elsewhere_in_the_block_keeps_the_escape() {
    let mut page = Page::empty();
    page.type_str("a \\[TODO]");
    page.caret(0, 0);
    page.type_str("ab");
    assert_eq!(page.text(), "aba [TODO]");
    assert_eq!(page.blocks[0].escaped(), &[4]);
    page.caret(0, page.blocks[0].text().len());
    page.type_str(" end");
    assert_eq!(page.blocks[0].escaped(), &[4]);
    assert_eq!(write(page.blocks.clone()), "aba \\[TODO] end\n");
}

#[test]
fn deleting_the_closing_bracket_of_an_escaped_marker_and_typing_it_again_makes_a_live_one() {
    let mut page = Page::empty();
    page.type_str("\\[TODO]");
    assert_eq!(page.blocks[0].escaped(), &[0]);
    for edit in estel_core::edit::backspace(&page.blocks, page.selection).into_iter() {
        edit.change.apply(&mut page.blocks).unwrap();
    }
    assert_eq!(page.text(), "[TODO");
    assert!(page.blocks[0].escaped().is_empty());
}

#[test]
fn a_backslash_not_right_before_a_closing_marker_stays_text() {
    let mut page = Page::empty();
    page.type_str("a \\ [TODO]");
    assert_eq!(page.text(), "a \\ [TODO]");
    assert!(page.blocks[0].escaped().is_empty());
    assert_eq!(write(page.blocks.clone()), "a \\ [TODO]\n");
}

#[test]
fn an_inline_form_never_marks_a_marker() {
    let mut page = Page::empty();
    page.type_str("*a [TODO] b*");
    assert_eq!(page.text(), "*a [TODO] b*");
    assert!(page.blocks[0].marks().is_empty());
    let mut page = Page::empty();
    page.type_str("*a* [TODO]");
    assert_eq!(page.text(), "a [TODO]");
}

#[test]
fn an_escaped_marker_is_text_to_an_inline_form_and_to_a_format_key_alike() {
    // `\[TODO]` is escaped: the italic form closes around it.
    let escaped = Block::new(BlockId(1), BlockKind::Paragraph, "*a [TODO] b").with_escaped(vec![3]);
    let mut page = Page::with(vec![escaped]);
    page.key('*');
    assert_eq!(page.text(), "a [TODO] b");
    assert_eq!(page.blocks[0].marks().len(), 1);
    assert_eq!(page.blocks[0].marks()[0].range, 0..10);
    // The same for the strike and the bold.
    for (opener, closer) in [("~~", "~"), ("**", "*")] {
        let text = format!("{opener}a [TODO] b{closer}");
        let escaped = Block::new(BlockId(1), BlockKind::Paragraph, text)
            .with_escaped(vec![3 + opener.len() - 1]);
        let mut page = Page::with(vec![escaped]);
        page.key(closer.chars().next().unwrap());
        assert_eq!(page.text(), "a [TODO] b", "{opener}");
    }
    // An unescaped marker is not text to it.
    let live = Block::new(BlockId(1), BlockKind::Paragraph, "*a [TODO] b");
    let mut page = Page::with(vec![live]);
    page.key('*');
    assert_eq!(page.text(), "*a [TODO] b*");
}

fn paragraph(text: &str) -> Vec<Block> {
    vec![Block::new(BlockId(1), BlockKind::Paragraph, text)]
}

fn apply(blocks: &mut Vec<Block>, edit: Option<estel_core::edit::Edit>) -> bool {
    match edit {
        Some(edit) => {
            edit.change.apply(blocks).unwrap();
            true
        }
        None => false,
    }
}

#[test]
fn collapsing_a_marker_with_no_note_drops_the_colon_and_the_blanks_around_it() {
    for (before, after) in [
        ("a [Todo : ] b", "a [Todo] b"),
        ("a [TODO:] b", "a [TODO] b"),
        ("a [retcon \t:\t ] b", "a [retcon] b"),
    ] {
        let mut blocks = paragraph(before);
        let start = blocks[0].markers()[0].found.range.start;
        let edit = estel_core::edit::collapse_edit(&blocks, 0, start);
        assert!(apply(&mut blocks, edit), "{before}");
        assert_eq!(blocks[0].text(), after);
    }
}

#[test]
fn collapsing_leaves_a_marker_with_a_note_or_none_or_an_escaped_one_alone() {
    for text in ["[TODO: x]", "[TODO]", "[TODO:\u{a0}]", "[Todo : \u{a0} ]"] {
        let blocks = paragraph(text);
        assert!(
            estel_core::edit::collapse_edit(&blocks, 0, 0).is_none(),
            "{text}"
        );
    }
    let escaped =
        vec![Block::new(BlockId(1), BlockKind::Paragraph, "[TODO:]").with_escaped(vec![0])];
    assert!(estel_core::edit::collapse_edit(&escaped, 0, 0).is_none());
    assert!(estel_core::edit::collapse_edit(&paragraph("[TODO:]"), 0, 1).is_none());
}

#[test]
fn a_format_key_never_marks_marker_bytes() {
    use estel_core::MarkFlags;
    use estel_core::edit::{Point, Selection, toggle_mark};
    let at = |byte| Point { index: 0, byte };
    let blocks = paragraph("ab [TODO] cd");
    let all = Selection {
        anchor: at(0),
        head: at(12),
    };
    let mut marked = blocks.clone();
    let edit = toggle_mark(&marked, all, MarkFlags::BOLD);
    assert!(apply(&mut marked, edit));
    let ranges: Vec<_> = marked[0].marks().iter().map(|m| m.range.clone()).collect();
    assert_eq!(ranges, [0..3, 9..12]);
    // Only marker bytes: nothing to do.
    let only = Selection {
        anchor: at(3),
        head: at(9),
    };
    assert!(toggle_mark(&blocks, only, MarkFlags::BOLD).is_none());
    // A selection that only touches the marker's edge holds none of its bytes.
    let touching = Selection {
        anchor: at(0),
        head: at(3),
    };
    assert!(toggle_mark(&blocks, touching, MarkFlags::ITALIC).is_some());
    // Is bold is judged on the other characters: all of them bold, so the key clears.
    let edit = toggle_mark(&marked, all, MarkFlags::BOLD);
    assert!(apply(&mut marked, edit));
    assert!(marked[0].marks().is_empty());
    // An escaped marker is ordinary text and takes the mark.
    let mut escaped =
        vec![Block::new(BlockId(1), BlockKind::Paragraph, "ab [TODO] cd").with_escaped(vec![3])];
    let edit = toggle_mark(&escaped, all, MarkFlags::BOLD);
    assert!(apply(&mut escaped, edit));
    assert_eq!(escaped[0].marks().len(), 1);
    assert_eq!(escaped[0].marks()[0].range, 0..12);
}

/// The blocks of a file with the text of the first block replaced as a typed
/// text is, so the writer has to write it.
fn typed_into_first(file: &str, text: &str) -> Vec<Block> {
    let mut blocks = read(file);
    blocks[0].set_text(text.to_owned(), Vec::new());
    blocks
}

#[test]
fn a_typed_bang_before_a_marker_beside_its_definition_is_written_so_the_reader_takes_no_image() {
    for (prefix, _) in SHELLS {
        for (typed, defined, written) in [
            ("![TODO]", "[todo]: /u", "\\![TODO]"),
            ("a ![TODO] b", "[todo]: /u", "a \\![TODO] b"),
            ("![TODO: note]", "[todo: note]: /u", "\\![TODO: note]"),
            ("!![TODO]", "[todo]: /u", "!\\![TODO]"),
            (
                "![Retcon: new name]",
                "[retcon: new name]: /r",
                "\\![Retcon: new name]",
            ),
        ] {
            let file = format!("{prefix}start\n\n{defined}\n");
            let blocks = typed_into_first(&file, typed);
            let saved = write(blocks);
            assert!(
                saved.starts_with(&format!("{prefix}{written}\n")),
                "{typed:?} after {file:?} is written {saved:?}"
            );
            let back = read(&saved);
            assert_ne!(back[0].kind(), BlockKind::RawPassthrough, "{saved:?}");
            assert_eq!(back[0].text(), typed, "{saved:?}");
            assert_eq!(sources(&back[0]).len(), 1, "{saved:?}");
            assert_eq!(write(back), saved, "a second save: {saved:?}");
        }
    }
}

/// What the writer writes for a typed first block of `text` (with the markers
/// at `escaped` plain text, and `bold` marked) in a file whose other block is
/// `defined`.
fn written_first(
    text: &str,
    escaped: &[usize],
    bold: Option<std::ops::Range<usize>>,
    defined: &str,
) -> String {
    let mut blocks = read(&format!("start\n\n{defined}\n"));
    blocks[0].set_text(text.to_owned(), Vec::new());
    if let Some(range) = bold {
        blocks[0].set_marks(vec![estel_core::Mark {
            range,
            flags: estel_core::MarkFlags::BOLD,
        }]);
    }
    blocks[0] = blocks[0].clone().with_escaped(escaped.to_vec());
    let saved = write(blocks);
    saved.lines().next().expect("a line").to_owned()
}

#[test]
fn the_writer_gives_way_the_bang_beside_a_marker_and_only_that_bang() {
    let defined = "[todo]: /u";
    // The bang right before the marker is the one that is escaped, once.
    assert_eq!(written_first("![TODO]", &[], None, defined), "\\![TODO]");
    assert_eq!(written_first("!![TODO]", &[], None, defined), "!\\![TODO]");
    // A backslash of the text before the bang is written as one of its own,
    // and the bang after it still stands unescaped, so it is escaped too.
    assert_eq!(
        written_first("\\![TODO]", &[], None, defined),
        "\\\\\\![TODO]"
    );
    // An escaped marker is text: the bang before it is not an image mark
    // for a marker, and the escape is what keeps it from a link.
    assert_eq!(written_first("![TODO]", &[1], None, defined), "!\\[TODO]");
    // A bang inside a mark has a delimiter between it and the marker.
    assert_eq!(
        written_first("a![TODO]", &[], Some(0..2), defined),
        "**a!**[TODO]"
    );
    // No definition of the label: nothing is escaped.
    assert_eq!(
        written_first("![TODO]", &[], None, "[other]: /u"),
        "![TODO]"
    );
    assert_eq!(
        written_first("!![TODO]", &[], None, "[other]: /u"),
        "!![TODO]"
    );
}

#[test]
fn a_bang_before_a_marker_is_left_alone_when_no_definition_makes_an_image() {
    for (prefix, _) in SHELLS {
        let file = format!("{prefix}start\n\n[other]: /u\n");
        let saved = write(typed_into_first(&file, "a ![TODO] b"));
        assert!(
            saved.starts_with(&format!("{prefix}a ![TODO] b\n")),
            "{saved:?}"
        );
        let back = read(&saved);
        assert_ne!(back[0].kind(), BlockKind::RawPassthrough, "{saved:?}");
    }
}

#[test]
fn a_loaded_escaped_bang_before_a_marker_stays_a_literal_bang_and_a_pin_after_an_edit_elsewhere() {
    for (prefix, _) in SHELLS {
        let file = format!("{prefix}\\![TODO] b\n\n[todo]: /u\n");
        let (blocks, saved) = round(&file);
        assert_eq!(saved, file);
        assert_eq!(blocks[0].text(), "![TODO] b");
        assert_eq!(sources(&blocks[0]), [("[TODO]".to_owned(), false)]);
        let saved = write(edited(&blocks));
        assert!(
            saved.starts_with(&format!("{prefix}x\\![TODO] b\n")),
            "{saved:?}"
        );
        let back = read(&saved);
        assert_eq!(back[0].text(), "x![TODO] b");
        assert_eq!(write(back), saved);
    }
}

#[test]
fn an_unedited_block_the_reader_takes_as_an_image_stays_source_text_with_its_bytes() {
    let file = "![TODO] b\n\n[todo]: /u\n";
    let (blocks, saved) = round(file);
    assert_eq!(blocks[0].kind(), BlockKind::RawPassthrough);
    assert_eq!(saved, file);
}

const ARMS: [(estel_core::MarkFlags, &str); 3] = [
    (estel_core::MarkFlags::BOLD, "**"),
    (estel_core::MarkFlags::ITALIC, "*"),
    (estel_core::MarkFlags::STRIKE, "~~"),
];

/// A paragraph `ab` with the caret between the letters and `flags` armed.
fn armed_between_letters(flags: estel_core::MarkFlags) -> Page {
    let mut page = Page::paragraphs(&["ab"]);
    page.caret(0, 1);
    page.pending = Some(flags);
    page
}

/// What the page writes, read again: one block, the marker a pin, the text the
/// same, and the marker's bytes standing whole in the file. A second save is
/// the same.
fn saved_whole(page: &Page, marker: &str) -> String {
    let saved = write(page.blocks.clone());
    assert!(
        saved.contains(marker),
        "{marker:?} stands whole in {saved:?}"
    );
    let back = read(&saved);
    assert_eq!(back.len(), page.blocks.len(), "{saved:?}");
    for (was, now) in page.blocks.iter().zip(&back) {
        assert_eq!(was.text(), now.text(), "{saved:?}");
        assert_eq!(sources(was), sources(now), "{saved:?}");
    }
    assert_eq!(write(back), saved, "a second save");
    saved
}

#[test]
fn an_armed_format_never_leaves_a_mark_edge_inside_a_marker_that_is_typed() {
    for (flags, delimiter) in ARMS {
        // Letter by letter.
        let mut page = armed_between_letters(flags);
        page.type_str("[TODO]");
        assert_eq!(page.text(), "a[TODO]b");
        assert!(
            page.blocks[0]
                .marks()
                .iter()
                .all(|m| m.range.end <= 1 || m.range.start >= 7),
            "{delimiter}: {:?}",
            page.blocks[0].marks()
        );
        assert_eq!(saved_whole(&page, "a[TODO]b"), "a[TODO]b\n");
        // The format is still armed for what comes after.
        assert_eq!(page.pending, Some(flags));
        page.type_str("c");
        assert_eq!(page.text(), "a[TODO]cb");
        let saved = saved_whole(&page, "[TODO]");
        assert!(
            saved.contains(&format!("{delimiter}c{delimiter}")),
            "{saved:?}"
        );

        // The same with a note.
        let mut page = armed_between_letters(flags);
        page.type_str("[Retcon: new name]");
        assert_eq!(
            saved_whole(&page, "[Retcon: new name]"),
            "a[Retcon: new name]b\n"
        );

        // The format is switched off in the middle of the marker.
        let mut page = armed_between_letters(flags);
        page.type_str("[TO");
        page.pending = Some(estel_core::MarkFlags::NONE);
        page.type_str("DO]");
        assert_eq!(saved_whole(&page, "a[TODO]b"), "a[TODO]b\n");
        // And switched on in the middle.
        let mut page = armed_between_letters(estel_core::MarkFlags::NONE);
        page.type_str("[TO");
        page.pending = Some(flags);
        page.type_str("DO]");
        assert_eq!(saved_whole(&page, "a[TODO]b"), "a[TODO]b\n");
    }
}

#[test]
fn a_marker_typed_whole_with_a_format_given_carries_none_on_its_bytes() {
    use estel_core::edit::{Selection, splice};
    for (flags, _) in ARMS {
        let mut page = armed_between_letters(flags);
        let edit = splice(&page.blocks, page.selection, "[TODO]", Some(flags)).expect("the edit");
        edit.change.apply(&mut page.blocks).expect("it applies");
        assert_eq!(page.text(), "a[TODO]b");
        assert_eq!(saved_whole(&page, "a[TODO]b"), "a[TODO]b\n");
        let _: Option<Selection> = None;
    }
}

#[test]
fn a_marker_typed_into_a_run_of_the_format_stays_whole_in_the_file() {
    // The mark runs through it with marked characters on both sides: it stays.
    for (_, delimiter) in ARMS {
        let file = format!("{delimiter}some  bold{delimiter}\n");
        let mut page = Page::with(read(&file));
        page.caret(0, 5);
        page.type_str("[TODO]");
        assert_eq!(page.text(), "some [TODO] bold");
        let saved = saved_whole(&page, "[TODO]");
        assert_eq!(saved, format!("{delimiter}some [TODO] bold{delimiter}\n"));

        // At the start of the run: it has no letter before it, so it is plain.
        let mut page = Page::with(read(&format!("{delimiter}bold{delimiter}\n")));
        page.caret(0, 0);
        page.type_str("[TODO]");
        let saved = saved_whole(&page, "[TODO]");
        assert_eq!(saved, format!("[TODO]{delimiter}bold{delimiter}\n"));

        // At its end: the format would go on into it with a letter on one
        // side only, so the marker is left out of the run and the format stays
        // armed for what comes after.
        let mut page = Page::with(read(&format!("{delimiter}bold{delimiter}\n")));
        page.caret(0, 4);
        page.type_str("[TODO]");
        let saved = saved_whole(&page, "[TODO]");
        assert_eq!(saved, format!("{delimiter}bold{delimiter}[TODO]\n"));
        page.type_str("c");
        let saved = saved_whole(&page, "[TODO]");
        assert_eq!(
            saved,
            format!("{delimiter}bold{delimiter}[TODO]{delimiter}c{delimiter}\n")
        );
    }
}

#[test]
fn text_that_closes_a_marker_over_a_mark_leaves_the_marker_whole() {
    // The closing bracket comes last, over bold letters that are inside.
    let mut page = Page::with(read("a [TO**DO**\n"));
    page.caret(0, 7);
    page.type_str("]");
    assert_eq!(page.text(), "a [TODO]");
    let saved = saved_whole(&page, "[TODO]");
    assert_eq!(saved, "a [TODO]\n");
    // A marker that was loaded with a mark inside and is not touched keeps it.
    let file = "a [TODO: **b** c] d\n";
    let blocks = read(file);
    let marks_before = blocks[0].marks().to_vec();
    let mut page = Page::with(blocks);
    page.caret(0, 0);
    page.type_str("x");
    assert_eq!(
        page.blocks[0].marks(),
        marks_before
            .iter()
            .map(|m| estel_core::Mark {
                range: m.range.start + 1..m.range.end + 1,
                flags: m.flags
            })
            .collect::<Vec<_>>()
    );
}

/// A block read from nothing but its text and marks: a marker with a mark that
/// starts at its edge, as a document left by earlier edits can hold.
fn marked_block(text: &str, marks: Vec<(std::ops::Range<usize>, estel_core::MarkFlags)>) -> Block {
    let mut block = Block::new(BlockId(1), BlockKind::Paragraph, text);
    block.set_marks(
        marks
            .into_iter()
            .map(|(range, flags)| estel_core::Mark { range, flags })
            .collect(),
    );
    block
}

#[test]
fn a_mark_edge_at_a_marker_beside_a_joiner_or_an_accent_leaves_it_whole() {
    use estel_core::MarkFlags;
    // A joiner, an accent and a direction mark join the word as a letter does:
    // a delimiter cannot stand between them and a bracket.
    for beside in ["\u{200d}", "e\u{301}", "\u{200e}", "\u{200b}", "a"] {
        // Bold from the marker on, a blank last in it; the edit is before.
        let text = format!("{beside}[TODO] z");
        let start = beside.len();
        let mut page = Page::with(vec![marked_block(
            &text,
            vec![(start..start + 7, MarkFlags::BOLD)],
        )]);
        page.caret(0, 0);
        page.type_str("y");
        saved_whole(&page, "[TODO]");
        // The same with the mark ending at the marker's end.
        let text = format!("[TODO]{beside} x");
        let mut page = Page::with(vec![marked_block(&text, vec![(0..6, MarkFlags::ITALIC)])]);
        page.caret(0, text.len());
        page.type_str("y");
        saved_whole(&page, "[TODO]");
    }
}

#[test]
fn a_mark_that_runs_through_a_marker_beside_a_different_mark_leaves_it_whole() {
    use estel_core::MarkFlags;
    // Bold goes on past the marker while italic stops at its edge: the writer
    // closes and opens both there, so the marker is left out of the bold.
    let both = MarkFlags::BOLD | MarkFlags::ITALIC;
    let (it, bold) = (MarkFlags::ITALIC, MarkFlags::BOLD);
    // Loaded with the run through it, then an edit before it.
    let text = "Third ma> quotedT![TODO]O [Todo : x";
    for marks in [
        vec![(15..16, it), (16..18, both), (18..25, bold)],
        vec![(16..18, both), (18..25, bold)],
        vec![
            (16..18, both),
            (18..25, bold),
            (27..32, bold),
            (33..35, bold),
        ],
    ] {
        let mut page = Page::with(vec![marked_block(text, marks)]);
        page.caret(0, 0);
        page.type_str("y");
        saved_whole(&page, "[TODO]");
    }
    for text in ["T![TODO O x", "T! [TODO O x", "T!x[TODO O x"] {
        let open = text.find('[').unwrap();
        let mut page = Page::with(vec![marked_block(
            text,
            vec![(0..open, both), (open..text.len(), MarkFlags::BOLD)],
        )]);
        page.caret(0, open + 5);
        page.type_str("]");
        assert_eq!(page.blocks[0].markers().len(), 1);
        saved_whole(&page, "[TODO]");
    }
}

#[test]
fn an_even_run_of_backslashes_before_a_marker_is_text_and_leaves_the_marker_live() {
    // Loaded: `\\[TODO]` is a backslash and a marker.
    for (prefix, _) in SHELLS {
        let file = format!("{prefix}a \\\\[TODO] b\n");
        let (blocks, saved) = round(&file);
        assert_eq!(saved, file);
        assert_eq!(blocks[0].text(), "a \\[TODO] b");
        assert_eq!(sources(&blocks[0]), [("[TODO]".to_owned(), false)]);
        // Edited elsewhere in the block, the bytes are the same.
        let saved = write(edited(&blocks));
        assert_eq!(saved, format!("{prefix}xa \\\\[TODO] b\n"));
        let back = read(&saved);
        assert_eq!(back[0].text(), "xa \\[TODO] b");
        assert_eq!(sources(&back[0]), [("[TODO]".to_owned(), false)]);
    }
    // Four backslashes in the file are two in the text, and the marker is live.
    let (blocks, saved) = round("\\\\\\\\[TODO]\n");
    assert_eq!(blocks[0].text(), "\\\\[TODO]");
    assert_eq!(sources(&blocks[0]), [("[TODO]".to_owned(), false)]);
    assert_eq!(saved, "\\\\\\\\[TODO]\n");

    // Typed: two backslashes and a marker.
    let mut page = Page::empty();
    page.type_str("\\\\[TODO]");
    assert_eq!(page.text(), "\\\\[TODO]");
    assert_eq!(sources(&page.blocks[0]), [("[TODO]".to_owned(), false)]);
    let saved = write(page.blocks.clone());
    assert_eq!(saved, "\\\\\\\\[TODO]\n");
    let back = read(&saved);
    assert_eq!(back[0].text(), "\\\\[TODO]");
    assert_eq!(sources(&back[0]), [("[TODO]".to_owned(), false)]);
    assert_eq!(write(back), saved);
    // One typed backslash, then a marker: an escape the typed bracket makes.
    let mut page = Page::empty();
    page.type_str("\\[TODO]");
    assert_eq!(sources(&page.blocks[0]), [("[TODO]".to_owned(), true)]);
}

#[test]
fn an_escape_is_not_kept_on_a_bracket_typed_over_the_escaped_one() {
    use estel_core::edit::{Point, Selection};
    let at = |byte| Point { index: 0, byte };
    let escaped = Block::new(BlockId(1), BlockKind::Paragraph, "x [TODO] y").with_escaped(vec![2]);
    let mut page = Page::with(vec![escaped]);
    page.selection = Selection {
        anchor: at(2),
        head: at(3),
    };
    page.key('[');
    assert_eq!(page.text(), "x [TODO] y");
    assert_eq!(sources(&page.blocks[0]), [("[TODO]".to_owned(), false)]);
    assert!(page.blocks[0].escaped().is_empty());
    // A key that types something else over it leaves no marker to escape.
    let escaped = Block::new(BlockId(1), BlockKind::Paragraph, "x [TODO] y").with_escaped(vec![2]);
    let mut page = Page::with(vec![escaped]);
    page.selection = Selection {
        anchor: at(2),
        head: at(3),
    };
    page.key('(');
    assert!(sources(&page.blocks[0]).is_empty());
    assert!(page.blocks[0].escaped().is_empty());
}
