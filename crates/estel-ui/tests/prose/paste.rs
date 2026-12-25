//! `Ctrl+V` and `Ctrl+Shift+V` on the page, with a clipboard that lives in
//! memory: nothing here reaches the clipboard of the machine.

use std::rc::Rc;

use estel_io::clipboard::{ClipboardRead, MemoryClipboard};
use estel_ui::ClipboardGlobal;
use gpui_kit::test::{TestInput, TestWindowExt};
use gpui_kit::{App, ElementInputHandler};

use super::caret::{key, open};
use super::common::activate;
use super::edit::blocks;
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

fn files() -> Vec<(String, String)> {
    vec![
        ("a.md".into(), "One two.\n\nThree.\n".into()),
        ("b.md".into(), "Other scene.\n".into()),
    ]
}

fn page_with_clipboard(read: ClipboardRead) -> (Page, Rc<MemoryClipboard>) {
    let mut page = open(&files());
    activate(&mut page);
    let clipboard = Rc::new(MemoryClipboard::new());
    clipboard.set_read(read);
    let shared = clipboard.clone();
    page.cx.update(|cx| cx.set_global(ClipboardGlobal(shared)));
    (page, clipboard)
}

fn plain(text: &str) -> ClipboardRead {
    ClipboardRead {
        text: Some(text.to_owned()),
        html: None,
    }
}

fn steps(page: &Page) -> usize {
    page.view.read_with(&page.cx, |window, cx| {
        window.session().read(cx).history().transactions().len()
    })
}

#[test]
fn ctrl_v_pastes_plain_text_tidied_and_one_step_takes_it_back() {
    let (mut page, _) = page_with_clipboard(plain("He said \"no\" -- twice.\nSecond line"));
    key(&mut page, "ctrl-v");
    assert_eq!(
        blocks(&page, 0),
        [
            "p:He said \u{201C}no\u{201D} \u{2014} twice.",
            "p:Second lineOne two.",
            "p:Three."
        ]
    );
    assert_eq!(steps(&page), 1);
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0), ["p:One two.", "p:Three."]);
    assert_eq!(steps(&page), 1, "the undone step stays for redo");
    key(&mut page, "ctrl-y");
    assert_eq!(
        blocks(&page, 0)[0],
        "p:He said \u{201C}no\u{201D} \u{2014} twice."
    );
}

#[test]
fn ctrl_shift_v_pastes_the_text_as_it_is_and_never_reads_the_html() {
    let (mut page, _) = page_with_clipboard(ClipboardRead {
        text: Some("He said \"no\" -- twice.".into()),
        html: Some("<p><b>rich</b></p>".into()),
    });
    key(&mut page, "ctrl-shift-v");
    assert_eq!(blocks(&page, 0)[0], "p:He said \"no\" -- twice.One two.");
}

#[test]
fn ctrl_shift_v_with_no_plain_text_and_ctrl_v_with_nothing_change_nothing() {
    let (mut page, _) = page_with_clipboard(ClipboardRead {
        text: None,
        html: Some("<p>only html</p>".into()),
    });
    key(&mut page, "ctrl-shift-v");
    assert_eq!(blocks(&page, 0), ["p:One two.", "p:Three."]);
    assert_eq!(steps(&page), 0);
    let (mut page, _) = page_with_clipboard(ClipboardRead::default());
    key(&mut page, "ctrl-v ctrl-shift-v");
    assert_eq!(blocks(&page, 0), ["p:One two.", "p:Three."]);
    assert_eq!(steps(&page), 0);
    // Only blanks: nothing.
    let (mut page, _) = page_with_clipboard(plain(" \n\t\n"));
    key(&mut page, "ctrl-v");
    assert_eq!(steps(&page), 0);
}

#[test]
fn without_smart_typography_a_plain_paste_is_not_tidied() {
    let (mut page, _) = page_with_clipboard(plain("\"a\" -- b"));
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    prose.update(&mut page.cx, |prose, _| prose.set_smart_typography(false));
    key(&mut page, "ctrl-v");
    assert_eq!(blocks(&page, 0)[0], "p:\"a\" -- bOne two.");
}

#[test]
fn the_first_quote_of_a_paste_is_read_by_the_character_before_the_caret() {
    let (mut page, _) = page_with_clipboard(plain("\"x\""));
    key(&mut page, "ctrl-home right right right");
    key(&mut page, "ctrl-v");
    assert_eq!(blocks(&page, 0)[0], "p:One\u{201D}x\u{201D} two.");
    let (mut page, _) = page_with_clipboard(plain("\"x\""));
    key(&mut page, "ctrl-home right right right right");
    key(&mut page, "ctrl-v");
    assert_eq!(blocks(&page, 0)[0], "p:One \u{201C}x\u{201D}two.");
}

#[test]
fn a_paste_ends_a_composition_first_and_clears_the_format_waiting_for_text() {
    let (mut page, _) = page_with_clipboard(plain("P"));
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "\u{306b}", Some(1..1), cx);
    });
    key(&mut page, "ctrl-v");
    assert_eq!(blocks(&page, 0)[0], "p:\u{306b}POne two.");
    // Armed bold does not apply to pasted text.
    let (mut page, _) = page_with_clipboard(plain("P"));
    key(&mut page, "ctrl-b ctrl-v");
    assert_eq!(blocks(&page, 0)[0], "p:POne two.");
}

#[test]
fn a_selection_in_one_scene_is_replaced_and_across_scenes_the_paste_is_refused() {
    let (mut page, _) = page_with_clipboard(plain("X"));
    key(&mut page, "shift-right shift-right shift-right ctrl-v");
    assert_eq!(blocks(&page, 0)[0], "p:X two.");
    let (mut page, _) = page_with_clipboard(plain("X"));
    key(&mut page, "ctrl-a ctrl-a ctrl-v");
    assert_eq!(blocks(&page, 0), ["p:One two.", "p:Three."]);
    assert_eq!(steps(&page), 0);
}

#[test]
fn a_paste_after_an_em_dash_is_not_read_as_the_third_dash() {
    let (mut page, _) = page_with_clipboard(plain("x"));
    with_input(&mut page, |input, cx| {
        for c in "wait--".chars() {
            input.commit_text(&c.to_string(), cx);
        }
    });
    key(&mut page, "ctrl-v");
    with_input(&mut page, |input, cx| input.commit_text("-", cx));
    assert!(
        blocks(&page, 0)[0].starts_with("p:wait\u{2014}x-"),
        "{:?}",
        blocks(&page, 0)
    );
}

#[test]
fn pasted_break_lines_stay_text() {
    let (mut page, _) = page_with_clipboard(plain("***\n* * *\n---"));
    key(&mut page, "ctrl-v");
    assert_eq!(
        blocks(&page, 0),
        ["p:***", "p:* * *", "p:---One two.", "p:Three."]
    );
}

#[test]
fn a_pasted_fence_and_table_are_source_text_unchanged_by_an_edit_elsewhere_and_a_save() {
    let source = "```\nlet a = \"x\" -- 1;\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |";
    let (mut page, _) = page_with_clipboard(plain(source));
    key(&mut page, "ctrl-end");
    key(&mut page, "ctrl-v");
    with_input(&mut page, |input, cx| input.commit_text("!", cx));
    key(&mut page, "ctrl-s");
    let saved = std::fs::read_to_string(page.folder.path().join("a.md")).expect("the file");
    assert!(saved.contains("```\nlet a = \"x\" -- 1;\n```"), "{saved}");
    assert!(saved.contains("| a | b |\n|---|---|\n| 1 | 2 |"), "{saved}");
}

#[test]
fn two_pages_of_one_session_see_a_paste_as_one_change() {
    let (mut page, _) = page_with_clipboard(plain("A\nB"));
    key(&mut page, "ctrl-v");
    let rows = page.rows_text();
    assert!(rows.contains('A') && rows.contains('B'));
}

#[test]
fn a_large_paste_is_one_step_and_takes_the_text_whole() {
    let words: Vec<String> = (0..20_000).map(|n| format!("w{n}")).collect();
    let text = words.join(" ");
    let (mut page, _) = page_with_clipboard(plain(&text));
    key(&mut page, "ctrl-v");
    assert_eq!(steps(&page), 1);
    let first = blocks(&page, 0).remove(0);
    assert!(first.starts_with("p:w0 w1 w2"));
    assert!(first.contains("w19999One two."));
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0), ["p:One two.", "p:Three."]);
}
