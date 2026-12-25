//! Text as it is read from disk.

use std::borrow::Cow;

/// Removes the byte-order marks at the start of the file and turns Windows
/// line endings and lone carriage returns (CommonMark's third kind of line
/// ending) into `\n`. Estel always writes `\n` and no mark, so a file
/// that had either is converted by its first save; no word changes.
///
/// A byte-order mark is U+FEFF in front of the first other character, however
/// many there are and also when blank lines come before them. Taking all of
/// them away on the first load means every later load sees the same text.
/// U+FEFF anywhere else is the writer's text.
pub fn normalize(raw: &str) -> Cow<'_, str> {
    let start = raw
        .find(|ch: char| ch != '\u{feff}' && !BLANKS.contains(&ch))
        .unwrap_or(raw.len());
    let raw: Cow<str> = if raw[..start].contains('\u{feff}') {
        let mut text = raw[..start].replace('\u{feff}', "");
        text.push_str(&raw[start..]);
        Cow::Owned(text)
    } else {
        Cow::Borrowed(raw)
    };
    if raw.contains('\r') {
        Cow::Owned(raw.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        raw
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
    fn every_mark_at_the_start_of_the_file_is_removed_and_no_other() {
        assert_eq!(normalize("\u{feff}\u{feff}word"), "word");
        assert_eq!(normalize("\n\u{feff}\u{200b}"), "\n\u{200b}");
        assert_eq!(normalize(" \u{feff}\n\u{feff}x"), " \nx");
        assert_eq!(normalize("a\u{feff}b"), "a\u{feff}b");
        assert_eq!(normalize("\u{200b}\u{feff}b"), "\u{200b}\u{feff}b");
        assert_eq!(normalize("\u{feff}"), "");
    }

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
    fn a_lone_carriage_return_is_a_line_end() {
        assert_eq!(normalize("a\rb"), "a\nb");
        assert_eq!(normalize("a\r\rb\r"), "a\n\nb\n");
        assert_eq!(normalize("a\r\nb\rc\nd\r\r\ne"), "a\nb\nc\nd\n\ne");
    }
}
