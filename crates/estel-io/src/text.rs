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

#[cfg(test)]
mod tests {
    use super::normalize;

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
