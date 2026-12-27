//! What a screen reader is given after the text was changed: the node's value
//! and its runs are the page as it is now, plain text with no mark of a
//! composition, and they change with each edit, undo and redo.

use gpui_kit::test::{TestInput, TestWindowExt};
use gpui_kit::{App, ElementInputHandler};

use super::caret::{key, open};
use super::common::activate;
use super::edit::type_text;
use super::page::Page;
use gpui_kit::VisualTestContext;

fn files() -> Vec<(String, String)> {
    vec![
        (
            "a.md".into(),
            "First paragraph here.\n\nSecond paragraph.\n\n---\n\nAfter the break.\n".into(),
        ),
        ("b.md".into(), "Other scene.\n".into()),
    ]
}

fn value(page: &mut Page) -> String {
    page.with_window(|window, _| {
        window
            .find("prose-editor")
            .value()
            .expect("a value")
            .to_owned()
    })
}

fn tree(page: &mut Page) -> String {
    VisualTestContext::from_window(page.handle, &page.cx).simulate_accessibility_activation();
    page.with_window(|window, _| window.debug_a11y_tree_json().unwrap_or_default())
}

fn run_values(tree: &str) -> Vec<String> {
    tree.split("\"role\": \"TextRun\"")
        .skip(1)
        .map(|node| {
            let value = node.split("\"value\": \"").nth(1).expect("a value");
            value.split('"').next().expect("a closing quote").to_owned()
        })
        .collect()
}

#[test]
fn typed_text_is_in_the_value_and_in_the_runs_and_goes_with_an_undo() {
    let mut page = open(&files());
    activate(&mut page);
    let before = value(&mut page);
    type_text(&mut page, "Zed ");
    let now = value(&mut page);
    assert!(now.starts_with("Zed First paragraph here."), "{now:?}");
    assert_eq!(now, page.rows_text(), "the value is the rows on the page");
    let runs = run_values(&tree(&mut page));
    assert!(runs[0].starts_with("Zed First paragraph here."), "{runs:?}");
    assert_eq!(runs.len(), page.rows().len(), "still one run to a row");

    key(&mut page, "ctrl-z");
    assert_eq!(
        value(&mut page),
        before,
        "an undo takes it out of the value"
    );
    key(&mut page, "ctrl-y");
    assert_eq!(value(&mut page), now, "and a redo brings it back");
}

#[test]
fn a_split_paragraph_is_two_rows_of_the_value() {
    let mut page = open(&files());
    activate(&mut page);
    key(&mut page, "right right right right right enter");
    let rows = page.rows();
    assert_eq!(rows[0].3.trim_end(), "First");
    assert!(rows[1].3.starts_with(" paragraph here."), "{:?}", rows[1].3);
    assert_eq!(value(&mut page), page.rows_text());
}

#[test]
fn composed_text_is_plain_text_in_the_value_without_a_mark_of_composing() {
    let mut page = open(&files());
    activate(&mut page);
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    page.with_window(|window, cx: &mut App| {
        let bounds = window.find("prose-editor").bounds();
        let mut input = TestInput::new(ElementInputHandler::new(bounds, prose), window);
        input.compose_text(None, "\u{306b}\u{307b}", Some(2..2), cx);
    });
    let now = value(&mut page);
    assert!(
        now.starts_with("\u{306b}\u{307b}First paragraph here."),
        "{now:?}"
    );
    let tree = tree(&mut page);
    assert!(
        run_values(&tree)[0].starts_with("\u{306b}\u{307b}First"),
        "the run holds the composed text too"
    );
    assert!(
        !tree.to_lowercase().contains("underline") && !tree.to_lowercase().contains("composing"),
        "nothing tells a reader that text is being composed"
    );
}

#[test]
fn the_scene_break_reads_as_before_whatever_is_typed_around_it() {
    let mut page = open(&files());
    activate(&mut page);
    let before = page.rows();
    let value_before = value(&mut page);
    type_text(&mut page, "Zed ");
    let after = page.rows();
    assert_eq!(after.len(), before.len());
    assert!(before.iter().any(|row| row.3 == "* * *"), "{before:?}");
    for (row_before, row_after) in before.iter().zip(&after).skip(1) {
        assert_eq!(row_before.3, row_after.3);
    }
    let lines_before: Vec<&str> = value_before.lines().collect();
    let now = value(&mut page);
    let lines_now: Vec<&str> = now.lines().collect();
    assert_eq!(lines_before[1..], lines_now[1..]);
}
