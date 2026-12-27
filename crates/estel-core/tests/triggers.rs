//! Markdown typed by hand: the block forms and the inline forms.

mod common;

use common::{Page, at, show};
use estel_core::edit::Conversion;
use estel_core::{Block, BlockId, BlockKind, Mark, MarkFlags, SceneDoc};

fn typed(text: &str) -> Vec<String> {
    let mut page = Page::empty();
    page.type_str(text);
    page.shown()
}

#[test]
fn each_block_form_turns_an_empty_paragraph_into_its_kind() {
    assert_eq!(typed("# "), vec!["h1:"]);
    assert_eq!(typed("## "), vec!["h2:"]);
    assert_eq!(typed("### "), vec!["h3:"]);
    assert_eq!(typed("> "), vec!["q:"]);
    assert_eq!(typed("- "), vec!["ul0:"]);
    assert_eq!(typed("1. "), vec!["ol0:1:"]);
    assert_eq!(typed("# Title"), vec!["h1:Title"]);
}

#[test]
fn forms_that_are_not_block_forms_stay_text() {
    for text in [
        "#### ", "##### ", "+ ", "* ", "2. ", "10. ", "1) ", "#", "#a ", "-- ", "a# ",
    ] {
        let mut page = Page::empty();
        page.smart = false;
        page.type_str(text);
        assert_eq!(page.shown(), vec![format!("p:{text}")], "{text:?}");
    }
}

#[test]
fn a_block_form_fires_only_when_the_marker_is_the_whole_text_before_the_caret() {
    let mut page = Page::paragraphs(&["ab # tail"]);
    page.caret(0, 5);
    page.key(' ');
    assert_eq!(page.shown(), vec!["p:ab #  tail"]);
    let mut page = Page::paragraphs(&["x"]);
    page.caret(0, 0);
    page.type_str("# ");
    assert_eq!(page.shown(), vec!["h1:x"]);
}

#[test]
fn a_block_form_in_other_kinds_of_block_does_not_fire() {
    for kind in [
        BlockKind::Heading(2),
        BlockKind::Blockquote,
        BlockKind::ListItem {
            ordered: false,
            index: 0,
            depth: 0,
        },
        BlockKind::ListItem {
            ordered: true,
            index: 1,
            depth: 0,
        },
    ] {
        let mut page = Page::with(vec![Block::new(BlockId(0), kind, "")]);
        page.type_str("- ");
        assert_eq!(page.text(), "- ", "{kind:?}");
        assert_eq!(page.blocks[0].kind(), kind);
    }
    let mut page = Page::with(vec![Block::new(BlockId(0), BlockKind::RawPassthrough, "")]);
    page.type_str("# ");
    assert_eq!(page.text(), "# ");
    let mut page = Page::with(vec![Block::new(BlockId(0), BlockKind::SceneDivider, "")]);
    page.type_str("# ");
    // Typing on a scene break starts a paragraph after it, which is ordinary.
    assert_eq!(page.shown(), vec!["hr:", "h1:"]);
}

#[test]
fn text_and_marks_after_the_caret_stay_and_move() {
    let mut page = Page::with(vec![Block::created(
        BlockId(0),
        BlockKind::Paragraph,
        "tail words".to_owned(),
        vec![Mark {
            range: 5..10,
            flags: MarkFlags::BOLD,
        }],
    )]);
    page.caret(0, 0);
    page.type_str("## ");
    assert_eq!(show(&page.blocks[0]), "h2:tail words{b 5..10}");
}

#[test]
fn the_numbered_item_continues_a_run_of_the_same_depth_before_it_else_is_one() {
    let mut page = Page::with(vec![
        Block::new(
            BlockId(0),
            BlockKind::ListItem {
                ordered: true,
                index: 4,
                depth: 0,
            },
            "four",
        ),
        Block::new(
            BlockId(1),
            BlockKind::ListItem {
                ordered: true,
                index: 5,
                depth: 0,
            },
            "five",
        ),
        Block::new(BlockId(2), BlockKind::Paragraph, ""),
    ]);
    page.type_str("1. ");
    assert_eq!(page.shown(), vec!["ol0:4:four", "ol0:5:five", "ol0:6:"]);
    // After a bullet list the numbered item starts a list of its own.
    let mut page = Page::with(vec![
        Block::new(
            BlockId(0),
            BlockKind::ListItem {
                ordered: false,
                index: 0,
                depth: 0,
            },
            "dot",
        ),
        Block::new(BlockId(1), BlockKind::Paragraph, ""),
    ]);
    page.type_str("1. ");
    assert_eq!(page.shown(), vec!["ul0:dot", "ol0:1:"]);
    // A paragraph above: one.
    let mut page = Page::paragraphs(&["above", ""]);
    page.type_str("1. ");
    assert_eq!(page.shown(), vec!["p:above", "ol0:1:"]);
}

#[test]
fn italic_bold_bold_italic_and_strikethrough_close_on_the_last_delimiter() {
    assert_eq!(typed("*x*"), vec!["p:x{i 0..1}"]);
    assert_eq!(typed("**x**"), vec!["p:x{b 0..1}"]);
    assert_eq!(typed("***x***"), vec!["p:x{bi 0..1}"]);
    assert_eq!(typed("~~x~~"), vec!["p:x{s 0..1}"]);
    assert_eq!(typed("a *b c* d"), vec!["p:a b c d{i 2..5}"]);
    assert_eq!(
        typed("**loud** and *soft*"),
        vec!["p:loud and soft{b 0..4}{i 9..13}"]
    );
}

#[test]
fn the_next_text_after_an_inline_form_is_not_in_the_new_format() {
    let mut page = Page::empty();
    page.type_str("*x*");
    assert_eq!(
        page.last.as_ref().expect("typed").pending,
        Some(MarkFlags::NONE)
    );
    page.type_str("y");
    assert_eq!(show(&page.blocks[0]), "p:xy{i 0..1}");
}

#[test]
fn mismatched_runs_do_not_make_a_format() {
    // `**x*`: the one closing `*` has no one-star opener; then a second makes bold.
    assert_eq!(typed("**x*"), vec!["p:**x*"]);
    // `*x**`: the first closing star makes italic, the other stays a star.
    assert_eq!(typed("*x**"), vec!["p:x*{i 0..1}"]);
    // `***x**`: no three-star closing; a two-star run closes no run of two.
    assert_eq!(typed("***x**"), vec!["p:***x**"]);
}

#[test]
fn an_opener_must_be_valid() {
    // Followed by a space, inside a word, empty, with another star between, escaped.
    assert_eq!(typed("* x*"), vec!["p:* x*"]);
    assert_eq!(typed("a*b*"), vec!["p:a*b*"]);
    assert_eq!(typed("**"), vec!["p:**"]);
    // The nearest earlier run is the opener, the first star stays text.
    assert_eq!(typed("*a *b*"), vec!["p:*a b{i 3..4}"]);
    assert_eq!(typed("\\*x*"), vec!["p:\\*x*"]);
    assert_eq!(typed("*x *"), vec!["p:*x *"]);
    // After a letter's neighbour that is not a letter it is valid: at a soft break.
    let mut page = Page::with(vec![Block::new(BlockId(0), BlockKind::Paragraph, "a\n")]);
    page.type_str("*x*");
    assert_eq!(show(&page.blocks[0]), "p:a\nx{i 2..3}");
    // `~` needs two.
    assert_eq!(typed("~x~"), vec!["p:~x~"]);
    assert_eq!(typed("~~x~"), vec!["p:~~x~"]);
}

#[test]
fn an_inline_form_works_in_a_heading_a_quote_and_a_list_item() {
    for kind in [
        BlockKind::Heading(1),
        BlockKind::Blockquote,
        BlockKind::ListItem {
            ordered: false,
            index: 0,
            depth: 0,
        },
    ] {
        let mut page = Page::with(vec![Block::new(BlockId(0), kind, "")]);
        page.type_str("**x**");
        assert_eq!(page.blocks[0].kind(), kind);
        assert_eq!(
            show(&page.blocks[0]).split_once(':').expect("kind").1,
            "x{b 0..1}"
        );
    }
}

#[test]
fn other_marks_of_the_block_stay_as_they_were() {
    let mut page = Page::with(vec![Block::created(
        BlockId(0),
        BlockKind::Paragraph,
        "old words ".to_owned(),
        vec![Mark {
            range: 0..3,
            flags: MarkFlags::BOLD,
        }],
    )]);
    page.pending = Some(MarkFlags::NONE);
    page.type_str("*new*");
    assert_eq!(show(&page.blocks[0]), "p:old words new{b 0..3}{i 10..13}");
}

#[test]
fn inline_forms_do_not_fire_in_raw_blocks_or_scene_breaks_or_by_smart() {
    let mut page = Page::with(vec![Block::new(BlockId(0), BlockKind::RawPassthrough, "")]);
    page.type_str("*x* **y**");
    assert_eq!(page.text(), "*x* **y**");
    let mut page = Page::empty();
    page.smart = false;
    page.type_str("*x* # ");
    assert_eq!(page.shown(), vec!["p:x # {i 0..1}"]);
}

#[test]
fn armed_marks_carry_on_the_delimiters_and_stay_armed_after_the_form() {
    let mut page = Page::empty();
    page.pending = Some(MarkFlags::BOLD);
    // Typed while bold is armed: the text and the delimiters are bold.
    for c in "*x*".chars() {
        page.pending = Some(MarkFlags::BOLD);
        page.key(c);
    }
    assert_eq!(show(&page.blocks[0]), "p:x{bi 0..1}");
    assert_eq!(page.pending, Some(MarkFlags::BOLD));
    page.type_str("y");
    assert_eq!(show(&page.blocks[0]), "p:xy{bi 0..1}{b 1..2}");
}

#[test]
fn a_block_form_leaves_the_armed_marks_as_they_were() {
    let mut page = Page::empty();
    page.pending = Some(MarkFlags::ITALIC);
    page.key('#');
    page.pending = Some(MarkFlags::ITALIC);
    page.key(' ');
    assert_eq!(page.shown(), vec!["h1:"]);
    assert_eq!(
        page.last.as_ref().expect("typed").pending,
        Some(MarkFlags::ITALIC)
    );
}

#[test]
fn a_block_form_with_nothing_armed_arms_nothing() {
    let mut page = Page::empty();
    page.type_str("#");
    page.key(' ');
    assert_eq!(page.shown(), vec!["h1:"]);
    assert_eq!(page.last.as_ref().expect("typed").pending, None);
}

#[test]
fn every_form_is_one_conversion_after_the_typed_character() {
    let mut page = Page::empty();
    page.type_str("#");
    page.key(' ');
    let typed = page.last.take().expect("typed");
    assert!(typed.literal);
    assert_eq!(typed.edits.len(), 2);
    assert_eq!(typed.kinds, vec![Conversion::Heading(1)]);
    page.undo();
    assert_eq!(page.shown(), vec!["p:# "]);
    let mut page = Page::empty();
    page.type_str("**x*");
    page.key('*');
    assert_eq!(
        page.last.as_ref().expect("typed").kinds,
        vec![Conversion::Inline(MarkFlags::BOLD)]
    );
    page.undo();
    assert_eq!(page.shown(), vec!["p:**x**"]);
}

#[test]
fn every_format_reads_back_after_a_save_and_a_reload() {
    let mut page = Page::paragraphs(&["", "", "", "", "", ""]);
    let typing = [
        "# T",
        "## U",
        "> q",
        "- b",
        "1. n",
        "a **b** *c* ~~d~~ ***e***",
    ];
    for (index, text) in typing.iter().enumerate() {
        page.caret(index, 0);
        page.type_str(text);
    }
    let doc = SceneDoc {
        frontmatter: None,
        blocks: page.blocks.clone(),
    };
    let first = doc.to_markdown().expect("written");
    let reread = SceneDoc::parse(&first).expect("read");
    let second = reread.to_markdown().expect("written again");
    assert_eq!(first, second);
    let shown: Vec<String> = reread.blocks.iter().map(show).collect();
    assert_eq!(shown, page.shown(), "\n{first}");
    let _ = at;
}
