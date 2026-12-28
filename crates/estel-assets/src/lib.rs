//! Files compiled into the program: the static fonts, the icons, the mark and the
//! sample scenes.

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
