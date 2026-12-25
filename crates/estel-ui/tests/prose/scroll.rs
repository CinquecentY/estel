//! A big folder open as one page: what a frame lays out while the page is
//! scrolled from the top to the end and back.

use std::time::Duration;

use estel_ui::prose::typography::ParagraphStyle;
use estel_ui::theme::ThemeName;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{ScrollDelta, point, px};

use super::common::generate_scenes;
use super::page::Page;

const SCENES: usize = 120;
const WORDS: usize = 1_000;
const STEP: f32 = 700.0;

/// What one frame left behind, read from the page.
struct After {
    heights: Vec<f64>,
    scroll_top: f64,
    total: f64,
    materialized: std::ops::Range<usize>,
    reach: std::ops::Range<usize>,
    cached: usize,
    in_reach_blocks: usize,
    rows: Vec<(usize, Option<usize>, std::ops::Range<usize>, f32)>,
}

fn look(page: &Page) -> After {
    page.view.read_with(&page.cx, |window, _| {
        let session = window.session();
        let multibuffer = session.multibuffer();
        let materialized = window.prose().last_work().materialized.clone();
        let blocks_in = |range: std::ops::Range<usize>| -> usize {
            range
                .filter_map(|slot| session.store().get(multibuffer.slots()[slot].doc))
                .map(|open| open.doc.blocks.len())
                .sum()
        };
        After {
            heights: (0..multibuffer.slots().len())
                .map(|slot| multibuffer.height(slot))
                .collect(),
            scroll_top: multibuffer.scroll_top(),
            total: multibuffer.total_height(),
            reach: multibuffer.materialize_range(),
            cached: window.prose().cached_blocks(),
            in_reach_blocks: blocks_in(materialized.clone()),
            materialized,
            rows: window
                .prose()
                .rows()
                .iter()
                .map(|row| (row.scene, row.block, row.range.clone(), row.y))
                .collect(),
        }
    })
}

fn step(page: &mut Page, delta: f32) {
    page.with_window(|window, cx| {
        window.scroll(
            "prose-editor",
            ScrollDelta::Pixels(point(px(0.0), px(delta))),
            cx,
        );
    });
}

#[test]
fn a_big_folder_is_laid_out_a_few_scenes_at_a_time_and_nothing_jumps() {
    let files = generate_scenes(SCENES, WORDS, 7);
    let mut page = Page::open(&files, ThemeName::SlateDark, ParagraphStyle::WebSerialBlock);
    let mut times: Vec<Duration> = Vec::new();
    let mut most_scenes = 0;
    let mut most_shaped = 0;

    for direction in [-STEP, STEP] {
        let mut moved_since_edge = 0;
        loop {
            let before = look(&page);
            page.view
                .update(&mut page.cx, |window, _| window.reset_prose_totals());
            step(&mut page, direction);
            let totals = page
                .view
                .read_with(&page.cx, |window, _| window.prose().totals().clone());
            times.push(totals.slowest);
            let after = look(&page);

            // Only the scenes just laid out may have changed their height.
            for (slot, (was, now)) in before.heights.iter().zip(&after.heights).enumerate() {
                if (was - now).abs() > 0.001 {
                    assert!(
                        after.materialized.contains(&slot),
                        "scene {slot} changed height without being laid out"
                    );
                }
            }
            // A frame lays out only what is within reach of the window.
            assert!(
                after.materialized == after.reach || after.materialized.start >= after.reach.start,
                "{:?} against {:?}",
                after.materialized,
                after.reach
            );
            most_scenes = most_scenes.max(totals.most_scenes_in_a_frame);
            most_shaped = most_shaped.max(totals.most_blocks_in_a_frame);
            assert!(
                after.cached <= after.in_reach_blocks,
                "{} layouts kept for {} blocks in reach",
                after.cached,
                after.in_reach_blocks
            );

            // What was on screen stays where the wheel put it, whatever was
            // measured above it in the meantime.
            let moved = (after.scroll_top - before.scroll_top) as f32;
            for (scene, block, range, y) in &before.rows {
                let found = after
                    .rows
                    .iter()
                    .find(|row| row.0 == *scene && row.1 == *block && row.2 == *range);
                if let Some(row) = found {
                    assert!(
                        (row.3 - (y - moved)).abs() < 0.5,
                        "a row of scene {scene} was at {y}, moved by {moved}, and is at {}",
                        row.3
                    );
                }
            }
            let corrections: f64 = before
                .heights
                .iter()
                .zip(&after.heights)
                .map(|(was, now)| (was - now).abs())
                .sum();
            assert!(
                (after.total - before.total).abs() <= corrections + 0.01,
                "the page's height went from {} to {} by more than the scenes just laid out",
                before.total,
                after.total
            );

            if (after.scroll_top - before.scroll_top).abs() < 0.001 {
                moved_since_edge += 1;
                if moved_since_edge > 2 {
                    break;
                }
            } else {
                moved_since_edge = 0;
            }
        }
    }
    assert!(look(&page).scroll_top < 0.001, "back at the top");

    times.sort();
    let at = |fraction: f64| times[((times.len() - 1) as f64 * fraction) as usize];
    println!(
        "{} steps; layout of the slowest frame in a step: worst {:?}, 99th percentile {:?}, \
         median {:?}; most scenes ready in one frame {most_scenes}; most blocks shaped in one \
         frame {most_shaped}",
        times.len(),
        times[times.len() - 1],
        at(0.99),
        at(0.5)
    );
}
