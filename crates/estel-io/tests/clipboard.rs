//! The clipboard seam. Nothing here writes to the clipboard of the machine.

use estel_io::clipboard::{Clipboard, ClipboardContent, MemoryClipboard, SystemClipboard};

#[test]
fn the_stand_in_starts_empty_and_keeps_the_last_content() {
    let clipboard = MemoryClipboard::new();
    assert_eq!(clipboard.last(), None);
    clipboard
        .write(&ClipboardContent::plain("first"))
        .expect("a write");
    clipboard
        .write(&ClipboardContent::plain("second\n\nblock"))
        .expect("a write");
    assert_eq!(
        clipboard.last(),
        Some(ClipboardContent::plain("second\n\nblock"))
    );
}

#[test]
fn content_is_plain_text_and_keeps_every_character() {
    let text = "caf\u{e9} \u{1F468}\u{200D}\u{1F469}\n\n* * *";
    assert_eq!(ClipboardContent::plain(text).text, text);
}

#[test]
fn both_clipboards_are_used_through_the_same_trait() {
    // Only built as a type, never connected or written to: a test must not
    // reach the clipboard of the machine it runs on.
    fn takes(_: &dyn Clipboard) {}
    let memory = MemoryClipboard::new();
    takes(&memory);
    let _connect: fn() -> Result<SystemClipboard, _> = SystemClipboard::new;
}
