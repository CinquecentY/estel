//! Copying: what Ctrl+C puts on the clipboard, and what it leaves alone.

use std::rc::Rc;

use estel_io::clipboard::MemoryClipboard;
use estel_ui::ClipboardGlobal;

use super::caret::{key, open, scenes};
use super::page::Page;

fn with_clipboard(page: &mut Page) -> Rc<MemoryClipboard> {
    let clipboard = Rc::new(MemoryClipboard::new());
    let shared = clipboard.clone();
    page.cx.update(|cx| cx.set_global(ClipboardGlobal(shared)));
    clipboard
}

fn copied(clipboard: &MemoryClipboard) -> Option<String> {
    clipboard.last().map(|content| content.text)
}

#[test]
fn ctrl_c_puts_the_selected_text_on_the_clipboard() {
    let mut page = open(&scenes());
    let clipboard = with_clipboard(&mut page);
    key(
        &mut page,
        "shift-right shift-right shift-right shift-right shift-right ctrl-c",
    );
    assert_eq!(copied(&clipboard).as_deref(), Some("Title"));
}

#[test]
fn ctrl_a_twice_selects_the_scene_and_then_the_page_and_ctrl_c_copies_each() {
    let mut page = open(&scenes());
    let clipboard = with_clipboard(&mut page);
    key(&mut page, "ctrl-a ctrl-c");
    let scene = copied(&clipboard).expect("a copy");
    assert!(scene.starts_with("Title"));
    assert!(scene.ends_with("Second one."));
    assert!(!scene.contains("Scene two"));
    key(&mut page, "ctrl-a ctrl-c");
    let all = copied(&clipboard).expect("a copy");
    assert!(all.starts_with("Title"));
    assert!(all.contains("Scene two opens."));
    assert!(all.contains("After the break."));
    assert!(all.ends_with("Last scene."));
    // A third Ctrl+A changes nothing.
    key(&mut page, "ctrl-a ctrl-c");
    assert_eq!(copied(&clipboard), Some(all));
}

#[test]
fn a_selection_across_two_scenes_copies_its_text_with_a_blank_line_between_blocks() {
    let mut page = open(&scenes());
    let clipboard = with_clipboard(&mut page);
    key(
        &mut page,
        "ctrl-down ctrl-down shift-ctrl-down shift-down ctrl-c",
    );
    let text = copied(&clipboard).expect("a copy");
    assert!(text.starts_with("Second one."), "{text:?}");
    assert!(text.contains("\n\n"), "{text:?}");
}

#[test]
fn an_empty_selection_leaves_the_clipboard_as_it_was() {
    let mut page = open(&scenes());
    let clipboard = with_clipboard(&mut page);
    key(&mut page, "shift-right shift-right ctrl-c");
    let first = copied(&clipboard);
    assert!(first.is_some());
    key(&mut page, "left ctrl-c");
    assert_eq!(copied(&clipboard), first);
}

#[test]
fn without_a_clipboard_ctrl_c_does_nothing_and_the_selection_stays() {
    let mut page = open(&scenes());
    key(&mut page, "shift-right shift-right");
    let before = super::caret::ends(&page);
    key(&mut page, "ctrl-c");
    assert_eq!(super::caret::ends(&page), before);
}

#[test]
fn preparing_the_app_sets_no_clipboard_of_its_own() {
    let page = open(&scenes());
    page.cx
        .update(|cx| assert!(cx.try_global::<ClipboardGlobal>().is_none()));
}

#[test]
fn copying_changes_no_text_in_the_scenes() {
    let mut page = open(&scenes());
    let clipboard = with_clipboard(&mut page);
    let files = |page: &Page| -> Vec<String> {
        std::fs::read_dir(page.folder.path())
            .expect("a folder")
            .map(|entry| std::fs::read_to_string(entry.expect("an entry").path()).expect("a file"))
            .collect()
    };
    let before = files(&page);
    key(&mut page, "ctrl-a ctrl-a ctrl-c");
    assert!(copied(&clipboard).is_some());
    assert_eq!(files(&page), before);
}
