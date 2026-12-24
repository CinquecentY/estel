//! Text as it is read from disk.

use std::borrow::Cow;

/// Removes one leading byte-order mark and turns Windows line endings into
/// `\n`. Estel always writes `\n` and no mark, so a file that had either is
/// converted by its first save; no word changes.
pub fn normalize(raw: &str) -> Cow<'_, str> {
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    if raw.contains("\r\n") {
        Cow::Owned(raw.replace("\r\n", "\n"))
    } else {
        Cow::Borrowed(raw)
    }
}

/// The characters Markdown counts as blank at the end of a line: space, tab
/// and the line ends. Every other space character (a no-break space, an em
/// space, an ideographic space) is the writer's text.
pub const BLANKS: [char; 4] = [' ', '\t', '\r', '\n'];

/// `text` without the blanks at its end; see [`BLANKS`].
pub fn trim_blanks_end(text: &str) -> &str {
    text.trim_end_matches(BLANKS)
}

/// Whether `line` holds nothing but blanks; see [`BLANKS`].
pub fn is_blank(line: &str) -> bool {
    line.trim_matches(BLANKS).is_empty()
}

#[cfg(test)]
mod tests {
    use super::{is_blank, normalize, trim_blanks_end};

    #[test]
    fn only_spaces_tabs_and_line_ends_are_blank() {
        assert_eq!(trim_blanks_end("a \t\r\n"), "a");
        assert_eq!(trim_blanks_end("a\u{a0}"), "a\u{a0}");
        assert_eq!(trim_blanks_end("a\u{3000} "), "a\u{3000}");
        assert!(is_blank(" \t"));
        assert!(!is_blank("\u{a0}"));
        assert!(!is_blank("\u{2003}"));
    }

    #[test]
    fn a_byte_order_mark_and_windows_line_endings_are_removed() {
        assert_eq!(normalize("\u{feff}a\r\nb\r\n"), "a\nb\n");
    }

    #[test]
    fn plain_text_is_returned_as_it_is() {
        assert!(matches!(
            normalize("a\nb\n"),
            std::borrow::Cow::Borrowed("a\nb\n")
        ));
    }

    #[test]
    fn a_lone_carriage_return_is_kept() {
        assert_eq!(normalize("a\rb"), "a\rb");
    }
}
