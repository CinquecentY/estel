//! Places in a scene as one offset into its text, and a first guess at
//! its height.

use estel_core::{BlockKind, SceneDoc};

/// The place `byte` of block `index` as one offset into the scene's text:
/// the bytes of the blocks before it, with one byte between two blocks.
pub fn offset_in_scene(doc: &SceneDoc, index: usize, byte: usize) -> usize {
    doc.blocks[..index.min(doc.blocks.len())]
        .iter()
        .map(|block| block.text().len() + 1)
        .sum::<usize>()
        + byte
}

/// The block and byte of an offset into the scene's text, as
/// [`offset_in_scene`] counts it. An offset past the end is the end; a byte
/// inside a character or a grapheme moves to the start of it.
pub fn place_in_scene(doc: &SceneDoc, offset: usize) -> Option<(usize, usize)> {
    let last = doc.blocks.len().checked_sub(1)?;
    let mut rest = offset;
    for (index, block) in doc.blocks.iter().enumerate() {
        let text = block.text();
        if rest <= text.len() || index == last {
            let byte = rest.min(text.len());
            let at_boundary = byte == 0
                || byte == text.len()
                || estel_core::grapheme_starts(text).contains(&byte);
            let byte = if at_boundary {
                byte
            } else {
                estel_core::grapheme_before(text, byte)
            };
            return Some((index, byte));
        }
        rest -= text.len() + 1;
    }
    None
}

/// A first guess at how tall a scene is, until the page measures it: rows of
/// 66 characters at 28.875 px (16.5 px text at a line height of 1.75), with
/// the gap between paragraphs.
pub fn estimate_scene_height(doc: &SceneDoc) -> f64 {
    const ROW_PX: f64 = 28.875;
    const GAP_PX: f64 = 14.025;
    const CHARACTERS_PER_ROW: usize = 66;
    let rows: usize = doc
        .blocks
        .iter()
        .map(|block| match block.kind() {
            BlockKind::SceneDivider => 1,
            _ => block
                .text()
                .split('\n')
                .map(|line| line.chars().count().div_ceil(CHARACTERS_PER_ROW).max(1))
                .sum(),
        })
        .sum();
    let gaps = doc.blocks.len().saturating_sub(1);
    ROW_PX * rows.max(1) as f64 + GAP_PX * gaps as f64
}

#[cfg(test)]
mod tests {
    use super::{estimate_scene_height, offset_in_scene, place_in_scene};
    use estel_core::SceneDoc;

    #[test]
    fn a_place_survives_the_trip_through_one_offset() {
        let doc = SceneDoc::parse("One é.\n\nTwo 👩‍👩‍👧 words.\n\nThree.\n").unwrap();
        for (index, block) in doc.blocks.iter().enumerate() {
            for byte in [0, block.text().len()] {
                let offset = offset_in_scene(&doc, index, byte);
                let back = place_in_scene(&doc, offset).unwrap();
                // The end of one block and the start of the next are two places.
                assert_eq!(back, (index, byte), "{index} {byte}");
            }
        }
        // Past the end is the end; inside a character is its start.
        let last = doc.blocks.len() - 1;
        let end = doc.blocks[last].text().len();
        assert_eq!(place_in_scene(&doc, 10_000), Some((last, end)));
        let inside = offset_in_scene(&doc, 0, 5);
        assert_eq!(place_in_scene(&doc, inside), Some((0, 4)));
        let family = doc.blocks[1].text().find('👩').unwrap();
        let inside = offset_in_scene(&doc, 1, family + 4);
        assert_eq!(place_in_scene(&doc, inside), Some((1, family)));
        assert_eq!(place_in_scene(&SceneDoc::default(), 3), None);
    }

    #[test]
    fn a_longer_scene_is_estimated_taller() {
        let short = SceneDoc::parse("One line.\n").unwrap();
        let long = SceneDoc::parse(&format!("{}\n\nSecond.\n", "word ".repeat(100))).unwrap();
        assert!(estimate_scene_height(&long) > estimate_scene_height(&short));
        assert_eq!(estimate_scene_height(&SceneDoc::default()), 28.875);
    }
}
