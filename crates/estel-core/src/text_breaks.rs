//! Where a line of prose may be cut: at a line-break opportunity of the
//! Unicode line-breaking rules, or, when a word does not fit a row, at a
//! grapheme boundary. Both come from the libraries the Architecture names;
//! nothing here looks at whitespace by hand.

use unicode_linebreak::linebreaks;
use unicode_segmentation::UnicodeSegmentation;

/// Byte offsets after which `line` may be cut, in order.
///
/// The offset 0 and the end of the line are never listed: a cut there makes
/// no second piece. The library also marks a mandatory break after a line
/// feed; `line` is one logical line, so what it marks at the end is the end.
/// A mandatory class inside the line (U+2028, U+0085, a form feed) is listed
/// as an allowed cut, not a forced one: only the `\n` the writer typed ends
/// a row for certain, and the caller has already split the text there.
///
/// An offset is only listed where a grapheme cluster starts. The line-breaking
/// rules allow a cut after a space even when a joiner, a variation selector
/// or an accent follows it, which would tear the cluster in two; those
/// offsets are left out.
pub fn break_opportunities(line: &str) -> Vec<usize> {
    let clusters = grapheme_starts(line);
    linebreaks(line)
        .map(|(offset, _)| offset)
        .filter(|&offset| offset > 0 && offset < line.len())
        .filter(|offset| clusters.binary_search(offset).is_ok())
        .collect()
}

/// Byte offsets where a grapheme cluster starts, except the first one at 0.
/// A cluster (a letter with its accents, an emoji sequence, a Hangul
/// syllable) is never cut inside.
pub fn grapheme_starts(line: &str) -> Vec<usize> {
    line.grapheme_indices(true)
        .map(|(offset, _)| offset)
        .filter(|&offset| offset > 0)
        .collect()
}

/// The byte of the grapheme boundary before `byte`: the start of the
/// grapheme that ends at or before it. At byte 0 there is no boundary before,
/// and the answer is 0 again. A byte inside a grapheme counts as the end of
/// the grapheme it is in.
pub fn grapheme_before(text: &str, byte: usize) -> usize {
    text.grapheme_indices(true)
        .map(|(offset, _)| offset)
        .take_while(|&offset| offset < byte)
        .last()
        .unwrap_or(0)
}

/// The byte of the grapheme boundary after `byte`. At the end of the text the
/// answer is the end again. A byte inside a grapheme moves to the end of it.
pub fn grapheme_after(text: &str, byte: usize) -> usize {
    text.grapheme_indices(true)
        .map(|(offset, grapheme)| offset + grapheme.len())
        .find(|&end| end > byte)
        .unwrap_or(text.len())
}

/// Whether a segment of the text is a word: it holds a letter or a digit.
/// Quotes, dashes, other punctuation and spaces are not words, however the
/// text system's own fields count them.
fn is_word(segment: &str) -> bool {
    segment.chars().any(char::is_alphanumeric)
}

/// The words of `text` as byte ranges, in order.
fn words(text: &str) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
    text.split_word_bound_indices()
        .filter(|(_, segment)| is_word(segment))
        .map(|(offset, segment)| offset..offset + segment.len())
}

/// The words of `text` as byte ranges, in order.
pub(crate) fn word_ranges(text: &str) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
    words(text)
}

/// How many words `text` holds.
pub(crate) fn word_count(text: &str) -> usize {
    words(text).count()
}

/// Where the current word ends, or the next one when `byte` is not inside a
/// word: the first word end after `byte`. When no word ends after it, the end
/// of the text.
pub fn word_end_after(text: &str, byte: usize) -> usize {
    words(text)
        .map(|word| word.end)
        .find(|&end| end > byte)
        .unwrap_or(text.len())
}

/// Where the current word starts, or the previous one when `byte` is not
/// inside a word: the last word start before `byte`. When no word starts
/// before it, the start of the text.
pub fn word_start_before(text: &str, byte: usize) -> usize {
    words(text)
        .map(|word| word.start)
        .take_while(|&start| start < byte)
        .last()
        .unwrap_or(0)
}

/// The word that holds the character starting at `byte`, or, where that is
/// not a word, the whole run of characters around it that are not words
/// (punctuation and spaces together). At the end of the text it is the last
/// word or run. Empty for an empty text.
pub fn word_range_at(text: &str, byte: usize) -> std::ops::Range<usize> {
    let segments: Vec<(usize, &str)> = text.split_word_bound_indices().collect();
    let Some(&(last, tail)) = segments.last() else {
        return 0..0;
    };
    let byte = byte.min(last + tail.len().saturating_sub(1));
    let at = segments.partition_point(|&(offset, _)| offset <= byte) - 1;
    let word = is_word(segments[at].1);
    let (mut first, mut stop) = (at, at);
    if !word {
        while first > 0 && !is_word(segments[first - 1].1) {
            first -= 1;
        }
        while stop + 1 < segments.len() && !is_word(segments[stop + 1].1) {
            stop += 1;
        }
    }
    let (end_offset, end_text) = segments[stop];
    segments[first].0..end_offset + end_text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_follows_a_space_not_precedes_it() {
        assert_eq!(break_opportunities("ab cd ef"), vec![3, 6]);
    }

    #[test]
    fn a_hyphen_and_a_dash_allow_a_cut_after_them() {
        assert_eq!(break_opportunities("well-known"), vec![5]);
        assert_eq!(break_opportunities("one\u{2014}two"), vec![3, 6]);
    }

    #[test]
    fn a_no_break_space_allows_no_cut() {
        assert_eq!(break_opportunities("ab\u{00A0}cd"), Vec::<usize>::new());
    }

    #[test]
    fn japanese_text_may_be_cut_between_characters() {
        let line = "日本語のテキスト";
        let cuts = break_opportunities(line);
        assert!(
            cuts.len() >= 3,
            "kana and kanji may be cut between characters: {cuts:?}"
        );
        for cut in cuts {
            assert!(line.is_char_boundary(cut));
        }
    }

    #[test]
    fn no_cut_is_listed_inside_a_grapheme_cluster() {
        for line in [
            "- \u{200d}e",
            "ab \u{fe0f}cd",
            "ab \u{301}cd ef",
            "a \u{1f469}\u{200d}\u{1f467} b",
        ] {
            let clusters = grapheme_starts(line);
            for cut in break_opportunities(line) {
                assert!(clusters.contains(&cut), "{line:?} may be cut at {cut}");
            }
        }
        assert_eq!(break_opportunities("- \u{200d}e"), Vec::<usize>::new());
    }

    #[test]
    fn a_long_unbroken_word_has_no_opportunity() {
        assert_eq!(
            break_opportunities("supercalifragilisticexpialidocious"),
            Vec::<usize>::new()
        );
    }

    #[test]
    fn a_web_address_may_be_cut_after_a_slash() {
        let line = "see https://example.com/a/b/c now";
        let cuts = break_opportunities(line);
        assert!(cuts.contains(&4));
        assert!(cuts.iter().any(|&cut| line[..cut].ends_with('/')));
    }

    #[test]
    fn a_line_separator_inside_a_line_is_an_allowed_cut_not_a_forced_end() {
        let line = "one\u{2028}two";
        assert_eq!(break_opportunities(line), vec!["one\u{2028}".len()]);
    }

    #[test]
    fn an_empty_line_and_a_line_of_one_word_have_no_cut() {
        assert!(break_opportunities("").is_empty());
        assert!(break_opportunities("word").is_empty());
    }

    #[test]
    fn spaces_alone_have_no_cut_inside() {
        assert!(break_opportunities("   ").is_empty());
    }

    #[test]
    fn a_letter_and_its_combining_accent_stay_whole() {
        let line = "ae\u{0301}b";
        assert_eq!(grapheme_starts(line), vec![1, "ae\u{0301}".len()]);
    }

    #[test]
    fn an_emoji_sequence_stays_whole() {
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
        let line = format!("a{family}b");
        assert_eq!(grapheme_starts(&line), vec![1, 1 + family.len()]);
    }

    #[test]
    fn a_crlf_pair_is_one_grapheme() {
        assert_eq!(grapheme_starts("a\r\nb"), vec![1, 3]);
    }

    #[test]
    fn an_empty_line_has_no_grapheme_start_after_the_first() {
        assert!(grapheme_starts("").is_empty());
        assert!(grapheme_starts("x").is_empty());
    }

    #[test]
    fn one_step_passes_a_letter_with_its_accent_and_a_joined_emoji() {
        let text = "ae\u{301}\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}b";
        let accent = "ae\u{301}".len();
        assert_eq!(grapheme_after(text, 1), accent);
        assert_eq!(grapheme_before(text, accent), 1);
        let family = accent + "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}".len();
        assert_eq!(grapheme_after(text, accent), family);
        assert_eq!(grapheme_before(text, family), accent);
    }

    #[test]
    fn the_ends_of_the_text_do_not_move() {
        for text in ["", "a", "ab\u{301}c"] {
            assert_eq!(grapheme_before(text, 0), 0);
            assert_eq!(grapheme_after(text, text.len()), text.len());
            assert_eq!(word_end_after(text, text.len()), text.len());
            assert_eq!(word_start_before(text, 0), 0);
        }
    }

    const SENTENCE: &str = "She said \u{201c}don't go\u{201d} \u{2014} well-known, 42 days.";

    /// The byte after the first `needle` in the sentence.
    fn after(needle: &str) -> usize {
        SENTENCE.find(needle).unwrap() + needle.len()
    }

    #[test]
    fn going_right_stops_at_word_ends_only() {
        let mut at = 0;
        let mut stops = Vec::new();
        loop {
            let next = word_end_after(SENTENCE, at);
            if next == at {
                break;
            }
            stops.push(next);
            at = next;
        }
        let expected = [
            after("She"),
            after("said"),
            after("don't"),
            after("go"),
            after("well"),
            after("known"),
            after("42"),
            after("days"),
            // No word ends after the last one: the next stop is the end.
            SENTENCE.len(),
        ];
        assert_eq!(stops, expected);
    }

    #[test]
    fn going_left_stops_at_word_starts_only() {
        let start = |needle: &str| SENTENCE.find(needle).unwrap();
        let mut at = SENTENCE.len();
        let mut stops = Vec::new();
        while at > 0 {
            at = word_start_before(SENTENCE, at);
            stops.push(at);
        }
        let expected = [
            start("days"),
            start("42"),
            start("known"),
            start("well"),
            start("go"),
            start("don't"),
            start("said"),
            start("She"),
        ];
        assert_eq!(stops, expected);
    }

    #[test]
    fn a_word_with_an_apostrophe_or_digits_is_one_word() {
        assert_eq!(word_range_at("it's 3.5 now", 1), 0..4);
        assert_eq!(word_range_at("it's 3.5 now", 5), 5..8);
    }

    #[test]
    fn a_double_press_on_punctuation_or_blanks_gets_that_run() {
        let text = "word,  \"next\"";
        assert_eq!(&text[word_range_at(text, 4)], ",  \"");
        assert_eq!(&text[word_range_at(text, 0)], "word");
        assert_eq!(&text[word_range_at(text, 8)], "next");
        assert_eq!(&text[word_range_at(text, text.len())], "\"");
        assert_eq!(word_range_at("", 0), 0..0);
    }

    #[test]
    fn every_result_is_on_a_grapheme_boundary_for_generated_text() {
        let pieces = [
            "a",
            "bc",
            " ",
            ", ",
            "e\u{301}",
            "\u{1F468}\u{200D}\u{1F469}",
            "\u{2014}",
            "7",
            "\"",
            "x'y",
        ];
        let mut seed = 12345_u64;
        for _ in 0..200 {
            let mut text = String::new();
            for _ in 0..12 {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                text.push_str(pieces[(seed >> 33) as usize % pieces.len()]);
            }
            let mut boundaries = vec![0, text.len()];
            boundaries.extend(grapheme_starts(&text));
            for &at in &boundaries {
                for found in [
                    grapheme_before(&text, at),
                    grapheme_after(&text, at),
                    word_end_after(&text, at),
                    word_start_before(&text, at),
                ] {
                    assert!(boundaries.contains(&found), "{text:?} at {at} gave {found}");
                }
                let range = word_range_at(&text, at);
                assert!(boundaries.contains(&range.start) && boundaries.contains(&range.end));
            }
        }
    }
}
