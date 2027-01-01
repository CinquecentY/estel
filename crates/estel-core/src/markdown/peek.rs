//! How the Markdown of a scene is inked when it is shown as text: the words
//! of its blocks, the Markdown symbols round them, and its markers.

use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser};

use crate::marker::markers_in;

/// The ink of a stretch of Markdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    /// The block's own text.
    Text,
    /// Markdown that is not the block's text: heading `#`s, `>`, list
    /// markers, emphasis delimiters, escapes, the scene-break line.
    Symbol,
    /// A marker, brackets included, by its index in the registered names.
    Marker(usize),
}

/// The inks of `body`, in order, covering every byte of it. The block's
/// own text is what the reader gives as text; every other byte but a line
/// break is a symbol; a marker not escaped by a backslash is a marker.
pub fn inks(body: &str) -> Vec<(Range<usize>, Ink)> {
    let mut ink: Vec<Ink> = body
        .bytes()
        .map(|byte| {
            if byte == b'\n' {
                Ink::Text
            } else {
                Ink::Symbol
            }
        })
        .collect();
    for (event, range) in Parser::new_ext(body, Options::ENABLE_STRIKETHROUGH).into_offset_iter() {
        if matches!(
            event,
            Event::Text(_) | Event::Code(_) | Event::Html(_) | Event::InlineHtml(_)
        ) {
            ink[range].fill(Ink::Text);
        }
    }
    for found in markers_in(body) {
        if !body[..found.range.start].ends_with('\\') {
            ink[found.range].fill(Ink::Marker(found.kind));
        }
    }
    let mut runs: Vec<(Range<usize>, Ink)> = Vec::new();
    for (at, ink) in ink.into_iter().enumerate() {
        match runs.last_mut() {
            Some((range, last)) if *last == ink => range.end = at + 1,
            _ => runs.push((at..at + 1, ink)),
        }
    }
    runs
}

/// Whether `paragraph` is a scene divider as the loader reads one: a
/// thematic break, whatever its characters (`---`, `* * *`, `___`).
pub fn scene_divider(paragraph: &str) -> bool {
    let mut events = Parser::new(paragraph);
    matches!(events.next(), Some(Event::Rule)) && events.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `body` with each stretch of the ink `ink` in brackets.
    fn marked(body: &str, ink: Ink) -> String {
        let mut out = String::new();
        for (range, found) in inks(body) {
            let piece = &body[range];
            if found == ink {
                out.push('{');
                out.push_str(piece);
                out.push('}');
            } else {
                out.push_str(piece);
            }
        }
        out
    }

    #[test]
    fn a_scene_divider_is_any_thematic_break_and_nothing_else() {
        let table = [
            ("---", true),
            ("* * *", true),
            ("***", true),
            ("___", true),
            ("- - -", true),
            ("--", false),
            ("* *", false),
            ("Text", false),
            ("Text\n---", false),
            ("", false),
        ];
        for (paragraph, divider) in table {
            assert_eq!(scene_divider(paragraph), divider, "{paragraph:?}");
        }
    }

    #[test]
    fn every_byte_that_is_no_text_of_a_block_is_a_symbol() {
        let table = [
            ("# One\n", "{# }One\n"),
            ("### Three\n", "{### }Three\n"),
            ("> A quote.\n", "{> }A quote.\n"),
            ("- item\n- other\n", "{- }item\n{- }other\n"),
            ("1. first\n2. second\n", "{1. }first\n{2. }second\n"),
            ("Some *italic* words.\n", "Some {*}italic{*} words.\n"),
            (
                "**bold** and ~~struck~~\n",
                "{**}bold{**} and {~~}struck{~~}\n",
            ),
            ("An \\*escaped\\* star.\n", "An {\\}*escaped{\\}* star.\n"),
            ("* * *\n", "{* * *}\n"),
            ("> **The seal.**\n", "{> **}The seal.{**}\n"),
            ("Plain words.\n", "Plain words.\n"),
        ];
        for (body, expected) in table {
            assert_eq!(marked(body, Ink::Symbol), expected, "{body:?}");
        }
    }

    #[test]
    fn a_marker_is_inked_whole_and_an_escaped_one_is_text() {
        let body = "Words [TODO: fix this] and [RETCON: later].\n";
        assert_eq!(
            marked(body, Ink::Marker(0)),
            "Words {[TODO: fix this]} and [RETCON: later].\n"
        );
        assert_eq!(
            marked(body, Ink::Marker(1)),
            "Words [TODO: fix this] and {[RETCON: later]}.\n"
        );
        let escaped = "Words \\[TODO] here.\n";
        assert_eq!(marked(escaped, Ink::Symbol), "Words {\\}[TODO] here.\n");
        assert!(
            inks(escaped)
                .iter()
                .all(|(_, ink)| !matches!(ink, Ink::Marker(_)))
        );
    }

    #[test]
    fn the_inks_cover_every_byte_once_in_order() {
        let body = "# One\n\n> Two *three* [TODO: four]\n\n- five\n\n* * *\n\nSix\n";
        let mut at = 0;
        for (range, _) in inks(body) {
            assert_eq!(range.start, at);
            assert!(range.end > range.start);
            at = range.end;
        }
        assert_eq!(at, body.len());
    }
}
