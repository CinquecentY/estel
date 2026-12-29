//! Pasted text as blocks, and where blocks go when they are pasted.

mod common;

use common::{DIALOGUE, Page, at, show};
use estel_core::edit::{self, OpenQuotes, Selection};
use estel_core::paste::{BreakLine, PasteSource, Tidy, blocks, break_lines, for_raw, text_of};
use estel_core::{Block, BlockId, BlockKind, Mark, MarkFlags, SceneDoc};

fn plain(text: &str) -> Vec<String> {
    blocks(PasteSource::Plain(text), Tidy::Off)
        .iter()
        .map(show)
        .collect()
}

fn tidy(text: &str) -> Vec<String> {
    blocks(PasteSource::Plain(text), edit::tidy_at(&[], at(0, 0)))
        .iter()
        .map(show)
        .collect()
}

#[test]
fn every_kind_of_line_end_ends_a_paragraph_and_blank_runs_are_one_end() {
    assert_eq!(plain("a\nb"), ["p:a", "p:b"]);
    assert_eq!(plain("a\r\nb"), ["p:a", "p:b"]);
    assert_eq!(plain("a\rb"), ["p:a", "p:b"]);
    assert_eq!(plain("a\u{2028}b\u{2029}c"), ["p:a", "p:b", "p:c"]);
    // Vertical tab, form feed and next line end a line too: two words are
    // never glued together.
    assert_eq!(plain("line\u{85}next"), ["p:line", "p:next"]);
    assert_eq!(plain("a\u{b}b\u{c}c"), ["p:a", "p:b", "p:c"]);
    assert_eq!(plain("a\u{85}\u{85}b\r\u{c}c"), ["p:a", "p:b", "p:c"]);
    assert_eq!(plain("a\n\n\n\nb"), ["p:a", "p:b"]);
    assert_eq!(plain("a\n \t \nb\n"), ["p:a", "p:b"]);
    assert_eq!(plain("\n\n a\n\n"), ["p: a"]);
    assert!(plain("").is_empty());
    assert!(plain("\n \n\t\n").is_empty());
    assert_eq!(plain("only"), ["p:only"]);
}

#[test]
fn tabs_at_a_line_edge_go_and_inside_a_line_are_one_space() {
    assert_eq!(plain("\t\ta\t"), ["p:a"]);
    assert_eq!(plain("a\tb"), ["p:a b"]);
    assert_eq!(plain("a\t\tb"), ["p:a  b"]);
    assert_eq!(plain("  \ta"), ["p:   a"]);
}

#[test]
fn other_control_characters_go_and_nothing_else_is_touched() {
    assert_eq!(plain("a\u{0}b\u{7}c\u{1b}d"), ["p:abcd"]);
    assert_eq!(
        plain("caf\u{e9} \u{1F468}\u{200D}\u{1F469} \u{5e9}\u{5dc}"),
        ["p:caf\u{e9} \u{1F468}\u{200D}\u{1F469} \u{5e9}\u{5dc}"]
    );
}

#[test]
fn markdown_symbols_and_break_lines_stay_text() {
    assert_eq!(
        plain("# not a heading\n> not a quote\n- not a list\n**not bold**"),
        [
            "p:# not a heading",
            "p:> not a quote",
            "p:- not a list",
            "p:**not bold**"
        ]
    );
    assert_eq!(
        plain("***\n* * *\n---\n___"),
        ["p:***", "p:* * *", "p:---", "p:___"]
    );
}

#[test]
fn tidying_curls_quotes_and_makes_an_em_dash_of_exactly_two_hyphens() {
    assert_eq!(
        tidy("He said \"no\" -- twice."),
        ["p:He said \u{201C}no\u{201D} \u{2014} twice."]
    );
    assert_eq!(
        tidy("'tis it's 'x'"),
        ["p:\u{2018}tis it\u{2019}s \u{2018}x\u{2019}"]
    );
    assert_eq!(tidy("a---b a----b"), ["p:a---b a----b"]);
    assert_eq!(tidy("a-b"), ["p:a-b"]);
    assert_eq!(tidy("\u{201C}x\u{201D} ... "), ["p:\u{201C}x\u{201D} ... "]);
    assert_eq!(
        tidy("\"a\"\n\"b\""),
        ["p:\u{201C}a\u{201D}", "p:\u{201C}b\u{201D}"]
    );
    // Nested.
    assert_eq!(tidy("\"'a'\""), ["p:\u{201C}\u{2018}a\u{2019}\u{201D}"]);
}

#[test]
fn the_first_quote_is_read_by_the_character_before_the_caret() {
    let tidied = |before: Option<char>| {
        blocks(
            PasteSource::Plain("\"x\""),
            Tidy::On {
                before,
                open: OpenQuotes::default(),
            },
        )
        .iter()
        .map(show)
        .collect::<Vec<_>>()
    };
    assert_eq!(tidied(None), ["p:\u{201C}x\u{201D}"]);
    assert_eq!(tidied(Some(' ')), ["p:\u{201C}x\u{201D}"]);
    assert_eq!(tidied(Some('a')), ["p:\u{201D}x\u{201D}"]);
    assert_eq!(tidied(Some('(')), ["p:\u{201C}x\u{201D}"]);
    // Only the first block has a character before it.
    let two = blocks(
        PasteSource::Plain("\"x\"\n\"y\""),
        Tidy::On {
            before: Some('a'),
            open: OpenQuotes::default(),
        },
    );
    assert_eq!(show(&two[0]), "p:\u{201D}x\u{201D}");
    assert_eq!(show(&two[1]), "p:\u{201C}y\u{201D}");
}

#[test]
fn without_tidying_straight_characters_stay() {
    assert_eq!(
        plain("He said \"no\" -- twice..."),
        ["p:He said \"no\" -- twice..."]
    );
}

#[test]
fn a_fenced_code_block_and_a_table_become_raw_blocks_with_their_exact_text() {
    let text = "before\n\n```rust\nlet x = \"a\" -- 1;\n\n    indented\n```\n\nbetween\n\n| a | b |\n|---|---|\n| \"1\" | 2 |\n\nafter";
    let shown = blocks(PasteSource::Plain(text), edit::tidy_at(&[], at(0, 0)));
    let kinds: Vec<_> = shown.iter().map(show).collect();
    assert_eq!(kinds[0], "p:before");
    assert_eq!(
        kinds[1],
        "raw:```rust\nlet x = \"a\" -- 1;\n\n    indented\n```"
    );
    assert_eq!(kinds[2], "p:between");
    assert_eq!(kinds[3], "raw:| a | b |\n|---|---|\n| \"1\" | 2 |");
    assert_eq!(kinds[4], "p:after");
    assert_eq!(kinds.len(), 5);
}

#[test]
fn a_fence_with_no_closing_line_runs_to_the_end_and_tilde_fences_count() {
    assert_eq!(plain("```\nx\ny"), ["raw:```\nx\ny"]);
    assert_eq!(plain("~~~\nx\n~~~\nz"), ["raw:~~~\nx\n~~~", "p:z"]);
    // Four spaces of indent are not a fence; a bar in a dialogue line is not a table.
    assert_eq!(plain("    code-looking"), ["p:    code-looking"]);
    assert_eq!(
        plain("\"yes | no\" she said\nnext"),
        ["p:\"yes | no\" she said", "p:next"]
    );
    assert_eq!(plain("a | b\nc | d"), ["p:a | b", "p:c | d"]);
}

#[test]
fn a_pasted_table_and_fence_keep_their_bytes_through_save_reload_and_save() {
    let table = "| a | b |\n|---|---|\n| 1 | 2 |";
    let fence = "```\ncode\n```";
    for source in [table, fence] {
        let mut page = Page::paragraphs(&["one", ""]);
        page.caret(1, 0);
        let pasted = blocks(PasteSource::Plain(source), edit::tidy_at(&[], at(0, 0)));
        assert!(page.paste(&pasted, &for_raw(source)));
        // An edit elsewhere.
        page.caret(0, 3);
        page.type_str("!");
        let doc = SceneDoc {
            frontmatter: None,
            blocks: page.blocks.clone(),
        };
        let first = doc.to_markdown().expect("written");
        assert!(first.contains(source), "{first}");
        let reread = SceneDoc::parse(&first).expect("read");
        let second = reread.to_markdown().expect("written again");
        assert_eq!(first, second);
        let again = SceneDoc::parse(&second).expect("read");
        assert_eq!(second, again.to_markdown().expect("written"));
    }
}

#[test]
fn a_pasted_fence_with_no_closing_line_is_verbatim_and_a_save_adds_only_the_closing_line() {
    let mut page = Page::paragraphs(&["one", ""]);
    page.caret(1, 0);
    let pasted = blocks(
        PasteSource::Plain("```\ncode"),
        edit::tidy_at(&[], at(0, 0)),
    );
    assert_eq!(pasted.len(), 1);
    assert_eq!(pasted[0].text(), "```\ncode");
    page.paste(&pasted, "```\ncode");
    assert_eq!(page.blocks[1].text(), "```\ncode");
    let doc = SceneDoc {
        frontmatter: None,
        blocks: page.blocks.clone(),
    };
    let first = doc.to_markdown().expect("written");
    // The writer closes the fence; nothing else about the text changes.
    assert_eq!(first, "one\n\n```\ncode\n```\n");
    let reread = SceneDoc::parse(&first).expect("read");
    assert_eq!(first, reread.to_markdown().expect("written again"));
}

#[test]
fn text_for_a_raw_block_keeps_line_feeds_and_tabs_and_drops_other_controls() {
    assert_eq!(
        for_raw("a\r\nb\rc\u{2028}d\te\u{0}f\n\n\ng"),
        "a\nb\nc\nd\te f\n\n\ng".replace("e f", "ef")
    );
    assert_eq!(
        text_of(&blocks(PasteSource::Plain("a\n\nb"), Tidy::Off)),
        "a\nb"
    );
}

fn heading_marks() -> Block {
    Block::created(
        BlockId(0),
        BlockKind::Paragraph,
        "bold plain".to_owned(),
        vec![Mark {
            range: 0..4,
            flags: MarkFlags::BOLD,
        }],
    )
}

#[test]
fn break_lines_are_three_or_more_of_one_marker_with_blanks_between() {
    let make = |lines: &[&str]| -> Vec<Block> {
        lines
            .iter()
            .enumerate()
            .map(|(i, t)| Block::new(BlockId(i as u64), BlockKind::Paragraph, *t))
            .collect()
    };
    let found = |lines: &[&str]| -> Vec<usize> {
        break_lines(&make(lines)).iter().map(|b| b.index).collect()
    };
    assert_eq!(
        found(&[
            "***", "* * *", "---", "- - -", "___", "_ _ _", "****", " *  * * ", "- - - -"
        ]),
        (0..9).collect::<Vec<_>>()
    );
    assert!(
        found(&[
            "**", "--", "__", "- - x", "-- -x", "*-*", "a ***", "*** a", "", "-_-", "* - *"
        ])
        .is_empty()
    );
    let mixed = vec![
        Block::new(BlockId(0), BlockKind::Heading(1), "***"),
        Block::new(BlockId(1), BlockKind::Paragraph, "***"),
        Block::new(
            BlockId(2),
            BlockKind::ListItem {
                ordered: false,
                index: 0,
                depth: 0,
            },
            "---",
        ),
    ];
    assert_eq!(break_lines(&mixed), vec![BreakLine { index: 1 }]);
    let _ = heading_marks();
}

fn texts(page: &Page) -> Vec<String> {
    page.shown()
}

fn pasted(lines: &[&str]) -> Vec<Block> {
    blocks(PasteSource::Plain(&lines.join("\n")), Tidy::Off)
}

fn page_with(kind: BlockKind, text: &str) -> Page {
    Page::with(vec![Block::new(BlockId(0), kind, text)])
}

const ITEM: BlockKind = BlockKind::ListItem {
    ordered: false,
    index: 0,
    depth: 0,
};

#[test]
fn one_pasted_paragraph_is_text_of_the_block_it_lands_in_for_every_kind() {
    for (kind, label) in [
        (BlockKind::Paragraph, "p"),
        (BlockKind::Heading(2), "h2"),
        (BlockKind::Blockquote, "q"),
        (ITEM, "ul0"),
    ] {
        let mut page = page_with(kind, "headtail");
        page.caret(0, 4);
        page.paste(&pasted(&["MID"]), "MID");
        assert_eq!(texts(&page), [format!("{label}:headMIDtail")]);
        assert_eq!(page.selection.head, at(0, 7));
        // At the start and at the end.
        let mut page = page_with(kind, "abc");
        page.caret(0, 0);
        page.paste(&pasted(&["X"]), "X");
        assert_eq!(texts(&page), [format!("{label}:Xabc")]);
        let mut page = page_with(kind, "abc");
        page.caret(0, 3);
        page.paste(&pasted(&["X"]), "X");
        assert_eq!(texts(&page), [format!("{label}:abcX")]);
        // Into an empty block of that kind it is text of it too.
        let mut page = page_with(kind, "");
        page.paste(&pasted(&["X"]), "X");
        assert_eq!(texts(&page), [format!("{label}:X")]);
    }
}

#[test]
fn several_paragraphs_join_the_head_and_the_tail_and_take_the_kind_pasted_into() {
    for (kind, label) in [
        (BlockKind::Paragraph, "p"),
        (BlockKind::Heading(2), "h2"),
        (BlockKind::Blockquote, "q"),
        (ITEM, "ul0"),
    ] {
        let mut page = page_with(kind, "headtail");
        page.caret(0, 4);
        page.paste(&pasted(&["A", "B", "C"]), "A\nB\nC");
        assert_eq!(
            texts(&page),
            [
                format!("{label}:headA"),
                "p:B".to_owned(),
                format!("{label}:Ctail")
            ]
        );
        assert_eq!(page.selection.head, at(2, 1));
    }
}

#[test]
fn a_side_with_no_text_is_not_a_join_and_the_pasted_block_keeps_its_own_kind() {
    // At the start of a heading: the first pasted paragraph stands as a paragraph.
    let mut page = page_with(BlockKind::Heading(1), "Title");
    page.caret(0, 0);
    page.paste(&pasted(&["A", "B"]), "A\nB");
    assert_eq!(texts(&page), ["p:A", "h1:BTitle"]);
    // At the end of a heading: the last stands as a paragraph.
    let mut page = page_with(BlockKind::Heading(1), "Title");
    page.caret(0, 5);
    page.paste(&pasted(&["A", "B"]), "A\nB");
    assert_eq!(texts(&page), ["h1:TitleA", "p:B"]);
    // Into an empty heading: both are paragraphs.
    let mut page = page_with(BlockKind::Heading(1), "");
    page.paste(&pasted(&["A", "B"]), "A\nB");
    assert_eq!(texts(&page), ["p:A", "p:B"]);
    assert_eq!(page.selection.head, at(1, 1));
}

#[test]
fn a_list_item_split_by_a_paste_gives_an_item_of_the_same_depth_and_kind_numbered_by_the_model() {
    let mut page = Page::with(vec![
        Block::new(
            BlockId(0),
            BlockKind::ListItem {
                ordered: true,
                index: 1,
                depth: 0,
            },
            "one",
        ),
        Block::new(
            BlockId(1),
            BlockKind::ListItem {
                ordered: true,
                index: 2,
                depth: 0,
            },
            "headtail",
        ),
        Block::new(
            BlockId(2),
            BlockKind::ListItem {
                ordered: true,
                index: 3,
                depth: 0,
            },
            "three",
        ),
    ]);
    page.caret(1, 4);
    page.paste(&pasted(&["A", "B"]), "A\nB");
    assert_eq!(
        texts(&page),
        ["ol0:1:one", "ol0:2:headA", "ol0:3:Btail", "ol0:4:three"]
    );
}

#[test]
fn pasted_blocks_of_other_kinds_keep_them_and_join_by_the_same_rule() {
    let pasted = vec![
        Block::new(BlockId(0), BlockKind::Heading(2), "H"),
        Block::new(BlockId(1), BlockKind::Blockquote, "Q"),
        Block::new(
            BlockId(2),
            BlockKind::ListItem {
                ordered: false,
                index: 0,
                depth: 0,
            },
            "L",
        ),
    ];
    let mut page = page_with(BlockKind::Paragraph, "headtail");
    page.caret(0, 4);
    page.paste(&pasted, "H\nQ\nL");
    assert_eq!(texts(&page), ["p:headH", "q:Q", "p:Ltail"]);
    // A single pasted heading at the start of a paragraph stands alone.
    let mut page = page_with(BlockKind::Paragraph, "abc");
    page.caret(0, 0);
    page.paste(&pasted[..1], "H");
    assert_eq!(texts(&page), ["h2:H", "p:abc"]);
    assert_eq!(page.selection.head, at(0, 1));
    // In the middle it is text of the block.
    let mut page = page_with(BlockKind::Paragraph, "abc");
    page.caret(0, 1);
    page.paste(&pasted[..1], "H");
    assert_eq!(texts(&page), ["p:aHbc"]);
    // Into an empty paragraph it stands.
    let mut page = page_with(BlockKind::Paragraph, "");
    page.paste(&pasted[..1], "H");
    assert_eq!(texts(&page), ["h2:H"]);
}

#[test]
fn raw_blocks_and_scene_breaks_are_never_joined_to_text() {
    let pasted = vec![
        Block::new(BlockId(0), BlockKind::Paragraph, "A"),
        Block::new(BlockId(1), BlockKind::RawPassthrough, "```\nx\n```"),
        Block::new(BlockId(2), BlockKind::SceneDivider, ""),
        Block::new(BlockId(3), BlockKind::Paragraph, "B"),
    ];
    let mut page = page_with(BlockKind::Paragraph, "headtail");
    page.caret(0, 4);
    page.paste(&pasted, "");
    assert_eq!(
        texts(&page),
        ["p:headA", "raw:```\nx\n```", "hr:", "p:Btail"]
    );
    // A fixed block last: the caret is at the start of the block after it.
    let mut page = page_with(BlockKind::Paragraph, "headtail");
    page.caret(0, 4);
    page.paste(&pasted[1..2], "");
    assert_eq!(texts(&page), ["p:head", "raw:```\nx\n```", "p:tail"]);
    assert_eq!(page.selection.head, at(2, 0));
    // A fixed block alone at the end of the destination: the caret ends it.
    let mut page = page_with(BlockKind::Paragraph, "head");
    page.caret(0, 4);
    page.paste(&pasted[1..2], "");
    assert_eq!(texts(&page), ["p:head", "raw:```\nx\n```"]);
    assert_eq!(page.selection.head, at(1, 9));
}

#[test]
fn pasting_into_a_raw_block_puts_the_text_in_verbatim() {
    let mut page = page_with(BlockKind::RawPassthrough, "```\nab\n```");
    page.caret(0, 6);
    page.paste(&pasted(&["x", "y"]), "x\n\n\ty \"q\" --");
    assert_eq!(texts(&page), ["raw:```\nabx\n\n\ty \"q\" --\n```"]);
    assert!(!page.paste(&pasted(&["x"]), ""));
}

#[test]
fn pasting_on_a_scene_break_puts_the_blocks_after_it() {
    let mut page = Page::with(vec![
        Block::new(BlockId(0), BlockKind::Paragraph, "a"),
        Block::new(BlockId(1), BlockKind::SceneDivider, ""),
        Block::new(BlockId(2), BlockKind::Paragraph, "b"),
    ]);
    page.caret(1, 0);
    page.paste(&pasted(&["X", "Y"]), "X\nY");
    assert_eq!(texts(&page), ["p:a", "hr:", "p:X", "p:Y", "p:b"]);
    assert_eq!(page.selection.head, at(3, 1));
}

#[test]
fn a_selection_is_replaced_by_the_paste_in_one_step() {
    let mut page = Page::paragraphs(&["abcdef", "ghijkl"]);
    page.selection = Selection {
        anchor: at(0, 2),
        head: at(1, 3),
    };
    page.paste(&pasted(&["X", "Y"]), "X\nY");
    assert_eq!(texts(&page), ["p:abX", "p:Yjkl"]);
    assert_eq!(page.done.len(), 1);
    page.undo();
    assert_eq!(texts(&page), ["p:abcdef", "p:ghijkl"]);
    assert_eq!(
        page.selection,
        Selection {
            anchor: at(0, 2),
            head: at(1, 3),
        }
    );
}

#[test]
fn a_paste_into_a_scene_with_no_block_makes_the_first_blocks() {
    let mut page = Page::with(Vec::new());
    page.paste(&pasted(&["A", "B"]), "A\nB");
    assert_eq!(texts(&page), ["p:A", "p:B"]);
    assert_eq!(page.selection.head, at(1, 1));
}

#[test]
fn marks_of_the_destination_and_of_the_pasted_text_are_kept_where_they_belong() {
    let mut page = Page::with(vec![Block::created(
        BlockId(0),
        BlockKind::Paragraph,
        "abcdef".to_owned(),
        vec![Mark {
            range: 1..5,
            flags: MarkFlags::BOLD,
        }],
    )]);
    page.caret(0, 3);
    let inserted = vec![Block::created(
        BlockId(0),
        BlockKind::Paragraph,
        "XY".to_owned(),
        vec![Mark {
            range: 0..1,
            flags: MarkFlags::ITALIC,
        }],
    )];
    page.paste(&inserted, "XY");
    assert_eq!(show(&page.blocks[0]), "p:abcXYdef{b 1..3}{i 3..4}{b 5..7}");
}

#[test]
fn nothing_changes_when_nothing_is_pasted() {
    let mut page = Page::paragraphs(&["a"]);
    assert!(!page.paste(&[], ""));
    assert!(edit::paste(&page.blocks, page.selection, &[], "").is_none());
}

#[test]
fn make_scene_breaks_turns_the_named_paragraphs_into_breaks_in_one_edit() {
    let blocks: Vec<Block> = ["a", "***", "b", "* * *", "c", "---", "d"]
        .iter()
        .enumerate()
        .map(|(i, t)| Block::new(BlockId(i as u64), BlockKind::Paragraph, *t))
        .collect();
    let edit = edit::make_scene_breaks(&blocks, &[1, 5]).expect("an edit");
    let mut after = blocks.clone();
    edit.change.apply(&mut after).expect("applies");
    let shown: Vec<_> = after.iter().map(show).collect();
    assert_eq!(shown, ["p:a", "hr:", "p:b", "p:* * *", "p:c", "hr:", "p:d"]);
    assert!(edit.change.at <= 1 && edit.change.at + edit.change.inserted.len() >= 6);
    edit.change.unapply(&mut after).expect("unapplies");
    assert_eq!(after, blocks);
    assert!(edit::make_scene_breaks(&blocks, &[]).is_none());
    assert!(edit::make_scene_breaks(&blocks, &[99]).is_none());
    // Not a paragraph: nothing.
    let hr = vec![Block::new(BlockId(0), BlockKind::SceneDivider, "")];
    assert!(edit::make_scene_breaks(&hr, &[0]).is_none());
}

#[test]
fn char_before_reads_the_text_before_the_place() {
    let blocks = vec![
        Block::new(BlockId(0), BlockKind::Paragraph, "ab\u{e9}"),
        Block::new(BlockId(1), BlockKind::RawPassthrough, "raw"),
    ];
    assert_eq!(edit::char_before(&blocks, at(0, 4)), Some('\u{e9}'));
    assert_eq!(edit::char_before(&blocks, at(0, 0)), None);
    assert_eq!(edit::char_before(&blocks, at(1, 2)), None);
    assert_eq!(edit::char_before(&blocks, at(5, 0)), None);
}

#[test]
fn a_pasted_quote_after_a_dash_closes_when_one_is_open_and_opens_otherwise() {
    assert_eq!(tidy("\"Wait--\""), ["p:\u{201C}Wait\u{2014}\u{201D}"]);
    assert_eq!(
        tidy("She said--\"never\""),
        ["p:She said\u{2014}\u{201C}never\u{201D}"]
    );
    assert_eq!(tidy("'Wait--'"), ["p:\u{2018}Wait\u{2014}\u{2019}"]);
    assert_eq!(
        tidy("I don't--'no'"),
        ["p:I don\u{2019}t\u{2014}\u{2018}no\u{2019}"]
    );
    // Each pasted paragraph starts with no quote open.
    assert_eq!(
        tidy("\"Days--\n--\"nights\""),
        ["p:\u{201C}Days\u{2014}", "p:\u{2014}\u{201C}nights\u{201D}"]
    );
    let html = blocks(
        PasteSource::Html("<p>\"Wait--\" she said--\"now.\"</p>"),
        edit::tidy_at(&[], at(0, 0)),
    );
    assert_eq!(
        show(&html[0]),
        "p:\u{201C}Wait\u{2014}\u{201D} she said\u{2014}\u{201C}now.\u{201D}"
    );
}

#[test]
fn pasted_dialogue_reads_as_the_same_dialogue_typed() {
    let source: Vec<&str> = DIALOGUE.iter().map(|(straight, _)| *straight).collect();
    let expected: Vec<String> = DIALOGUE
        .iter()
        .map(|(_, curly)| format!("p:{curly}"))
        .collect();
    assert_eq!(tidy(&source.join("\n")), expected);
    assert_eq!(tidy(&source.join("\r\n\r\n")), expected);
}

fn paste_tidied(page: &mut Page, text: &str) {
    let tidy = edit::tidy_at(&page.blocks, page.selection.start());
    let pasted = blocks(PasteSource::Plain(text), tidy);
    assert!(page.paste(&pasted, text));
}

#[test]
fn a_pasted_quote_after_a_dash_reads_the_paragraph_it_lands_in() {
    let mut page = Page::paragraphs(&["\u{201C}Wait"]);
    paste_tidied(&mut page, "--\" she said.");
    assert_eq!(page.text(), "\u{201C}Wait\u{2014}\u{201D} she said.");

    let mut page = Page::paragraphs(&["\u{201C}Wait\u{2014}"]);
    paste_tidied(&mut page, "\"");
    assert_eq!(page.text(), "\u{201C}Wait\u{2014}\u{201D}");

    let mut page = Page::paragraphs(&["She said\u{2014}"]);
    paste_tidied(&mut page, "\"never\"");
    assert_eq!(page.text(), "She said\u{2014}\u{201C}never\u{201D}");

    // Only the paragraph the paste lands in counts.
    let mut page = Page::paragraphs(&["\u{201C}Open", "and\u{2014}"]);
    paste_tidied(&mut page, "\"so\"");
    assert_eq!(
        page.texts(),
        ["\u{201C}Open", "and\u{2014}\u{201C}so\u{201D}"]
    );

    // Pasted in the middle of a sentence, between a dash and the rest.
    let mut page = Page::paragraphs(&["\u{2018}I don\u{2019}t\u{2014} and more"]);
    page.caret(0, "\u{2018}I don\u{2019}t\u{2014}".len());
    paste_tidied(&mut page, "'");
    assert_eq!(
        page.text(),
        "\u{2018}I don\u{2019}t\u{2014}\u{2019} and more"
    );
}

#[test]
fn a_pasted_curly_quote_counts_before_a_pasted_quote_after_a_dash() {
    assert_eq!(tidy("\u{201C}Wait--\""), ["p:\u{201C}Wait\u{2014}\u{201D}"]);
    assert_eq!(tidy("\u{2018}Wait--'"), ["p:\u{2018}Wait\u{2014}\u{2019}"]);
    assert_eq!(
        tidy("\u{201C}Go\u{201D} and--\"now\""),
        ["p:\u{201C}Go\u{201D} and\u{2014}\u{201C}now\u{201D}"]
    );
}

#[test]
fn the_words_of_a_paste_are_counted_as_the_app_counts_them() {
    let pasted = blocks(
        PasteSource::Plain("One two three.\n***\nFour [TODO: not counted] five.\n* * *\nSix."),
        Tidy::Off,
    );
    assert_eq!(estel_core::paste::words_of(&pasted), 6);
    assert_eq!(break_lines(&pasted).len(), 2);
    assert_eq!(estel_core::paste::words_of(&[]), 0);
}
