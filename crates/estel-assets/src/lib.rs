//! Files compiled into the program: the static fonts, the icons, the mark, the
//! sample scenes, the Launcher's texts and the licence texts.

pub mod icons;
pub mod mark;

/// One bundled static font file.
pub struct BundledFont {
    /// The family name GPUI is asked for.
    pub family: &'static str,
    /// CSS-style weight, 400 for regular.
    pub weight: u16,
    pub italic: bool,
    pub bytes: &'static [u8],
}

macro_rules! font {
    ($family:literal, $weight:literal, $italic:literal, $file:literal) => {
        BundledFont {
            family: $family,
            weight: $weight,
            italic: $italic,
            bytes: include_bytes!(concat!("../fonts/", $file)),
        }
    };
}

/// All 11 fonts. None of them is a variable font.
pub const FONTS: [BundledFont; 11] = [
    font!("Inter", 400, false, "Inter-Regular.ttf"),
    font!("Inter", 400, true, "Inter-Italic.ttf"),
    font!("Inter", 500, false, "Inter-Medium.ttf"),
    font!("Inter", 600, false, "Inter-SemiBold.ttf"),
    font!("Merriweather", 400, false, "Merriweather-Regular.ttf"),
    font!("Merriweather", 400, true, "Merriweather-Italic.ttf"),
    font!("Merriweather", 700, false, "Merriweather-Bold.ttf"),
    font!("Merriweather", 700, true, "Merriweather-BoldItalic.ttf"),
    font!("JetBrains Mono", 400, false, "JetBrainsMono-Regular.ttf"),
    font!("JetBrains Mono", 500, false, "JetBrainsMono-Medium.ttf"),
    font!("Fraunces 72pt", 400, false, "Fraunces-Regular.ttf"),
];

/// A few scenes for a start without a folder: a file name and its text, in the
/// order they are read.
pub const SAMPLE_SCENES: [(&str, &str); 4] = [
    ("01-the-lamp.md", include_str!("../sample/01-the-lamp.md")),
    (
        "02-the-ledger.md",
        include_str!("../sample/02-the-ledger.md"),
    ),
    (
        "03-the-signal.md",
        include_str!("../sample/03-the-signal.md"),
    ),
    ("04-morning.md", include_str!("../sample/04-morning.md")),
];

/// The lines the Launcher may show under the wordmark, one per line.
pub const SPLASH_LINES: &str = include_str!("../splashes.txt");

/// The text behind the Launcher before any project has been opened: the
/// opening of *Pride and Prejudice*, one paragraph per line, with a blank line
/// between paragraphs.
pub const BACKDROP_DEFAULT: &str = include_str!("../backdrop_default.txt");

/// The licence texts of Estel and of every package built into it, as
/// `cargo xtask build-licences` writes them. Nothing reads them until the
/// writer asks to see them.
pub const LICENCES: &str = include_str!("../licences.txt");

#[cfg(test)]
mod launcher_texts {
    use super::{BACKDROP_DEFAULT, SPLASH_LINES};

    const STORY_AND_CRAFT: [&str; 5] = [
        "Where long stories get written.",
        "One chapter at a time.",
        "Second drafts welcome.",
        "Chekhov\u{2019}s gun is still loaded.",
        "Take a breather. The lines will follow.",
    ];

    const TIPS: [&str; 9] = [
        "Don\u{2019}t be afraid of [RETCON]s.",
        "[IDEA: Add your own marker types in Settings.]",
        "Check your Stash.",
        "Hover a name to see what they\u{2019}re all about.",
        "F2 once, rename everywhere.",
        "Ctrl+P knows where it all is.",
        "Ctrl+K Z in, Ctrl+K Z out.",
        "History remembers every draft.",
        "It\u{2019}s just folders on disk.",
    ];

    const VERSUS_THE_CLOUD: [&str; 7] = [
        "Long story short, it\u{2019}s all in your computer.",
        "Wi-Fi optional. Talent may vary.",
        "No account. No trial. Simple.",
        "Free. Not \u{201C}free for 21 days.\u{201D}",
        "No quotas here. Get wild.",
        "Zero browser tabs required.",
        "final_v3_REAL.docx? Never again.",
    ];

    const JUST_FOR_FUN: [&str; 4] = [
        "[TODO: Insert witty message here.]",
        "Reading this instead of writing?",
        "One\u{2026} more\u{2026} scene.",
        "Also try a fresh cup of tea.",
    ];

    /// The lines drawn among the 71 that wait for later updates.
    const LATER: [&str; 46] = [
        "To be continued.",
        "Watch out for them plot holes.",
        "Where loose ends finally meet.",
        "Cliffhangers encouraged.",
        "\u{201C}Said\u{201D} is fine. Really.",
        "Adverbs, sparingly. Very sparingly.",
        "Hold the exposition.",
        "Mind your POV.",
        "Somewhere, a subplot misses you.",
        "Red herrings, stocked fresh daily.",
        "Your villain has a good point.",
        "Warning: characters may rebel.",
        "No rush. The finale can wait.",
        "Leave a [TODO] and keep going.",
        "Check Canon before you [RETCON].",
        "[TODO]s never make it to print.",
        "Notes don\u{2019}t count. Literally.",
        "F12 jumps to the Canon entry.",
        "Shift+F7 when the right word\u{2019}s at the tip of your tongue.",
        "Ctrl+K M lifts every pin.",
        "Ctrl+Shift+M for margin comments.",
        "Ctrl+J to see where the problem is.",
        "Ctrl+Z always here for you.",
        "Canon types are yours to define.",
        "Progressions (Ctrl+K P) are good for progress.",
        "Lost? Try the Outliner.",
        "From outline to scenes in seconds.",
        "Save a Milestone before Act 3.",
        "Split the scene, keep the thread.",
        "The archive holds many\u{2026} bad ideas.",
        "Already in Markdown format.",
        "Built to outlive every startup.",
        "\u{221E} days without downtime.",
        "No tier required to export.",
        "No character limit in sight.",
        "Yours, cover to cover.",
        "Your words, not ours.",
        "Ctrl+S? Already saved.",
        "Approved by procrastinators.",
        "Side effects: unfinished work.",
        "Almost finished. Probably.",
        "Party of one.",
        "Genre: hard to label.",
        "Spellchecked. Mostly.",
        "Those typos won\u{2019}t fix themselves.",
        "Proofread this!",
    ];

    fn lines() -> Vec<&'static str> {
        SPLASH_LINES.lines().collect()
    }

    fn assert_all_present(group: &[&str]) {
        let lines = lines();
        for line in group {
            assert!(lines.contains(line), "missing: {line}");
        }
    }

    #[test]
    fn the_pool_has_exactly_25_lines_and_no_blank_one() {
        let lines = lines();
        assert_eq!(lines.len(), 25);
        assert!(
            lines
                .iter()
                .all(|line| line.trim() == *line && !line.is_empty())
        );
        let mut unique = lines.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), 25, "a line is there twice");
    }

    #[test]
    fn every_story_and_craft_line_is_there_letter_for_letter() {
        assert_all_present(&STORY_AND_CRAFT);
    }

    #[test]
    fn every_tip_is_there_letter_for_letter() {
        assert_all_present(&TIPS);
    }

    #[test]
    fn every_versus_the_cloud_line_is_there_letter_for_letter() {
        assert_all_present(&VERSUS_THE_CLOUD);
    }

    #[test]
    fn every_just_for_fun_line_is_there_letter_for_letter() {
        assert_all_present(&JUST_FOR_FUN);
    }

    #[test]
    fn none_of_the_lines_kept_for_later_is_in_the_pool() {
        let lines = lines();
        for line in LATER {
            assert!(!lines.contains(&line), "kept for later: {line}");
        }
    }

    #[test]
    fn the_pool_is_the_file_beside_the_crate_in_the_order_of_its_groups() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/splashes.txt");
        let on_disk = std::fs::read_to_string(path).expect("the pool file");
        let expected: Vec<&str> = [
            &STORY_AND_CRAFT[..],
            &TIPS,
            &VERSUS_THE_CLOUD,
            &JUST_FOR_FUN,
        ]
        .concat();
        assert_eq!(on_disk.lines().collect::<Vec<_>>(), expected);
        assert_eq!(lines(), expected);
    }

    #[test]
    fn shown_text_uses_typographic_marks_only() {
        for text in [SPLASH_LINES, BACKDROP_DEFAULT] {
            assert!(!text.contains(['\'', '"']), "{text}");
        }
    }

    #[test]
    fn the_backdrop_is_the_opening_of_pride_and_prejudice_under_4_kb() {
        assert!(BACKDROP_DEFAULT.len() < 4096, "{}", BACKDROP_DEFAULT.len());
        let paragraphs: Vec<&str> = BACKDROP_DEFAULT
            .lines()
            .filter(|line| !line.is_empty())
            .collect();
        assert_eq!(
            paragraphs,
            [
                "It is a truth universally acknowledged, that a single man in possession of a \
                 good fortune, must be in want of a wife.",
                "\u{201C}My dear Mr. Bennet,\u{201D} said his lady to him one day, \u{201C}have \
                 you heard that Netherfield Park is let at last?\u{201D}",
                "Mr. Bennet replied that he had not.",
                "\u{201C}But it is,\u{201D} returned she; \u{201C}for Mrs. Long has just been \
                 here, and she told me all about it.\u{201D}",
            ]
        );
    }
}

#[cfg(test)]
mod tests {
    use super::FONTS;

    /// The tables of a TrueType file as `(tag, bytes)`, or `None` when the
    /// file is not TrueType or is cut short.
    fn tables(file: &[u8]) -> Option<Vec<([u8; 4], &[u8])>> {
        if file.get(..4)? != [0, 1, 0, 0] {
            return None;
        }
        let count = usize::from(u16::from_be_bytes([file[4], file[5]]));
        (0..count)
            .map(|i| {
                let entry = file.get(12 + 16 * i..28 + 16 * i)?;
                let tag = [entry[0], entry[1], entry[2], entry[3]];
                let offset = u32::from_be_bytes([entry[8], entry[9], entry[10], entry[11]]);
                let length = u32::from_be_bytes([entry[12], entry[13], entry[14], entry[15]]);
                let start = usize::try_from(offset).ok()?;
                let end = start.checked_add(usize::try_from(length).ok()?)?;
                Some((tag, file.get(start..end)?))
            })
            .collect()
    }

    fn table<'a>(tables: &[([u8; 4], &'a [u8])], tag: &[u8; 4]) -> Option<&'a [u8]> {
        tables
            .iter()
            .find(|(t, _)| t == tag)
            .map(|(_, bytes)| *bytes)
    }

    fn be16(bytes: &[u8], at: usize) -> Option<u16> {
        Some(u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]))
    }

    /// A Windows-platform name from the `name` table, such as id 16.
    fn name(name_table: &[u8], id: u16) -> Option<String> {
        let count = usize::from(be16(name_table, 2)?);
        let strings = usize::from(be16(name_table, 4)?);
        (0..count).find_map(|i| {
            let record = 6 + 12 * i;
            if be16(name_table, record)? != 3 || be16(name_table, record + 6)? != id {
                return None;
            }
            let length = usize::from(be16(name_table, record + 8)?);
            let start = strings + usize::from(be16(name_table, record + 10)?);
            let units: Vec<u16> = (0..length / 2)
                .map(|i| be16(name_table, start + 2 * i))
                .collect::<Option<_>>()?;
            String::from_utf16(&units).ok()
        })
    }

    #[test]
    fn every_font_is_a_static_truetype_file() {
        for font in &FONTS {
            let tables = tables(font.bytes)
                .unwrap_or_else(|| panic!("{} {} is not TrueType", font.family, font.weight));
            assert!(
                table(&tables, b"glyf").is_some(),
                "{} has no outlines",
                font.family
            );
            assert!(
                table(&tables, b"fvar").is_none(),
                "{} {} is a variable font",
                font.family,
                font.weight
            );
        }
    }

    #[test]
    fn each_file_matches_the_family_weight_and_style_it_is_listed_under() {
        for font in &FONTS {
            let tables = tables(font.bytes).expect("a TrueType file");
            let names = table(&tables, b"name").expect("a name table");
            let family = name(names, 16).or_else(|| name(names, 1));
            assert_eq!(family.as_deref(), Some(font.family));

            let os2 = table(&tables, b"OS/2").expect("an OS/2 table");
            assert_eq!(be16(os2, 4), Some(font.weight), "{}", font.family);
            let italic = be16(os2, 62).expect("fsSelection") & 1 == 1;
            assert_eq!(italic, font.italic, "{} {}", font.family, font.weight);
        }
    }

    #[test]
    fn eleven_distinct_fonts_are_bundled() {
        let mut keys: Vec<_> = FONTS
            .iter()
            .map(|font| (font.family, font.weight, font.italic))
            .collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), 11);
    }
}
