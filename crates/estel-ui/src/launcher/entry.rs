//! What one recent project shows, as a row and as a tile: one function for
//! both, so the two never write a count or an age differently.

use estel_io::hash::fnv1a;
use estel_io::recent::{self, RecentProject};

use crate::shown_text as shown;
use crate::theme::Token;

/// The eight colours of the type palette, in their order; a placeholder
/// tile takes one of them.
pub const TINTS: [Token; 8] = [
    Token::CanonCharacter,
    Token::CanonLocation,
    Token::CanonItem,
    Token::CanonLore,
    Token::CanonFaction,
    Token::SwatchTeal,
    Token::SwatchRose,
    Token::SwatchNeutral,
];

/// The parts a recent project shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub title: String,
    pub path: String,
    /// The line of a row, such as 64,280 words · 2h ago; the age alone without a count.
    pub row_line: String,
    /// The line under a tile, such as 64k · 2h ago.
    pub tile_line: String,
    /// The placeholder's colour, from the project's path.
    pub tint: Token,
}

/// What `entry` shows at the time `now`, as the list writes times.
pub fn look(entry: &RecentProject, now: &str) -> Look {
    let age = recent::age(&entry.time, now).map(age);
    let line = |count: Option<String>| recent_line([count, age.clone()].into_iter().flatten());
    let path = entry.path.display().to_string();
    let tint = TINTS[(fnv1a(path.as_bytes()) % TINTS.len() as u64) as usize];
    Look {
        title: entry.title.clone(),
        row_line: line(entry.word_count.map(recent_words)),
        tile_line: line(entry.word_count.map(short_words)),
        path,
        tint,
    }
}

/// A recent project's count in a row: 64,280 words.
fn recent_words(count: u64) -> String {
    match count {
        1 => shown::RECENT_ONE_WORD.to_owned(),
        _ => shown::RECENT_WORDS.replace(shown::COUNT, &shown::thousands(count as usize)),
    }
}

/// A recent project's count under a tile: the number under 1,000; one
/// decimal, cut down and without .0, under 50,000; whole thousands, cut
/// down, from there: 999, 41.3k, 64k, 1,000k.
pub(crate) fn short_words(count: u64) -> String {
    let k = shown::THOUSANDS_SHORT;
    match count {
        0..1_000 => count.to_string(),
        1_000..50_000 => {
            let tenths = count / 100;
            match tenths % 10 {
                0 => format!("{}{k}", tenths / 10),
                rest => format!("{}.{rest}{k}", tenths / 10),
            }
        }
        _ => format!("{}{k}", shown::thousands((count / 1_000) as usize)),
    }
}

/// How long ago `time` was at `now`, in the launcher's short form; none
/// for a time that cannot be read.
pub(crate) fn age_of(time: &str, now: &str) -> Option<String> {
    recent::age(time, now).map(age)
}

/// How long ago, in the launcher's short form: 2h ago.
fn age(age: recent::Age) -> String {
    use recent::AgeUnit::*;
    let unit = match age.unit {
        Minutes => shown::AGE_MINUTES,
        Hours => shown::AGE_HOURS,
        Days => shown::AGE_DAYS,
        Weeks => shown::AGE_WEEKS,
        Months => shown::AGE_MONTHS,
        Years => shown::AGE_YEARS,
    };
    format!("{}{unit} {}", age.count, shown::AGO)
}

/// The parts of a recent project's line, a dot between them.
fn recent_line(parts: impl IntoIterator<Item = String>) -> String {
    let dot = format!(" {} ", shown::COUNT_DOT);
    parts.into_iter().collect::<Vec<_>>().join(&dot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_shortens_a_count_the_way_the_design_does() {
        for (words, shown) in [
            (0, "0"),
            (999, "999"),
            (1_000, "1k"),
            (1_099, "1k"),
            (1_100, "1.1k"),
            (18_900, "18.9k"),
            (41_399, "41.3k"),
            (49_999, "49.9k"),
            (50_000, "50k"),
            (64_280, "64k"),
            (112_450, "112k"),
            (999_999, "999k"),
            (1_000_000, "1,000k"),
        ] {
            assert_eq!(short_words(words), shown, "{words}");
        }
    }

    #[test]
    fn a_row_writes_the_whole_count() {
        for (words, shown) in [
            (0, "0 words"),
            (1, "1 word"),
            (2, "2 words"),
            (999, "999 words"),
            (1_000, "1,000 words"),
            (64_280, "64,280 words"),
            (1_000_000, "1,000,000 words"),
        ] {
            assert_eq!(recent_words(words), shown);
        }
    }

    fn entry(title: &str, path: &str, words: Option<u64>, time: &str) -> RecentProject {
        RecentProject {
            path: path.into(),
            title: title.into(),
            time: time.into(),
            word_count: words,
            backdrop: None,
            extra: Default::default(),
        }
    }

    #[test]
    fn rows_and_tiles_read_the_same_facts() {
        let now = "2026-12-31T12:00:00Z";
        let two_hours = "2026-12-31T10:00:00Z";
        for (words, time, row, tile) in [
            (
                Some(64_280),
                two_hours,
                "64,280 words · 2h ago",
                "64k · 2h ago",
            ),
            (Some(0), two_hours, "0 words · 2h ago", "0 · 2h ago"),
            (None, two_hours, "2h ago", "2h ago"),
            (Some(18_900), "broken", "18,900 words", "18.9k"),
            (None, "broken", "", ""),
        ] {
            let look = look(&entry("Iron & Rust", "D:/Writing/Iron", words, time), now);
            assert_eq!(look.row_line, row);
            assert_eq!(look.tile_line, tile);
            assert_eq!(look.title, "Iron & Rust");
        }
        let other = look(&entry("Ворон 鉄", "D:/Писатель/鉄", None, now), now);
        assert_eq!(other.title, "Ворон 鉄");
        assert_eq!(
            other.path,
            std::path::Path::new("D:/Писатель/鉄").display().to_string()
        );
    }

    #[test]
    fn the_tint_follows_the_path_and_reaches_every_colour() {
        let now = "2026-12-31T12:00:00Z";
        let tint = |path: &str| look(&entry("T", path, None, now), now).tint;
        assert_eq!(tint("D:/a"), tint("D:/a"));
        let mut seen = std::collections::HashSet::new();
        for n in 0..200 {
            seen.insert(format!("{:?}", tint(&format!("D:/Writing/{n}"))));
        }
        assert_eq!(seen.len(), TINTS.len());
    }
}
