//! What one recent project shows, as a row and as a tile: one function for
//! both, so the two never write a count or an age differently.

use estel_io::hash::fnv1a;
use estel_io::recent::{self, RecentProject};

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
    /// "64,280 words · 2h ago" in a row; only the age without a count.
    pub row_line: String,
    /// "64k · 2h ago" under a tile.
    pub tile_line: String,
    /// The placeholder's colour, from the project's path.
    pub tint: Token,
}

/// A count of words for a tile: the number under 1,000; one decimal, cut
/// down and without ".0", under 50,000; whole thousands, cut down, above.
pub fn short_count(words: u64) -> String {
    match words {
        0..1_000 => words.to_string(),
        1_000..50_000 => {
            let tenths = words / 100;
            match tenths % 10 {
                0 => format!("{}k", tenths / 10),
                rest => format!("{}.{rest}k", tenths / 10),
            }
        }
        _ => format!("{}k", grouped(words / 1_000)),
    }
}

/// A count of words for a row: "64,280 words".
pub fn long_count(words: u64) -> String {
    format!("{} words", grouped(words))
}

fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// What `entry` shows at the time `now`, as the list writes times.
pub fn look(entry: &RecentProject, now: &str) -> Look {
    let age = recent::age(&entry.time, now);
    let line = |count: Option<String>| {
        [count, age.clone()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ")
    };
    let path = entry.path.display().to_string();
    let tint = TINTS[(fnv1a(path.as_bytes()) % TINTS.len() as u64) as usize];
    Look {
        title: entry.title.clone(),
        row_line: line(entry.word_count.map(long_count)),
        tile_line: line(entry.word_count.map(short_count)),
        path,
        tint,
    }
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
            assert_eq!(short_count(words), shown, "{words}");
        }
    }

    #[test]
    fn a_row_writes_the_whole_count() {
        for (words, shown) in [
            (0, "0 words"),
            (999, "999 words"),
            (1_000, "1,000 words"),
            (64_280, "64,280 words"),
            (1_000_000, "1,000,000 words"),
        ] {
            assert_eq!(long_count(words), shown);
        }
    }

    fn entry(title: &str, path: &str, words: Option<u64>, time: &str) -> RecentProject {
        RecentProject {
            path: path.into(),
            title: title.into(),
            time: time.into(),
            word_count: words,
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
