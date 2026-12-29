//! Word-level comparison of two texts, as the writer reads it: which words
//! were taken out and which were put in, grouped by paragraph.
//!
//! A comparison that takes too long is finished in coarser pieces, but it
//! is always complete: every word taken out shows as taken out and every
//! word put in as put in.

use std::time::{Duration, Instant};

use similar::{Algorithm, DiffTag};

/// How long a comparison may look for the finest pieces.
pub const DEADLINE: Duration = Duration::from_millis(200);

/// What a piece of text is in the comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Same,
    Removed,
    Added,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub kind: Kind,
    pub text: String,
}

/// A comparison: the paragraphs that hold a change, in order, and how many
/// words were put in and taken out by the app's counting rule.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WordDiff {
    pub paragraphs: Vec<Vec<Piece>>,
    pub added: usize,
    pub removed: usize,
}

/// Compares `old` with `new` word by word.
pub fn words(old: &str, new: &str) -> WordDiff {
    words_within(old, new, DEADLINE)
}

/// [`words`] with its own deadline.
pub fn words_within(old: &str, new: &str, deadline: Duration) -> WordDiff {
    let (old, new) = (tokens(old), tokens(new));
    // Words are compared without the space after them, so a change of
    // space alone pairs the words and shows no mark.
    let bare = |tokens: &[&'_ str]| -> Vec<String> {
        tokens
            .iter()
            .map(|token| token.trim_end().to_owned())
            .collect()
    };
    let (old_words, new_words) = (bare(&old), bare(&new));
    let ops = similar::capture_diff_slices_deadline(
        Algorithm::Myers,
        &old_words,
        &new_words,
        Some(Instant::now() + deadline),
    );
    let mut result = WordDiff::default();
    let mut paragraph: Vec<Piece> = Vec::new();
    let mut added = String::new();
    let mut removed = String::new();
    let mut changes: Vec<(Kind, &str)> = Vec::new();
    for op in &ops {
        let (tag, old_range, new_range) = op.as_tag_tuple();
        match tag {
            DiffTag::Equal => {
                changes.extend(new[new_range].iter().map(|t| (Kind::Same, *t)));
            }
            DiffTag::Delete => {
                changes.extend(old[old_range].iter().map(|t| (Kind::Removed, *t)));
            }
            DiffTag::Insert => {
                changes.extend(new[new_range].iter().map(|t| (Kind::Added, *t)));
            }
            DiffTag::Replace => {
                changes.extend(old[old_range].iter().map(|t| (Kind::Removed, *t)));
                changes.extend(new[new_range].iter().map(|t| (Kind::Added, *t)));
            }
        }
    }
    for (kind, text) in changes {
        // Each piece is a whole word with the space after it; a space more
        // keeps a word at the very end apart from the next piece's.
        match kind {
            Kind::Added => {
                added.push_str(text);
                added.push(' ');
            }
            Kind::Removed => {
                removed.push_str(text);
                removed.push(' ');
            }
            Kind::Same => {}
        }
        // A blank line ends a paragraph.
        let mut rest = text;
        while let Some(at) = rest.find("\n\n") {
            push(&mut paragraph, kind, &rest[..at]);
            close(&mut result.paragraphs, &mut paragraph);
            rest = rest[at + 2..].trim_start_matches('\n');
        }
        push(&mut paragraph, kind, rest);
    }
    close(&mut result.paragraphs, &mut paragraph);
    if result.paragraphs.is_empty() && old != new {
        // The same words with other space: the paragraphs that differ show,
        // without marks.
        let (old, new) = (old.concat(), new.concat());
        let before: Vec<&str> = old.split("\n\n").collect();
        result.paragraphs = new
            .split("\n\n")
            .filter(|text| !before.contains(text) && !text.trim().is_empty())
            .map(|text| {
                vec![Piece {
                    kind: Kind::Same,
                    text: text.trim_start_matches('\n').to_owned(),
                }]
            })
            .collect();
    }
    result.added = crate::marker::words_outside_markers(&added, &[]);
    result.removed = crate::marker::words_outside_markers(&removed, &[]);
    result
}

/// A text cut into words, each with the space that follows it (a leading
/// space is a piece of its own): two words are the same only with the same
/// space after them, so a comparison never pairs a word with a lone space.
fn tokens(text: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut start = 0;
    let mut in_space = text.starts_with(char::is_whitespace);
    for (at, character) in text.char_indices() {
        let space = character.is_whitespace();
        if in_space && !space && at > start {
            tokens.push(&text[start..at]);
            start = at;
        }
        in_space = space;
    }
    if start < text.len() {
        tokens.push(&text[start..]);
    }
    tokens
}

fn push(paragraph: &mut Vec<Piece>, kind: Kind, text: &str) {
    if text.is_empty() {
        return;
    }
    match paragraph.last_mut() {
        Some(last) if last.kind == kind => last.text.push_str(text),
        _ => paragraph.push(Piece {
            kind,
            text: text.to_owned(),
        }),
    }
}

/// Keeps `paragraph` when it holds a change, and starts a new one.
fn close(paragraphs: &mut Vec<Vec<Piece>>, paragraph: &mut Vec<Piece>) {
    let changed = paragraph.iter().any(|piece| piece.kind != Kind::Same);
    let taken = std::mem::take(paragraph);
    if changed {
        paragraphs.push(taken);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joined(diff: &WordDiff, keep: Kind) -> String {
        diff.paragraphs
            .iter()
            .flatten()
            .filter(|piece| piece.kind == keep)
            .map(|piece| piece.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn a_changed_word_shows_taken_out_and_put_in_and_only_its_paragraph_shows() {
        let old = "First one stays.\n\nFrost still clung to the hinges.\n";
        let new = "First one stays.\n\nFrost furred the hinges.\n\nA new line.\n";
        let diff = words(old, new);
        assert_eq!(diff.paragraphs.len(), 2);
        assert!(joined(&diff, Kind::Removed).contains("still"));
        assert!(joined(&diff, Kind::Added).contains("furred"));
        assert!(joined(&diff, Kind::Added).contains("new"));
        assert_eq!(diff.added, 4);
        assert_eq!(diff.removed, 3);
    }

    #[test]
    fn equal_texts_have_no_paragraphs() {
        let diff = words("Same.\n", "Same.\n");
        assert!(diff.paragraphs.is_empty());
        assert_eq!((diff.added, diff.removed), (0, 0));
    }

    #[test]
    fn a_rewritten_long_scene_past_the_deadline_still_shows_every_word() {
        let old: String = (0..6000).map(|i| format!("old{i} ")).collect();
        let new: String = (0..6000).map(|i| format!("new{i} ")).collect();
        for deadline in [Duration::ZERO, DEADLINE] {
            let started = Instant::now();
            let diff = words_within(&old, &new, deadline);
            assert!(started.elapsed() < Duration::from_secs(2));
            let removed = joined(&diff, Kind::Removed);
            let added = joined(&diff, Kind::Added);
            for i in (0..6000).step_by(97) {
                assert!(removed.contains(&format!("old{i} ")), "{i}");
                assert!(added.contains(&format!("new{i} ")), "{i}");
            }
            assert_eq!(diff.removed, 6000);
            assert_eq!(diff.added, 6000);
        }
    }

    #[test]
    fn a_change_of_bytes_but_not_words_still_shows_its_paragraph() {
        let diff = words("One  two.\n", "One two.\n");
        assert_eq!(diff.paragraphs.len(), 1);
        assert_eq!((diff.added, diff.removed), (0, 0));
    }
}
