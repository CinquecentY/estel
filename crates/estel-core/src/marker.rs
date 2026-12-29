//! Markers: bracketed names such as `[TODO]` or `[Retcon: new name]` that a
//! scene holds as plain text and the page shows as pins.
//!
//! A marker is found by the grammar alone, from the characters of a block's
//! text. Nothing about it is stored except whether it is escaped (see
//! `Block::escaped`).

use std::ops::Range;

/// The registered names, in the one place the app knows them. Matching ignores
/// case. The index of a name is the kind of its marker.
pub const REGISTERED: [&str; 2] = ["TODO", "RETCON"];

/// A marker found in a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// From `[` to `]`, both included.
    pub range: Range<usize>,
    /// The index of the name in `REGISTERED`.
    pub kind: usize,
    /// The name as written.
    pub name: Range<usize>,
    /// From the end of the name to the start of the note, when a colon was
    /// written (the blanks before it, the colon and the blanks after it).
    pub colon: Option<Range<usize>>,
    /// The note: after the colon and its blanks, up to `]`. Empty when there is
    /// none or it holds nothing but blanks.
    pub note: Range<usize>,
}

/// A blank is a space or a tab and nothing else.
fn is_blank(byte: u8) -> bool {
    byte == b' ' || byte == b'\t'
}

fn parse(text: &str, open: usize) -> Option<Found> {
    let bytes = text.as_bytes();
    let name_start = open + 1;
    let (kind, name_len) = REGISTERED.iter().enumerate().find_map(|(kind, name)| {
        let end = name_start + name.len();
        let word = bytes.get(name_start..end)?;
        (word.eq_ignore_ascii_case(name.as_bytes())
            && matches!(bytes.get(end), Some(b']' | b':' | b' ' | b'\t')))
        .then_some((kind, name.len()))
    })?;
    let name_end = name_start + name_len;
    let mut at = name_end;
    while bytes.get(at).copied().is_some_and(is_blank) {
        at += 1;
    }
    match bytes.get(at)? {
        b']' if at == name_end => Some(Found {
            range: open..at + 1,
            kind,
            name: name_start..name_end,
            colon: None,
            note: at..at,
        }),
        b':' => {
            at += 1;
            while bytes.get(at).copied().is_some_and(is_blank) {
                at += 1;
            }
            let note_start = at;
            loop {
                match bytes.get(at)? {
                    b']' => break,
                    b'[' | b'\n' | b'\r' => return None,
                    _ => at += 1,
                }
            }
            Some(Found {
                range: open..at + 1,
                kind,
                name: name_start..name_end,
                colon: Some(name_end..note_start),
                note: note_start..at,
            })
        }
        _ => None,
    }
}

/// The markers of `text`, in order, none overlapping.
pub fn markers_in(text: &str) -> Vec<Found> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(offset) = text[at..].find('[') {
        let open = at + offset;
        match parse(text, open) {
            Some(marker) => {
                at = marker.range.end;
                found.push(marker);
            }
            None => at = open + 1,
        }
    }
    found
}

/// The marker that starts exactly at `open`, if one does.
pub fn marker_at(text: &str, open: usize) -> Option<Found> {
    if text.as_bytes().get(open) == Some(&b'[') {
        parse(text, open)
    } else {
        None
    }
}

/// Whether `word`, a bracketed word as the file writes it, is one recognised
/// marker with no character in it that a reader would take for Markdown. This
/// governs the link rule and the skip of the label escape and nothing else:
/// whether a text holds a marker is the grammar's question.
pub fn plain_source(word: &str) -> bool {
    let all = markers_in(word);
    all.len() == 1
        && all[0].range == (0..word.len())
        && !word
            .chars()
            .any(|c| matches!(c, '\\' | '*' | '_' | '~' | '`' | '<' | '&'))
}

/// How many words `text` holds when every marker that is not escaped is left
/// out whole, with its note. `escaped` holds the offsets of the `[` of the
/// escaped markers.
pub fn words_outside_markers(text: &str, escaped: &[usize]) -> usize {
    let mut count = 0;
    let mut from = 0;
    for marker in markers_in(text) {
        if escaped.contains(&marker.range.start) {
            continue;
        }
        count += crate::text_breaks::word_count(&text[from..marker.range.start]);
        from = marker.range.end;
    }
    count + crate::text_breaks::word_count(&text[from..])
}

/// How many words of `text` the bytes `range` touch, every marker that is
/// not escaped left out whole: a word the range's edge cuts counts once,
/// and a marker's words never count, also when the range cuts through it.
/// Over the whole text it is [`words_outside_markers`].
pub fn words_in(text: &str, escaped: &[usize], range: std::ops::Range<usize>) -> usize {
    let mut count = 0;
    let mut from = 0;
    let mut segments = Vec::new();
    for marker in markers_in(text) {
        if escaped.contains(&marker.range.start) {
            continue;
        }
        segments.push(from..marker.range.start);
        from = marker.range.end;
    }
    segments.push(from..text.len());
    for segment in segments {
        for word in crate::text_breaks::word_ranges(&text[segment.clone()]) {
            let (start, end) = (segment.start + word.start, segment.start + word.end);
            if start < range.end && range.start < end {
                count += 1;
            }
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources(text: &str) -> Vec<&str> {
        markers_in(text)
            .into_iter()
            .map(|m| &text[m.range])
            .collect()
    }

    #[test]
    fn a_registered_name_with_or_without_a_note_is_a_marker() {
        assert_eq!(sources("a [TODO] b"), ["[TODO]"]);
        assert_eq!(sources("[Retcon: new name] x"), ["[Retcon: new name]"]);
        assert_eq!(sources("[todo:note]"), ["[todo:note]"]);
        assert_eq!(sources("[TODO : x]"), ["[TODO : x]"]);
        assert_eq!(sources("[TODO :]"), ["[TODO :]"]);
        assert_eq!(sources("[TODO:\tx]"), ["[TODO:\tx]"]);
    }

    #[test]
    fn blanks_matter_only_around_the_colon() {
        for prose in [
            "[TODO ]",
            "[ TODO]",
            "[TODO2]",
            "[to do]",
            "[QUERY]",
            "[REDACTED]",
            "[b]",
            "[TODO",
        ] {
            assert!(markers_in(prose).is_empty(), "{prose}");
        }
        // A no-break space is a note character, not a blank.
        assert_eq!(sources("[TODO:\u{a0}x]"), ["[TODO:\u{a0}x]"]);
        assert!(markers_in("[TODO\u{a0}:]").is_empty());
    }

    #[test]
    fn a_note_holds_no_bracket_and_no_line_break() {
        assert_eq!(sources("[TODO: a [TODO]"), ["[TODO]"]);
        assert!(markers_in("[TODO: a ] b").len() == 1);
        assert!(markers_in("[TODO: a\nb]").is_empty());
        assert_eq!(sources("[TODO: [RETCON]"), ["[RETCON]"]);
    }

    #[test]
    fn markers_do_not_overlap_and_may_touch() {
        assert_eq!(
            sources("[TODO][RETCON: x][todo]"),
            ["[TODO]", "[RETCON: x]", "[todo]"]
        );
    }

    #[test]
    fn the_parts_of_a_marker_are_given() {
        let text = "[Todo : note]";
        let m = &markers_in(text)[0];
        assert_eq!(&text[m.name.clone()], "Todo");
        assert_eq!(&text[m.colon.clone().unwrap()], " : ");
        assert_eq!(&text[m.note.clone()], "note");
        assert_eq!(m.kind, 0);
        let blank = &markers_in("[RETCON: ]")[0];
        assert_eq!(blank.kind, 1);
        assert!(blank.note.is_empty());
        assert_eq!(marker_at("x[TODO]", 1).map(|m| m.range), Some(1..7));
        assert!(marker_at("x[TODO]", 0).is_none());
    }

    #[test]
    fn plain_source_governs_the_link_rule_only() {
        assert!(plain_source("[TODO]"));
        assert!(plain_source("[TODO: a note]"));
        assert!(!plain_source("[TODO: a*note]"));
        assert!(!plain_source("[TODO: a_b]"));
        assert!(!plain_source("[QUERY]"));
        assert!(!plain_source("a [TODO]"));
        // Recognition does not ask it.
        assert_eq!(sources("[TODO: a*b]"), ["[TODO: a*b]"]);
    }

    #[test]
    fn words_in_a_range_count_cut_words_once_and_never_a_marker() {
        let text = "one two [TODO: five words of note] three";
        assert_eq!(
            words_in(text, &[], 0..text.len()),
            words_outside_markers(text, &[])
        );
        assert_eq!(words_in(text, &[], 1..6), 2);
        assert_eq!(words_in(text, &[], 4..20), 1);
        assert_eq!(words_in(text, &[], 10..20), 0);
        assert_eq!(words_in(text, &[], 3..3), 0);
        assert_eq!(words_in("a [TODO] b", &[2], 0..10), 3);
    }

    #[test]
    fn words_leave_out_unescaped_markers_whole() {
        assert_eq!(
            words_outside_markers("one [TODO: five words of note] two", &[]),
            2
        );
        assert_eq!(words_outside_markers("a[TODO]b", &[]), 2);
        assert_eq!(words_outside_markers("one [TODO] two", &[4]), 3);
        assert_eq!(words_outside_markers("[REDACTED] [b] x", &[]), 3);
        assert_eq!(words_outside_markers("[TODO]", &[]), 0);
    }
}
