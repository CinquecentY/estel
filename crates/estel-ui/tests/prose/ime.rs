//! The page as the text input of the window, driven through the toolkit's
//! stand-in for an input method. A real input method is not part of these.

use estel_ui::prose::frame::PaintItem;
use estel_ui::prose::typography::Typography;
use gpui_kit::test::{TestInput, TestWindowExt};
use gpui_kit::{App, AppContext, ElementInputHandler};

use super::caret::{head, key, open};
use super::common::activate;
use super::edit::blocks;
use super::page::Page;

fn with_input<R>(page: &mut Page, body: impl FnOnce(&mut TestInput, &mut App) -> R) -> R {
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    page.with_window(|window, cx| {
        let bounds = window.find("prose-editor").bounds();
        let mut input = TestInput::new(ElementInputHandler::new(bounds, prose), window);
        body(&mut input, cx)
    })
}

fn files() -> Vec<(String, String)> {
    vec![
        (
            "a.md".into(),
            "First paragraph here.\n\nSecond paragraph.\n".into(),
        ),
        ("b.md".into(), "Other scene.\n".into()),
    ]
}

fn steps(page: &Page) -> usize {
    page.view.read_with(&page.cx, |window, cx| {
        window.session().read(cx).history().transactions().len()
    })
}

fn composing(page: &Page) -> bool {
    page.view
        .read_with(&page.cx, |window, cx| window.prose().read(cx).composing())
}

fn saved(page: &Page, name: &str) -> String {
    page.saved(name).unwrap()
}

#[test]
fn a_dead_key_letter_is_plain_typing_and_joins_the_group_of_the_typing_around_it() {
    let mut page = open(&files());
    activate(&mut page);
    with_input(&mut page, |input, cx| {
        input.commit_text("a", cx);
        input.commit_text("\u{ea}", cx);
        input.commit_text("b", cx);
    });
    assert_eq!(blocks(&page, 0)[0], "p:a\u{ea}bFirst paragraph here.");
    assert_eq!(steps(&page), 1);
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0)[0], "p:First paragraph here.");
}

#[test]
fn composing_japanese_marks_the_text_and_leaves_no_step_until_it_is_done() {
    let mut page = open(&files());
    activate(&mut page);
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "\u{306b}", Some(1..1), cx);
        assert_eq!(input.marked_text_range(cx), Some(0..1));
        input.compose_text(None, "\u{306b}\u{307b}", Some(2..2), cx);
        input.compose_text(None, "\u{306b}\u{307b}\u{3093}", Some(3..3), cx);
        assert_eq!(input.marked_text_range(cx), Some(0..3));
        let selected = input.selected_text_range(cx).expect("a selection");
        assert_eq!(selected.range, 3..3);
    });
    assert_eq!(
        blocks(&page, 0)[0],
        "p:\u{306b}\u{307b}\u{3093}First paragraph here."
    );
    assert!(composing(&page));
    assert_eq!(steps(&page), 0, "the states of a composition are no steps");
    assert_eq!(head(&page), (0, 0, 9));
    with_input(&mut page, |input, cx| input.unmark_text(cx));
    assert!(!composing(&page));
    assert_eq!(steps(&page), 1);
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0)[0], "p:First paragraph here.");
    key(&mut page, "ctrl-y");
    assert_eq!(
        blocks(&page, 0)[0],
        "p:\u{306b}\u{307b}\u{3093}First paragraph here."
    );
}

#[test]
fn the_result_of_the_input_method_replaces_the_marked_text_as_one_step() {
    let mut page = open(&files());
    activate(&mut page);
    with_input(&mut page, |input, cx| {
        input.commit_text("x", cx);
        input.compose_text(None, "nihon", Some(5..5), cx);
        input.commit_text("\u{65e5}\u{672c}", cx);
    });
    assert_eq!(
        blocks(&page, 0)[0],
        "p:x\u{65e5}\u{672c}First paragraph here."
    );
    assert!(!composing(&page));
    assert_eq!(steps(&page), 2, "the typing and the composition");
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0)[0], "p:xFirst paragraph here.");
}

#[test]
fn an_empty_composition_gives_back_what_it_replaced_and_records_nothing() {
    let mut page = open(&files());
    activate(&mut page);
    key(
        &mut page,
        "shift-right shift-right shift-right shift-right shift-right",
    );
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "z", Some(1..1), cx);
    });
    assert_eq!(blocks(&page, 0)[0], "p:z paragraph here.");
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "", None, cx)
    });
    assert_eq!(blocks(&page, 0)[0], "p:First paragraph here.");
    assert!(!composing(&page));
    assert_eq!(steps(&page), 0);
    assert_eq!(head(&page), (0, 0, 5));
}

#[test]
fn saving_while_composing_keeps_every_character_and_drops_a_late_result_once() {
    let mut page = open(&files());
    activate(&mut page);
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "\u{306b}\u{307b}\u{3093}", Some(3..3), cx);
    });
    page.save();
    assert!(!composing(&page));
    assert!(saved(&page, "a.md").starts_with("\u{306b}\u{307b}\u{3093}First paragraph here."));
    // The input method then sends the result of what it composed: the same
    // text, which is already there.
    with_input(&mut page, |input, cx| {
        input.commit_text("\u{306b}\u{307b}\u{3093}", cx)
    });
    assert_eq!(
        blocks(&page, 0)[0],
        "p:\u{306b}\u{307b}\u{3093}First paragraph here."
    );
    // The same text typed a second time is typed.
    with_input(&mut page, |input, cx| {
        input.commit_text("\u{306b}\u{307b}\u{3093}", cx)
    });
    assert_eq!(
        blocks(&page, 0)[0],
        "p:\u{306b}\u{307b}\u{3093}\u{306b}\u{307b}\u{3093}First paragraph here."
    );
}

#[test]
fn a_different_text_after_a_finished_composition_is_typed_and_clears_the_record() {
    let mut page = open(&files());
    activate(&mut page);
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "ab", Some(2..2), cx);
    });
    page.save();
    with_input(&mut page, |input, cx| {
        input.commit_text("cd", cx);
        input.commit_text("ab", cx);
    });
    assert_eq!(blocks(&page, 0)[0], "p:abcdabFirst paragraph here.");
}

#[test]
fn a_new_composition_clears_the_record_of_the_late_result() {
    let mut page = open(&files());
    activate(&mut page);
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "ab", Some(2..2), cx);
    });
    page.save();
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "q", Some(1..1), cx);
        input.unmark_text(cx);
        input.commit_text("ab", cx);
    });
    assert_eq!(blocks(&page, 0)[0], "p:abqabFirst paragraph here.");
}

#[test]
fn a_key_action_or_a_click_ends_the_wait_for_a_late_result() {
    use super::pointer::{point_of, press};
    for how in ["a caret key", "a click", "an editing key"] {
        let mut page = open(&files());
        activate(&mut page);
        with_input(&mut page, |input, cx| {
            input.compose_text(None, "ab", Some(2..2), cx);
        });
        page.save();
        match how {
            "a caret key" => key(&mut page, "home"),
            "a click" => {
                let at = point_of(&page, 0, 0, 0);
                press(&mut page, at, 1, gpui_kit::Modifiers::default());
                key(&mut page, "home");
            }
            _ => {
                key(&mut page, "home");
                key(&mut page, "delete");
                key(&mut page, "ctrl-z");
            }
        }
        // The same text, typed now, is typed and not taken for the late result.
        with_input(&mut page, |input, cx| input.commit_text("ab", cx));
        assert_eq!(
            blocks(&page, 0)[0],
            "p:ababFirst paragraph here.",
            "after {how}"
        );
    }
}

#[test]
fn an_editing_key_commits_what_is_composed_before_it_acts() {
    let mut page = open(&files());
    activate(&mut page);
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "ab", Some(2..2), cx);
    });
    key(&mut page, "enter");
    assert!(!composing(&page));
    assert_eq!(blocks(&page, 0)[..2], ["p:ab", "p:First paragraph here."]);
    assert_eq!(
        steps(&page),
        2,
        "the composition is a step, the split another"
    );

    let mut page = open(&files());
    activate(&mut page);
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "ab", Some(2..2), cx);
    });
    key(&mut page, "backspace");
    assert!(!composing(&page));
    assert_eq!(blocks(&page, 0)[0], "p:aFirst paragraph here.");
    assert_eq!(steps(&page), 2);
}

#[test]
fn losing_the_focus_commits_what_is_composed() {
    let mut page = open(&files());
    activate(&mut page);
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "ab", Some(2..2), cx);
    });
    assert!(composing(&page));
    page.with_window(|window, cx| window.blur(cx));
    page.frame();
    assert!(!composing(&page));
    assert_eq!(blocks(&page, 0)[0], "p:abFirst paragraph here.");
    assert_eq!(steps(&page), 1);
}

#[test]
fn the_window_going_inactive_commits_what_is_composed() {
    use gpui_kit::VisualTestContext;
    let mut page = open(&files());
    activate(&mut page);
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "ab", Some(2..2), cx);
    });
    assert!(composing(&page));
    VisualTestContext::from_window(page.handle, &page.cx).deactivate_window();
    page.frame();
    assert!(!composing(&page));
    assert_eq!(blocks(&page, 0)[0], "p:abFirst paragraph here.");
    assert_eq!(steps(&page), 1);
}

#[test]
fn a_press_of_the_pointer_alone_ends_the_wait_for_a_late_result() {
    use super::pointer::{point_of, press};
    let mut page = open(&files());
    activate(&mut page);
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "ab", Some(2..2), cx);
    });
    page.save();
    // Nothing but a press of the pointer comes between the save and the text.
    let at = point_of(&page, 0, 0, 0);
    press(&mut page, at, 1, gpui_kit::Modifiers::default());
    with_input(&mut page, |input, cx| input.commit_text("ab", cx));
    assert_eq!(blocks(&page, 0)[0], "p:ababFirst paragraph here.");
}

#[test]
fn a_scene_jump_while_composing_keeps_the_text_and_moves_the_caret() {
    let mut page = open(&files());
    activate(&mut page);
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "\u{3042}\u{3044}", Some(2..2), cx);
    });
    key(&mut page, "ctrl-down ctrl-down");
    assert!(!composing(&page));
    assert_eq!(
        blocks(&page, 0)[0],
        "p:\u{3042}\u{3044}First paragraph here."
    );
    assert_eq!(head(&page).0, 1);
    assert_eq!(steps(&page), 1);
}

#[test]
fn undo_while_composing_commits_first_and_then_takes_the_composition_back() {
    let mut page = open(&files());
    activate(&mut page);
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "xy", Some(2..2), cx);
    });
    key(&mut page, "ctrl-z");
    assert!(!composing(&page));
    assert_eq!(blocks(&page, 0)[0], "p:First paragraph here.");
}

#[test]
fn a_format_toggled_for_the_next_letters_applies_to_the_composed_text() {
    let mut page = open(&files());
    activate(&mut page);
    key(&mut page, "ctrl-b");
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "\u{3042}", Some(1..1), cx);
        input.unmark_text(cx);
    });
    let marks = page.view.read_with(&page.cx, |window, cx| {
        let slots = window.prose().read(cx).page().slots();
        let doc = window.session().read(cx).store().get(slots[0].doc).unwrap();
        doc.doc.blocks[0].marks().to_vec()
    });
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].range, 0..3);
    // Used up: more text is typed as text after bold is, which takes its
    // format from the letter before it, with nothing pending.
    with_input(&mut page, |input, cx| input.commit_text("z", cx));
    let marks = page.view.read_with(&page.cx, |window, cx| {
        let slots = window.prose().read(cx).page().slots();
        let doc = window.session().read(cx).store().get(slots[0].doc).unwrap();
        doc.doc.blocks[0].marks().to_vec()
    });
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].range, 0..4);
}

#[test]
fn the_composition_underline_is_a_thin_line_under_the_composed_text_only() {
    let mut page = open(&files());
    activate(&mut page);
    let t = Typography::STANDARD;
    let lines = |page: &Page| -> Vec<(f32, f32, f32, f32)> {
        page.view.read_with(&page.cx, |window, cx| {
            window
                .prose()
                .read(cx)
                .paint_items()
                .iter()
                .filter_map(|item| match item {
                    PaintItem::Rect {
                        x,
                        y,
                        width,
                        height,
                        ..
                    } if *height == t.composition_underline_width && *width > t.caret_width => {
                        Some((*x, *y, *width, *height))
                    }
                    _ => None,
                })
                .collect()
        })
    };
    let at_rest = lines(&page);
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "\u{306b}\u{307b}", Some(2..2), cx);
    });
    let under: Vec<_> = lines(&page)
        .into_iter()
        .filter(|line| !at_rest.contains(line))
        .collect();
    assert_eq!(under.len(), 1);
    let rows = page.rows();
    let row = &rows[0];
    assert!(under[0].0 >= row.0 - 0.5, "starts at the row's text");
    assert!(under[0].2 > 10.0 && under[0].2 < row.2 * 100.0);
    // Below the baseline and inside the row's box.
    assert!(under[0].1 > row.1 && under[0].1 + under[0].3 <= row.1 + row.2 + 0.01);
    with_input(&mut page, |input, cx| input.unmark_text(cx));
    assert_eq!(lines(&page), at_rest, "nothing is underlined after");
}

/// The drawn caret bar, in pane coordinates, when one is drawn.
fn drawn_caret(page: &Page) -> Option<(f32, f32, f32, f32)> {
    let t = Typography::STANDARD;
    page.view.read_with(&page.cx, |window, cx| {
        window
            .prose()
            .read(cx)
            .paint_items()
            .iter()
            .find_map(|item| match item {
                PaintItem::Rect {
                    x,
                    y,
                    width,
                    height,
                    ..
                } if *width == t.caret_width => Some((*x, *y, *width, *height)),
                _ => None,
            })
    })
}

/// Where the input method is told the caret is, as the handler of the page
/// answers it for the offset the page itself reports.
fn told_caret(page: &mut Page) -> Option<(f32, f32, f32, f32)> {
    use gpui_kit::EntityInputHandler;
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    page.with_window(|window, cx| {
        let element = window.find("prose-editor").bounds();
        prose.update(cx, |prose, cx| {
            let at = prose.selected_text_range(false, window, cx)?.range.start;
            let found = prose.bounds_for_range(at..at, element, window, cx)?;
            Some((
                f32::from(found.origin.x - element.origin.x),
                f32::from(found.origin.y - element.origin.y),
                f32::from(found.size.width),
                f32::from(found.size.height),
            ))
        })
    })
}

fn candidate_window_matches_the_caret_all_along(text: &str, steps: usize) {
    let mut page = open(&[("a.md".into(), format!("{text}\n"))]);
    activate(&mut page);
    for step in 0..steps {
        let drawn = drawn_caret(&page).expect("a caret is drawn");
        let told = told_caret(&mut page).expect("the page tells where the caret is");
        for (a, b) in [
            (drawn.0, told.0),
            (drawn.1, told.1),
            (drawn.2, told.2),
            (drawn.3, told.3),
        ] {
            assert!(
                (a - b).abs() < 0.01,
                "step {step}: drawn {drawn:?}, told {told:?}"
            );
        }
        key(&mut page, "right");
    }
}

#[test]
fn the_candidate_window_is_put_where_the_caret_is_drawn_along_wrapped_rows() {
    let words = "lantern harbour willow ".repeat(14);
    candidate_window_matches_the_caret_all_along(&words, 120);
}

#[test]
fn the_candidate_window_is_put_where_the_caret_is_drawn_in_right_to_left_text() {
    let hebrew = "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd} ".repeat(24);
    candidate_window_matches_the_caret_all_along(&hebrew, 80);
}

#[test]
fn the_candidate_window_follows_the_start_of_the_composed_text() {
    let mut page = open(&files());
    activate(&mut page);
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "\u{306b}\u{307b}\u{3093}", Some(0..0), cx);
    });
    // The caret is at the start of the marked text: where it is drawn is where
    // the input method puts its window.
    let drawn = drawn_caret(&page).expect("a caret");
    let told = told_caret(&mut page).expect("a place");
    assert!((drawn.0 - told.0).abs() < 0.01 && (drawn.1 - told.1).abs() < 0.01);
}

/// The page ends the composition at once, with no frame after it.
fn finish(page: &mut Page) {
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    prose.update(&mut page.cx, |prose, cx| prose.finish_composition(cx));
}

fn accepts_text(page: &mut Page) -> bool {
    use gpui_kit::EntityInputHandler;
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    page.cx
        .update_window(page.handle, |_, window, cx| {
            prose.update(cx, |prose, cx| prose.accepts_text_input(window, cx))
        })
        .expect("the window is open")
}

#[test]
fn after_the_page_finished_a_composition_it_refuses_text_for_a_frame_so_the_system_ends_its_side() {
    let mut page = open(&files());
    activate(&mut page);
    assert!(accepts_text(&mut page));
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "ab", Some(2..2), cx);
    });
    assert!(accepts_text(&mut page), "composing, the page takes text");
    finish(&mut page);
    assert!(!accepts_text(&mut page), "refused for the frame of the end");
    page.frame();
    page.frame();
    assert!(
        accepts_text(&mut page),
        "the page takes text again, so the input method is never left off"
    );
}

#[test]
fn finishing_a_composition_asks_for_a_frame_because_the_system_ends_its_side_when_it_draws() {
    let mut page = open(&files());
    activate(&mut page);
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    let asked = std::rc::Rc::new(std::cell::Cell::new(0));
    let counter = asked.clone();
    let _watch = page
        .cx
        .update(|cx| cx.observe(&prose, move |_, _| counter.set(counter.get() + 1)));
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "ab", Some(2..2), cx);
    });
    let before = asked.get();
    finish(&mut page);
    assert!(asked.get() > before, "the page asked to be drawn");
    // With nothing composing, finishing asks for nothing.
    let before = asked.get();
    finish(&mut page);
    assert_eq!(asked.get(), before);
}

#[test]
fn the_first_call_of_the_input_method_ends_the_refusal_at_once() {
    let mut page = open(&files());
    activate(&mut page);
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "ab", Some(2..2), cx);
    });
    finish(&mut page);
    assert!(!accepts_text(&mut page));
    with_input(&mut page, |input, cx| input.commit_text("zz", cx));
    assert!(accepts_text(&mut page));
}

#[test]
fn no_save_is_made_while_a_composition_is_open_and_one_follows_its_end() {
    let mut page = open(&files());
    activate(&mut page);
    let before = saved(&page, "a.md");
    with_input(&mut page, |input, cx| {
        input.commit_text("x", cx);
        input.compose_text(None, "\u{306b}", Some(1..1), cx);
    });
    assert!(composing(&page));
    let wait = |page: &mut Page, millis: u64| {
        page.cx
            .executor()
            .advance_clock(std::time::Duration::from_millis(millis));
        page.cx.run_until_parked();
        page.settle_saves();
    };
    wait(&mut page, 5000);
    assert_eq!(
        saved(&page, "a.md"),
        before,
        "nothing is written while composing"
    );
    with_input(&mut page, |input, cx| input.commit_text("\u{306b}", cx));
    assert!(!composing(&page));
    wait(&mut page, 2100);
    assert!(
        saved(&page, "a.md").starts_with("x\u{306b}First paragraph here."),
        "{}",
        saved(&page, "a.md")
    );
}

#[test]
fn a_composition_in_one_view_moves_the_other_views_caret_by_where_it_starts() {
    use estel_ui::prose::place::Selection;
    let mut page = open(&[("a.md".into(), "la la.\n".into())]);
    activate(&mut page);
    let other = super::edit::second_view(&mut page);
    // The other caret inside the second “la”: “la l|a.”.
    let inside = super::edit::place_in(&page, 0, 0, 4);
    other.update(&mut page.cx, |view, _| {
        view.set_selection(Some(Selection::caret(inside)))
    });
    // This view composes “la ” after the first “la ”: the text repeats.
    let after_first = super::edit::place_in(&page, 0, 0, 3);
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    prose.update(&mut page.cx, |view, _| {
        view.set_selection(Some(Selection::caret(after_first)))
    });
    let other_byte =
        |page: &Page| other.read_with(&page.cx, |view, _| view.selection().unwrap().head.byte);
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "l", Some(1..1), cx);
    });
    assert_eq!(other_byte(&page), 5, "moved past the composed letter");
    with_input(&mut page, |input, cx| {
        input.compose_text(None, "la", Some(2..2), cx);
    });
    assert_eq!(other_byte(&page), 6);
    with_input(&mut page, |input, cx| input.commit_text("la ", cx));
    assert_eq!(blocks(&page, 0), ["p:la la la."]);
    assert_eq!(other_byte(&page), 7, "still inside the same “la”");
}
