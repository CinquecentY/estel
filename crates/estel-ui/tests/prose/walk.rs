//! Walking over generated pages. Hand-picked cases miss what a writer's text
//! can hold, so this sets pages from words that ligate, accents, quotes,
//! dashes and joined emoji, presses thousands of keys on them, and checks
//! what has to be true after every one. The seeds are fixed; a failure prints
//! the seed, the step and the keys so far.

use estel_core::grapheme_starts;
use estel_ui::prose::geometry::RowPoints;
use estel_ui::prose::layout::{LayoutContext, layout_block};
use estel_ui::prose::typography::{ParagraphStyle, Typography};
use estel_ui::theme::{Theme, ThemeName};

use super::caret::{ends, head, key, open};
use super::common::{Lcg, blocks_of, text_system};
use super::page::Page;

const SEEDS: [u64; 4] = [11, 12, 13, 14];
const STEPS: usize = 150;

const WORDS: [&str; 24] = [
    "office",
    "coffee",
    "difficult",
    "fine",
    "affluent",
    "shuffle",
    "the",
    "lantern",
    "caf\u{e9}",
    "cre\u{300}me",
    "road",
    "\"quoted\"",
    "dash\u{2014}word",
    "a",
    "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}",
    "remembered",
    "river,",
    "fifty-five",
    "ffi",
    "fl",
    "stone.",
    "(brackets)",
    "x",
    "waffles",
];

const KEYS: [(&str, bool); 28] = [
    ("left", false),
    ("right", false),
    ("ctrl-left", false),
    ("ctrl-right", false),
    ("home", false),
    ("end", false),
    ("ctrl-up", false),
    ("ctrl-down", false),
    ("up", true),
    ("down", true),
    ("pageup", true),
    ("pagedown", true),
    ("ctrl-home", false),
    ("ctrl-end", false),
    ("shift-left", false),
    ("shift-right", false),
    ("ctrl-shift-left", false),
    ("ctrl-shift-right", false),
    ("shift-home", false),
    ("shift-end", false),
    ("ctrl-shift-up", false),
    ("ctrl-shift-down", false),
    ("shift-up", true),
    ("shift-down", true),
    ("shift-pageup", true),
    ("shift-pagedown", true),
    ("ctrl-shift-home", false),
    ("ctrl-shift-end", false),
];

fn sentence(random: &mut Lcg, count: usize) -> String {
    (0..count)
        .map(|_| WORDS[random.next(WORDS.len())])
        .collect::<Vec<_>>()
        .join(" ")
}

fn scenes(seed: u64) -> Vec<(String, String)> {
    let mut random = Lcg(seed);
    (0..4)
        .map(|scene| {
            let mut text = String::new();
            for block in 0..(8 + random.next(10)) {
                match block % 7 {
                    2 => text.push_str(&format!("## {}\n\n", sentence(&mut random, 3))),
                    4 => text.push_str(&format!("> {}\n\n", sentence(&mut random, 30))),
                    _ => {
                        let words = 2 + random.next(60);
                        text.push_str(&format!("{}\n\n", sentence(&mut random, words)));
                    }
                }
            }
            if scene == 2 {
                text.push_str("---\n\nAfter the break.\n");
            }
            (format!("s{scene}.md"), text)
        })
        .collect()
}

/// Whether `byte` of the text of the block is a place for a caret.
fn on_a_boundary(page: &Page, at: (usize, usize, usize)) -> bool {
    page.view.read_with(&page.cx, |window, cx| {
        let session = window.session().read(cx);
        let slots = window.prose().read(cx).page().slots();
        let text = session
            .store()
            .get(slots[at.0].doc)
            .expect("an open scene")
            .doc
            .blocks[at.1]
            .text()
            .to_owned();
        at.2 == 0 || at.2 == text.len() || grapheme_starts(&text).contains(&at.2)
    })
}

fn on_screen(page: &Page) -> bool {
    let (scene, block, byte) = head(page);
    page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).rows().iter().any(|row| {
            row.scene == scene
                && row.block == Some(block)
                && row.range.start <= byte
                && byte <= row.range.end
        })
    })
}

/// The bytes the page itself holds for the two ends, before any reading
/// back rounds them to a boundary.
fn held(page: &Page) -> (usize, usize) {
    page.view.read_with(&page.cx, |window, cx| {
        let selection = window.prose().read(cx).selection().expect("a selection");
        (selection.anchor.byte, selection.head.byte)
    })
}

/// Whether some row on the screen of the head's block ends at its byte.
fn at_a_row_end(page: &Page) -> bool {
    let (scene, block, byte) = head(page);
    page.view.read_with(&page.cx, |window, cx| {
        window
            .prose()
            .read(cx)
            .rows()
            .iter()
            .any(|row| row.scene == scene && row.block == Some(block) && row.range.end == byte)
    })
}

fn goal(page: &Page) -> Option<f32> {
    page.view
        .read_with(&page.cx, |window, cx| window.prose().read(cx).goal_x())
}

#[test]
fn every_key_on_generated_pages_leaves_the_caret_on_a_grapheme_boundary_on_the_screen() {
    for seed in SEEDS {
        let mut page = open(&scenes(seed));
        let mut random = Lcg(seed * 7919);
        let mut pressed: Vec<&str> = Vec::new();
        for step in 0..STEPS {
            let (typed, vertical) = KEYS[random.next(KEYS.len())];
            pressed.push(typed);
            let before = ends(&page);
            key(&mut page, typed);
            let now = ends(&page);
            let context = format!("seed {seed}, step {step}, keys {pressed:?}");
            assert!(
                on_a_boundary(&page, now.head),
                "head off a boundary: {context}"
            );
            assert!(
                on_a_boundary(&page, now.anchor),
                "anchor off a boundary: {context}"
            );
            assert_eq!(
                held(&page),
                (now.anchor.2, now.head.2),
                "the page holds a byte that is not a boundary: {context}"
            );
            assert!(on_screen(&page), "the head is not on the screen: {context}");
            if typed.ends_with("end") && !typed.contains("ctrl") {
                assert!(
                    at_a_row_end(&page),
                    "End is not at the end of a row: {context}"
                );
            }
            if !typed.contains("shift") {
                assert_eq!(
                    now.anchor, now.head,
                    "a plain key leaves a selection: {context}"
                );
                if before.anchor == before.head && now.head == before.head {
                    assert_eq!(
                        now, before,
                        "a key that moved nothing changed something: {context}"
                    );
                }
            } else {
                assert_eq!(
                    now.anchor, before.anchor,
                    "a shifted key moved the anchor: {context}"
                );
            }
            if !vertical && now.head != before.head {
                assert_eq!(
                    goal(&page),
                    None,
                    "the column outlived a sideways key: {context}"
                );
            }
        }
    }
}

#[test]
fn right_then_left_inside_a_block_comes_back_to_where_it_was() {
    for seed in SEEDS {
        let mut page = open(&scenes(seed));
        let mut random = Lcg(seed * 31);
        for _ in 0..120 {
            let (typed, _) = KEYS[random.next(14)];
            key(&mut page, typed);
            let before = head(&page);
            key(&mut page, "right");
            let after = head(&page);
            if after.0 == before.0 && after.1 == before.1 && after.2 != before.2 {
                key(&mut page, "left");
                assert_eq!(head(&page), before, "seed {seed}, after {typed}");
            }
        }
    }
}

#[test]
fn every_grapheme_boundary_of_every_row_has_a_place_and_the_places_never_run_backwards() {
    let system = text_system();
    let theme = Theme::new(ThemeName::SlateDark);
    let ctx = LayoutContext {
        text: &system,
        typography: &Typography::STANDARD,
        family: estel_ui::prose::layout::PROSE_FONT,
        style: ParagraphStyle::WebSerialBlock,
        theme: &theme,
        column: 420.0,
        notes: estel_ui::prose::notes::Notes::OFF,
    };
    let mut rows_seen = 0;
    let mut ligatures_seen = 0;
    for seed in SEEDS {
        for (_, text) in scenes(seed) {
            for block in blocks_of(&text) {
                let layout = layout_block(&block, &ctx);
                for row in &layout.rows {
                    let points = RowPoints::new(row);
                    let mut last = f32::MIN;
                    let mut boundaries: Vec<usize> = std::iter::once(row.range.start)
                        .chain(
                            grapheme_starts(&row.text)
                                .into_iter()
                                .map(|start| row.range.start + start),
                        )
                        .filter(|byte| *byte <= row.range.end)
                        .collect();
                    boundaries.push(row.range.end);
                    boundaries.dedup();
                    for byte in boundaries {
                        let x = points.caret_x(byte, 420.0);
                        assert!(
                            x.is_finite(),
                            "seed {seed}: no place at {byte} in {:?}",
                            row.text
                        );
                        assert!(
                            x + 0.01 >= last,
                            "seed {seed}: the place ran back at {byte} in {:?}: {x} after {last}",
                            row.text
                        );
                        last = x;
                    }
                    rows_seen += 1;
                    for word in ["ffi", "office", "coffee", "waffles"] {
                        if let Some(at) = row.text.find(word) {
                            let xs: Vec<f32> = (0..=word.len())
                                .map(|k| points.caret_x(row.range.start + at + k, 420.0))
                                .collect();
                            ligatures_seen += 1;
                            for pair in xs.windows(2) {
                                assert!(
                                    pair[1] > pair[0],
                                    "seed {seed}: two places of {word:?} coincide in {:?}: {xs:?}",
                                    row.text
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(rows_seen > 100, "{rows_seen} rows");
    assert!(ligatures_seen > 10, "{ligatures_seen} ligature words");
}
