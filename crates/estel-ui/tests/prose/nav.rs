//! The rules of caret movement and selection, on a page of rows of fixed
//! width, so they hold on any machine whatever fonts it has.

use std::ops::Range;

use estel_ui::prose::nav::{
    self, Moved, Page, Pos, Step, apply, block_at, grow, page_end, page_start, select_all, word_at,
};
use estel_ui::prose::place::Selection;

use super::common::Lcg;

const CHAR: f32 = 10.0;
const ROW: f32 = 20.0;
const GAP: f32 = 8.0;
const DIVIDER: f32 = 30.0;

/// A block of the fake page: its text, or a scene break.
#[derive(Clone)]
struct Fake {
    text: String,
    is_break: bool,
}

/// Scenes of blocks of ASCII text drawn in rows of `cols` characters of
/// `CHAR` pixels, cut after `cols` characters or at a `\n`.
struct Rows {
    scenes: Vec<Vec<Fake>>,
    cols: usize,
}

fn rows(scenes: &[&[&str]], cols: usize) -> Rows {
    Rows {
        scenes: scenes
            .iter()
            .map(|scene| {
                scene
                    .iter()
                    .map(|&text| {
                        if text == "---" {
                            Fake {
                                text: String::new(),
                                is_break: true,
                            }
                        } else {
                            Fake {
                                text: text.to_owned(),
                                is_break: false,
                            }
                        }
                    })
                    .collect()
            })
            .collect(),
        cols,
    }
}

impl Rows {
    fn block(&self, scene: usize, block: usize) -> &Fake {
        &self.scenes[scene][block]
    }

    fn rows_in(&self, scene: usize, block: usize) -> Vec<Range<usize>> {
        let text = &self.block(scene, block).text;
        let mut rows = Vec::new();
        let mut start = 0;
        for line in text.split('\n') {
            let mut at = 0;
            loop {
                let end = (at + self.cols).min(line.len());
                rows.push(start + at..start + end);
                at = end;
                if at >= line.len() {
                    break;
                }
            }
            start += line.len() + 1;
        }
        rows
    }

    fn block_height(&self, scene: usize, block: usize) -> f32 {
        self.rows_in(scene, block).len() as f32 * ROW + GAP
    }
}

impl Page for Rows {
    fn scene_count(&self) -> usize {
        self.scenes.len()
    }

    fn block_count(&self, scene: usize) -> usize {
        self.scenes[scene].len()
    }

    fn text(&self, scene: usize, block: usize) -> &str {
        &self.block(scene, block).text
    }

    fn rows(&self, scene: usize, block: usize) -> Vec<Range<usize>> {
        self.rows_in(scene, block)
    }

    fn caret_x(&self, scene: usize, block: usize, row: usize, byte: usize) -> f32 {
        (byte - self.rows_in(scene, block)[row].start) as f32 * CHAR
    }

    fn byte_at(&self, scene: usize, block: usize, row: usize, x: f32) -> usize {
        let range = self.rows_in(scene, block)[row].clone();
        range.start + ((x / CHAR).round().max(0.0) as usize).min(range.len())
    }

    fn row_top(&self, scene: usize, block: usize, row: usize) -> f32 {
        let before: f32 = (0..block).map(|b| self.block_height(scene, b)).sum();
        before + row as f32 * ROW
    }

    fn row_height(&self, _: usize, _: usize, _: usize) -> f32 {
        ROW
    }

    fn scene_height(&self, scene: usize) -> f32 {
        let blocks: f32 = (0..self.block_count(scene))
            .map(|b| self.block_height(scene, b))
            .sum();
        blocks + DIVIDER
    }

    fn is_break(&self, scene: usize, block: usize) -> bool {
        self.block(scene, block).is_break
    }
}

fn at(scene: usize, block: usize, byte: usize) -> Pos {
    Pos::at(scene, block, byte)
}

fn caret(pos: Pos) -> Selection<Pos> {
    Selection::caret(pos)
}

const PAGE: f32 = 100.0;

fn press(page: &Rows, from: Selection<Pos>, step: Step) -> Option<Moved> {
    apply(page, from, None, step, false, PAGE)
}

fn head_after(page: &Rows, from: Pos, step: Step) -> Pos {
    press(page, caret(from), step).map_or(from, |moved| moved.selection.head)
}

/// Three scenes: a paragraph and a heading, a list item and a scene break and
/// a raw-like block with a forced break, and an empty paragraph.
fn story() -> Rows {
    rows(
        &[
            &["alpha beta", "Title"],
            &["one", "---", "raw\nline two"],
            &["", "last words here"],
        ],
        8,
    )
}

#[test]
fn right_and_left_cross_blocks_and_scenes_one_place_at_a_time() {
    let page = story();
    assert_eq!(head_after(&page, at(0, 0, 9), Step::Right), at(0, 0, 10));
    // The end of a block and the start of the next are two places.
    assert_eq!(head_after(&page, at(0, 0, 10), Step::Right), at(0, 1, 0));
    assert_eq!(head_after(&page, at(0, 1, 0), Step::Left), at(0, 0, 10));
    // Across the scene edge: the end of one scene, byte 0 of the next.
    assert_eq!(head_after(&page, at(0, 1, 5), Step::Right), at(1, 0, 0));
    assert_eq!(head_after(&page, at(1, 0, 0), Step::Left), at(0, 1, 5));
    // The scene break is one place that is passed through.
    assert_eq!(head_after(&page, at(1, 0, 3), Step::Right), at(1, 1, 0));
    assert_eq!(head_after(&page, at(1, 1, 0), Step::Right), at(1, 2, 0));
    assert_eq!(head_after(&page, at(1, 2, 0), Step::Left), at(1, 1, 0));
}

#[test]
fn a_scene_without_blocks_is_not_a_place() {
    let mut page = story();
    page.scenes.insert(1, Vec::new());
    assert_eq!(head_after(&page, at(0, 1, 5), Step::Right), at(2, 0, 0));
    assert_eq!(head_after(&page, at(2, 0, 0), Step::Left), at(0, 1, 5));
    assert_eq!(page_start(&page), Some(at(0, 0, 0)));
    let only_empty = rows(&[&[], &[]], 8);
    assert_eq!(page_start(&only_empty), None);
    assert_eq!(page_end(&only_empty), None);
}

#[test]
fn a_key_that_cannot_move_the_head_still_gives_up_a_selection_unless_it_is_extended() {
    let page = story();
    let last = page_end(&page).expect("a last place");
    let selected = Selection {
        anchor: at(0, 0, 2),
        head: last,
    };
    for step in [
        Step::WordEnd,
        Step::ParagraphDown,
        Step::RowDown,
        Step::PageDown,
        Step::SceneOrPageEnd,
        Step::RowEnd,
    ] {
        let moved = apply(&page, selected, None, step, false, PAGE)
            .unwrap_or_else(|| panic!("{step:?} left the selection"));
        assert_eq!(moved.selection, Selection::caret(last), "{step:?}");
        assert!(
            apply(&page, selected, None, step, true, PAGE).is_none(),
            "{step:?} extended"
        );
    }
}

#[test]
fn nothing_changes_where_a_key_would_go_past_either_end_of_the_page() {
    let page = story();
    let first = caret(at(0, 0, 0));
    let last = caret(page_end(&page).expect("a last place"));
    for step in [
        Step::Left,
        Step::WordStart,
        Step::ParagraphUp,
        Step::RowUp,
        Step::PageUp,
        Step::SceneOrPageStart,
    ] {
        for extend in [false, true] {
            assert!(
                apply(&page, first, None, step, extend, PAGE).is_none(),
                "{step:?} {extend}"
            );
        }
    }
    for step in [
        Step::Right,
        Step::WordEnd,
        Step::ParagraphDown,
        Step::RowDown,
        Step::PageDown,
        Step::SceneOrPageEnd,
    ] {
        for extend in [false, true] {
            assert!(
                apply(&page, last, None, step, extend, PAGE).is_none(),
                "{step:?} {extend}"
            );
        }
    }
}

#[test]
fn shift_keeps_the_anchor_and_moves_the_head() {
    let page = story();
    let start = caret(at(0, 0, 2));
    let moved = apply(&page, start, None, Step::Right, true, PAGE).expect("a move");
    assert_eq!(moved.selection.anchor, at(0, 0, 2));
    assert_eq!(moved.selection.head, at(0, 0, 3));
    let again = apply(&page, moved.selection, None, Step::WordEnd, true, PAGE).expect("a move");
    assert_eq!(again.selection.anchor, at(0, 0, 2));
    assert_eq!(again.selection.head, at(0, 0, 5));
}

#[test]
fn left_and_right_collapse_a_selection_and_the_other_keys_move_from_its_head() {
    let page = story();
    let selection = Selection {
        anchor: at(0, 0, 6),
        head: at(0, 0, 2),
    };
    let left = apply(&page, selection, None, Step::Left, false, PAGE).expect("collapsed");
    assert_eq!(left.selection, caret(at(0, 0, 2)));
    let right = apply(&page, selection, None, Step::Right, false, PAGE).expect("collapsed");
    assert_eq!(right.selection, caret(at(0, 0, 6)));
    let end = apply(&page, selection, None, Step::RowEnd, false, PAGE).expect("moved");
    assert_eq!(end.selection.head.byte, 8);
    assert!(end.selection.is_empty());
    // With Shift Left moves the head by one instead.
    let shifted = apply(&page, selection, None, Step::Left, true, PAGE).expect("moved");
    assert_eq!(shifted.selection.head, at(0, 0, 1));
    assert_eq!(shifted.selection.anchor, at(0, 0, 6));
}

#[test]
fn word_keys_stop_at_ends_and_starts_and_cross_into_the_next_block() {
    let page = rows(&[&["one two, \"three\"", "next block"]], 64);
    assert_eq!(head_after(&page, at(0, 0, 0), Step::WordEnd), at(0, 0, 3));
    assert_eq!(head_after(&page, at(0, 0, 3), Step::WordEnd), at(0, 0, 7));
    // Quotes and commas are never stops.
    assert_eq!(head_after(&page, at(0, 0, 7), Step::WordEnd), at(0, 0, 15));
    assert_eq!(head_after(&page, at(0, 0, 15), Step::WordEnd), at(0, 0, 16));
    assert_eq!(head_after(&page, at(0, 0, 16), Step::WordEnd), at(0, 1, 4));
    assert_eq!(
        head_after(&page, at(0, 0, 15), Step::WordStart),
        at(0, 0, 10)
    );
    assert_eq!(
        head_after(&page, at(0, 0, 10), Step::WordStart),
        at(0, 0, 4)
    );
    assert_eq!(head_after(&page, at(0, 0, 4), Step::WordStart), at(0, 0, 0));
    assert_eq!(
        head_after(&page, at(0, 1, 0), Step::WordStart),
        at(0, 0, 10)
    );
}

#[test]
fn home_and_end_go_to_the_ends_of_the_row_and_end_stays_at_the_end_of_a_wrapped_row() {
    let page = rows(&[&["abcdefghijklmnopqrst"]], 8);
    // Rows: 0..8, 8..16, 16..20.
    let end = press(&page, caret(at(0, 0, 3)), Step::RowEnd).expect("moved");
    assert_eq!(
        end.selection.head,
        Pos {
            upstream: true,
            ..at(0, 0, 8)
        }
    );
    let home = press(&page, caret(at(0, 0, 12)), Step::RowStart).expect("moved");
    assert_eq!(home.selection.head, at(0, 0, 8));
    // At the wrap, the upstream place is on the first row and the downstream
    // one on the second.
    let rows = page.rows(0, 0);
    assert_eq!(nav::row_of(&rows, 8, true), 0);
    assert_eq!(nav::row_of(&rows, 8, false), 1);
    let from_end = press(&page, end.selection, Step::RowStart).expect("moved");
    assert_eq!(from_end.selection.head, at(0, 0, 0));
    // Right moves on from the wrap as the next place, belonging to row two.
    let right = press(&page, end.selection, Step::Right).expect("moved");
    assert_eq!(right.selection.head, at(0, 0, 9));
    // The last row ends at the end of the text, with no second row to claim it.
    let last = press(&page, caret(at(0, 0, 17)), Step::RowEnd).expect("moved");
    assert_eq!(last.selection.head, at(0, 0, 20));
}

#[test]
fn up_and_down_land_on_the_side_of_the_row_they_reach() {
    let page = rows(&[&["abcdefghijklmnopqrstuvwxyz"]], 8);
    // From the end of the third row (upstream) up to the same column of the
    // second, which is its end too: the place stays at the end of that row.
    let end_of_third = Pos {
        upstream: true,
        ..at(0, 0, 24)
    };
    let moved = apply(&page, caret(end_of_third), None, Step::RowUp, false, PAGE).expect("up");
    assert_eq!(
        moved.selection.head,
        Pos {
            upstream: true,
            ..at(0, 0, 16)
        }
    );
    let down = apply(&page, caret(at(0, 0, 3)), None, Step::RowDown, false, PAGE).expect("down");
    assert_eq!(down.selection.head, at(0, 0, 11));
    let wide = Pos {
        upstream: false,
        ..at(0, 0, 8)
    };
    let from_start = apply(&page, caret(wide), None, Step::RowDown, false, PAGE).expect("down");
    assert_eq!(from_start.selection.head, at(0, 0, 16));
}

#[test]
fn the_column_is_kept_through_a_short_row_and_forgotten_by_other_keys() {
    let page = rows(&[&["abcdefgh", "ab", "abcdefgh"]], 8);
    let from = caret(at(0, 0, 6));
    let down = apply(&page, from, None, Step::RowDown, false, PAGE).expect("down");
    assert_eq!(down.selection.head, at(0, 1, 2));
    assert_eq!(down.goal_x, Some(60.0));
    let again = apply(
        &page,
        down.selection,
        down.goal_x,
        Step::RowDown,
        false,
        PAGE,
    )
    .expect("down");
    assert_eq!(again.selection.head, at(0, 2, 6));
    assert_eq!(again.goal_x, Some(60.0));
    let sideways = apply(
        &page,
        again.selection,
        again.goal_x,
        Step::Left,
        false,
        PAGE,
    )
    .expect("left");
    assert_eq!(sideways.goal_x, None);
}

#[test]
fn up_on_the_first_row_and_down_on_the_last_do_nothing() {
    let page = rows(&[&["abcdefgh ijkl"]], 8);
    assert!(press(&page, caret(at(0, 0, 3)), Step::RowUp).is_none());
    assert!(press(&page, caret(at(0, 0, 11)), Step::RowDown).is_none());
}

#[test]
fn a_forced_break_ends_a_row_and_its_newline_belongs_to_none() {
    let page = story();
    let rows = page.rows(1, 2);
    assert_eq!(rows, [0..3, 4..12]);
    let down = apply(&page, caret(at(1, 2, 2)), None, Step::RowDown, false, PAGE).expect("down");
    assert_eq!(down.selection.head, at(1, 2, 6));
    let end = press(&page, caret(at(1, 2, 1)), Step::RowEnd).expect("end");
    assert_eq!(end.selection.head, at(1, 2, 3));
}

#[test]
fn paragraph_keys_go_to_block_starts_and_the_end_of_the_page() {
    let page = story();
    assert_eq!(
        head_after(&page, at(0, 0, 4), Step::ParagraphUp),
        at(0, 0, 0)
    );
    assert_eq!(
        head_after(&page, at(0, 0, 0), Step::ParagraphUp),
        at(0, 0, 0)
    );
    assert_eq!(
        head_after(&page, at(0, 1, 0), Step::ParagraphUp),
        at(0, 0, 0)
    );
    assert_eq!(
        head_after(&page, at(1, 0, 0), Step::ParagraphUp),
        at(0, 1, 0)
    );
    assert_eq!(
        head_after(&page, at(0, 0, 4), Step::ParagraphDown),
        at(0, 1, 0)
    );
    assert_eq!(
        head_after(&page, at(0, 1, 2), Step::ParagraphDown),
        at(1, 0, 0)
    );
    let end = page_end(&page).expect("an end");
    assert_eq!(head_after(&page, at(2, 1, 0), Step::ParagraphDown), end);
    assert!(press(&page, caret(end), Step::ParagraphDown).is_none());
}

#[test]
fn ctrl_home_and_ctrl_end_go_to_the_scene_and_then_the_page_by_the_head_place() {
    let page = story();
    let mid = at(1, 2, 5);
    assert_eq!(head_after(&page, mid, Step::SceneOrPageStart), at(1, 0, 0));
    assert_eq!(
        head_after(&page, at(1, 0, 0), Step::SceneOrPageStart),
        at(0, 0, 0)
    );
    assert_eq!(
        head_after(&page, at(0, 0, 0), Step::SceneOrPageStart),
        at(0, 0, 0)
    );
    let scene_end = at(1, 2, 12);
    assert_eq!(head_after(&page, mid, Step::SceneOrPageEnd), scene_end);
    assert_eq!(
        head_after(&page, scene_end, Step::SceneOrPageEnd),
        page_end(&page).expect("an end")
    );
    // With Shift the anchor stays.
    let selection = Selection {
        anchor: mid,
        head: at(1, 0, 0),
    };
    let moved = apply(&page, selection, None, Step::SceneOrPageStart, true, PAGE).expect("moved");
    assert_eq!(moved.selection.anchor, mid);
    assert_eq!(moved.selection.head, at(0, 0, 0));
}

#[test]
fn page_keys_move_about_a_page_and_report_how_far() {
    let blocks: Vec<String> = (0..30).map(|n| format!("block {n}")).collect();
    let refs: Vec<&str> = blocks.iter().map(String::as_str).collect();
    let page = rows(&[&refs], 16);
    let from = caret(at(0, 5, 3));
    let down = apply(&page, from, None, Step::PageDown, false, 100.0).expect("down");
    // 28 pixels a row with its gap: four rows pass 100.
    assert_eq!(down.selection.head, at(0, 9, 3));
    assert_eq!(down.travelled, 112.0);
    assert_eq!(down.goal_x, Some(30.0));
    let up = apply(
        &page,
        down.selection,
        down.goal_x,
        Step::PageUp,
        false,
        100.0,
    )
    .expect("up");
    assert_eq!(up.selection.head, at(0, 5, 3));
    assert_eq!(up.travelled, -112.0);
    // At the ends a page key goes as far as it can, and none past them.
    let near_end = caret(at(0, 28, 1));
    let last = apply(&page, near_end, None, Step::PageDown, false, 1000.0).expect("down");
    assert_eq!(last.selection.head.block, 29);
    assert!(press(&page, last.selection, Step::PageDown).is_none());
    let first = apply(&page, caret(at(0, 1, 1)), None, Step::PageUp, false, 1000.0).expect("up");
    assert_eq!(first.selection.head.block, 0);
    assert!(press(&page, first.selection, Step::PageUp).is_none());
}

#[test]
fn page_keys_cross_scenes_by_the_height_of_the_scenes() {
    let page = rows(&[&["a", "b"], &["c", "d"], &["e"]], 8);
    let down = apply(
        &page,
        caret(at(0, 0, 0)),
        None,
        Step::PageDown,
        false,
        100.0,
    )
    .expect("down");
    // a to b is 28, b to c is 28 plus the divider of 30, c to d is 28 again,
    // which is the first row that passes a page of 100.
    assert_eq!(down.selection.head, at(1, 1, 0));
    assert_eq!(down.travelled, 28.0 + 58.0 + 28.0);
}

#[test]
fn select_all_takes_the_scene_then_the_page_and_then_nothing() {
    let page = story();
    let start = caret(at(1, 2, 5));
    let scene = select_all(&page, start).expect("the scene");
    assert_eq!(scene.anchor, at(1, 0, 0));
    assert_eq!(scene.head, at(1, 2, 12));
    let whole = select_all(&page, scene).expect("the page");
    assert_eq!(whole.anchor, at(0, 0, 0));
    assert_eq!(whole.head, page_end(&page).expect("an end"));
    assert!(select_all(&page, whole).is_none());
    // Selecting the scene backwards counts as the scene too.
    let backwards = Selection {
        anchor: scene.head,
        head: scene.anchor,
    };
    assert_eq!(select_all(&page, backwards), Some(whole));
    // Part of the scene is not the scene.
    let part = Selection {
        anchor: at(1, 0, 1),
        head: at(1, 2, 12),
    };
    assert_eq!(select_all(&page, part), Some(scene));
}

#[test]
fn a_page_of_one_scene_selects_it_once() {
    let page = rows(&[&["only", "scene"]], 8);
    let whole = select_all(&page, caret(at(0, 0, 1))).expect("the page");
    assert_eq!(whole.anchor, at(0, 0, 0));
    assert_eq!(whole.head, at(0, 1, 5));
    assert!(select_all(&page, whole).is_none());
}

#[test]
fn a_double_press_selects_a_word_and_a_triple_press_the_block() {
    let page = rows(&[&["say \"hello, world\" now"]], 64);
    let word = word_at(&page, at(0, 0, 7));
    assert_eq!((word.anchor.byte, word.head.byte), (5, 10));
    let run = word_at(&page, at(0, 0, 10));
    assert_eq!((run.anchor.byte, run.head.byte), (10, 12));
    let block = block_at(&page, at(0, 0, 7));
    assert_eq!((block.anchor.byte, block.head.byte), (0, 22));
}

#[test]
fn a_drag_after_a_double_press_grows_by_words_in_both_directions() {
    let page = rows(&[&["one two three four"]], 64);
    let base = word_at(&page, at(0, 0, 5));
    assert_eq!((base.anchor.byte, base.head.byte), (4, 7));
    let right = grow(&page, base, at(0, 0, 14), false);
    assert_eq!((right.anchor.byte, right.head.byte), (4, 18));
    let left = grow(&page, base, at(0, 0, 1), false);
    assert_eq!((left.anchor.byte, left.head.byte), (7, 0));
    let inside = grow(&page, base, at(0, 0, 5), false);
    assert_eq!(inside, base);
}

#[test]
fn going_down_n_rows_and_up_n_rows_returns_to_the_row_of_a_generated_page() {
    let mut random = Lcg(11);
    for round in 0..40 {
        let blocks: Vec<String> = (0..2 + random.next(6))
            .map(|_| {
                let length = random.next(30);
                (0..length)
                    .map(|i| if i % 7 == 6 { ' ' } else { 'a' })
                    .collect()
            })
            .collect();
        let refs: Vec<&str> = blocks.iter().map(String::as_str).collect();
        let page = rows(&[&refs, &refs], 6 + random.next(5));
        let start_block = random.next(refs.len());
        let start = at(0, start_block, 0);
        // Walk down as far as the page goes, then back as many rows.
        let mut goal = None;
        let mut head = caret(start);
        let mut steps = 0;
        while let Some(moved) = apply(&page, head, goal, Step::RowDown, false, PAGE) {
            head = moved.selection;
            goal = moved.goal_x;
            steps += 1;
        }
        for _ in 0..steps {
            let moved = apply(&page, head, goal, Step::RowUp, false, PAGE)
                .unwrap_or_else(|| panic!("round {round}: up ended early"));
            head = moved.selection;
            goal = moved.goal_x;
        }
        let rows_here = page.rows(0, start_block);
        let start_row = nav::row_of(&rows_here, 0, false);
        let end_row = nav::row_of(
            &page.rows(head.head.scene, head.head.block),
            head.head.byte,
            head.head.upstream,
        );
        assert_eq!(
            (head.head.scene, head.head.block, end_row),
            (0, start_block, start_row),
            "round {round}"
        );
    }
}

#[test]
fn every_key_on_a_generated_page_lands_on_a_place_that_exists() {
    let mut random = Lcg(5);
    let steps = [
        Step::Left,
        Step::Right,
        Step::WordStart,
        Step::WordEnd,
        Step::RowStart,
        Step::RowEnd,
        Step::ParagraphUp,
        Step::ParagraphDown,
        Step::RowUp,
        Step::RowDown,
        Step::PageUp,
        Step::PageDown,
        Step::SceneOrPageStart,
        Step::SceneOrPageEnd,
    ];
    for round in 0..30 {
        let blocks: Vec<String> = (0..1 + random.next(5))
            .map(|_| {
                (0..random.next(40))
                    .map(|i| match (i + random.next(3)) % 9 {
                        0 => ' ',
                        1 => ',',
                        2 => '\n',
                        _ => 'x',
                    })
                    .collect()
            })
            .collect();
        let refs: Vec<&str> = blocks.iter().map(String::as_str).collect();
        let page = rows(&[&refs, &[], &refs], 5 + random.next(6));
        let mut selection = caret(page_start(&page).expect("a start"));
        let mut goal = None;
        for _ in 0..80 {
            let step = steps[random.next(steps.len())];
            let extend = random.next(2) == 0;
            if let Some(moved) = apply(&page, selection, goal, step, extend, PAGE) {
                selection = moved.selection;
                goal = moved.goal_x;
            }
            for place in [selection.anchor, selection.head] {
                assert!(page.block_count(place.scene) > place.block, "round {round}");
                assert!(
                    place.byte <= page.text(place.scene, place.block).len(),
                    "round {round}: {place:?}"
                );
                assert!(
                    page.text(place.scene, place.block)
                        .is_char_boundary(place.byte)
                );
            }
        }
    }
}

fn copied(page: &Rows, from: Pos, to: Pos) -> String {
    estel_ui::prose::copy::selected_text(page, from, to)
}

#[test]
fn copying_part_of_a_block_gives_those_bytes() {
    let page = story();
    assert_eq!(copied(&page, at(0, 0, 2), at(0, 0, 7)), "pha b");
    assert_eq!(copied(&page, at(0, 0, 4), at(0, 0, 4)), "");
    // A reversed order is the caller's: the start comes first.
    assert_eq!(copied(&page, at(0, 0, 7), at(0, 0, 2)), "");
}

#[test]
fn copying_blocks_and_scenes_leaves_one_blank_line_between_them() {
    let page = story();
    assert_eq!(copied(&page, at(0, 0, 6), at(0, 1, 3)), "beta\n\nTit");
    // Across a scene edge, the scene break as its mark, a raw block as its
    // source, and no title or rule of a scene.
    assert_eq!(
        copied(&page, at(0, 1, 2), at(1, 2, 8)),
        "tle\n\none\n\n* * *\n\nraw\nline"
    );
}

#[test]
fn every_block_and_scene_boundary_inside_the_selection_is_one_blank_line() {
    let page = story();
    let whole = copied(&page, at(0, 0, 0), page_end(&page).expect("an end"));
    // The empty block of the last scene is a block with its two boundaries.
    assert_eq!(
        whole,
        "alpha beta\n\nTitle\n\none\n\n* * *\n\nraw\nline two\n\n\n\nlast words here"
    );
    // A selection ending at the start of a block keeps the boundary before it.
    assert_eq!(copied(&page, at(1, 0, 1), at(1, 1, 0)), "ne\n\n");
    assert_eq!(copied(&page, at(1, 1, 0), at(1, 2, 0)), "* * *\n\n");
    assert_eq!(copied(&page, at(1, 2, 4), at(2, 0, 0)), "line two\n\n");
}

#[test]
fn a_selection_from_the_end_of_a_block_to_the_start_of_the_next_copies_the_boundary_alone() {
    let page = story();
    // Two blocks of one scene.
    assert_eq!(copied(&page, at(0, 0, 10), at(0, 1, 0)), "\n\n");
    // Two scenes: the end of one and the start of the next.
    assert_eq!(copied(&page, at(0, 1, 5), at(1, 0, 0)), "\n\n");
    // Equal ends copy nothing, wherever they are.
    for place in [at(0, 0, 10), at(0, 1, 0), at(1, 1, 0), at(2, 0, 0)] {
        assert_eq!(copied(&page, place, place), "");
    }
}

#[test]
fn a_selection_that_starts_or_ends_on_an_empty_block_keeps_its_boundary() {
    let page = story();
    assert_eq!(copied(&page, at(2, 0, 0), at(2, 1, 4)), "\n\nlast");
    assert_eq!(copied(&page, at(1, 2, 4), at(2, 0, 0)), "line two\n\n");
}

#[test]
fn page_keys_through_a_short_row_keep_the_column_and_bring_it_back() {
    let page = rows(&[&["abcdefghijklmnop", "hi", "abcdefghijklmnop"]], 20);
    let from = caret(at(0, 0, 8));
    // A page that is one row high: each press lands on the next row.
    let down = apply(&page, from, None, Step::PageDown, false, ROW).expect("down");
    assert_eq!(down.selection, caret(at(0, 1, 2)), "the short row's end");
    assert_eq!(down.goal_x, Some(8.0 * CHAR), "the column is kept");
    let again = apply(
        &page,
        down.selection,
        down.goal_x,
        Step::PageDown,
        false,
        ROW,
    )
    .expect("down");
    assert_eq!(again.selection, caret(at(0, 2, 8)), "the column came back");
    let up = apply(
        &page,
        again.selection,
        again.goal_x,
        Step::PageUp,
        false,
        ROW,
    )
    .expect("up");
    assert_eq!(up.selection, caret(at(0, 1, 2)));
    let back = apply(&page, up.selection, up.goal_x, Step::PageUp, false, ROW).expect("up");
    assert_eq!(
        back.selection,
        caret(at(0, 0, 8)),
        "and up to where it began"
    );
}
