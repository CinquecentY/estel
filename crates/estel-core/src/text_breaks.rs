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
}
