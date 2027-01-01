//! Fuzzy matching of a short query against names, best first, with the
//! places of the matched letters for drawing them.

use std::ops::Range;

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use unicode_segmentation::UnicodeSegmentation;

/// One name that matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// Where the name stands in the list that was searched.
    pub index: usize,
    pub score: u32,
    /// The byte ranges of the matched letters in the name, in order and
    /// never overlapping; neighbours are joined.
    pub letters: Vec<Range<usize>>,
}

/// A matcher that keeps its buffers between queries.
pub struct Fuzzy {
    matcher: Matcher,
    chars: Vec<char>,
    found: Vec<u32>,
}

impl Default for Fuzzy {
    fn default() -> Self {
        Self::new()
    }
}

impl Fuzzy {
    pub fn new() -> Self {
        Self {
            matcher: Matcher::new(Config::DEFAULT),
            chars: Vec::new(),
            found: Vec::new(),
        }
    }

    /// The names of `names` that match `query`, best first; equal scores
    /// keep the order of `names`. A blank query matches every name, in
    /// order, with no letters. Lower-case letters match either case; a
    /// capital matches only a capital.
    pub fn rank<'a>(&mut self, query: &str, names: impl IntoIterator<Item = &'a str>) -> Vec<Hit> {
        let names = names.into_iter();
        if query.trim().is_empty() {
            return names
                .enumerate()
                .map(|(index, _)| Hit {
                    index,
                    score: 0,
                    letters: Vec::new(),
                })
                .collect();
        }
        let pattern = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
        let mut hits = Vec::new();
        for (index, name) in names.enumerate() {
            self.found.clear();
            let haystack = Utf32Str::new(name, &mut self.chars);
            let Some(score) = pattern.indices(haystack, &mut self.matcher, &mut self.found) else {
                continue;
            };
            self.found.sort_unstable();
            self.found.dedup();
            hits.push(Hit {
                index,
                score,
                letters: byte_ranges(name, &self.found),
            });
        }
        // A stable sort: equal scores stay in the order of the names.
        hits.sort_by_key(|hit| std::cmp::Reverse(hit.score));
        hits
    }
}

/// The byte ranges in `name` of the user-perceived characters numbered
/// `found` (sorted), neighbours joined.
fn byte_ranges(name: &str, found: &[u32]) -> Vec<Range<usize>> {
    let mut ranges: Vec<Range<usize>> = Vec::new();
    let mut wanted = found.iter().copied().peekable();
    for (number, (start, grapheme)) in name.grapheme_indices(true).enumerate() {
        let Some(&next) = wanted.peek() else {
            break;
        };
        if next as usize != number {
            continue;
        }
        wanted.next();
        let end = start + grapheme.len();
        match ranges.last_mut() {
            Some(last) if last.end == start => last.end = end,
            _ => ranges.push(start..end),
        }
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(query: &str, names: &[&str]) -> Vec<usize> {
        Fuzzy::new()
            .rank(query, names.iter().copied())
            .iter()
            .map(|hit| hit.index)
            .collect()
    }

    #[test]
    fn the_query_as_one_run_of_letters_comes_before_scattered_letters() {
        let names = ["Market Square", "Kind Aunt Eli", "Kaelen"];
        assert_eq!(order("kael", &names), [2, 1]);
    }

    #[test]
    fn lower_case_matches_either_case_and_a_capital_only_a_capital() {
        assert_eq!(order("oath", &["The OATH"]), [0]);
        assert_eq!(order("Oath", &["the oath"]), Vec::<usize>::new());
    }

    #[test]
    fn a_blank_query_keeps_every_name_in_order_without_letters() {
        let hits = Fuzzy::new().rank("  ", ["b", "a", "c"]);
        assert_eq!(hits.iter().map(|h| h.index).collect::<Vec<_>>(), [0, 1, 2]);
        assert!(hits.iter().all(|hit| hit.letters.is_empty()));
    }

    #[test]
    fn a_query_that_matches_nothing_gives_no_hit() {
        assert!(order("xq", &["Before the Seal", "Ashfall"]).is_empty());
    }

    #[test]
    fn equal_scores_keep_the_order_of_the_names() {
        assert_eq!(order("seal", &["Seal", "Seal", "Seal"]), [0, 1, 2]);
    }

    #[test]
    fn the_matched_letters_are_joined_byte_ranges() {
        let hits = Fuzzy::new().rank("kael", ["Kaelen"]);
        assert_eq!(hits[0].letters.len(), 1);
        assert_eq!(hits[0].letters[0], 0..4);
    }

    #[test]
    fn other_scripts_and_emoji_match_without_a_panic_and_inside_the_name() {
        for (query, name) in [
            ("é", "Café au lait"),
            ("東", "東京の夜"),
            ("ж", "Жизнь"),
            ("a", "🌙 a night 👨‍👩‍👧"),
            ("🌙", "🌙 moon"),
            ("x", "e\u{301}x"),
        ] {
            for hit in Fuzzy::new().rank(query, [name]) {
                for range in hit.letters {
                    assert!(range.end <= name.len(), "{name}");
                    assert!(name.is_char_boundary(range.start) && name.is_char_boundary(range.end));
                }
            }
        }
    }
}
