//! Editing on the page: typing, the keys, undo and redo, and two pages of one
//! session. Every key goes through the window's real key path.

use estel_core::{Block, BlockKind};
use estel_ui::prose::view::ProseView;
use gpui_kit::{Context, Modifiers};

use super::caret::{head, key, open, scenes};
use super::common::activate;
use super::page::Page;
use super::pointer::{point_of, press};

fn edit(page: &mut Page, body: impl FnOnce(&mut ProseView, &mut Context<ProseView>)) {
    let prose = page
        .view
        .read_with(&page.cx, |window, _| window.prose().clone());
    prose.update(&mut page.cx, body);
    page.cx.run_until_parked();
    page.frame();
}

pub fn type_text(page: &mut Page, text: &str) {
    edit(page, |prose, cx| prose.type_text(text, cx));
}

fn short(block: &Block) -> String {
    let kind = match block.kind() {
        BlockKind::Paragraph => "p".to_owned(),
        BlockKind::Heading(level) => format!("h{level}"),
        BlockKind::Blockquote => "q".to_owned(),
        BlockKind::SceneDivider => "hr".to_owned(),
        BlockKind::RawPassthrough => "raw".to_owned(),
        BlockKind::ListItem { depth, .. } => format!("li{depth}"),
    };
    format!("{kind}:{}", block.text().replace('\n', "\\n"))
}

/// The blocks of scene `scene`, as `kind:text`.
pub fn blocks(page: &Page, scene: usize) -> Vec<String> {
    page.view.read_with(&page.cx, |window, cx| {
        let slots = window.prose().read(cx).page().slots();
        window
            .session()
            .read(cx)
            .store()
            .get(slots[scene].doc)
            .expect("an open scene")
            .doc
            .blocks
            .iter()
            .map(short)
            .collect()
    })
}

fn version(page: &Page, scene: usize) -> u64 {
    page.view.read_with(&page.cx, |window, cx| {
        let slots = window.prose().read(cx).page().slots();
        window
            .session()
            .read(cx)
            .store()
            .get(slots[scene].doc)
            .expect("an open scene")
            .version
    })
}

fn files() -> Vec<(String, String)> {
    vec![
        (
            "a.md".into(),
            "First paragraph here.\n\nSecond paragraph.\n".into(),
        ),
        ("b.md".into(), "- one\n- two\n".into()),
        ("c.md".into(), "Third.\n".into()),
    ]
}

#[test]
fn typing_goes_in_at_the_caret_and_the_caret_follows_it() {
    let mut page = open(&files());
    activate(&mut page);
    type_text(&mut page, "Hi ");
    assert_eq!(
        blocks(&page, 0),
        ["p:Hi First paragraph here.", "p:Second paragraph."]
    );
    assert_eq!(head(&page), (0, 0, 3));
    type_text(&mut page, "\u{7}\u{0}");
    assert_eq!(head(&page), (0, 0, 3), "a control character is not text");
}

#[test]
fn the_keys_make_and_unmake_blocks() {
    let mut page = open(&files());
    activate(&mut page);
    key(&mut page, "right right right right right right");
    key(&mut page, "enter");
    assert_eq!(
        blocks(&page, 0),
        ["p:First ", "p:paragraph here.", "p:Second paragraph."]
    );
    assert_eq!(head(&page), (0, 1, 0));
    key(&mut page, "backspace");
    assert_eq!(
        blocks(&page, 0),
        ["p:First paragraph here.", "p:Second paragraph."]
    );
    assert_eq!(head(&page), (0, 0, 6));
    key(&mut page, "delete");
    assert_eq!(
        blocks(&page, 0),
        ["p:First aragraph here.", "p:Second paragraph."]
    );
    key(&mut page, "ctrl-delete");
    assert_eq!(blocks(&page, 0)[0], "p:First  here.");
    key(&mut page, "ctrl-backspace");
    assert_eq!(blocks(&page, 0)[0], "p: here.");
    assert_eq!(head(&page), (0, 0, 0));
    key(&mut page, "shift-enter");
    assert_eq!(blocks(&page, 0)[0], "p: here.", "no break at byte 0");
}

#[test]
fn tab_moves_a_list_item_in_and_does_nothing_in_prose() {
    let mut page = open(&files());
    activate(&mut page);
    key(&mut page, "tab");
    assert_eq!(blocks(&page, 0)[0], "p:First paragraph here.");
    key(&mut page, "ctrl-down ctrl-down ctrl-down");
    assert_eq!(head(&page), (1, 1, 0));
    key(&mut page, "tab");
    assert_eq!(blocks(&page, 1), ["li0:one", "li1:two"]);
    key(&mut page, "shift-tab");
    assert_eq!(blocks(&page, 1), ["li0:one", "li0:two"]);
}

#[test]
fn typing_over_a_selection_replaces_it_in_one_step_of_undo() {
    let mut page = open(&files());
    activate(&mut page);
    key(
        &mut page,
        "shift-right shift-right shift-right shift-right shift-right",
    );
    type_text(&mut page, "1st");
    assert_eq!(blocks(&page, 0)[0], "p:1st paragraph here.");
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0)[0], "p:First paragraph here.");
    key(&mut page, "ctrl-y");
    assert_eq!(blocks(&page, 0)[0], "p:1st paragraph here.");
}

#[test]
fn a_selection_across_scenes_blocks_every_edit_silently() {
    let mut page = open(&files());
    activate(&mut page);
    key(&mut page, "ctrl-shift-down ctrl-shift-down ctrl-shift-down");
    let before: Vec<_> = (0..3).map(|scene| blocks(&page, scene)).collect();
    let versions: Vec<_> = (0..3).map(|scene| version(&page, scene)).collect();
    type_text(&mut page, "x");
    for typed in [
        "enter",
        "shift-enter",
        "backspace",
        "delete",
        "ctrl-backspace",
        "ctrl-delete",
        "tab",
        "shift-tab",
        "ctrl-b",
        "ctrl-i",
        "ctrl-shift-x",
        "ctrl-x",
    ] {
        key(&mut page, typed);
    }
    let after: Vec<_> = (0..3).map(|scene| blocks(&page, scene)).collect();
    assert_eq!(before, after);
    let now: Vec<_> = (0..3).map(|scene| version(&page, scene)).collect();
    assert_eq!(versions, now);
}

#[test]
fn ten_enters_on_an_empty_paragraph_change_nothing_in_the_file() {
    let mut page = open(&[("a.md".into(), "One.\n".into())]);
    activate(&mut page);
    key(&mut page, "end enter");
    assert_eq!(blocks(&page, 0), ["p:One.", "p:"]);
    let version_then = version(&page, 0);
    for _ in 0..10 {
        key(&mut page, "enter");
    }
    assert_eq!(blocks(&page, 0), ["p:One.", "p:"]);
    assert_eq!(version(&page, 0), version_then);
    key(&mut page, "ctrl-s");
    let saved = std::fs::read_to_string(page.folder.path().join("a.md")).unwrap();
    assert_eq!(saved, "One.\n");
}

#[test]
fn typing_makes_only_the_changed_block_lay_out_again() {
    let mut page = open(&files());
    activate(&mut page);
    let made = |page: &Page| {
        page.view.read_with(&page.cx, |window, cx| {
            window.prose().read(cx).layouts_made()
        })
    };
    let before = made(&page);
    type_text(&mut page, "x");
    assert_eq!(made(&page) - before, 1);
    key(&mut page, "ctrl-z");
    // The undone block comes back with the revision it had: it is laid out
    // again once, or taken from what was kept.
    assert!(made(&page) - before <= 2);
}

#[test]
fn undo_after_a_different_edit_shows_the_new_text_not_a_stale_layout() {
    let mut page = open(&files());
    activate(&mut page);
    type_text(&mut page, "aaa");
    key(&mut page, "ctrl-z");
    type_text(&mut page, "bbb");
    assert_eq!(blocks(&page, 0)[0], "p:bbbFirst paragraph here.");
    assert!(page.rows_text().starts_with("bbbFirst paragraph here."));
}

#[test]
fn a_press_ends_what_typing_may_join_so_undo_takes_one_burst() {
    let mut page = open(&files());
    activate(&mut page);
    type_text(&mut page, "a");
    type_text(&mut page, "b");
    let at = point_of(&page, 0, 1, 3);
    press(&mut page, at, 1, Modifiers::default());
    type_text(&mut page, "c");
    key(&mut page, "ctrl-z");
    assert_eq!(
        blocks(&page, 0),
        ["p:abFirst paragraph here.", "p:Second paragraph."]
    );
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0)[0], "p:First paragraph here.");
}

#[test]
fn bold_toggled_with_no_selection_marks_the_next_letters_and_survives_a_save() {
    let mut page = open(&files());
    activate(&mut page);
    key(&mut page, "ctrl-b");
    type_text(&mut page, "Bold");
    key(&mut page, "ctrl-s");
    let saved = std::fs::read_to_string(page.folder.path().join("a.md")).unwrap();
    assert!(
        saved.starts_with("**Bold**First paragraph here."),
        "{saved:?}"
    );
    // A caret move ends the pending format.
    key(&mut page, "ctrl-b right");
    type_text(&mut page, "x");
    let marks: Vec<_> = page.view.read_with(&page.cx, |window, cx| {
        let slots = window.prose().read(cx).page().slots();
        let doc = window.session().read(cx).store().get(slots[0].doc).unwrap();
        doc.doc.blocks[0].marks().to_vec()
    });
    assert_eq!(marks.len(), 1);
}

#[test]
fn undo_goes_to_the_newest_edit_of_the_scenes_shown_and_redo_to_the_oldest_undone() {
    let mut page = open(&files());
    activate(&mut page);
    type_text(&mut page, "A");
    key(&mut page, "ctrl-down ctrl-down");
    type_text(&mut page, "B");
    assert_eq!(blocks(&page, 1)[0], "li0:Bone");
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 1)[0], "li0:one");
    assert_eq!(head(&page).0, 1);
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0)[0], "p:First paragraph here.");
    assert_eq!(head(&page).0, 0);
    key(&mut page, "ctrl-shift-z");
    assert_eq!(blocks(&page, 0)[0], "p:AFirst paragraph here.");
    key(&mut page, "ctrl-y");
    assert_eq!(blocks(&page, 1)[0], "li0:Bone");
}

#[test]
fn with_nothing_to_undo_nothing_changes_and_nothing_scrolls() {
    let mut page = open(&files());
    activate(&mut page);
    let top = super::caret::scroll_top(&page);
    key(&mut page, "ctrl-z ctrl-y ctrl-shift-z");
    assert_eq!(super::caret::scroll_top(&page), top);
    assert_eq!(version(&page, 0), 0);
}

#[test]
fn an_empty_scene_has_a_place_and_the_first_letter_makes_its_first_paragraph() {
    let mut page = open(&[
        ("a.md".into(), "One.\n".into()),
        ("b.md".into(), String::new()),
        ("c.md".into(), String::new()),
    ]);
    activate(&mut page);
    key(&mut page, "ctrl-down");
    assert_eq!(head(&page).0, 1, "down reaches the empty scene");
    assert!(blocks(&page, 1).is_empty());
    assert_eq!(version(&page, 1), 0);
    type_text(&mut page, "Hello");
    assert_eq!(blocks(&page, 1), ["p:Hello"]);
    assert_eq!(head(&page), (1, 0, 5));
    // The scene after it was never touched: its file is not written.
    key(&mut page, "ctrl-s");
    assert_eq!(version(&page, 2), 0);
    assert_eq!(
        std::fs::read_to_string(page.folder.path().join("c.md")).unwrap(),
        ""
    );
    assert_eq!(
        std::fs::read_to_string(page.folder.path().join("b.md")).unwrap(),
        "Hello\n"
    );
}

#[test]
fn typing_into_a_folder_of_only_empty_scenes_goes_into_the_first_scene() {
    let mut page = open(&[
        ("a.md".into(), String::new()),
        ("b.md".into(), String::new()),
    ]);
    activate(&mut page);
    assert_eq!(head(&page), (0, 0, 0));
    type_text(&mut page, "x");
    assert_eq!(blocks(&page, 0), ["p:x"]);
    assert!(blocks(&page, 1).is_empty());
}

#[test]
fn a_page_of_scenes_has_all_its_scenes_as_scenes_in_the_default_files() {
    // The helper scenes of the caret tests still open and take a letter.
    let mut page = open(&scenes());
    activate(&mut page);
    type_text(&mut page, "z");
    assert_eq!(blocks(&page, 0)[0], "h1:zTitle");
}
