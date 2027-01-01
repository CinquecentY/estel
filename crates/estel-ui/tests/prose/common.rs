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

thread_local! {
    /// Whether this thread is running a case of `Cases`, whose panics are
    /// caught and reported at the end rather than printed one by one.
    static COLLECTING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The text a panic was raised with.
pub fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| {
            payload
                .downcast_ref::<&str>()
                .map(|text| (*text).to_owned())
        })
        .unwrap_or_else(|| "a panic without a message".to_owned())
}

/// How many failures a report shows in full.
const SHOWN_IN_FULL: usize = 12;

/// How much of one failure a report shows.
const LONGEST_FAILURE: usize = 2_500;

/// Many cases of one test, each of which may fail without stopping the rest.
///
/// A case that fails (by returning an error or by panicking, as an assertion
/// does) is written down, and `finish` fails the test once, at the end, with
/// how many cases were checked, how many failed, the first few failures in
/// full and a count of each kind of failure. A run in which every case
/// passes shows nothing.
pub struct Cases {
    checked: usize,
    failures: Vec<(String, String)>,
    finished: bool,
}

impl Drop for Cases {
    /// A run of cases that is not finished never reports its failures, so a
    /// test that forgets `finish` fails here (unless it is panicking anyway).
    fn drop(&mut self) {
        assert!(
            self.finished || std::thread::panicking(),
            "a run of cases was dropped without `finish`: {} cases checked, {} failed",
            self.checked,
            self.failures.len()
        );
    }
}

impl Cases {
    pub fn new() -> Self {
        static HOOK: std::sync::Once = std::sync::Once::new();
        HOOK.call_once(|| {
            let previous = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                if !COLLECTING.with(std::cell::Cell::get) {
                    previous(info);
                }
            }));
        });
        Self {
            checked: 0,
            failures: Vec::new(),
            finished: false,
        }
    }

    /// Runs one case. `context` says which case it was, and is only built if
    /// the case fails. The value of a case that passed is returned.
    pub fn case<T>(
        &mut self,
        context: impl FnOnce() -> String,
        body: impl FnOnce() -> Result<T, String>,
    ) -> Option<T> {
        self.checked += 1;
        COLLECTING.with(|collecting| collecting.set(true));
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(body));
        COLLECTING.with(|collecting| collecting.set(false));
        let wrong: String = match outcome {
            Ok(Ok(value)) => return Some(value),
            Ok(Err(wrong)) => wrong,
            Err(payload) => panic_message(payload.as_ref()),
        };
        let kind = kind_of(&wrong);
        let context = context();
        let mut text = if context.is_empty() {
            wrong
        } else {
            format!("{context}: {wrong}")
        };
        if text.len() > LONGEST_FAILURE {
            let mut end = LONGEST_FAILURE;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            text.truncate(end);
            text.push_str(" ...");
        }
        self.failures.push((kind, text));
        None
    }

    /// A case that asserts and returns nothing.
    pub fn assert(&mut self, context: impl FnOnce() -> String, body: impl FnOnce()) {
        self.case(context, || {
            body();
            Ok(())
        });
    }

    /// Fails the test if any case failed, or if no case was checked at all.
    pub fn finish(mut self, test: &str) {
        self.finished = true;
        // A wide run lists every failure.
        let shown = if std::env::var("ESTEL_WIDE_SEEDS").is_ok() {
            usize::MAX
        } else {
            SHOWN_IN_FULL
        };
        assert!(self.checked > 0, "{test}: no case was checked");
        if self.failures.is_empty() {
            return;
        }
        let mut report = format!(
            "{test}: {} cases checked, {} failed.\n\nThe first {} failures:\n",
            self.checked,
            self.failures.len(),
            self.failures.len().min(shown)
        );
        for (at, (_, text)) in self.failures.iter().take(shown).enumerate() {
            report.push_str(&format!("\n{}. {text}\n", at + 1));
        }
        let mut kinds: Vec<(&str, usize)> = Vec::new();
        for (kind, _) in &self.failures {
            match kinds.iter_mut().find(|(known, _)| known == kind) {
                Some((_, count)) => *count += 1,
                None => kinds.push((kind, 1)),
            }
        }
        kinds.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
        report.push_str("\nKinds of failure, with how many cases:\n");
        for (kind, count) in kinds {
            report.push_str(&format!("  {count:>6}  {kind}\n"));
        }
        panic!("{report}");
    }
}

/// What kind of failure a message is: its first line, with the numbers, the
/// quoted texts and the lists in it left out, cut short.
fn kind_of(message: &str) -> String {
    let first = message.lines().next().unwrap_or_default();
    let mut kind = String::new();
    let mut chars = first.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                while let Some(inner) = chars.next() {
                    match inner {
                        '\\' => {
                            chars.next();
                        }
                        '"' => break,
                        _ => {}
                    }
                }
                kind.push_str("\"..\"");
            }
            '[' => {
                let mut depth = 1;
                for inner in chars.by_ref() {
                    depth += i32::from(inner == '[') - i32::from(inner == ']');
                    if depth == 0 {
                        break;
                    }
                }
                kind.push_str("[..]");
            }
            digit
                if digit.is_ascii_digit()
                    || (digit == '-' && chars.peek().is_some_and(char::is_ascii_digit)) =>
            {
                while chars
                    .peek()
                    .is_some_and(|next| next.is_ascii_digit() || *next == '.')
                {
                    chars.next();
                }
                kind.push('N');
            }
            _ => kind.push(c),
        }
    }
    kind.chars().take(110).collect()
}

#[test]
fn a_run_of_cases_goes_on_after_a_failure_and_fails_once_at_the_end() {
    let mut passing = Cases::new();
    passing.assert(String::new, || assert_eq!(1 + 1, 2));
    passing.finish("passing");

    let mut cases = Cases::new();
    for n in 0..20 {
        cases.assert(
            || format!("case {n}"),
            || {
                assert!(n % 4 != 0, "a multiple of four, {n}");
                if n == 7 {
                    panic!("seven");
                }
            },
        );
    }
    cases.case(String::new, || Err::<(), _>("an error, 9".to_owned()));
    let report = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cases.finish("many")))
        .expect_err("a failed case fails the test");
    let report = panic_message(report.as_ref());
    assert!(report.contains("21 cases checked, 7 failed"), "{report}");
    assert!(
        report.contains("case 16: a multiple of four, 16"),
        "{report}"
    );
    assert!(report.contains("case 7: seven"), "{report}");
    assert!(
        report.contains("      5  a multiple of four, N"),
        "{report}"
    );
}

#[test]
fn a_run_of_cases_that_is_dropped_without_finish_or_has_no_case_fails() {
    let forgotten = std::panic::catch_unwind(|| {
        let mut cases = Cases::new();
        cases.assert(String::new, || panic!("a failing case"));
    });
    let message = panic_message(forgotten.expect_err("not finished").as_ref());
    assert!(message.contains("without `finish`"), "{message}");

    let forgotten = std::panic::catch_unwind(|| {
        let mut cases = Cases::new();
        cases.assert(String::new, || ());
    });
    assert!(forgotten.is_err(), "not finished, though every case passed");

    let empty = std::panic::catch_unwind(|| Cases::new().finish("empty"));
    let message = panic_message(empty.expect_err("no case").as_ref());
    assert!(message.contains("no case was checked"), "{message}");
}

/// Makes the window of `page` the active one, as the platform does when the
/// writer clicks it, and lets the change reach the page.
pub fn activate(page: &mut super::page::Page) {
    page.with_window(|window, _| window.activate_window());
    page.cx.run_until_parked();
    page.frame();
}

/// Moves the focus to the page the way keyboard traversal does: from
/// nowhere, after a key, in an active window.
pub fn traverse(page: &mut super::page::Page) {
    use gpui_kit::test::TestWindowExt;
    activate(page);
    page.with_window(|window, cx| window.press("escape", cx));
    page.with_window(|window, cx| window.blur(cx));
    tab_to_page(page);
}

/// Presses `Tab` from where the focus is until the page has it: the title
/// bar's two buttons come before it.
pub fn tab_to_page(page: &mut super::page::Page) {
    use gpui_kit::test::TestWindowExt;
    for _ in 0..4 {
        page.with_window(|window, cx| window.press("tab", cx));
        page.frame();
        if page.with_window(|window, _| window.find("prose-editor").focused()) == Some(true) {
            return;
        }
    }
    panic!("Tab never reached the page");
}
