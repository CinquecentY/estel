//! The clipboard seam. Nothing here writes to the clipboard of the machine.

use estel_io::clipboard::cf_html::{self, fragment};
use estel_io::clipboard::{
    Clipboard, ClipboardContent, ClipboardRead, MemoryClipboard, SystemClipboard,
};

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

#[test]
fn the_stand_in_reads_back_what_was_written_or_what_was_set() {
    let clipboard = MemoryClipboard::new();
    assert_eq!(clipboard.read().expect("a read"), ClipboardRead::default());
    clipboard
        .write(&ClipboardContent::plain("written"))
        .expect("a write");
    let read = clipboard.read().expect("a read");
    assert_eq!(read.text.as_deref(), Some("written"));
    assert_eq!(read.html, None);

    clipboard.set_read(ClipboardRead {
        text: Some("plain".into()),
        html: Some("<b>rich</b>".into()),
    });
    let read = clipboard.read().expect("a read");
    assert_eq!(read.text.as_deref(), Some("plain"));
    assert_eq!(read.html.as_deref(), Some("<b>rich</b>"));

    clipboard.set_read(ClipboardRead {
        text: None,
        html: Some("<i>only</i>".into()),
    });
    assert_eq!(clipboard.read().expect("a read").text, None);
}

/// A Windows buffer with the header offsets computed for `html`, whose copied
/// part is between the two comments.
fn windows_buffer(html: &str) -> String {
    let template = |start_html: usize, end_html: usize, start: usize, end: usize| {
        format!(
            "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start:010}\r\nEndFragment:{end:010}\r\n"
        )
    };
    let header_len = template(0, 0, 0, 0).len();
    let start_html = header_len;
    let end_html = header_len + html.len();
    let start = header_len + html.find("<!--StartFragment-->").expect("start") + 20;
    let end = header_len + html.find("<!--EndFragment-->").expect("end");
    format!("{}{html}", template(start_html, end_html, start, end))
}

const PAGE: &str =
    "<html><body><!--StartFragment--><b>caf\u{e9}</b> text<!--EndFragment--></body></html>";

#[test]
fn a_windows_buffer_gives_the_copied_part() {
    let buffer = windows_buffer(PAGE);
    assert_eq!(
        fragment(buffer.as_bytes()).as_deref(),
        Some("<b>caf\u{e9}</b> text")
    );
}

#[test]
fn a_header_with_unix_line_ends_and_a_trailing_nul_is_read() {
    let buffer = windows_buffer(PAGE).replace("\r\n", "\n");
    // The offsets moved by one byte per header line; markers decide instead.
    let mut bytes = buffer.into_bytes();
    bytes.push(0);
    bytes.push(0);
    assert_eq!(fragment(&bytes).as_deref(), Some("<b>caf\u{e9}</b> text"));
}

#[test]
fn markers_win_over_offsets_that_do_not_agree_with_them() {
    let buffer = windows_buffer(PAGE);
    let wrong = buffer
        .replace("StartFragment:", "StartFragment:9")
        .replace("EndFragment:", "EndFragment:9");
    assert_eq!(
        fragment(wrong.as_bytes()).as_deref(),
        Some("<b>caf\u{e9}</b> text")
    );
}

#[test]
fn offsets_that_do_not_fit_never_panic_and_fall_back() {
    let html = "<p>whole</p>";
    let header = |a: &str, b: &str, c: &str, d: &str| {
        format!(
            "Version:0.9\r\nStartHTML:{a}\r\nEndHTML:{b}\r\nStartFragment:{c}\r\nEndFragment:{d}\r\n{html}"
        )
    };
    // Starts inside the header, or the end before the start: not a range.
    assert_eq!(fragment(header("0", "5", "20", "10").as_bytes()), None);
    // Past the end of the buffer.
    assert_eq!(
        fragment(header("0", "9999", "9990", "9999").as_bytes()),
        None
    );
    // Missing lines.
    assert_eq!(
        fragment(format!("Version:0.9\r\nStartHTML:0000000010\r\n{html}").as_bytes()),
        None
    );
    // Not digits, empty values, huge numbers.
    assert_eq!(fragment(header("x", "y", "z", "w").as_bytes()), None);
    assert_eq!(fragment(header("", "", "", "").as_bytes()), None);
    assert_eq!(
        fragment(header("99999999999999999999999", "1", "2", "3").as_bytes()),
        None
    );
}

#[test]
fn the_html_range_is_used_when_there_is_no_fragment() {
    let html = "<p>whole</p>";
    let header = |start: usize, end: usize| {
        format!("Version:0.9\r\nStartHTML:{start:010}\r\nEndHTML:{end:010}\r\n")
    };
    let length = header(0, 0).len();
    let buffer = format!("{}{html}", header(length, length + html.len()));
    assert_eq!(fragment(buffer.as_bytes()).as_deref(), Some("<p>whole</p>"));
}

#[test]
fn an_offset_inside_a_multi_byte_character_never_panics() {
    // The two bytes of the e with an acute accent start at 56 + 7 = 63.
    let html = "<p>caf\u{e9}</p>";
    let header = "Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n";
    let start = header.len() + 3;
    let inside = start + 4;
    let buffer = format!(
        "Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:{start:010}\r\nEndFragment:{inside:010}\r\n{html}"
    );
    assert_eq!(fragment(buffer.as_bytes()), None);
}

#[test]
fn bytes_that_are_not_text_are_not_read() {
    assert_eq!(fragment(&[0xFF, 0xFD, 0x80, 0x00]), None);
    assert_eq!(fragment(b"<p>bad \xC3(</p>"), None);
    assert_eq!(fragment(b""), None);
    assert_eq!(fragment(b"\0\0\0"), None);
    assert_eq!(fragment(b"   \r\n "), None);
    assert_eq!(fragment(b"Version:0.9\r\n"), None);
}

#[test]
fn bare_html_with_or_without_markers_is_read_whole() {
    assert_eq!(fragment(b"<p>bare</p>").as_deref(), Some("<p>bare</p>"));
    assert_eq!(
        fragment(b"<meta charset='utf-8'><!--StartFragment--><i>x</i><!--EndFragment-->")
            .as_deref(),
        Some("<i>x</i>")
    );
    // Markers in the wrong order are not markers.
    assert_eq!(
        fragment(b"<!--EndFragment-->a<!--StartFragment-->").as_deref(),
        Some("<!--EndFragment-->a<!--StartFragment-->")
    );
    // A first line that holds a colon is still HTML.
    assert_eq!(
        fragment(b"<p>note: 5</p>").as_deref(),
        Some("<p>note: 5</p>")
    );
}

fn utf16_le(text: &str, mark: bool) -> Vec<u8> {
    let mut bytes = if mark { vec![0xFF, 0xFE] } else { Vec::new() };
    bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    bytes
}

fn utf16_be(text: &str, mark: bool) -> Vec<u8> {
    let mut bytes = if mark { vec![0xFE, 0xFF] } else { Vec::new() };
    bytes.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
    bytes
}

#[test]
fn utf16_with_a_byte_order_mark_is_decoded_in_both_orders() {
    let html = "<p>caf\u{e9} \u{1F600}</p>";
    assert_eq!(fragment(&utf16_le(html, true)).as_deref(), Some(html));
    assert_eq!(fragment(&utf16_be(html, true)).as_deref(), Some(html));
    // A terminating NUL character does not matter.
    let mut with_nul = utf16_le(html, true);
    with_nul.extend([0, 0]);
    assert_eq!(fragment(&with_nul).as_deref(), Some(html));
    // Markers inside the UTF-16 text are found.
    let marked = "<!--StartFragment--><i>x</i><!--EndFragment-->";
    assert_eq!(
        fragment(&utf16_le(marked, true)).as_deref(),
        Some("<i>x</i>")
    );
}

#[test]
fn utf16_that_is_broken_is_not_read_and_without_a_mark_the_rules_stand() {
    // An odd number of bytes after the mark, and a lone surrogate.
    assert_eq!(fragment(&[0xFF, 0xFE, b'<', 0, b'p']), None);
    assert_eq!(fragment(&[0xFF, 0xFE, 0x00, 0xD8, b'a', 0]), None);
    // Without a mark the bytes are UTF-8 and UTF-16 text is not UTF-8 text.
    assert_eq!(fragment(&utf16_le("<p>x</p>", false)), None);
}

#[test]
fn html_over_the_size_limit_is_not_read() {
    let big = vec![b'a'; cf_html::MAX_BYTES + 1];
    assert_eq!(fragment(&big), None);
    let mut edge = b"<p>".to_vec();
    edge.resize(cf_html::MAX_BYTES, b'a');
    assert!(fragment(&edge).is_some());
}

#[test]
fn every_prefix_and_every_byte_change_of_a_buffer_is_survived() {
    let buffer = windows_buffer(PAGE).into_bytes();
    for end in 0..=buffer.len() {
        let _ = fragment(&buffer[..end]);
    }
    for at in 0..buffer.len() {
        for value in [0u8, b'9', 0x80, 0xFF, b':'] {
            let mut changed = buffer.clone();
            changed[at] = value;
            let _ = fragment(&changed);
        }
    }
}

#[test]
fn the_fragment_offsets_are_used_when_the_html_has_no_markers() {
    let html = "<html><body><u>a</u><b>b</b></body></html>";
    let header = |a: usize, b: usize, c: usize, d: usize| {
        format!(
            "Version:0.9\r\nStartHTML:{a:010}\r\nEndHTML:{b:010}\r\nStartFragment:{c:010}\r\nEndFragment:{d:010}\r\n"
        )
    };
    let length = header(0, 0, 0, 0).len();
    let start = length + html.find("<b>").expect("bold");
    let end = length + html.find("</body>").expect("body");
    let buffer = format!("{}{html}", header(length, length + html.len(), start, end));
    assert_eq!(fragment(buffer.as_bytes()).as_deref(), Some("<b>b</b>"));
}
