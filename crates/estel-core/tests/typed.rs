//! Smart Typography as typed: what one character does to the blocks.

mod common;

use common::{DIALOGUE, Page, at, show};
use estel_core::edit::{Conversion, Selection, Typing, type_char};
use estel_core::{Block, BlockId, BlockKind, MarkFlags, SceneDoc};

fn typed(text: &str) -> String {
    let mut page = Page::empty();
    page.type_str(text);
    page.text()
}

#[test]
fn quotes_open_at_the_start_and_after_space_brackets_quotes_and_dashes() {
    assert_eq!(typed("\"Go,\" she said"), "\u{201C}Go,\u{201D} she said");
    assert_eq!(typed("'it'"), "\u{2018}it\u{2019}");
    assert_eq!(typed("a \"b\""), "a \u{201C}b\u{201D}");
    assert_eq!(typed("(\"b\")"), "(\u{201C}b\u{201D})");
    assert_eq!(typed("[\"b"), "[\u{201C}b");
    assert_eq!(typed("\u{AB}\"b"), "\u{AB}\u{201C}b");
    assert_eq!(typed("a\u{2014}\"b"), "a\u{2014}\u{201C}b");
    assert_eq!(typed("a\u{2010}\"b"), "a\u{2010}\u{201C}b");
    assert_eq!(typed("a\u{3010}\"b"), "a\u{3010}\u{201C}b");
}

#[test]
fn quotes_close_after_a_letter_a_digit_a_mark_an_emoji_and_a_closing_quote() {
    assert_eq!(typed("a\""), "a\u{201D}");
    assert_eq!(typed("5\""), "5\u{201D}");
    assert_eq!(typed("e\u{301}\""), "e\u{301}\u{201D}");
    assert_eq!(typed("\u{1F600}\""), "\u{1F600}\u{201D}");
    assert_eq!(typed("\u{201D}\""), "\u{201D}\u{201D}");
    assert_eq!(typed("\u{5E9}\u{5DC}\""), "\u{5E9}\u{5DC}\u{201D}");
    assert_eq!(typed("a."), "a.");
    assert_eq!(typed("it's"), "it\u{2019}s");
}

#[test]
fn a_quote_after_a_soft_break_opens() {
    let mut page = Page::with(vec![Block::new(BlockId(0), BlockKind::Paragraph, "a\n")]);
    page.type_str("\"");
    assert_eq!(page.text(), "a\n\u{201C}");
}

#[test]
fn nested_quotes_and_a_word_that_starts_with_an_apostrophe_follow_the_rule() {
    assert_eq!(typed("\"'"), "\u{201C}\u{2018}");
    assert_eq!(typed("a'\""), "a\u{2019}\u{201D}");
    // A known limit of the rule: an apostrophe at the start of a word opens.
    assert_eq!(typed("'tis"), "\u{2018}tis");
    assert_eq!(typed("the '90s"), "the \u{2018}90s");
}

#[test]
fn a_quote_after_a_dash_closes_when_one_is_open_in_the_paragraph_and_opens_otherwise() {
    assert_eq!(typed("\"Wait--\""), "\u{201C}Wait\u{2014}\u{201D}");
    assert_eq!(
        typed("She said--\"never\""),
        "She said\u{2014}\u{201C}never\u{201D}"
    );
    assert_eq!(typed("'Wait--'"), "\u{2018}Wait\u{2014}\u{2019}");
    assert_eq!(
        typed("She said--'never'"),
        "She said\u{2014}\u{2018}never\u{2019}"
    );
    // A single hyphen is a dash too.
    assert_eq!(typed("\"Wait-\""), "\u{201C}Wait-\u{201D}");
    // A quote that was opened and closed again is not open.
    assert_eq!(
        typed("\"Go\"--\"now\""),
        "\u{201C}Go\u{201D}\u{2014}\u{201C}now\u{201D}"
    );
    // Nested: the single quote closes inside the double one.
    assert_eq!(
        typed("\"He said 'stop--'\""),
        "\u{201C}He said \u{2018}stop\u{2014}\u{2019}\u{201D}"
    );
    assert_eq!(
        typed("\"He said--'stop'\""),
        "\u{201C}He said\u{2014}\u{2018}stop\u{2019}\u{201D}"
    );
}

#[test]
fn an_apostrophe_inside_a_word_neither_opens_nor_closes_a_quote() {
    assert_eq!(
        typed("I don't--'no'"),
        "I don\u{2019}t\u{2014}\u{2018}no\u{2019}"
    );
    assert_eq!(
        typed("'I don't--'"),
        "\u{2018}I don\u{2019}t\u{2014}\u{2019}"
    );
    assert_eq!(
        typed("\"I can't--\""),
        "\u{201C}I can\u{2019}t\u{2014}\u{201D}"
    );
}

#[test]
fn a_quote_open_in_an_earlier_paragraph_does_not_count() {
    let mut page = Page::paragraphs(&["\u{201C}I walked for days\u{2014}", ""]);
    page.type_str("and--\"");
    assert_eq!(
        page.texts(),
        ["\u{201C}I walked for days\u{2014}", "and\u{2014}\u{201C}"]
    );
}

#[test]
fn dialogue_typed_paragraph_by_paragraph_reads_as_curly_quotes() {
    let mut written: Vec<String> = Vec::new();
    for (source, _) in DIALOGUE {
        let mut texts: Vec<&str> = written.iter().map(String::as_str).collect();
        texts.push("");
        let mut page = Page::paragraphs(&texts);
        page.type_str(source);
        written = page.texts();
    }
    let expected: Vec<&str> = DIALOGUE.iter().map(|(_, curly)| *curly).collect();
    assert_eq!(written, expected);
}

#[test]
fn undo_right_after_a_quote_that_closes_after_a_dash_gives_the_straight_quote_back() {
    let mut page = Page::empty();
    page.type_str("\"Wait--");
    page.key('"');
    let typed = page.last.take().expect("typed");
    assert_eq!(typed.kinds, vec![Conversion::ClosingQuote]);
    assert_eq!(page.text(), "\u{201C}Wait\u{2014}\u{201D}");
    page.undo();
    assert_eq!(page.text(), "\u{201C}Wait\u{2014}\"");
    page.undo();
    assert_eq!(page.text(), "\u{201C}Wait\u{2014}");

    let mut page = Page::empty();
    page.type_str("'Not--");
    page.key('\'');
    assert_eq!(
        page.last.take().expect("typed").kinds,
        vec![Conversion::ClosingQuote]
    );
    page.undo();
    assert_eq!(page.text(), "\u{2018}Not\u{2014}'");
}

#[test]
fn two_hyphens_make_one_em_dash_only_after_exactly_one_hyphen() {
    assert_eq!(typed("wait--"), "wait\u{2014}");
    assert_eq!(typed("a-b"), "a-b");
    assert_eq!(typed("a - b"), "a - b");
    assert_eq!(typed("a --"), "a \u{2014}");
    assert_eq!(typed("x-"), "x-");
    // The third hyphen reverts the dash; the fourth is a hyphen.
    assert_eq!(typed("a---"), "a---");
    assert_eq!(typed("a----"), "a----");
    // Pasted or earlier hyphens in front of the pair: the typed one is not the second.
    let mut page = Page::paragraphs(&["--"]);
    page.key('-');
    assert_eq!(page.text(), "---");
}

#[test]
fn three_dots_make_one_ellipsis_only_after_exactly_two_dots() {
    assert_eq!(typed("wait..."), "wait\u{2026}");
    assert_eq!(typed("a.."), "a..");
    assert_eq!(typed("a...."), "a\u{2026}.");
    let mut page = Page::paragraphs(&["a..."]);
    page.key('.');
    assert_eq!(page.text(), "a....");
    assert_eq!(typed("1.5"), "1.5");
}

#[test]
fn the_replacement_takes_the_format_of_the_first_replaced_character() {
    let mut blocks = vec![Block::created(
        BlockId(0),
        BlockKind::Paragraph,
        "ab-".to_owned(),
        vec![estel_core::Mark {
            range: 2..3,
            flags: MarkFlags::BOLD,
        }],
    )];
    // The first hyphen is bold, the typed one is plain: the dash is bold.
    let mut page = Page::with(std::mem::take(&mut blocks));
    page.pending = Some(MarkFlags::NONE);
    page.key('-');
    assert_eq!(show(&page.blocks[0]), "p:ab\u{2014}{b 2..5}");
    // The other marks stay as they were.
    let mut page = Page::with(vec![Block::created(
        BlockId(0),
        BlockKind::Paragraph,
        "xy a-".to_owned(),
        vec![
            estel_core::Mark {
                range: 0..2,
                flags: MarkFlags::ITALIC,
            },
            estel_core::Mark {
                range: 4..5,
                flags: MarkFlags::BOLD,
            },
        ],
    )]);
    page.pending = Some(MarkFlags::BOLD);
    page.key('-');
    assert_eq!(show(&page.blocks[0]), "p:xy a\u{2014}{i 0..2}{b 4..7}");
}

#[test]
fn one_keystroke_is_the_typed_character_then_one_conversion() {
    let mut page = Page::paragraphs(&["a"]);
    page.key('"');
    let typed = page.last.take().expect("typed");
    assert!(typed.literal);
    assert_eq!(typed.edits.len(), 2);
    assert_eq!(typed.kinds, vec![Conversion::ClosingQuote]);
    page.undo();
    assert_eq!(page.text(), "a\"");
    page.undo();
    assert_eq!(page.text(), "a");
}

#[test]
fn nothing_converts_in_a_raw_block_source_text_or_a_scene_break() {
    let mut page = Page::with(vec![Block::new(
        BlockId(0),
        BlockKind::RawPassthrough,
        "```\ncode",
    )]);
    page.type_str("\"a -- b ... 'c' ");
    assert_eq!(page.text(), "```\ncode\"a -- b ... 'c' ");
    // Typing on a scene break starts a paragraph after it; that is ordinary.
    let mut page = Page::with(vec![Block::new(BlockId(0), BlockKind::SceneDivider, "")]);
    page.key('"');
    assert_eq!(page.shown(), vec!["hr:", "p:\u{201C}"]);
}

#[test]
fn smart_typography_off_converts_no_quote_dash_or_dot() {
    let mut page = Page::empty();
    page.smart = false;
    page.type_str("\"a\" -- b... it's");
    assert_eq!(page.text(), "\"a\" -- b... it's");
}

#[test]
fn quotes_and_dashes_convert_in_a_heading_a_quote_and_a_list_item() {
    for blocks in [
        vec![Block::new(BlockId(0), BlockKind::Heading(2), "")],
        vec![Block::new(BlockId(0), BlockKind::Blockquote, "")],
        vec![Block::new(
            BlockId(0),
            BlockKind::ListItem {
                ordered: false,
                index: 0,
                depth: 1,
            },
            "",
        )],
    ] {
        let mut page = Page::with(blocks);
        page.type_str("\"a\"--");
        assert_eq!(page.text(), "\u{201C}a\u{201D}\u{2014}");
    }
}

#[test]
fn a_selection_is_replaced_by_the_quote_first() {
    let mut page = Page::paragraphs(&["say hello now"]);
    page.selection = Selection {
        anchor: at(0, 4),
        head: at(0, 9),
    };
    page.key('"');
    // The characters before the caret are "say ", so the quote opens.
    assert_eq!(page.text(), "say \u{201C} now");
}

#[test]
fn right_to_left_text_and_emoji_around_a_conversion() {
    assert_eq!(
        typed("\u{5E9}\u{5DC}\u{5D5}\u{5DD} \"a"),
        "\u{5E9}\u{5DC}\u{5D5}\u{5DD} \u{201C}a"
    );
    assert_eq!(
        typed("\u{1F468}\u{200D}\u{1F469} --"),
        "\u{1F468}\u{200D}\u{1F469} \u{2014}"
    );
    assert_eq!(
        typed("\u{1F468}\u{200D}\u{1F469}\""),
        "\u{1F468}\u{200D}\u{1F469}\u{201D}"
    );
}

#[test]
fn the_third_dash_makes_three_hyphens_and_a_fourth_is_a_hyphen() {
    let mut page = Page::paragraphs(&["wait"]);
    page.type_str("--");
    assert_eq!(page.text(), "wait\u{2014}");
    page.key('-');
    assert_eq!(page.text(), "wait---");
    let typed = page.last.take().expect("typed");
    assert!(!typed.literal);
    assert_eq!(typed.edits.len(), 1);
    assert_eq!(typed.kinds, vec![Conversion::RevertDash]);
    page.key('-');
    assert_eq!(page.text(), "wait----");
    // One undo after the third dash gives the em dash back, inline.
    let mut page = Page::paragraphs(&["wait"]);
    page.type_str("---");
    page.undo();
    assert_eq!(page.text(), "wait\u{2014}");
    page.undo();
    assert_eq!(page.text(), "wait--");
}

#[test]
fn an_em_dash_the_previous_keystroke_did_not_make_is_never_touched() {
    let mut page = Page::paragraphs(&["a\u{2014}"]);
    page.key('-');
    assert_eq!(page.text(), "a\u{2014}-");
    // The caret moved away and back: the fact is gone.
    let mut page = Page::paragraphs(&["wait"]);
    page.type_str("--");
    page.caret(0, 0);
    page.caret(0, "wait\u{2014}".len());
    page.key('-');
    assert_eq!(page.text(), "wait\u{2014}-");
    // A character typed in between ends it.
    let mut page = Page::paragraphs(&["wait"]);
    page.type_str("--x");
    page.caret(0, "wait\u{2014}".len());
    page.key('-');
    assert_eq!(page.text(), "wait\u{2014}-x");
    // A fact for another revision of the block is not valid.
    let mut page = Page::paragraphs(&["wait"]);
    page.type_str("--");
    let fact = page.dash.expect("a fact");
    let stale = estel_core::edit::DashFact {
        rev: fact.rev + 1,
        ..fact
    };
    let typing = Typing {
        smart: true,
        dash: Some(stale),
    };
    let typed = type_char(&page.blocks, page.selection, '-', None, &typing).expect("typed");
    assert!(typed.literal);
}

#[test]
fn three_dashes_on_an_otherwise_empty_paragraph_make_a_scene_break() {
    let mut page = Page::paragraphs(&["above", ""]);
    page.type_str("---");
    assert_eq!(page.shown(), vec!["p:above", "hr:", "p:"]);
    // The caret is in the new empty paragraph.
    assert_eq!(page.selection.head, at(2, 0));
    // One step each: the break, the three hyphens, the em dash, the two hyphens.
    page.undo();
    assert_eq!(page.shown(), vec!["p:above", "p:---"]);
    page.undo();
    assert_eq!(page.shown(), vec!["p:above", "p:\u{2014}"]);
    page.undo();
    assert_eq!(page.shown(), vec!["p:above", "p:--"]);
}

#[test]
fn the_scene_break_leaves_the_caret_at_the_next_text_block_and_adds_no_paragraph() {
    let mut page = Page::paragraphs(&["above", "", "below"]);
    page.caret(1, 0);
    page.type_str("---");
    assert_eq!(page.shown(), vec!["p:above", "hr:", "p:below"]);
    assert_eq!(page.selection.head, at(2, 0));
    // Next to another scene break or source text a new paragraph is added.
    let mut page = Page::with(vec![
        Block::new(BlockId(0), BlockKind::Paragraph, "above"),
        Block::new(BlockId(1), BlockKind::Paragraph, ""),
        Block::new(BlockId(2), BlockKind::SceneDivider, ""),
    ]);
    page.caret(1, 0);
    page.type_str("---");
    assert_eq!(page.shown(), vec!["p:above", "hr:", "p:", "hr:"]);
    assert_eq!(page.selection.head, at(2, 0));
    let mut page = Page::with(vec![
        Block::new(BlockId(0), BlockKind::Paragraph, ""),
        Block::new(BlockId(1), BlockKind::RawPassthrough, "```\nx\n```"),
    ]);
    page.caret(0, 0);
    page.type_str("---");
    assert_eq!(page.shown(), vec!["hr:", "p:", "raw:```\nx\n```"]);
}

#[test]
fn spaces_and_tabs_around_the_dash_still_make_the_line_empty() {
    let mut page = Page::paragraphs(&["above", " "]);
    page.type_str("--");
    page.key('-');
    assert_eq!(page.shown()[1], "hr:");
    // In a heading, a quote or a list item the third dash gives the hyphens only.
    for kind in [BlockKind::Heading(1), BlockKind::Blockquote] {
        let mut page = Page::with(vec![Block::new(BlockId(0), kind, "")]);
        page.type_str("---");
        assert_eq!(page.text(), "---");
        assert_eq!(page.blocks.len(), 1);
    }
    // After other text the paragraph stays a paragraph.
    let mut page = Page::paragraphs(&["Then"]);
    page.type_str(" ---");
    assert_eq!(page.shown(), vec!["p:Then ---"]);
}

#[test]
fn a_dash_typed_in_the_middle_of_a_block_reverts_without_touching_the_rest() {
    let mut page = Page::paragraphs(&["a  tail"]);
    page.caret(0, 2);
    page.type_str("---");
    assert_eq!(page.text(), "a --- tail");
}

#[test]
fn the_scene_break_round_trips_through_the_file_with_a_blank_line_each_side() {
    let cases: Vec<(&str, Vec<&str>)> = vec![("above", vec!["above"]), ("", vec![])];
    for (above, _) in cases {
        let mut blocks = Vec::new();
        if !above.is_empty() {
            blocks.push(Block::new(BlockId(0), BlockKind::Paragraph, above));
        }
        blocks.push(Block::new(
            BlockId(blocks.len() as u64),
            BlockKind::Paragraph,
            "",
        ));
        blocks.push(Block::new(
            BlockId(blocks.len() as u64),
            BlockKind::Paragraph,
            "below",
        ));
        let mut page = Page::with(blocks);
        let empty = page
            .blocks
            .iter()
            .position(|b| b.text().is_empty())
            .unwrap();
        page.caret(empty, 0);
        page.type_str("---");
        assert!(
            page.blocks
                .iter()
                .any(|b| b.kind() == BlockKind::SceneDivider)
        );
        let doc = SceneDoc {
            frontmatter: None,
            blocks: page.blocks.clone(),
        };
        let first = doc.to_markdown().expect("written");
        let reread = SceneDoc::parse(&first).expect("read");
        let second = reread.to_markdown().expect("written again");
        assert_eq!(first, second, "the second save writes the same bytes");
        let breaks = |blocks: &[Block]| {
            blocks
                .iter()
                .filter(|b| b.kind() == BlockKind::SceneDivider)
                .count()
        };
        assert_eq!(breaks(&reread.blocks), 1, "one break after reload\n{first}");
        let words = |blocks: &[Block]| {
            blocks
                .iter()
                .map(|b| b.text().to_owned())
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
        };
        assert_eq!(words(&reread.blocks), words(&page.blocks));
        if !above.is_empty() {
            assert_eq!(reread.blocks[0].kind(), BlockKind::Paragraph);
        }
    }
}

#[test]
fn a_scene_break_as_the_first_block_after_frontmatter_reads_back() {
    let mut doc = SceneDoc::parse("---\nid: abc\n---\n\nbelow\n").expect("read");
    doc.blocks
        .insert(0, Block::new(BlockId(7), BlockKind::Paragraph, ""));
    let mut page = Page::with(doc.blocks.clone());
    page.caret(0, 0);
    page.type_str("---");
    assert_eq!(page.shown()[0], "hr:");
    doc.blocks = page.blocks.clone();
    let first = doc.to_markdown().expect("written");
    let reread = SceneDoc::parse(&first).expect("read");
    assert_eq!(first, reread.to_markdown().expect("written"));
    assert_eq!(reread.id(), Some("abc"));
    assert_eq!(reread.blocks[0].kind(), BlockKind::SceneDivider);
    assert_eq!(reread.blocks.last().expect("a block").text(), "below");
}

#[test]
fn a_scene_break_as_the_last_block_reads_back() {
    let mut page = Page::paragraphs(&["above", ""]);
    page.type_str("---");
    let doc = SceneDoc {
        frontmatter: None,
        blocks: page.blocks.clone(),
    };
    let first = doc.to_markdown().expect("written");
    let reread = SceneDoc::parse(&first).expect("read");
    assert_eq!(first, reread.to_markdown().expect("written"));
    assert_eq!(reread.blocks[0].text(), "above");
    assert_eq!(reread.blocks[0].kind(), BlockKind::Paragraph);
    assert!(
        reread
            .blocks
            .iter()
            .any(|b| b.kind() == BlockKind::SceneDivider)
    );
}

#[test]
fn two_scene_breaks_next_to_each_other_read_back_as_two() {
    let mut page = Page::paragraphs(&["above", "", "below"]);
    page.caret(1, 0);
    page.type_str("---");
    // The caret is at "below"; make a second break right after the first.
    page.caret(1, 0);
    page.key('-');
    let _ = page;
    let blocks = vec![
        Block::new(BlockId(0), BlockKind::Paragraph, "above"),
        Block::new(BlockId(1), BlockKind::SceneDivider, ""),
        Block::new(BlockId(2), BlockKind::SceneDivider, ""),
        Block::new(BlockId(3), BlockKind::Paragraph, "below"),
    ];
    let doc = SceneDoc {
        frontmatter: None,
        blocks,
    };
    let text = doc.to_markdown().expect("written");
    let reread = SceneDoc::parse(&text).expect("read");
    assert_eq!(
        reread
            .blocks
            .iter()
            .filter(|b| b.kind() == BlockKind::SceneDivider)
            .count(),
        2
    );
}

#[test]
fn a_quote_straight_after_a_delimiter_opens_or_closes_by_what_is_before_the_delimiters() {
    // At the start of the block and after a space it opens.
    assert_eq!(typed("*\""), "*\u{201C}");
    assert_eq!(typed("**\""), "**\u{201C}");
    assert_eq!(typed("~~'"), "~~\u{2018}");
    assert_eq!(typed("_\""), "_\u{201C}");
    assert_eq!(typed("a *\""), "a *\u{201C}");
    assert_eq!(typed("a ~~\""), "a ~~\u{201C}");
    // After a letter it closes, and a single quote is an apostrophe.
    assert_eq!(typed("a*\""), "a*\u{201D}");
    assert_eq!(typed("a**\""), "a**\u{201D}");
    assert_eq!(typed("a_'"), "a_\u{2019}");
    assert_eq!(typed("a~~'"), "a~~\u{2019}");
    // After an opening bracket or quote it opens.
    assert_eq!(typed("(*\""), "(*\u{201C}");
    // With Smart Typography off nothing changes.
    let mut page = Page::empty();
    page.smart = false;
    page.type_str("*\"");
    assert_eq!(page.text(), "*\"");
}

#[test]
fn a_new_block_made_by_a_conversion_never_takes_the_id_of_a_block_further_down() {
    // The empty first paragraph and the code block after it are all the
    // conversion looks at; the paragraph below them is not, and its id is the
    // next one after theirs.
    let mut page = Page::with(vec![
        Block::new(BlockId(0), BlockKind::Paragraph, ""),
        Block::new(BlockId(1), BlockKind::RawPassthrough, "```\ncode\n```"),
        Block::new(BlockId(2), BlockKind::Paragraph, "below"),
        Block::new(BlockId(3), BlockKind::Paragraph, "last"),
    ]);
    page.caret(0, 0);
    page.type_str("---");
    assert_eq!(page.shown()[0], "hr:");
    let mut ids: Vec<u64> = page.blocks.iter().map(|block| block.id.0).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), page.blocks.len(), "{:?}", page.shown());
    assert_eq!(page.shown().last().map(String::as_str), Some("p:last"));
    page.undo();
    page.undo();
    assert_eq!(page.shown()[0], "p:\u{2014}");
}

#[test]
fn a_single_quote_closed_after_a_letter_is_closed_before_a_later_dash() {
    assert_eq!(
        typed("'Stop' he said. 'Wait--'"),
        "\u{2018}Stop\u{2019} he said. \u{2018}Wait\u{2014}\u{2019}"
    );
    // The quote closed after the letter, so none is open at the dash.
    assert_eq!(
        typed("'Stop' he said--'no'"),
        "\u{2018}Stop\u{2019} he said\u{2014}\u{2018}no\u{2019}"
    );
}

#[test]
fn straight_quotes_already_in_the_text_count_before_a_quote_after_a_dash() {
    let mut page = Page::paragraphs(&["\"Wait--"]);
    page.key('"');
    assert_eq!(page.text(), "\"Wait--\u{201D}");

    let mut page = Page::paragraphs(&["'Wait--"]);
    page.key('\'');
    assert_eq!(page.text(), "'Wait--\u{2019}");

    // A straight pair that is closed leaves nothing open.
    let mut page = Page::paragraphs(&["\"Go\" and--"]);
    page.key('"');
    assert_eq!(page.text(), "\"Go\" and--\u{201C}");

    let mut page = Page::paragraphs(&["'Go' and--"]);
    page.key('\'');
    assert_eq!(page.text(), "'Go' and--\u{2018}");
}
