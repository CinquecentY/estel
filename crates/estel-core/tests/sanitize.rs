//! Clipboard HTML read into blocks: what stays, what goes, and that nothing
//! hangs or overflows on the worst input a page can hold.

use std::time::Instant;

use estel_core::edit::OpenQuotes;
use estel_core::paste::{PasteSource, Tidy, blocks, sanitize_html};
use estel_core::{Block, BlockKind, MarkFlags};
use estel_io::clipboard::cf_html;
use html5ever::tendril::TendrilSink;
use html5ever::{ParseOpts, QualName, local_name, namespace_url, ns, parse_fragment};
use markup5ever_rcdom::{NodeData, RcDom};

/// A block as `kind:text`; a list item is `ul2` or `ol0`, with its depth and
/// no number (the page numbers the items).
fn kind(block: &Block) -> String {
    match block.kind() {
        BlockKind::Paragraph => "p".to_owned(),
        BlockKind::Heading(level) => format!("h{level}"),
        BlockKind::Blockquote => "q".to_owned(),
        BlockKind::SceneDivider => "hr".to_owned(),
        BlockKind::RawPassthrough => "raw".to_owned(),
        BlockKind::ListItem { ordered, depth, .. } => {
            format!("{}{depth}", if ordered { "ol" } else { "ul" })
        }
    }
}

/// The marked parts of a block: the text under each mark and its flags.
fn marked(block: &Block) -> Vec<(String, String)> {
    block
        .marks()
        .iter()
        .map(|mark| {
            let mut letters = String::new();
            for (flag, letter) in [
                (MarkFlags::BOLD, 'b'),
                (MarkFlags::ITALIC, 'i'),
                (MarkFlags::STRIKE, 's'),
            ] {
                if mark.flags.contains(flag) {
                    letters.push(letter);
                }
            }
            (block.text()[mark.range.clone()].to_owned(), letters)
        })
        .collect()
}

/// Each block as `kind:text`, with its marks as `[text flags]` after it.
fn html(source: &str) -> Vec<String> {
    sanitize_html(source)
        .iter()
        .map(|block| {
            let marks: String = marked(block)
                .iter()
                .map(|(text, letters)| format!("[{text}|{letters}]"))
                .collect();
            format!("{}:{}{marks}", kind(block), block.text())
        })
        .collect()
}

fn plain(source: &str) -> Vec<String> {
    sanitize_html(source)
        .iter()
        .map(|block| format!("{}:{}", kind(block), block.text()))
        .collect()
}

fn fixture(name: &str) -> Vec<Block> {
    let path = format!(
        "{}/tests/fixtures/clipboard/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    let bytes = std::fs::read(&path).expect("the fixture is in the repository");
    let fragment = cf_html::fragment(&bytes).expect("the fixture has a fragment");
    sanitize_html(&fragment)
}

fn shown(blocks: &[Block]) -> Vec<String> {
    blocks
        .iter()
        .map(|block| format!("{}:{}", kind(block), block.text()))
        .collect()
}

#[test]
fn bold_italic_and_strikethrough_by_their_tags_and_their_stacking() {
    assert_eq!(html("<p><b>x</b></p>"), ["p:x[x|b]"]);
    assert_eq!(html("<p><strong>x</strong></p>"), ["p:x[x|b]"]);
    assert_eq!(html("<p><i>x</i> <em>y</em></p>"), ["p:x y[x y|i]"]);
    assert_eq!(
        html("<p><s>a</s><strike>b</strike><del>c</del></p>"),
        ["p:abc[abc|s]"]
    );
    assert_eq!(html("<p><b><i>x</i></b></p>"), ["p:x[x|bi]"]);
    assert_eq!(html("<p><b><i><s>x</s></i></b></p>"), ["p:x[x|bis]"]);
    assert_eq!(
        html("<p>a<b>b<i>c</i>d</b>e</p>"),
        ["p:abcde[b|b][c|bi][d|b]"]
    );
    assert_eq!(html("<p>a <b>b</b> c</p>"), ["p:a b c[b|b]"]);
}

#[test]
fn a_space_between_marked_parts_takes_a_mark_only_when_both_sides_have_it() {
    assert_eq!(html("<p><b>a <i>b</i></b></p>"), ["p:a b[a |b][b|bi]"]);
    assert_eq!(html("<p><b>bold</b> next</p>"), ["p:bold next[bold|b]"]);
    assert_eq!(html("<p><b>bold </b>next</p>"), ["p:bold next[bold|b]"]);
    assert_eq!(html("<p><b>a</b> <b>b</b></p>"), ["p:a b[a b|b]"]);
}

#[test]
fn a_heading_that_says_it_is_bold_is_not_marked_for_it() {
    assert_eq!(
        html("<h2 style=\"font-weight:700\">a <b>b</b></h2>"),
        ["h2:a b[b|b]"]
    );
    assert_eq!(html("<h4 style=\"font-weight:700\">a</h4>"), ["p:a[a|b]"]);
}

#[test]
fn headings_one_to_three_and_the_rest_are_paragraphs() {
    assert_eq!(
        plain("<h1>a</h1><h2>b</h2><h3>c</h3><h4>d</h4><h5>e</h5><h6>f</h6>"),
        ["h1:a", "h2:b", "h3:c", "p:d", "p:e", "p:f"]
    );
    assert_eq!(html("<h2>a <b>b</b></h2>"), ["h2:a b[b|b]"]);
}

#[test]
fn a_quote_is_a_quote_line_for_each_paragraph() {
    assert_eq!(
        plain("<blockquote><p>a</p><p>b</p></blockquote>"),
        ["q:a", "q:b"]
    );
    assert_eq!(plain("<blockquote>a<br>b</blockquote>"), ["q:a\nb"]);
    assert_eq!(plain("<blockquote>a</blockquote><p>b</p>"), ["q:a", "p:b"]);
    assert_eq!(
        html("<blockquote><p><b>a</b></p><p>b</p></blockquote>"),
        ["q:a[a|b]", "q:b"]
    );
}

#[test]
fn a_mark_that_spans_paragraphs_is_closed_and_opened_again() {
    assert_eq!(html("<b><p>a</p><p>b</p></b>"), ["p:a[a|b]", "p:b[b|b]"]);
}

#[test]
fn lists_go_to_depth_two_and_deeper_items_stay_at_two() {
    assert_eq!(
        plain(
            "<ul><li>a</li><li>b<ul><li>c<ul><li>d<ul><li>e<ul><li>f</li></ul></li></ul></li></ul></li></ul></li></ul>"
        ),
        ["ul0:a", "ul0:b", "ul1:c", "ul2:d", "ul2:e", "ul2:f"]
    );
    assert_eq!(
        plain("<ul><li>a</li></ul><ol><li>b</li></ol>"),
        ["ul0:a", "ol0:b"]
    );
    assert_eq!(
        plain("<ol><li>a<ul><li>b</li></ul></li><li>c</li></ol>"),
        ["ol0:a", "ul1:b", "ol0:c"]
    );
    assert_eq!(plain("<li>a</li>"), ["ul0:a"]);
}

#[test]
fn a_list_start_and_value_are_ignored_and_the_items_are_numbered_from_one() {
    let blocks = sanitize_html("<ol start=\"5\"><li value=\"9\">a</li><li>b</li></ol>");
    let numbers: Vec<u64> = blocks
        .iter()
        .map(|block| match block.kind() {
            BlockKind::ListItem { index, .. } => index,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(numbers, [1, 2]);
}

#[test]
fn paragraphs_in_one_item_join_with_a_soft_break() {
    assert_eq!(plain("<ul><li><p>a</p><p>b</p></li></ul>"), ["ul0:a\nb"]);
    assert_eq!(
        plain("<ul><li><div>a</div><div>b</div></li></ul>"),
        ["ul0:a\nb"]
    );
    assert_eq!(plain("<ul><li>a<br>b</li></ul>"), ["ul0:a\nb"]);
}

#[test]
fn a_list_in_a_quote_gives_items_and_a_quote_in_an_item_gives_the_text() {
    assert_eq!(
        plain("<blockquote><ul><li>a</li></ul></blockquote>"),
        ["ul0:a"]
    );
    assert_eq!(
        plain("<ul><li><blockquote>a</blockquote></li></ul>"),
        ["ul0:a"]
    );
    assert_eq!(
        plain("<blockquote><p>a</p><ul><li>b</li></ul><p>c</p></blockquote>"),
        ["q:a", "ul0:b", "q:c"]
    );
}

#[test]
fn a_rule_is_a_scene_break_and_breaks_are_line_ends() {
    assert_eq!(plain("<p>a</p><hr><p>b</p>"), ["p:a", "hr:", "p:b"]);
    assert_eq!(plain("<p>a<hr>b</p>"), ["p:a", "hr:", "p:b"]);
    assert_eq!(plain("<p>a<br>b</p>"), ["p:a\nb"]);
    assert_eq!(plain("<p>a<br><br>b</p>"), ["p:a", "p:b"]);
    assert_eq!(plain("<p>a<br><br><br>b</p>"), ["p:a", "p:b"]);
    assert_eq!(plain("<p>a<br></p>"), ["p:a"]);
    assert_eq!(plain("<p><br>a</p>"), ["p:a"]);
    assert_eq!(plain("<h1>a<br>b</h1>"), ["h1:a b"]);
    assert_eq!(plain("a<br>b"), ["p:a\nb"]);
}

#[test]
fn divs_rows_and_text_between_blocks_end_blocks() {
    assert_eq!(plain("<div>a</div><div>b</div>"), ["p:a", "p:b"]);
    assert_eq!(plain("<div>a<div>b</div>c</div>"), ["p:a", "p:b", "p:c"]);
    assert_eq!(plain("a<p>b</p>c"), ["p:a", "p:b", "p:c"]);
    assert_eq!(
        plain("<table><tr><td>a</td><td>b</td></tr><tr><td>c</td></tr></table>"),
        ["p:a b", "p:c"]
    );
}

#[test]
fn every_other_tag_and_every_attribute_goes_and_the_text_stays() {
    assert_eq!(plain("<p>a<script>alert(1)</script>b</p>"), ["p:ab"]);
    assert_eq!(plain("<style>p { color: red }</style><p>x</p>"), ["p:x"]);
    assert_eq!(plain("<title>T</title><p>x</p>"), ["p:x"]);
    assert_eq!(plain("<head><title>T</title></head><p>x</p>"), ["p:x"]);
    assert_eq!(plain("<noscript>hidden</noscript><p>x</p>"), ["p:x"]);
    assert_eq!(plain("<p>a<!-- hidden -->b</p>"), ["p:ab"]);
    assert_eq!(
        plain("<p>a<!--[if gte mso 9]><xml>hidden</xml><![endif]-->b</p>"),
        ["p:ab"]
    );
    assert_eq!(
        plain("<p>a<![if !supportLists]>b<![endif]>c</p>"),
        ["p:abc"]
    );
    assert_eq!(
        plain("<p><font face=\"Arial\" color=\"red\" size=\"5\">x</font></p>"),
        ["p:x"]
    );
    assert_eq!(
        plain("<p><a href=\"https://example.com/\">link text</a> after</p>"),
        ["p:link text after"]
    );
    assert_eq!(
        plain("<p>a<img src=\"x.png\" alt=\"picture\">b</p>"),
        ["p:ab"]
    );
    assert_eq!(plain("<pre>x  y</pre>"), ["p:x y"]);
    assert_eq!(
        plain("<p>a<code>b</code><u>c</u><sup>d</sup><mark>e</mark></p>"),
        ["p:abcde"]
    );
    assert_eq!(
        plain(
            "<p class=\"c\" id=\"i\" data-x=\"1\" style=\"color:red;font-size:99px;text-align:center\">x</p>"
        ),
        ["p:x"]
    );
    assert_eq!(
        html("<p><span style=\"color:red;background:#fff\"><b>x</b></span></p>"),
        ["p:x[x|b]"]
    );
    assert_eq!(
        plain("<p>a<o:p></o:p>b<svg><text>c</text></svg></p>"),
        ["p:abc"]
    );
}

#[test]
fn line_ends_inside_pre_and_pre_white_space_are_soft_line_breaks() {
    assert_eq!(plain("<pre>a\nb</pre>"), ["p:a\nb"]);
    assert_eq!(plain("<pre>a  \n  b   c</pre>"), ["p:a\nb c"]);
    assert_eq!(plain("<pre>a\n\n\nb</pre>"), ["p:a", "p:b"]);
    assert_eq!(plain("<pre>a\r\nb</pre>"), ["p:a\nb"]);
    assert_eq!(plain("<pre>\na\n</pre>"), ["p:a"]);
    for value in ["pre", "pre-wrap", "pre-line", "PRE-WRAP !important"] {
        assert_eq!(
            plain(&format!("<div style=\"white-space: {value}\">a\nb</div>")),
            ["p:a\nb"],
            "{value}"
        );
    }
    assert_eq!(
        plain("<div style=\"white-space:nowrap\">a\nb</div>"),
        ["p:a b"]
    );
    assert_eq!(plain("<p>a\nb</p>"), ["p:a b"]);
    assert_eq!(
        plain("<pre>a\n<span style=\"white-space:normal\">b\nc</span></pre>"),
        ["p:a\nb c"]
    );
    // A line end is a space in a heading, and a soft break in an item.
    assert_eq!(plain("<h1 style=\"white-space:pre\">a\nb</h1>"), ["h1:a b"]);
    assert_eq!(plain("<ul><li><pre>a\nb</pre></li></ul>"), ["ul0:a\nb"]);
    // A pre is a block of its own.
    assert_eq!(
        plain("<p>x</p><pre>a\nb</pre><p>y</p>"),
        ["p:x", "p:a\nb", "p:y"]
    );
    assert_eq!(plain("x<pre>a</pre>y"), ["p:x", "p:a", "p:y"]);
    // Marks go across the line end.
    assert_eq!(html("<pre><b>a\nb</b></pre>"), ["p:a\nb[a|b][b|b]"]);
}

#[test]
fn entities_are_decoded_and_an_unknown_one_stays_as_it_is() {
    assert_eq!(
        plain("<p>a &amp; b &lt;c&gt; &quot;d&quot; &eacute;&#233;&#xE9; &#x1F44D;</p>"),
        ["p:a & b <c> \"d\" \u{e9}\u{e9}\u{e9} \u{1f44d}"]
    );
    assert_eq!(plain("<p>&unknown; &amp</p>"), ["p:&unknown; &"]);
    assert_eq!(plain("<p>a&nbsp;b</p>"), ["p:a\u{a0}b"]);
}

#[test]
fn white_space_is_collapsed_as_a_browser_shows_it() {
    assert_eq!(plain("<p>  a \n\t b  </p>"), ["p:a b"]);
    assert_eq!(plain("<p>a <b> b</b> </p>"), ["p:a b"]);
    assert_eq!(plain("<p>a</p>\n  <p>b</p>\n"), ["p:a", "p:b"]);
    assert_eq!(plain("<p>a<br> b</p>"), ["p:a\nb"]);
    assert_eq!(plain("<p>a\u{a0}\u{a0}b</p>"), ["p:a\u{a0}\u{a0}b"]);
    assert_eq!(plain("<p>a&nbsp;</p>"), ["p:a"]);
    assert_eq!(plain("<p>\u{3000}a</p>"), ["p:\u{3000}a"]);
}

#[test]
fn a_paragraph_of_blanks_and_no_break_spaces_is_not_a_block() {
    assert!(plain("<p>&nbsp;</p><p> &nbsp; </p><p><br></p><div> </div>").is_empty());
    assert_eq!(plain("<p>&nbsp;</p><p>x</p><p>&nbsp;&nbsp;</p>"), ["p:x"]);
    assert!(plain("<ul><li>&nbsp;</li></ul>").is_empty());
    assert!(plain("").is_empty());
    assert!(plain("   \n  ").is_empty());
    assert!(plain("<p><b></b></p>").is_empty());
}

#[test]
fn the_three_properties_are_read_on_any_element() {
    assert_eq!(
        html("<p><span style=\"font-weight:700\">x</span></p>"),
        ["p:x[x|b]"]
    );
    assert_eq!(
        html("<p><span style=\"font-weight:600\">x</span></p>"),
        ["p:x[x|b]"]
    );
    assert_eq!(
        html("<p><span style=\"font-weight:1000\">x</span></p>"),
        ["p:x[x|b]"]
    );
    assert_eq!(
        html("<p><span style=\"font-weight:599\">x</span></p>"),
        ["p:x"]
    );
    assert_eq!(
        html("<p><span style=\"font-weight:1\">x</span></p>"),
        ["p:x"]
    );
    assert_eq!(
        html("<p><span style=\"font-weight:bold\">x</span></p>"),
        ["p:x[x|b]"]
    );
    assert_eq!(
        html("<p><span style=\"font-weight:bolder\">x</span></p>"),
        ["p:x[x|b]"]
    );
    assert_eq!(
        html("<p><span style=\"font-weight:lighter\">x</span></p>"),
        ["p:x"]
    );
    assert_eq!(
        html("<p><span style=\"font-weight:normal\">x</span></p>"),
        ["p:x"]
    );
    assert_eq!(
        html("<p><span style=\"font-style:italic\">x</span></p>"),
        ["p:x[x|i]"]
    );
    assert_eq!(
        html("<p><span style=\"font-style:oblique\">x</span></p>"),
        ["p:x[x|i]"]
    );
    assert_eq!(
        html("<p><span style=\"font-style:oblique 10deg\">x</span></p>"),
        ["p:x[x|i]"]
    );
    assert_eq!(
        html("<p><span style=\"font-style:normal\">x</span></p>"),
        ["p:x"]
    );
    assert_eq!(
        html("<p><span style=\"text-decoration:line-through\">x</span></p>"),
        ["p:x[x|s]"]
    );
    assert_eq!(
        html("<p><span style=\"text-decoration: underline line-through\">x</span></p>"),
        ["p:x[x|s]"]
    );
    assert_eq!(
        html("<p><span style=\"text-decoration-line:line-through\">x</span></p>"),
        ["p:x[x|s]"]
    );
    assert_eq!(
        html("<p><span style=\"text-decoration:underline\">x</span></p>"),
        ["p:x"]
    );
    assert_eq!(
        html("<p><span style=\"text-decoration:none\">x</span></p>"),
        ["p:x"]
    );
}

#[test]
fn the_grammar_ignores_case_white_space_and_important() {
    assert_eq!(
        html("<p><span style=\"FONT-WEIGHT : BOLD\">x</span></p>"),
        ["p:x[x|b]"]
    );
    assert_eq!(
        html("<p><span style=\"  font-weight:700 ! important ;;\">x</span></p>"),
        ["p:x[x|b]"]
    );
    assert_eq!(
        html("<p><span style=\"font-weight:700!IMPORTANT\">x</span></p>"),
        ["p:x[x|b]"]
    );
    assert_eq!(
        html("<p><span style=\"color:red;font-style:ITALIC\">x</span></p>"),
        ["p:x[x|i]"]
    );
    assert_eq!(
        html("<p><span style=\"font-weight:700;font-weight:400\">x</span></p>"),
        ["p:x"]
    );
    assert_eq!(
        html("<p><span style=\"font-weight:heavy\">x</span></p>"),
        ["p:x"]
    );
    assert_eq!(
        html("<p><span style=\"font-weight:\">x</span></p>"),
        ["p:x"]
    );
    assert_eq!(html("<p><span style=\"nonsense\">x</span></p>"), ["p:x"]);
    assert_eq!(
        html("<p><span style=\"font-family:'a;b';font-weight:700\">x</span></p>"),
        ["p:x[x|b]"]
    );
    // The shorthand is not read.
    assert_eq!(
        html("<p><span style=\"font: bold italic 12px Arial\">x</span></p>"),
        ["p:x"]
    );
}

#[test]
fn a_style_takes_the_mark_off_a_tag_that_would_put_it_on() {
    assert_eq!(
        html("<p><b style=\"font-weight:normal\">x</b></p>"),
        ["p:x"]
    );
    assert_eq!(html("<p><b style=\"font-weight:500\">x</b></p>"), ["p:x"]);
    assert_eq!(
        html("<p><strong style=\"font-weight:lighter\">x</strong></p>"),
        ["p:x"]
    );
    assert_eq!(html("<p><i style=\"font-style:normal\">x</i></p>"), ["p:x"]);
    assert_eq!(
        html("<p><em style=\"font-style:normal\">x</em></p>"),
        ["p:x"]
    );
    // A tag with a style that says nothing about the mark keeps it.
    assert_eq!(html("<p><b style=\"color:red\">x</b></p>"), ["p:x[x|b]"]);
    assert_eq!(
        html("<p><b style=\"font-weight:heavy\">x</b></p>"),
        ["p:x[x|b]"]
    );
    // A span does not take a mark off what its parent put on.
    assert_eq!(
        html("<p><b><span style=\"font-weight:normal\">x</span></b></p>"),
        ["p:x[x|b]"]
    );
    // A wrapper that says normal over spans that say bold.
    assert_eq!(
        html(
            "<b style=\"font-weight:normal\"><p><span style=\"font-weight:700\">a</span> b</p></b>"
        ),
        ["p:a b[a|b]"]
    );
}

#[test]
fn a_paragraph_with_a_list_level_is_a_list_item_and_its_fake_bullet_goes() {
    let item = |bullet: &str, level: &str| {
        format!(
            "<p style=\"text-indent:-.25in;mso-list:l0 {level} lfo1\"><span style=\"mso-list:Ignore\">{bullet}<span>&nbsp;&nbsp;</span></span>x<o:p></o:p></p>"
        )
    };
    for bullet in [
        "\u{b7}", "o", "\u{a7}", "-", "\u{2013}", "", "1", "a", "\u{2022}",
    ] {
        assert_eq!(
            plain(&item(bullet, "level1")),
            ["ul0:x"],
            "bullet {bullet:?}"
        );
    }
    for bullet in ["1.", "12)", "a.", "B)", "iv.", "XII)", "aa."] {
        assert_eq!(
            plain(&item(bullet, "level1")),
            ["ol0:x"],
            "bullet {bullet:?}"
        );
    }
    assert_eq!(plain(&item("\u{b7}", "level2")), ["ul1:x"]);
    assert_eq!(plain(&item("\u{b7}", "level3")), ["ul2:x"]);
    assert_eq!(plain(&item("\u{b7}", "level4")), ["ul2:x"]);
    assert_eq!(plain(&item("\u{b7}", "level9")), ["ul2:x"]);
    assert_eq!(plain(&item("\u{b7}", "LEVEL2")), ["ul1:x"]);
    // No level, no list.
    assert_eq!(plain("<p style=\"mso-list:none\">x</p>"), ["p:x"]);
    assert_eq!(plain("<p style=\"mso-list:l0 lfo1\">x</p>"), ["p:x"]);
    // A paragraph without a list ends it.
    let text = format!(
        "{}<p>between</p>{}",
        item("\u{b7}", "level1"),
        item("1.", "level1")
    );
    assert_eq!(plain(&text), ["ul0:x", "p:between", "ol0:x"]);
    // The bullet is not part of the text, and neither are the blanks after it.
    assert_eq!(html(&item("\u{b7}", "level1")), ["ul0:x"]);
}

#[test]
fn broken_html_loses_no_word() {
    assert_eq!(plain("<p><b>a<i>b"), ["p:ab"]);
    assert_eq!(plain("<p>a < b</p>"), ["p:a < b"]);
    assert_eq!(plain("a <3 b"), ["p:a <3 b"]);
    assert_eq!(plain("<p>a</b></i></div>b</p>"), ["p:ab"]);
    assert_eq!(plain("<p>a</p><!-- never closed words"), ["p:a"]);
    assert_eq!(plain("<p>a<b"), ["p:a"]);
    assert_eq!(plain("<p>a<b attr=\"never closed"), ["p:a"]);
    assert_eq!(plain("</p></p>text"), ["p:text"]);
    assert_eq!(plain("<b><p>a</b>b</p>"), ["p:ab"]);
    assert_eq!(plain("<ul><li>a<li>b</ul>c"), ["ul0:a", "ul0:b", "p:c"]);
    assert_eq!(plain("\u{0}a\u{0}"), ["p:a"]);
    assert_eq!(plain("<p>a\u{fffd}b</p>"), ["p:a\u{fffd}b"]);
    let long = "word ".repeat(200_000);
    let blocks = sanitize_html(&format!("<p>{long}</p>"));
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].text().split(' ').count(), 200_000);
}

#[test]
fn nesting_ten_thousand_deep_and_a_hundred_thousand_tags_neither_panic_nor_overflow() {
    for tag in ["div", "b", "blockquote", "span", "i"] {
        let deep = format!(
            "{}deep words{}",
            format!("<{tag}>").repeat(10_000),
            format!("</{tag}>").repeat(10_000)
        );
        let blocks = sanitize_html(&deep);
        assert!(
            blocks
                .iter()
                .any(|block| block.text().contains("deep words")),
            "{tag}"
        );
    }
    let lists = format!(
        "{}items{}",
        "<ul><li>".repeat(10_000),
        "</li></ul>".repeat(10_000)
    );
    let blocks = sanitize_html(&lists);
    assert!(blocks.iter().any(|block| block.text() == "items"));
    for block in &blocks {
        match block.kind() {
            BlockKind::ListItem { depth, .. } => assert!(depth <= 2),
            other => panic!("{other:?}"),
        }
    }
    // Unclosed, a hundred thousand tags.
    let open = format!("{}tail", "<div>".repeat(100_000));
    assert!(
        sanitize_html(&open)
            .iter()
            .any(|block| block.text() == "tail")
    );
    let many = "<p>x</p>".repeat(100_000 / 2);
    assert_eq!(sanitize_html(&many).len(), 50_000);
}

#[test]
fn a_page_that_never_closes_its_items_keeps_them_all() {
    let items = format!("<ul>{}</ul>", "<li>x".repeat(20_000));
    assert_eq!(sanitize_html(&items).len(), 20_000);
    let rows = format!("<table>{}</table>", "<tr><td>a<td>b".repeat(20_000));
    assert_eq!(sanitize_html(&rows).len(), 20_000);
    let paragraphs = "<p>x".repeat(20_000);
    assert_eq!(sanitize_html(&paragraphs).len(), 20_000);
}

#[test]
fn a_page_far_deeper_than_the_parser_is_let_to_go_is_cut_and_keeps_its_text() {
    let start = Instant::now();
    let deep = format!(
        "{}one two{}",
        "<div><b>".repeat(100_000),
        "</b></div>".repeat(100_000)
    );
    let blocks = sanitize_html(&deep);
    assert!(blocks.iter().any(|block| block.text() == "one two"));
    assert!(start.elapsed().as_secs() < 30, "{:?}", start.elapsed());
}

#[test]
fn a_cut_page_and_a_changed_page_never_panic() {
    for name in [
        "chromium.html",
        "word.html",
        "google-docs.html",
        "libreoffice.html",
    ] {
        let path = format!(
            "{}/tests/fixtures/clipboard/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        let text = String::from_utf8(std::fs::read(path).unwrap()).unwrap();
        let mut at = 0;
        while at < text.len() {
            if text.is_char_boundary(at) {
                std::hint::black_box(sanitize_html(&text[..at]));
            }
            at += 11;
        }
        // Every byte in turn made a character that HTML treats as a mark.
        for (index, _) in text.char_indices().step_by(37) {
            for mark in ["<", ">", "\"", "'", "&", "/", "!", "-", "\u{0}", "\u{fffd}"] {
                let mut changed = text.clone();
                let end = index + changed[index..].chars().next().unwrap().len_utf8();
                changed.replace_range(index..end, mark);
                std::hint::black_box(sanitize_html(&changed));
            }
        }
    }
}

/// Pages that made the parser rebuild its open formatting elements at every
/// block, or search a long stack at every end tag: `n` units of each.
fn slow_shapes(n: usize) -> Vec<(&'static str, String)> {
    vec![
        (
            "unclosed bold with a different attribute in every paragraph",
            (0..n).map(|i| format!("<p><b x={i}>w{i}")).collect(),
        ),
        (
            "unclosed bold, then end tags that match nothing",
            format!("{}w{}", "<b>".repeat(n), "</i>".repeat(10 * n)),
        ),
        (
            "nested lists",
            format!("{}w{}", "<ul><li>".repeat(n), "</li></ul>".repeat(n)),
        ),
        // Guards the scan that cuts a page that is too deep: the parser
        // ignores a slash before the `>` of an element that is not void, so
        // each of these stays open and must count toward the depth. When the
        // scan let them go uncounted, 160,000 of them took 77 seconds.
        (
            "a slash on elements that are not void and stay open",
            "<div/>w".repeat(n * 4),
        ),
        ("filler", "<b>w</b>".repeat(n * 2)),
    ]
}

#[test]
fn pages_that_slowed_the_parser_take_time_in_proportion_to_their_size() {
    // The same pages four times as big; a linear reader takes about four
    // times as long, a quadratic one sixteen times.
    let small = slow_shapes(2_500);
    let big = slow_shapes(10_000);
    for ((label, small), (_, big)) in small.iter().zip(&big) {
        let best = |html: &str| {
            (0..3)
                .map(|_| {
                    let start = Instant::now();
                    std::hint::black_box(sanitize_html(html));
                    start.elapsed().as_secs_f64()
                })
                .fold(f64::MAX, f64::min)
        };
        let (a, b) = (best(small), best(big));
        println!(
            "{label}: {} bytes {a:.3}s, {} bytes {b:.3}s",
            small.len(),
            big.len()
        );
        assert!(
            b < a * 8.0 + 0.1,
            "{label}: four times the input took {b:.3}s against {a:.3}s"
        );
    }
}

#[test]
fn the_slow_shapes_keep_every_word_that_can_be_seen() {
    let blocks = sanitize_html(&slow_shapes(300)[0].1);
    let text: String = blocks.iter().map(Block::text).collect::<Vec<_>>().join(" ");
    for i in 0..300 {
        assert!(text.split(' ').any(|word| word == format!("w{i}")), "w{i}");
    }
    let blocks = sanitize_html(&slow_shapes(300)[1].1);
    assert!(blocks.iter().any(|block| block.text() == "w"));
    let blocks = sanitize_html(&slow_shapes(300)[2].1);
    assert!(blocks.iter().any(|block| block.text() == "w"));
}

#[test]
fn the_time_is_linear_in_the_input() {
    fn time(html: &str) -> f64 {
        let start = Instant::now();
        let blocks = sanitize_html(html);
        std::hint::black_box(&blocks);
        start.elapsed().as_secs_f64()
    }
    for piece in [
        "<p>some <b>bold</b> and <i>italic</i> words</p>",
        "<ul><li>a<ul><li>b</li></ul></li></ul>",
        "<div><span style=\"font-weight:700\">x</span></div>",
    ] {
        let small = piece.repeat(20_000);
        let big = piece.repeat(40_000);
        // Warm up, then take the best of three of each.
        time(&small);
        let a = (0..3).map(|_| time(&small)).fold(f64::MAX, f64::min);
        let b = (0..3).map(|_| time(&big)).fold(f64::MAX, f64::min);
        assert!(
            b < a * 4.0 + 0.05,
            "twice the input took {b:.3}s against {a:.3}s for {piece}"
        );
    }
}

#[test]
fn what_a_chromium_page_gives() {
    let blocks = fixture("chromium.html");
    assert_eq!(
        shown(&blocks),
        [
            "h2:A short title",
            "p:Plain words, strong words, slanted words and struck words with a linked phrase in it.",
            "p:Second paragraph\nafter a break, semi bold and oblique.",
            "ul0:First item",
            "ul0:Second item",
            "ul1:Nested item",
            "ul1:Another nested",
            "ul2:Deep item",
            "ol0:Numbered one",
            "ol0:Numbered two",
            "q:A quoted line.",
            "q:Another quoted line.",
            "hr:",
            "p:Last paragraph & entities <done> \u{e9}\u{e9}\u{1f44d}.",
        ]
    );
    assert_eq!(
        marked(&blocks[1]),
        [
            ("strong words".to_owned(), "b".to_owned()),
            ("slanted words".to_owned(), "i".to_owned()),
            ("struck words".to_owned(), "s".to_owned()),
        ]
    );
    assert_eq!(
        marked(&blocks[2]),
        [
            ("semi bold".to_owned(), "b".to_owned()),
            ("oblique".to_owned(), "i".to_owned()),
        ]
    );
    assert!(marked(&blocks[0]).is_empty());
}

#[test]
fn what_a_firefox_page_gives() {
    let blocks = fixture("firefox.html");
    assert_eq!(
        shown(&blocks),
        [
            "h1:Firefox page",
            "p:One bold and italic word\non two lines.",
            "ul0:alpha",
            "ul0:beta",
            "ol0:first",
            "ol0:second",
            "q:quoted",
            "p:Fourth level",
        ]
    );
    assert_eq!(
        marked(&blocks[1]),
        [
            ("bold".to_owned(), "b".to_owned()),
            ("italic".to_owned(), "i".to_owned()),
        ]
    );
}

#[test]
fn what_google_docs_gives() {
    let blocks = fixture("google-docs.html");
    assert_eq!(
        shown(&blocks),
        [
            "h1:Notes title",
            "p:Some bold and italic and struck text.",
            "ul0:Bullet one",
            "ul1:Bullet nested",
            "ul0:Bullet two",
            "ol0:Step one",
            "ol0:Step two",
        ]
    );
    assert!(marked(&blocks[0]).is_empty());
    assert_eq!(
        marked(&blocks[1]),
        [
            ("bold".to_owned(), "b".to_owned()),
            ("italic".to_owned(), "i".to_owned()),
            ("struck".to_owned(), "s".to_owned()),
        ]
    );
}

#[test]
fn what_word_gives() {
    let blocks = fixture("word.html");
    assert_eq!(
        shown(&blocks),
        [
            "p:Word heading line",
            "p:Plain text with italic and bold and struck words.",
            "ul0:Bullet one",
            "ul1:Bullet nested",
            "ul0:Bullet two",
            "p:A paragraph that ends the list.",
            "ol0:Step one",
            "ol1:Step one-a",
            "ol0:Step two",
        ]
    );
    assert_eq!(
        marked(&blocks[0]),
        [("Word heading line".to_owned(), "b".to_owned())]
    );
    assert_eq!(
        marked(&blocks[1]),
        [
            ("italic".to_owned(), "i".to_owned()),
            ("bold".to_owned(), "b".to_owned()),
            ("struck".to_owned(), "s".to_owned()),
        ]
    );
}

#[test]
fn what_libreoffice_gives() {
    let blocks = fixture("libreoffice.html");
    assert_eq!(
        shown(&blocks),
        [
            "h1:Office title",
            "p:Text with bold, italic and struck words.",
            "ol0:Numbered one",
            "ol0:Numbered two",
            "q:Quoted text",
            "ul0:Bullet",
            "hr:",
            "h3:Third level",
        ]
    );
    assert_eq!(
        marked(&blocks[1]),
        [
            ("bold".to_owned(), "b".to_owned()),
            ("italic".to_owned(), "i".to_owned()),
            ("struck".to_owned(), "s".to_owned()),
        ]
    );
}

#[test]
fn no_visible_word_of_a_fixture_is_lost() {
    for (name, words) in [
        (
            "chromium.html",
            &[
                "short", "title", "Plain", "linked", "phrase", "Second", "oblique", "Deep",
                "Numbered", "quoted", "Last",
            ][..],
        ),
        (
            "firefox.html",
            &["Firefox", "alpha", "beta", "quoted", "Fourth"][..],
        ),
        (
            "google-docs.html",
            &["Notes", "struck", "nested", "Step"][..],
        ),
        (
            "word.html",
            &[
                "Word", "heading", "struck", "nested", "ends", "one-a", "two",
            ][..],
        ),
        (
            "libreoffice.html",
            &["Office", "struck", "Numbered", "Quoted", "Bullet", "Third"][..],
        ),
    ] {
        let text: String = fixture(name)
            .iter()
            .map(Block::text)
            .collect::<Vec<_>>()
            .join(" ");
        for word in words {
            assert!(text.contains(word), "{name} lost {word}");
        }
    }
}

#[test]
fn nothing_the_page_hid_comes_out() {
    for name in [
        "chromium.html",
        "firefox.html",
        "google-docs.html",
        "word.html",
        "libreoffice.html",
    ] {
        let text: String = fixture(name)
            .iter()
            .map(Block::text)
            .collect::<Vec<_>>()
            .join("\n");
        for hidden in [
            "alert",
            "color",
            "px",
            "mso-",
            "Symbol",
            "supportLists",
            "docs-internal",
            "https://",
            "font-",
            "Liberation",
            "o:p",
            "<!--",
            "never",
        ] {
            assert!(!text.contains(hidden), "{name} shows {hidden}");
        }
    }
}

#[test]
fn pasted_rich_text_is_tidied_like_typed_text_and_not_when_it_is_off() {
    let source = "<p>He said \"hi\" -- <b>'ok'</b></p>";
    let on = blocks(
        PasteSource::Html(source),
        Tidy::On {
            before: None,
            open: OpenQuotes::default(),
        },
    );
    assert_eq!(
        on[0].text(),
        "He said \u{201C}hi\u{201D} \u{2014} \u{2018}ok\u{2019}"
    );
    assert_eq!(
        marked(&on[0]),
        [("\u{2018}ok\u{2019}".to_owned(), "b".to_owned())]
    );
    let off = blocks(PasteSource::Html(source), Tidy::Off);
    assert_eq!(off[0].text(), "He said \"hi\" -- 'ok'");
    let after = blocks(
        PasteSource::Html("<p>\"x\"</p>"),
        Tidy::On {
            before: Some('a'),
            open: OpenQuotes::default(),
        },
    );
    assert_eq!(after[0].text(), "\u{201D}x\u{201D}");
}

/// The pages that were slow, at the size they were reported at, through
/// `paste::blocks`: `cargo test --release --test sanitize -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn the_slow_pages_timed_at_full_size() {
    for (label, html) in [
        (
            "unclosed bold, a new attribute in every paragraph, 10,000 units",
            (0..10_000)
                .map(|i| format!("<p><b x={i}>t"))
                .collect::<String>(),
        ),
        (
            "10,000 unclosed bold, 100,000 end tags that match nothing",
            format!("{}t{}", "<b>".repeat(10_000), "</i>".repeat(100_000)),
        ),
        (
            "100,000 nested lists",
            format!(
                "{}t{}",
                "<ul><li>".repeat(100_000),
                "</li></ul>".repeat(100_000)
            ),
        ),
        (
            "16 MiB of <b>a</b>",
            "<b>a</b>".repeat(16 * 1024 * 1024 / 8),
        ),
    ] {
        let start = Instant::now();
        let blocks = blocks(PasteSource::Html(&html), Tidy::Off);
        println!(
            "{label}: {} bytes, {} blocks, {:.3}s",
            html.len(),
            blocks.len(),
            start.elapsed().as_secs_f64()
        );
    }
}

/// The tags that carry attributes in the tests below, which the sanitiser
/// must find the end of as the parser does.
#[test]
fn an_attribute_never_swallows_the_words_after_it() {
    let cases: [(&str, &[&str]); 14] = [
        // An apostrophe inside an unquoted value is no quote.
        (
            "<p><a href=it's>x</a> y 'z</p><p title='k'>after</p>",
            &["p:x y 'z", "p:after"],
        ),
        // So is a double quote.
        (
            "<p><a href=a\"b>x</a> y \"z</p><p>after</p>",
            &["p:x y \"z", "p:after"],
        ),
        // A quote opens a value only after `=`, white space allowed.
        ("<p><a href = 'a>b'>x</a> y</p>", &["p:x y"]),
        // A `>` inside a quoted value ends nothing.
        (
            "<p><a title=\"a>b\">x</a></p><p>after</p>",
            &["p:x", "p:after"],
        ),
        (
            "<p><a title='a>b'>x</a></p><p>after</p>",
            &["p:x", "p:after"],
        ),
        // An `=` with no value.
        ("<p><a href=>x</a> y</p><p>after</p>", &["p:x y", "p:after"]),
        (
            "<p><a href= >x</a> y</p><p>after</p>",
            &["p:x y", "p:after"],
        ),
        // A `<` in text that starts no tag.
        (
            "<p>a < b <3 c</p><p>after</p>",
            &["p:a < b <3 c", "p:after"],
        ),
        // A comment opener inside an attribute value, quoted or not.
        (
            "<p><a t=\"<!--\">x</a> y</p><p>after</p>",
            &["p:x y", "p:after"],
        ),
        (
            "<p><a t=<!--c>x</a> y</p><p>after</p>",
            &["p:x y", "p:after"],
        ),
        // An apostrophe in the text between tags.
        (
            "<p>it's</p><p>'q' and \"r\"</p>",
            &["p:it's", "p:'q' and \"r\""],
        ),
        // A comment that ends in `--!>`.
        ("<p>a<!-- c --!>b</p><p>after</p>", &["p:ab", "p:after"]),
        // A doctype.
        ("<!DOCTYPE html><p>a</p>", &["p:a"]),
        // The page ends inside a tag: the tag goes, what came before stays.
        ("<p>a</p><p>b</p><b c='", &["p:a", "p:b"]),
    ];
    for (source, want) in cases {
        assert_eq!(html(source), want, "{source:?}");
    }
    // `plaintext` holds text to the end of the page, tags and all.
    assert_eq!(
        html("<plaintext><b class=c>words</b>"),
        ["p:<b class=c>words</b>"]
    );
    // A text element ends at its own end tag only.
    assert_eq!(
        html("<textarea><b class=c>w</b></textareas>x</textarea><p>y</p>"),
        ["p:<b class=c>w</b></textareas>x", "p:y"]
    );
}

/// The words of a fragment come out whatever attributes the tags around them
/// carry, alone and in a page far past the size the pre-pass works on.
#[test]
fn tags_with_awkward_attributes_around_known_words_lose_none() {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move |n: usize| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((state >> 33) as usize) % n
    };
    // Attributes the parser reads whole, each in its own odd way.
    let attributes = [
        "href=it's",
        "href=a\"b",
        "x=<!--",
        "x=a=b",
        "x=`q`",
        "title='k'",
        "title=\"k\"",
        "title='a>b'",
        "title=\"a>b\"",
        "t=\"<!--\"",
        "t='<!-- <b>'",
        "t = 'q'",
        "t =  \"q\"",
        "t=",
        "t",
        "=x",
        "q=\"x\"y='z'",
        "style=\"color: red\"",
        "style='font-weight: bold'",
        "t=a/b",
        "\"odd",
        "'odd",
        "<odd",
    ];
    let tags = ["a", "span", "b", "i", "font", "div", "p", "em", "s"];
    let words = [
        "alpha", "it's", "'q'", "\"r\"", "a<b", "<3", ">x", "x&amp;y",
    ];
    for case in 0..3000 {
        let mut fragment = String::new();
        let mut plain = String::new();
        for piece in 0..1 + next(4) {
            let tag = tags[next(tags.len())];
            let mut with = String::new();
            for _ in 0..next(4) {
                // A value left empty takes the next attribute for its value
                // when that opens with a quote: it stays the last.
                if with.ends_with('=') {
                    break;
                }
                with.push(' ');
                with.push_str(attributes[next(attributes.len())]);
            }
            let word = words[next(words.len())];
            let end = if next(2) == 0 { " " } else { "" };
            fragment.push_str(&format!("<{tag}{with}{end}>w{piece}{word} </{tag}>"));
            plain.push_str(&format!("<{tag}>w{piece}{word} </{tag}>"));
        }
        // What the same tags give with no attributes at all.
        let want = html(&plain);
        // `style` is read, and moves marks: only compare what has none.
        if fragment.contains("style=") {
            let words: Vec<String> = html(&fragment);
            for piece in 0..8 {
                let w = format!("w{piece}");
                assert_eq!(
                    words.join("\n").contains(&w),
                    plain.contains(&w),
                    "{case}: {fragment:?}"
                );
            }
            continue;
        }
        assert_eq!(html(&fragment), want, "{case}: {fragment:?}");
        // The same, many times over, in a page of some hundred kilobytes.
        if case % 25 != 0 {
            continue;
        }
        let page = fragment.repeat(400);
        let want = html(&plain.repeat(400));
        assert_eq!(html(&page), want, "{case}: {fragment:?} x 400");
    }
}

/// A script ends where the parser ends it: a comment opener inside it, and a
/// script opener after that, change which end tag counts.
#[test]
fn a_script_ends_where_the_parser_ends_it() {
    let cases: [(&str, &[&str]); 15] = [
        // The end tag in the double-escaped part goes back to the escaped
        // part; the next one ends the script, and `<i</script>` is no tag.
        ("<script><!--<script></script><i</script>word", &["p:word"]),
        ("<script><!--<script></script></script>word", &["p:word"]),
        // Outside the double-escaped part the first end tag ends it.
        ("<script><!--</script>word", &["p:word"]),
        ("<script><!--<scriptx></script>word", &["p:word"]),
        ("<script>a<script></script>word", &["p:word"]),
        // A script that never ends hides the rest of the page.
        ("<script><!--<script></script>word", &[]),
        ("<script><!--<script ></script>word", &[]),
        ("<script><!--<script/></script>word", &[]),
        // `-->` leaves the escaped part, in either.
        ("<script><!--<script>--></script>word", &["p:word"]),
        ("<script><!--></script>word", &["p:word"]),
        ("<script><!---></script>word", &["p:word"]),
        // A style has no such parts.
        ("<style><!--<script></style>word", &["p:word"]),
        // A slash in the start tag of a text element does not close it.
        ("<script/><i</script>word", &["p:word"]),
        ("<script x <br/><i</script>word", &["p:word"]),
        ("<style/><b</style>word", &["p:word"]),
    ];
    for (source, want) in cases {
        assert_eq!(plain(source), want, "{source:?}");
    }
}

/// The characters of a page that are not white space and are not in a hidden
/// element, as the parser alone gives them, in order.
fn seen_by_the_parser(source: &str) -> String {
    const HIDDEN: [&str; 9] = [
        "script", "style", "head", "title", "xml", "template", "noscript", "iframe", "object",
    ];
    let dom = parse_fragment(
        RcDom::default(),
        ParseOpts::default(),
        QualName::new(None, ns!(html), local_name!("body")),
        Vec::new(),
    )
    .one(source);
    let mut seen = String::new();
    let mut stack = vec![dom.document.clone()];
    while let Some(node) = stack.pop() {
        match &node.data {
            NodeData::Text { contents } => {
                seen.extend(contents.borrow().chars().filter(|c| !c.is_whitespace()));
            }
            NodeData::Element { name, .. } if HIDDEN.contains(&&*name.local) => {}
            _ => stack.extend(node.children.borrow().iter().rev().cloned()),
        }
    }
    seen
}

/// The same characters of what the sanitiser gives.
fn seen_by_the_sanitiser(source: &str) -> String {
    sanitize_html(source)
        .iter()
        .flat_map(|block| block.text().chars())
        .filter(|c| !c.is_whitespace())
        .collect()
}

/// A page of tags, broken tags and the strings the parser takes in other
/// ways (scripts, comments, quotes), around words nobody can mistake.
fn a_page_of_pieces(next: &mut impl FnMut(usize) -> usize) -> String {
    const PIECES: [&str; 58] = [
        "<script>",
        "</script>",
        "<script",
        "</script",
        "<!--",
        "-->",
        "<style>",
        "</style>",
        "<i",
        "<i>",
        "</i>",
        "<b>",
        "</b>",
        "<p>",
        "</p>",
        "'",
        "\"",
        "=",
        "<",
        ">",
        "/",
        " ",
        "-",
        "!",
        "<title>",
        "</title>",
        "<textarea>",
        "</textarea>",
        "<a href=",
        "<a x='",
        "<!",
        "<?",
        "</",
        "<svg>",
        "</svg>",
        "<noscript>",
        "<xmp>",
        "</xmp>",
        "&amp;",
        "&lt;",
        "<scriptx>",
        "--",
        "<!-->",
        "<br/>",
        "<math>",
        "</math>",
        "<foreignObject>",
        "</foreignObject>",
        "<desc>",
        "<g/>",
        "<path d=1/>",
        "<div>",
        "<script/>",
        "<font>",
        "</font>",
        "<font color=x>",
        "<font size=1>",
        "<font face=a>",
    ];
    let mut page = String::new();
    for piece in 0..2 + next(9) {
        if next(3) == 0 {
            page.push_str(&format!(" w{piece} "));
        } else {
            page.push_str(PIECES[next(PIECES.len())]);
        }
    }
    page.push_str(" word");
    page
}

/// A page of pieces of those pieces, cut anywhere.
fn a_page_of_characters(next: &mut impl FnMut(usize) -> usize) -> String {
    const PIECES: [&str; 30] = [
        "<", ">", "!", "-", "--", "/", "'", "\"", "=", " ", "s", "c", "r", "i", "p", "t", "<s",
        "cri", "pt", "<!-", "</s", "<i", "a", "b", "<script", "</script", "<!--", "-->", "ipt>",
        "w",
    ];
    let mut page = String::new();
    for _ in 0..4 + next(20) {
        page.push_str(PIECES[next(PIECES.len())]);
    }
    page.push_str(" word");
    page
}

/// A page that opens with a script, whose text holds what changes the end
/// tag that ends it, and goes on after it with a half tag in front of the
/// last end tag.
fn a_page_with_a_script(next: &mut impl FnMut(usize) -> usize) -> String {
    const INSIDE: [&str; 9] = [
        "<!--", "<!--", "<script", "<script>", "<script ", "-->", "<i", "x", "--",
    ];
    const AFTER: [&str; 6] = ["<i>", "<p>", "'", "\"", "<!--", "<style>"];
    const HALF: [&str; 5] = ["<i", "<b", "<b x", "<p", "<a href='"];
    // A slash before the `>` changes nothing about what the element holds.
    const ENDINGS: [&str; 4] = [">", ">", "/>", " x <br/>"];
    let (name, close) = if next(5) == 0 {
        ("style", "</style>")
    } else {
        ("script", "</script>")
    };
    let open = format!("<{name}{}", ENDINGS[next(ENDINGS.len())]);
    let mut page = open;
    for _ in 0..1 + next(4) {
        page.push_str(INSIDE[next(INSIDE.len())]);
    }
    page.push_str(close);
    for _ in 0..next(3) {
        page.push_str(AFTER[next(AFTER.len())]);
    }
    if next(4) != 0 {
        page.push_str(HALF[next(HALF.len())]);
        page.push_str(close);
    }
    page.push_str(" word");
    page
}

/// Pages that differ: the visible characters of the sanitiser must be those
/// of the parser alone.
fn pages_that_differ(first: u64, cases: usize) -> Vec<String> {
    let mut state = first.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut next = move |n: usize| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((state >> 33) as usize) % n
    };
    let mut found = Vec::new();
    for case in 0..cases {
        let page = match case % 4 {
            0 => a_page_of_pieces(&mut next),
            1 => a_page_of_characters(&mut next),
            _ => a_page_with_a_script(&mut next),
        };
        let (want, got) = (seen_by_the_parser(&page), seen_by_the_sanitiser(&page));
        if want != got {
            found.push(format!("{page:?}\n  parser {want:?}\n  sanitiser {got:?}"));
        }
    }
    found
}

/// What the sanitiser shows of a page is what the parser alone shows of it,
/// whatever the page does with scripts, comments, quotes and half tags.
#[test]
fn the_sanitiser_shows_what_the_parser_alone_shows() {
    let found = pages_that_differ(1, 20_000);
    assert!(
        found.is_empty(),
        "{} pages:\n{}",
        found.len(),
        found.join("\n")
    );
}

/// The same, over many more pages: `ESTEL_PAGES=2000000 ESTEL_FIRST=7 cargo
/// test --release --test sanitize -- --ignored --nocapture`.
#[test]
#[ignore = "a long run, for looking for new differences"]
fn the_sanitiser_shows_what_the_parser_alone_shows_on_many_pages() {
    let var = |name: &str, default: u64| {
        std::env::var(name)
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(default)
    };
    let found = pages_that_differ(var("ESTEL_FIRST", 7), var("ESTEL_PAGES", 200_000) as usize);
    for page in found.iter().take(30) {
        println!("{page}");
    }
    assert!(found.is_empty(), "{} pages differ", found.len());
}

/// In `svg` and `math` the elements that hold text in a page hold elements
/// like any other, up to a tag that takes the parser out of them: the sanitiser
/// shows the same text as the parser alone.
#[test]
fn text_elements_inside_svg_and_math_are_read_as_the_parser_reads_them() {
    let pages = [
        "<svg> w1 <title></svg></xmp><textarea></title><i</script> word",
        // An end tag of `p` takes the parser out of `math`.
        "<math></p><textarea><path d=1/> word",
        "<math></p><xmp><i</script> word",
        // So does a start tag of `p`.
        "<svg><p><xmp><path d=1/> word",
        "<svg><br/><textarea><a href=x> word",
        // `font` with a colour, a face or a size takes the parser out; with
        // none of them, or with another attribute, it does not.
        "<svg><font color=x><xmp><i</script> word",
        "<math><font size=1><textarea><path d=1/> word",
        "<svg><font face=a><xmp><b x=1>w1</b> word",
        "<svg><font COLOR=x><xmp><b x=1>w1</b> word",
        "<svg><font><xmp><b x=1>w1</b></xmp> word",
        "<svg><font class=x><xmp><b x=1>w1</b></xmp> word",
        // Still inside, where `xmp` and `textarea` are elements.
        "<svg><xmp><b x=1>w1</b><textarea><i x=2>w2</i> word",
        // `foreignObject`, `desc` and `title` hold HTML.
        "<svg><foreignObject><textarea><b x=1>w1</b></textarea>w2</foreignObject>w3",
        "<svg><desc><xmp><i x=1>w1</xmp>w2</desc>w3",
        // A slash closes an element in `svg`, and none in the page.
        "<svg><g/><g/><path d=1/></svg><div/>w1<div/>w2",
    ];
    for page in pages {
        assert_eq!(
            seen_by_the_sanitiser(page),
            seen_by_the_parser(page),
            "{page:?}"
        );
    }
    // Two of them, said out: the text of an element of `svg` is shown, and
    // the text of an `xmp` after a tag that takes the parser out is shown as
    // it was written, tags and all.
    assert_eq!(plain("<svg><xmp><b x=1>w1</b></xmp> word"), ["p:w1 word"]);
    assert_eq!(
        plain("<math></p><xmp><i x=1>w1</i> word"),
        ["p:<i x=1>w1</i> word"]
    );
}
