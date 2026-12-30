//! What the screen reader is told of the selection: where its two ends are
//! among the rows on the screen.

use std::rc::Rc;

use estel_ui::prose::accessibility::{TextPlace, run_of, selection_ends};
use estel_ui::prose::flow::{SceneLayout, layout_scene};
use estel_ui::prose::frame::{FrameBuilder, FrameRows};
use estel_ui::prose::layout::{LayoutContext, layout_block};
use estel_ui::prose::nav::Pos;
use estel_ui::prose::place::Selection;
use estel_ui::prose::typography::{ParagraphStyle, Typography};
use estel_ui::theme::{Theme, ThemeName};

use super::common::{blocks_of, text_system};

const COLUMN: f32 = 700.0;

/// Twenty one-row paragraphs, set so that the pane shows only a few of them:
/// the first ones are above it and the last ones are below it.
fn middle_of_a_scene(markdown: &str) -> FrameRows {
    let system = text_system();
    let theme = Theme::new(ThemeName::SlateDark);
    let ctx = LayoutContext {
        text: &system,
        typography: &Typography::STANDARD,
        family: estel_ui::prose::layout::PROSE_FONT,
        style: ParagraphStyle::WebSerialBlock,
        theme: &theme,
        column: COLUMN,
        notes: estel_ui::prose::notes::Notes::OFF,
    };
    let mut builder = FrameBuilder::new(&ctx, 900.0, 200.0);
    let blocks = blocks_of(markdown)
        .iter()
        .map(|block| Rc::new(layout_block(block, &ctx)))
        .collect();
    let scene: SceneLayout = layout_scene(blocks, true, false, "Scene", &ctx);
    builder.add_scene(0, -300.0, &scene);
    builder.finish()
}

fn text() -> String {
    (0..20)
        .map(|n| format!("Paragraph {n} caf\u{e9} cr\u{e8}me.\n"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn block_of_row(frame: &FrameRows, row: usize) -> usize {
    frame.rows()[row].block.expect("a text row")
}

fn selection(anchor: Pos, head: Pos) -> Selection<Pos> {
    Selection { anchor, head }
}

#[test]
fn both_ends_on_the_screen_are_named_by_their_row_and_character() {
    let frame = middle_of_a_scene(&text());
    let first = block_of_row(&frame, 0);
    let ends = selection_ends(
        &frame,
        selection(Pos::at(0, first, 3), Pos::at(0, first + 1, 5)),
    )
    .expect("both ends are on the screen");
    assert_eq!(
        ends.0,
        TextPlace {
            row: 0,
            character: 3
        }
    );
    assert_eq!(
        ends.1,
        TextPlace {
            row: 1,
            character: 5
        }
    );
}

#[test]
fn a_letter_with_its_accent_is_one_character_and_not_two_bytes() {
    let frame = middle_of_a_scene(&text());
    let block = block_of_row(&frame, 0);
    let line = frame.text(0).to_owned();
    let after_cafe = line.find("cr").expect("a word") - 1;
    assert!(after_cafe > line.find('\u{e9}').expect("an accent"));
    let ends = selection_ends(
        &frame,
        selection(Pos::at(0, block, 0), Pos::at(0, block, after_cafe)),
    )
    .expect("on the screen");
    assert_eq!(ends.1.character, line[..after_cafe].chars().count());
    assert!(ends.1.character < after_cafe);
}

#[test]
fn an_end_above_the_rows_is_put_at_the_start_of_the_first_row() {
    let frame = middle_of_a_scene(&text());
    let inside = block_of_row(&frame, 1);
    let ends = selection_ends(&frame, selection(Pos::at(0, 0, 4), Pos::at(0, inside, 2)))
        .expect("one end is on the screen");
    assert_eq!(
        ends.0,
        TextPlace {
            row: 0,
            character: 0
        }
    );
    assert_eq!(
        ends.1,
        TextPlace {
            row: 1,
            character: 2
        }
    );
}

#[test]
fn an_end_below_the_rows_is_put_at_the_end_of_the_last_row() {
    let frame = middle_of_a_scene(&text());
    let last = frame.rows().len() - 1;
    let inside = block_of_row(&frame, 1);
    let ends = selection_ends(&frame, selection(Pos::at(0, inside, 2), Pos::at(0, 19, 4)))
        .expect("one end is on the screen");
    assert_eq!(
        ends.0,
        TextPlace {
            row: 1,
            character: 2
        }
    );
    assert_eq!(ends.1.row, last);
    assert_eq!(ends.1.character, frame.text(last).chars().count());
}

#[test]
fn a_selection_that_runs_over_the_whole_screen_is_named_from_its_first_to_its_last_row() {
    let frame = middle_of_a_scene(&text());
    let last = frame.rows().len() - 1;
    let ends = selection_ends(&frame, selection(Pos::at(0, 0, 0), Pos::at(0, 19, 4)))
        .expect("it covers the screen");
    assert_eq!(
        ends.0,
        TextPlace {
            row: 0,
            character: 0
        }
    );
    assert_eq!(ends.1.row, last);
}

#[test]
fn two_ends_off_the_screen_on_the_same_side_say_nothing() {
    let frame = middle_of_a_scene(&text());
    assert_eq!(
        selection_ends(&frame, selection(Pos::at(0, 0, 1), Pos::at(0, 1, 2))),
        None,
        "both above"
    );
    assert_eq!(
        selection_ends(&frame, selection(Pos::at(0, 18, 1), Pos::at(0, 19, 2))),
        None,
        "both below"
    );
}

#[test]
fn a_caret_is_a_selection_with_the_same_place_at_both_ends() {
    let frame = middle_of_a_scene(&text());
    let block = block_of_row(&frame, 2);
    let at = Pos::at(0, block, 6);
    let ends = selection_ends(&frame, selection(at, at)).expect("on the screen");
    assert_eq!(ends.0, ends.1);
    assert_eq!(
        ends.0,
        TextPlace {
            row: 2,
            character: 6
        }
    );
}

#[test]
fn an_empty_screen_says_nothing() {
    let frame = FrameRows::default();
    assert_eq!(
        selection_ends(&frame, selection(Pos::at(0, 0, 0), Pos::at(0, 0, 1))),
        None
    );
}

#[test]
fn a_character_of_a_long_row_is_named_by_its_run_and_its_place_in_the_run() {
    assert_eq!(run_of(0), (0, 0));
    assert_eq!(run_of(254), (0, 254));
    assert_eq!(run_of(255), (1, 0));
    assert_eq!(run_of(600), (2, 90));
    // Every character of a long row has exactly one name and the names run in order.
    let names: Vec<(usize, usize)> = (0..1000).map(run_of).collect();
    assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
}
