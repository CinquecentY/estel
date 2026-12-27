//! Smart Typography and the live Markdown triggers as the window sees them:
//! characters arrive one at a time through the input handler.

use gpui_kit::test::{TestInput, TestWindowExt};
use gpui_kit::{App, ElementInputHandler, EntityInputHandler};

use super::caret::{key, open};
use super::common::activate;
use super::edit::{blocks, type_text};
use super::page::Page;

fn with_input<R>(page: &mut Page, body: impl FnOnce(&mut TestInput, &mut App) -> R) -> R {
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    page.with_window(|window, cx| {
        let bounds = window.find("prose-editor").bounds();
        let mut input = TestInput::new(ElementInputHandler::new(bounds, prose), window);
        body(&mut input, cx)
    })
}

/// A page with one scene that has no text yet and the caret in it.
fn blank() -> Page {
    let mut page = open(&[("a.md".into(), String::new())]);
    activate(&mut page);
    page
}

fn with_text(text: &str) -> Page {
    let mut page = open(&[("a.md".into(), text.to_owned())]);
    activate(&mut page);
    page
}

/// Types each character as one ordinary typed key.
fn typed(page: &mut Page, text: &str) {
    with_input(page, |input, cx| {
        for c in text.chars() {
            input.commit_text(&c.to_string(), cx);
        }
    });
    page.cx.run_until_parked();
    page.frame();
}

fn steps(page: &Page) -> usize {
    page.view.read_with(&page.cx, |window, cx| {
        window.session().read(cx).history().transactions().len()
    })
}

fn made(page: &Page) -> usize {
    page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).layouts_made()
    })
}

fn smart(page: &mut Page, on: bool) {
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    prose.update(&mut page.cx, |prose, _| prose.set_smart_typography(on));
}

fn saved(page: &mut Page) -> String {
    key(page, "ctrl-s");
    std::fs::read_to_string(page.folder.path().join("a.md")).expect("the file")
}

#[test]
fn typed_quotes_dashes_and_dots_become_typography() {
    let mut page = blank();
    typed(&mut page, "\"Go,\" she said. 'It's late.' Wait -- and...");
    assert_eq!(
        blocks(&page, 0),
        [
            "p:\u{201C}Go,\u{201D} she said. \u{2018}It\u{2019}s late.\u{2019} Wait \u{2014} and\u{2026}"
        ]
    );
}

#[test]
fn ctrl_z_right_after_a_conversion_gives_back_the_typed_characters() {
    let mut page = blank();
    typed(&mut page, "a\"");
    assert_eq!(blocks(&page, 0), ["p:a\u{201D}"]);
    assert_eq!(steps(&page), 2, "the typing, and the conversion on its own");
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0), ["p:a\""]);
    // Redo does the step again; nothing converts a second time.
    key(&mut page, "ctrl-y");
    assert_eq!(blocks(&page, 0), ["p:a\u{201D}"]);
    key(&mut page, "ctrl-z");
    // A typed character right after the undo is plain, then the next converts.
    typed(&mut page, "b");
    assert_eq!(blocks(&page, 0), ["p:a\"b"]);
    key(&mut page, "ctrl-z ctrl-z");
    assert_eq!(blocks(&page, 0).len(), 0);
}

#[test]
fn an_undo_after_the_dash_and_the_dots_gives_the_literal_characters() {
    let mut page = blank();
    typed(&mut page, "wait--");
    assert_eq!(blocks(&page, 0), ["p:wait\u{2014}"]);
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0), ["p:wait--"]);
    let mut page = blank();
    typed(&mut page, "wait...");
    assert_eq!(blocks(&page, 0), ["p:wait\u{2026}"]);
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0), ["p:wait..."]);
}

#[test]
fn the_third_dash_reverts_and_on_an_empty_paragraph_makes_a_scene_break() {
    let mut page = with_text("above\n");
    key(&mut page, "ctrl-end enter");
    typed(&mut page, "---");
    assert_eq!(blocks(&page, 0), ["p:above", "hr:", "p:"]);
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0), ["p:above", "p:---"]);
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0), ["p:above", "p:\u{2014}"]);
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0), ["p:above", "p:--"]);
    // Inline, the third dash gives three hyphens and one undo gives the dash.
    let mut page = blank();
    typed(&mut page, "Then ---");
    assert_eq!(blocks(&page, 0), ["p:Then ---"]);
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0), ["p:Then \u{2014}"]);
}

#[test]
fn a_scene_break_typed_by_hand_is_saved_with_a_blank_line_each_side() {
    let mut page = with_text("above\n\nbelow\n");
    key(&mut page, "ctrl-home end enter");
    typed(&mut page, "---");
    // The caret goes to the text block after the break; no paragraph is added.
    assert_eq!(blocks(&page, 0), ["p:above", "hr:", "p:below"]);
    let file = saved(&mut page);
    assert!(file.contains("above\n\n---\n\n"), "{file:?}");
    assert!(file.contains("below"));
}

#[test]
fn an_em_dash_the_caret_left_is_not_reverted() {
    let mut page = blank();
    typed(&mut page, "wait--");
    key(&mut page, "left right");
    typed(&mut page, "-");
    assert_eq!(blocks(&page, 0), ["p:wait\u{2014}-"]);
}

#[test]
fn text_that_is_not_one_ordinary_typed_character_never_converts() {
    let mut page = blank();
    // More than one character at once, and the public typing call.
    with_input(&mut page, |input, cx| {
        input.commit_text("\"a\" -- b...", cx)
    });
    type_text(&mut page, "\"");
    assert_eq!(blocks(&page, 0), ["p:\"a\" -- b...\""]);
    // A composition and what it commits.
    let mut page = blank();
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "\"", Some(1..1), cx);
        input.commit_text("\"", cx);
    });
    assert_eq!(blocks(&page, 0), ["p:\""]);
    // A replacement with a range.
    let mut page = with_text("abc\n");
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    page.with_window(|window, cx| {
        prose.update(cx, |prose, cx| {
            prose.replace_text_in_range(Some(0..1), "\"", window, cx);
        });
    });
    assert_eq!(blocks(&page, 0), ["p:\"bc"]);
}

#[test]
fn a_late_result_after_a_finished_composition_is_not_converted() {
    let mut page = blank();
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "\"", Some(1..1), cx);
    });
    key(&mut page, "ctrl-s");
    with_input(&mut page, |input, cx| input.commit_text("\"", cx));
    assert_eq!(blocks(&page, 0), ["p:\""]);
    // The first character after that is ordinary again.
    typed(&mut page, "\"");
    assert_eq!(blocks(&page, 0), ["p:\"\u{201D}"]);
}

#[test]
fn smart_typography_off_leaves_quotes_dashes_and_dots_alone_but_triggers_fire() {
    let mut page = blank();
    smart(&mut page, false);
    typed(&mut page, "\"a\" -- b...");
    assert_eq!(blocks(&page, 0), ["p:\"a\" -- b..."]);
    let mut page = blank();
    smart(&mut page, false);
    typed(&mut page, "# T");
    assert_eq!(blocks(&page, 0), ["h1:T"]);
}

#[test]
fn a_converting_keystroke_lays_out_one_block_once() {
    let mut page = with_text("one\n\ntwo\n");
    typed(&mut page, "x");
    let before = made(&page);
    typed(&mut page, "\"");
    assert_eq!(made(&page) - before, 1);
    let before = made(&page);
    typed(&mut page, "-");
    typed(&mut page, "-");
    assert_eq!(made(&page) - before, 2, "one layout for each key");
}

#[test]
fn block_forms_and_inline_forms_fire_and_undo_to_the_typed_characters() {
    let mut page = blank();
    typed(&mut page, "# ");
    assert_eq!(blocks(&page, 0), ["h1:"]);
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0), ["p:# "]);
    let mut page = blank();
    typed(&mut page, "a **b** c");
    assert_eq!(blocks(&page, 0), ["p:a b c"]);
    key(&mut page, "ctrl-z");
    // The typing that follows the conversion is undone first (the letter; the
    // space before it closed its own step).
    assert_eq!(blocks(&page, 0), ["p:a b "]);
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0), ["p:a b"]);
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0), ["p:a **b**"]);
}

#[test]
fn every_format_typed_by_hand_is_still_there_after_a_save_and_a_reload() {
    let mut page = blank();
    typed(&mut page, "# T");
    key(&mut page, "enter");
    typed(&mut page, "> q");
    key(&mut page, "enter");
    typed(&mut page, "- b");
    key(&mut page, "enter enter");
    typed(&mut page, "1. n");
    key(&mut page, "enter enter");
    typed(&mut page, "a **b** *c* ~~d~~ ***e***");
    let first = saved(&mut page);
    let second = saved(&mut page);
    assert_eq!(first, second);
    assert!(first.contains("# T"), "{first}");
    assert!(first.contains("> q"), "{first}");
    assert!(
        first.contains("**b**") && first.contains("*c*") && first.contains("~~d~~"),
        "{first}"
    );
    let reread = estel_core::SceneDoc::parse(&first).expect("read");
    let shown: Vec<_> = reread.blocks.iter().map(|b| b.kind()).collect();
    assert!(shown.len() >= 5, "{shown:?}");
}

#[test]
fn a_second_view_of_the_same_scene_sees_one_conversion_as_it_happens() {
    // The conversion is made in the session, so any page reads it from there.
    let mut page = blank();
    typed(&mut page, "a\"");
    let value = page.rows_text();
    assert!(value.contains('\u{201D}'), "{value:?}");
    assert!(!value.contains('"'));
}

fn second_view(page: &mut Page) -> gpui_kit::Entity<estel_ui::prose::view::ProseView> {
    use gpui_kit::AppContext;
    let session = page
        .view
        .read_with(&page.cx, |window, _| window.session().clone());
    let style = page
        .view
        .read_with(&page.cx, |window, cx| window.prose().read(cx).style());
    page.cx
        .new(|cx| estel_ui::prose::view::ProseView::new(cx, session, style))
}

#[test]
fn the_dash_fact_ends_with_a_change_of_its_block_from_another_page_not_with_a_save() {
    // A save does not end it.
    let mut page = blank();
    typed(&mut page, "wait--");
    key(&mut page, "ctrl-s");
    typed(&mut page, "-");
    assert_eq!(blocks(&page, 0), ["p:wait---"]);
    // Another page of the session edits the same block.
    let mut page = with_text("wait\n");
    key(&mut page, "ctrl-end");
    typed(&mut page, "--");
    let other = second_view(&mut page);
    let place = page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).selection().expect("a caret").head
    });
    other.update(&mut page.cx, |view, cx| {
        view.set_selection(Some(estel_ui::prose::place::Selection::caret(
            estel_ui::prose::place::Place { byte: 0, ..place },
        )));
        view.type_text("Q", cx);
    });
    page.cx.run_until_parked();
    typed(&mut page, "-");
    assert_eq!(blocks(&page, 0), ["p:Qwait\u{2014}-"]);
}

#[test]
fn a_focus_loss_ends_the_dash_fact_and_so_does_a_composition() {
    let mut page = blank();
    typed(&mut page, "wait--");
    page.with_window(|window, cx| window.blur(cx));
    page.frame();
    page.with_window(|window, cx| window.focus_next(cx));
    page.frame();
    typed(&mut page, "-");
    assert_eq!(blocks(&page, 0), ["p:wait\u{2014}-"]);
    let mut page = blank();
    typed(&mut page, "wait--");
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "x", Some(1..1), cx);
        input.unmark_text(cx);
    });
    typed(&mut page, "-");
    assert_eq!(blocks(&page, 0), ["p:wait\u{2014}x-"]);
}

/// A format key pressed with no selection applies to what is typed next; a
/// block form typed after it leaves that as it was, and the marker characters
/// carry no mark.
#[test]
fn an_armed_mark_survives_a_block_form_typed_after_it() {
    for form in ["# ", "## ", "### ", "> ", "- ", "1. "] {
        for (shortcut, delimiter) in [("ctrl-b", "**"), ("ctrl-i", "*"), ("ctrl-shift-x", "~~")] {
            let mut page = blank();
            key(&mut page, shortcut);
            typed(&mut page, form);
            typed(&mut page, "AA");
            let file = saved(&mut page);
            let wanted = format!("{form}{delimiter}AA{delimiter}");
            assert!(
                file.contains(&wanted),
                "{shortcut} then {form:?}: {file:?} has no {wanted:?}"
            );
            // Nothing of the marker is marked.
            assert!(
                !file.contains(&format!("{delimiter}{}", form.trim_end())),
                "{shortcut} then {form:?}: {file:?}"
            );
        }
    }
}

#[test]
fn quotes_after_a_dash_close_when_one_is_open_and_undo_gives_the_straight_quote_back() {
    let mut page = blank();
    typed(&mut page, "\"Wait--\" Mara caught his sleeve.");
    key(&mut page, "enter");
    typed(&mut page, "She said--\"never\"--and meant it.");
    key(&mut page, "enter");
    typed(&mut page, "'I don't--' He stopped. 'I can't--'");
    assert_eq!(
        blocks(&page, 0),
        [
            "p:\u{201C}Wait\u{2014}\u{201D} Mara caught his sleeve.",
            "p:She said\u{2014}\u{201C}never\u{201D}\u{2014}and meant it.",
            "p:\u{2018}I don\u{2019}t\u{2014}\u{2019} He stopped. \u{2018}I can\u{2019}t\u{2014}\u{2019}",
        ]
    );
    let file = saved(&mut page);
    assert!(
        file.contains("\u{2018}I don\u{2019}t\u{2014}\u{2019} He stopped."),
        "{file}"
    );
    // Undo right after the closing quote gives the straight one back.
    key(&mut page, "ctrl-z");
    assert_eq!(
        blocks(&page, 0)[2],
        "p:\u{2018}I don\u{2019}t\u{2014}\u{2019} He stopped. \u{2018}I can\u{2019}t\u{2014}'"
    );
}

#[test]
fn a_list_written_with_stars_or_parentheses_is_a_list_and_keeps_its_sign_when_edited() {
    for (file, written) in [
        ("* one\n* two\n", "* one\n* two!\n* three\n"),
        ("1) one\n2) two\n", "1) one\n2) two!\n3) three\n"),
    ] {
        let mut page = with_text(file);
        let read = blocks(&page, 0);
        assert!(
            read.iter().all(|block| block.starts_with("li0:")),
            "{read:?}"
        );
        key(&mut page, "ctrl-end");
        typed(&mut page, "!");
        key(&mut page, "enter");
        typed(&mut page, "three");
        assert_eq!(saved(&mut page), written);
    }
}
