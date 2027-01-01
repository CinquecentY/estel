//! Find in the open page: what a query and its toggles match in the text of
//! one block.

use std::ops::Range;

use regex::RegexBuilder;

/// A compiled query.
pub type Finder = regex::Regex;

use crate::{Block, BlockKind};

/// What the writer looks for, and how.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    pub text: String,
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
}

/// The query is a pattern the regex engine refuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Invalid;

/// The matcher for `query`, `None` for an empty query. Without Regex the
/// text is plain, and a straight quote or apostrophe also matches its curly
/// forms and the other way round, since smart typography stores the curly
/// ones the writer cannot type into the field.
pub fn finder(query: &Query) -> Result<Option<Finder>, Invalid> {
    if query.text.is_empty() {
        return Ok(None);
    }
    let pattern = if query.regex {
        query.text.clone()
    } else {
        query.text.chars().map(plain).collect()
    };
    let pattern = if query.whole_word {
        format!(r"\b(?:{pattern})\b")
    } else {
        pattern
    };
    RegexBuilder::new(&pattern)
        .case_insensitive(!query.match_case)
        .build()
        .map(Some)
        .map_err(|_| Invalid)
}

/// One character of a plain query as a pattern.
fn plain(c: char) -> String {
    match c {
        '\'' | '’' | '‘' => "['’‘]".to_owned(),
        '"' | '“' | '”' => "[\"“”]".to_owned(),
        _ => regex::escape(c.encode_utf8(&mut [0; 4])),
    }
}

/// The matches of `finder` in the text of `block`, in order. A scene break
/// has none; a marker's text is not searched, nor is a match that runs into
/// one. An empty match is no match.
pub fn matches(finder: &Finder, block: &Block) -> Vec<Range<usize>> {
    if block.kind() == BlockKind::SceneDivider {
        return Vec::new();
    }
    let markers: Vec<Range<usize>> = block
        .markers()
        .into_iter()
        .filter(|marker| !marker.escaped)
        .map(|marker| marker.found.range)
        .collect();
    finder
        .find_iter(block.text())
        .map(|found| found.range())
        .filter(|range| !range.is_empty())
        .filter(|range| {
            !markers
                .iter()
                .any(|marker| range.start < marker.end && marker.start < range.end)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BlockId;

    fn query(text: &str, match_case: bool, whole_word: bool, regex: bool) -> Query {
        Query {
            text: text.to_owned(),
            match_case,
            whole_word,
            regex,
        }
    }

    fn found(query: &Query, kind: BlockKind, text: &str) -> Vec<String> {
        let block = Block::new(BlockId(1), kind, text);
        let finder = finder(query).expect("valid").expect("not empty");
        matches(&finder, &block)
            .into_iter()
            .map(|range| text[range].to_owned())
            .collect()
    }

    #[test]
    fn each_toggle_alone_and_in_pairs_finds_exactly_its_matches() {
        let text = "The seal. the Seal, theseal and THE SEAL";
        // (match case, whole word, regex, query) → the matched texts.
        let table: [(bool, bool, bool, &str, &[&str]); 12] = [
            (
                false,
                false,
                false,
                "the seal",
                &["The seal", "the Seal", "THE SEAL"],
            ),
            (true, false, false, "the seal", &[]),
            (true, false, false, "the Seal", &["the Seal"]),
            (false, true, false, "seal", &["seal", "Seal", "SEAL"]),
            (
                false,
                false,
                false,
                "seal",
                &["seal", "Seal", "seal", "SEAL"],
            ),
            (
                false,
                false,
                true,
                "s.al",
                &["seal", "Seal", "seal", "SEAL"],
            ),
            (false, false, false, "s.al", &[]),
            (true, true, false, "Seal", &["Seal"]),
            (true, false, true, "S[eE][aA][lL]", &["Seal", "SEAL"]),
            (
                false,
                true,
                true,
                "th\\w+",
                &["The", "the", "theseal", "THE"],
            ),
            (true, true, true, "[A-Z]+", &["THE", "SEAL"]),
            (
                false,
                false,
                true,
                "the.seal",
                &["The seal", "the Seal", "THE SEAL"],
            ),
        ];
        for (case, word, regex, q, expected) in table {
            let got = found(&query(q, case, word, regex), BlockKind::Paragraph, text);
            assert_eq!(got, expected, "{q:?} case {case} word {word} regex {regex}");
        }
    }

    #[test]
    fn straight_and_curly_quotes_match_each_other_only_without_regex() {
        let text = "He said “don’t” and ‘no’; then \"won't\".";
        let table: [(&str, bool, &[&str]); 8] = [
            ("don't", false, &["don’t"]),
            ("won’t", false, &["won't"]),
            ("\"don", false, &["“don"]),
            ("”", false, &["“", "”", "\"", "\""]),
            ("'no'", false, &["‘no’"]),
            ("don't", true, &[]),
            ("won't", true, &["won't"]),
            ("“", true, &["“"]),
        ];
        for (q, regex, expected) in table {
            let got = found(&query(q, false, false, regex), BlockKind::Paragraph, text);
            assert_eq!(got, expected, "{q:?} regex {regex}");
        }
    }

    #[test]
    fn a_marker_s_text_is_never_searched_but_an_escaped_one_is_prose() {
        let text = "Seal it [TODO: seal the door] and seal";
        let got = found(
            &query("seal", false, false, false),
            BlockKind::Paragraph,
            text,
        );
        assert_eq!(got, ["Seal", "seal"]);
        // A match that would run into the marker is no match either.
        let got = found(
            &query("it [TODO", false, false, false),
            BlockKind::Paragraph,
            text,
        );
        assert!(got.is_empty(), "{got:?}");
        let escaped = Block::new(BlockId(1), BlockKind::Paragraph, text).with_escaped(vec![8]);
        let finder = finder(&query("seal", false, false, false))
            .unwrap()
            .unwrap();
        assert_eq!(matches(&finder, &escaped).len(), 3);
    }

    #[test]
    fn a_match_at_the_end_of_a_block_is_found_and_a_scene_break_has_none() {
        let got = found(
            &query("end", false, false, false),
            BlockKind::Heading(2),
            "The end",
        );
        assert_eq!(got, ["end"]);
        let got = found(
            &query("seal", false, false, false),
            BlockKind::ListItem {
                ordered: false,
                index: 0,
                depth: 0,
            },
            "a seal",
        );
        assert_eq!(got, ["seal"]);
        let got = found(
            &query("*", false, false, false),
            BlockKind::SceneDivider,
            "* * *",
        );
        assert!(got.is_empty());
    }

    #[test]
    fn a_pattern_that_matches_nothing_finds_nothing_and_ends() {
        for pattern in ["a*", "^", "$", "\\b", "(?:)"] {
            let got = found(
                &query(pattern, false, false, true),
                BlockKind::Paragraph,
                "bbb ccc",
            );
            assert!(got.is_empty(), "{pattern}: {got:?}");
        }
        let got = found(
            &query("a*", false, false, true),
            BlockKind::Paragraph,
            "baab",
        );
        assert_eq!(got, ["aa"]);
    }

    #[test]
    fn an_empty_query_has_no_finder_and_a_broken_pattern_is_invalid() {
        let state = |q: Query| finder(&q).map(|found| found.is_some());
        assert_eq!(state(query("", false, false, true)), Ok(false));
        assert_eq!(state(query("", true, true, false)), Ok(false));
        assert_eq!(state(query("(", false, false, true)), Err(Invalid));
        assert_eq!(state(query("[a", false, true, true)), Err(Invalid));
        // Too large for the engine's limits.
        assert_eq!(
            state(query("\\w{1000}{1000}", false, false, true)),
            Err(Invalid)
        );
        // Without Regex the same text is plain.
        assert!(finder(&query("(", false, false, false)).unwrap().is_some());
        let got = found(
            &query("(", false, false, false),
            BlockKind::Paragraph,
            "a (b) c",
        );
        assert_eq!(got, ["("]);
    }
}
