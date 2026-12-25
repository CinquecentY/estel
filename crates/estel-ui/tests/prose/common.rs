//! Shared by the tests that shape real text. The headless test platform has
//! no text system, so these open the real one of the operating system. On
//! Linux that needs a display (CI runs the tests under a virtual one).

use std::borrow::Cow;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::platform::current_platform;
use gpui_kit::{
    Font, FontId, FontStyle, FontWeight, GlyphId, LineLayout, ShapedGlyph, ShapedGlyphs,
    ShapedLine, ShapedRun, SharedString, TextRun, TextSystem, WindowTextSystem, font, point, px,
};

/// A text system holding the real fonts of the system and the bundled ones.
pub fn text_system() -> Rc<WindowTextSystem> {
    let platform = current_platform(false).text_system();
    let system = Arc::new(TextSystem::new(platform));
    system
        .add_fonts(
            estel_assets::FONTS
                .iter()
                .map(|font| Cow::Borrowed(font.bytes))
                .collect(),
        )
        .expect("the bundled fonts install");
    Rc::new(WindowTextSystem::new(system))
}

pub fn font_of(family: &str, weight: f32, italic: bool) -> Font {
    let mut requested = font(family.to_owned());
    requested.weight = FontWeight(weight);
    if italic {
        requested.style = FontStyle::Italic;
    }
    requested
}

/// One line of Merriweather 400 at 16.5 px, as body text is shaped.
pub fn body_line(system: &WindowTextSystem, text: &str) -> ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: font_of("Merriweather", 400.0, false),
        color: gpui_kit::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    system.shape_line(
        SharedString::from(text.to_owned()),
        px(16.5),
        std::slice::from_ref(&run),
        None,
    )
}

/// The blocks of a scene file's text.
pub fn blocks_of(markdown: &str) -> Vec<estel_core::Block> {
    estel_core::SceneDoc::parse(markdown)
        .expect("a readable scene")
        .blocks
}

/// A small, repeatable random run: the same seed always gives the same
/// numbers, so a folder made from it is the same folder every time.
pub struct Lcg(pub u64);

impl Lcg {
    pub fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % below
    }
}

const VOCABULARY: [&str; 48] = [
    "the",
    "lantern",
    "road",
    "she",
    "remembered",
    "quiet",
    "river",
    "bridge",
    "window",
    "gather",
    "morning",
    "carried",
    "slowly",
    "across",
    "empty",
    "field",
    "letter",
    "never",
    "opened",
    "behind",
    "door",
    "winter",
    "orchard",
    "whispered",
    "stone",
    "garden",
    "clock",
    "answered",
    "before",
    "silver",
    "harbour",
    "storm",
    "returned",
    "a",
    "small",
    "voice",
    "among",
    "the",
    "trees",
    "while",
    "everyone",
    "slept",
    "and",
    "nothing",
    "moved",
    "except",
    "smoke",
    "light",
];

fn words(random: &mut Lcg, count: usize) -> String {
    (0..count)
        .map(|_| VOCABULARY[random.next(VOCABULARY.len())])
        .collect::<Vec<_>>()
        .join(" ")
}

/// `count` scenes of about `words_per_scene` words each, as `(file name,
/// text)`: paragraphs with now and then a heading, a quote, a short list or a
/// forced break inside a paragraph.
pub fn generate_scenes(count: usize, words_per_scene: usize, seed: u64) -> Vec<(String, String)> {
    let mut random = Lcg(seed);
    (0..count)
        .map(|scene| {
            let mut text = String::new();
            let mut written = 0;
            let mut block = 0;
            while written < words_per_scene {
                let length = (40 + random.next(80)).min(words_per_scene - written).max(1);
                match block % 11 {
                    3 => text.push_str(&format!("## {}\n\n", words(&mut random, 3))),
                    5 => text.push_str(&format!("> {}\n\n", words(&mut random, length))),
                    8 => {
                        for _ in 0..3 {
                            text.push_str(&format!("- {}\n", words(&mut random, 6)));
                        }
                        text.push('\n');
                    }
                    6 => text.push_str(&format!(
                        "{}\n{}\n\n",
                        words(&mut random, length / 2),
                        words(&mut random, length - length / 2)
                    )),
                    _ => text.push_str(&format!("{}\n\n", words(&mut random, length))),
                }
                written += length;
                block += 1;
            }
            (format!("scene-{scene:03}.md"), text)
        })
        .collect()
}

/// The phrase of four Hebrew words, `words` times, each followed by a space.
pub fn hebrew(words: usize) -> String {
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd} \u{5d6}\u{5d4} \u{5de}\u{5e9}\u{5e4}\u{5d8} "
        .repeat(words)
}

/// The phrase of three Arabic words, `words` times, each followed by a space.
pub fn arabic(words: usize) -> String {
    "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645} \u{643}\u{64a}\u{641} "
        .repeat(words)
}

/// The phrase of two words of unassigned code points, `words` times, each
/// followed by a space. No font has a glyph for them, so they are drawn as the
/// box for a missing glyph, which is what a machine without a Hebrew or Arabic
/// font draws for those letters. The shaper gives such glyphs in byte order.
pub fn tofu(words: usize) -> String {
    "\u{5c8}\u{5c9}\u{5ca}\u{5cb} \u{5cc}\u{5cd}\u{5ce}\u{5cf} ".repeat(words)
}

/// Whether the glyphs of `line`, listed from left to right, are in the order of
/// their bytes. Where they are not, the text has stretches that lie apart on
/// the line. Text systems list right-to-left text in either direction, so the
/// list is put from left to right first, as the rows are.
pub fn in_byte_order(line: &ShapedLine) -> bool {
    estel_ui::prose::wrap::in_visual_order(line)
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter().map(|glyph| glyph.index))
        .is_sorted()
}

/// A shaped line made by hand: `glyphs` are the byte and the left edge of each
/// glyph, in the order of the list, in one run of one font. Nothing is shaped,
/// so it is the same on every machine.
pub fn hand_made(text: &str, width: f32, glyphs: &[(usize, f32)]) -> ShapedLine {
    let glyphs = glyphs
        .iter()
        .map(|&(index, x)| ShapedGlyph {
            id: GlyphId(1),
            position: point(px(x), px(0.0)),
            index,
            is_emoji: false,
        })
        .collect();
    let mut line = ShapedLine::default();
    line.text = SharedString::from(text.to_owned());
    *line = Arc::new(LineLayout {
        font_size: px(16.5),
        width: px(width),
        ascent: px(14.0),
        descent: px(4.0),
        runs: vec![ShapedRun {
            font_id: FontId(0),
            glyphs: ShapedGlyphs::from_vec(glyphs),
        }],
        len: text.len(),
    });
    line
}

/// `line` with its list of glyphs read backwards, which is how a line of
/// right-to-left text is listed by the text system of Linux: the first glyph is
/// the rightmost. Every glyph keeps its byte and its position.
pub fn listed_backwards(line: &ShapedLine) -> ShapedLine {
    let runs = line
        .runs
        .iter()
        .rev()
        .map(|run| {
            let mut glyphs: Vec<ShapedGlyph> = run.glyphs.iter().cloned().collect();
            glyphs.reverse();
            ShapedRun {
                font_id: run.font_id,
                glyphs: ShapedGlyphs::from_vec(glyphs),
            }
        })
        .collect();
    let mut backwards = line.clone();
    *backwards = Arc::new(LineLayout {
        font_size: line.font_size,
        width: line.width(),
        ascent: line.ascent,
        descent: line.descent,
        runs,
        len: line.len(),
    });
    backwards
}

/// Everything the rows say about what is drawn, one line per piece, for
/// comparing two sets of rows: ranges, widths, where each piece is, its lines
/// through struck text and its glyphs by byte and position. The glyphs of a
/// piece are in the order of their bytes, so that two text systems that list
/// them differently still agree.
pub fn describe(rows: &[estel_ui::prose::wrap::Cut]) -> String {
    let mut text = String::new();
    for row in rows {
        text.push_str(&format!("row {:?} width {:?}\n", row.range, row.width));
        for piece in &row.pieces {
            let mut glyphs: Vec<(usize, f32, f32)> = piece
                .line
                .runs
                .iter()
                .flat_map(|run| run.glyphs.iter())
                .map(|glyph| {
                    (
                        glyph.index,
                        f32::from(glyph.position.x),
                        f32::from(glyph.position.y),
                    )
                })
                .collect();
            glyphs.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
            text.push_str(&format!(
                "  piece {:?} x {:?} shift {:?} strikes {:?} glyphs {glyphs:?}\n",
                piece.range, piece.x, piece.shift, piece.strikes
            ));
        }
    }
    text
}

/// What to know about the shaped lines of `text` to tell how the text system
/// listed their glyphs, when a test about right-to-left text fails on a
/// machine nobody can look at: for each line its width and the byte and left
/// edge of its first glyphs and its last one, in the order of the list.
pub fn facts(text: &str) -> String {
    let system = text_system();
    let lines: Vec<String> = text
        .split('\n')
        .filter(|line| !line.is_empty())
        .map(|line| {
            let shaped = body_line(&system, &estel_ui::prose::wrap::text_to_shape(line));
            let glyphs: Vec<(usize, f32)> = shaped
                .runs
                .iter()
                .flat_map(|run| run.glyphs.iter())
                .map(|glyph| (glyph.index, f32::from(glyph.position.x).round()))
                .collect();
            format!(
                "{} bytes, width {}, first glyphs (byte, x) {:?}, last {:?}",
                line.len(),
                f32::from(shaped.width()).round(),
                &glyphs[..glyphs.len().min(5)],
                glyphs.last()
            )
        })
        .collect();
    format!("[shaped: {}]", lines.join("; "))
}
