//! Editing on the page: typing, the keys, undo and redo, and two pages of one
//! session. Every key goes through the window's real key path.

use estel_core::{Block, BlockKind};
use estel_ui::prose::view::ProseView;
use gpui_kit::{Context, Modifiers, VisualTestContext};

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
    let saved = page.saved("a.md").unwrap();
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
    let saved = page.saved("a.md").unwrap();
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
    assert_eq!(page.saved("c.md").unwrap(), "");
    assert_eq!(page.saved("b.md").unwrap(), "Hello\n");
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

fn tall(scenes: usize) -> Vec<(String, String)> {
    (0..scenes)
        .map(|scene| {
            let text: String = (0..40)
                .map(|n| {
                    format!(
                        "Scene {scene} paragraph {n} has words enough for a few rows of the column.\n\n"
                    )
                })
                .collect();
            (format!("s{scene}.md"), text)
        })
        .collect()
}

fn wheel(page: &mut Page, delta: f32) {
    use gpui_kit::test::TestWindowExt;
    page.with_window(|window, cx| {
        window.scroll(
            "prose-editor",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.0), gpui_kit::px(delta))),
            cx,
        );
    });
}

/// The top and bottom of the caret's row on screen, if it is on screen.
fn head_row(page: &Page) -> Option<(f32, f32)> {
    let (scene, block, byte) = head(page);
    page.view.read_with(&page.cx, |window, cx| {
        window
            .prose()
            .read(cx)
            .rows()
            .iter()
            .filter(|row| row.scene == scene && row.block == Some(block))
            .find(|row| row.range.start <= byte && byte <= row.range.end)
            .map(|row| (row.y, row.y + row.height))
    })
}

#[test]
fn typing_after_the_wheel_goes_in_at_the_old_place_and_brings_it_back_with_room_below() {
    let mut page = open(&tall(3));
    activate(&mut page);
    key(&mut page, "down down right");
    let place = head(&page);
    wheel(&mut page, -6000.0);
    assert!(head_row(&page).is_none(), "the caret row is far away");
    type_text(&mut page, "x");
    assert_eq!(head(&page), (place.0, place.1, place.2 + 1));
    let (top, bottom) = head_row(&page).expect("the row is in view");
    let height = 1080.0_f32; // the headless window's height
    let line = estel_ui::prose::typography::Typography::STANDARD.body_line_height();
    assert!(
        top >= 0.0 && bottom <= height - line + 0.5,
        "{top} {bottom} {height}"
    );
}

#[test]
fn undo_far_from_the_place_scrolls_to_it_first_and_the_next_press_undoes() {
    let mut page = open(&tall(3));
    activate(&mut page);
    type_text(&mut page, "x");
    wheel(&mut page, -5000.0);
    let away = super::caret::scroll_top(&page);
    assert!(head_row(&page).is_none());
    key(&mut page, "ctrl-z");
    assert!(
        blocks(&page, 0)[0].starts_with("p:xScene"),
        "nothing was undone yet"
    );
    assert!(
        super::caret::scroll_top(&page) < away,
        "the page went back to the place"
    );
    assert!(head_row(&page).is_some());
    key(&mut page, "ctrl-z");
    assert!(blocks(&page, 0)[0].starts_with("p:Scene"));
}

#[test]
fn cut_puts_the_text_on_the_clipboard_and_one_undo_brings_it_back() {
    use estel_io::clipboard::MemoryClipboard;
    use std::rc::Rc;
    let mut page = open(&files());
    activate(&mut page);
    let clipboard = Rc::new(MemoryClipboard::new());
    let shared = clipboard.clone();
    page.cx
        .update(|cx| cx.set_global(estel_ui::ClipboardGlobal(shared)));
    key(
        &mut page,
        "shift-right shift-right shift-right shift-right shift-right",
    );
    key(&mut page, "ctrl-x");
    assert_eq!(clipboard.last().map(|c| c.text).as_deref(), Some("First"));
    assert_eq!(blocks(&page, 0)[0], "p: paragraph here.");
    key(&mut page, "ctrl-z");
    assert_eq!(blocks(&page, 0)[0], "p:First paragraph here.");
}

#[test]
fn bold_over_a_selection_toggles_and_one_undo_takes_it_back() {
    let mut page = open(&files());
    activate(&mut page);
    key(
        &mut page,
        "shift-right shift-right shift-right shift-right shift-right",
    );
    key(&mut page, "ctrl-b ctrl-s");
    let saved = page.saved("a.md").unwrap();
    assert!(saved.starts_with("**First** paragraph here."), "{saved:?}");
    key(&mut page, "ctrl-b ctrl-s");
    let saved = page.saved("a.md").unwrap();
    assert!(saved.starts_with("First paragraph here."), "{saved:?}");
    key(&mut page, "ctrl-z ctrl-s");
    let saved = page.saved("a.md").unwrap();
    assert!(saved.starts_with("**First** paragraph here."), "{saved:?}");
}

fn second_view(page: &mut Page) -> gpui_kit::Entity<ProseView> {
    use gpui_kit::AppContext;
    let session = page
        .view
        .read_with(&page.cx, |window, _| window.session().clone());
    let style = page
        .view
        .read_with(&page.cx, |window, cx| window.prose().read(cx).style());
    page.cx.new(|cx| ProseView::new(cx, session, style))
}

fn place_in(page: &Page, scene: usize, block: usize, byte: usize) -> estel_ui::prose::place::Place {
    page.view.read_with(&page.cx, |window, cx| {
        let slots = window.prose().read(cx).page().slots();
        let doc = slots[scene].doc;
        let block = window
            .session()
            .read(cx)
            .store()
            .get(doc)
            .unwrap()
            .doc
            .blocks[block]
            .id;
        estel_ui::prose::place::Place {
            doc,
            block,
            byte,
            affinity: estel_ui::prose::place::Affinity::Downstream,
        }
    })
}

#[test]
fn a_second_page_carries_its_caret_through_what_the_first_page_does() {
    use estel_ui::prose::place::Selection;
    let mut page = open(&files());
    activate(&mut page);
    let other = second_view(&mut page);
    let inside = place_in(&page, 0, 1, 6);
    let start = place_in(&page, 0, 0, 6);
    other.update(&mut page.cx, |view, _| {
        view.set_selection(Some(Selection {
            anchor: start,
            head: inside,
        }))
    });
    let read = |page: &Page| other.read_with(&page.cx, |view, _| view.selection().unwrap());
    // Typing at the start of the first block moves the ends that follow it.
    type_text(&mut page, "ab");
    let now = read(&page);
    assert_eq!((now.anchor.byte, now.head.byte), (8, 6));
    assert_eq!(now.head.block, inside.block);
    // Undo and redo are carried the same way.
    key(&mut page, "ctrl-z");
    assert_eq!(read(&page).anchor.byte, 6);
    key(&mut page, "ctrl-y");
    assert_eq!(read(&page).anchor.byte, 8);
    // Joining the second block into the first: the end in the gone block
    // keeps its place in the text, now in the first block.
    key(&mut page, "ctrl-down");
    key(&mut page, "backspace");
    assert_eq!(blocks(&page, 0).len(), 1);
    let now = read(&page);
    assert_eq!(now.head.block, place_in(&page, 0, 0, 0).block);
    assert_eq!(now.head.byte, "abFirst paragraph here.".len() + 6);
    // The save state is one fact for both.
    let dirty = page.view.read_with(&page.cx, |window, cx| {
        let session = window.session().read(cx);
        session.is_dirty(session.store().ids()[0])
    });
    assert!(dirty);
}

#[test]
fn a_second_page_keeps_its_caret_in_its_text_through_a_style_a_list_and_a_scene_break() {
    use estel_core::edit::Style;
    use estel_ui::prose::commands::Command;
    use estel_ui::prose::place::Selection;
    let mut page = open(&files());
    activate(&mut page);
    let other = second_view(&mut page);
    // The other page's caret six bytes into the first paragraph, which is
    // where the first page's commands act.
    let inside = place_in(&page, 0, 0, 6);
    other.update(&mut page.cx, |view, _| {
        view.set_selection(Some(Selection::caret(inside)))
    });
    let where_other = |page: &Page| {
        page.view.read_with(&page.cx, |window, cx| {
            let head = other.read(cx).selection().unwrap().head;
            let session = window.session().read(cx);
            let blocks = &session.store().get(head.doc).unwrap().doc.blocks;
            let index = blocks.iter().position(|block| block.id == head.block);
            (index.map(|at| blocks[at].text().to_owned()), head.byte)
        })
    };
    let first = (Some("First paragraph here.".to_owned()), 6);
    for (command, shape) in [
        (
            Command::Style(Style::Heading(2)),
            "h2:First paragraph here.",
        ),
        (Command::BulletList, "li0:First paragraph here."),
        (Command::SceneBreak, "hr:"),
    ] {
        edit(&mut page, |prose, cx| prose.run_command(command, cx));
        assert!(
            blocks(&page, 0).iter().any(|block| block == shape),
            "{command:?}: {:?}",
            blocks(&page, 0)
        );
        assert_eq!(where_other(&page), first, "after {command:?}");
    }
}

#[test]
fn the_other_page_does_not_scroll_when_the_first_one_edits() {
    let mut page = open(&tall(3));
    activate(&mut page);
    let other = second_view(&mut page);
    let before = other.read_with(&page.cx, |view, _| view.page().scroll_top());
    type_text(&mut page, "hello");
    key(&mut page, "ctrl-z");
    let after = other.read_with(&page.cx, |view, _| view.page().scroll_top());
    assert_eq!(before, after);
}

fn any_dirty(page: &Page) -> bool {
    page.view
        .read_with(&page.cx, |window, cx| window.session().read(cx).any_dirty())
}

fn names(folder: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Puts a directory where the file of the first scene is, so no write to it
/// can succeed.
fn block_the_file(page: &Page) -> std::path::PathBuf {
    let path = page.scene_file("a.md");
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    path
}

#[test]
fn a_save_that_cannot_write_leaves_the_text_in_the_window_and_still_changed() {
    let mut page = open(&[("a.md".into(), "One.\n".into())]);
    activate(&mut page);
    type_text(&mut page, "More ");
    let typed = blocks(&page, 0);
    assert!(any_dirty(&page));
    let path = block_the_file(&page);
    let before = names(&page.scene_file(""));
    key(&mut page, "ctrl-s");
    assert!(any_dirty(&page), "the scene is still changed");
    assert_eq!(blocks(&page, 0), typed, "the text is still in the window");
    assert_eq!(names(&page.scene_file("")), before, "no half-written file");
    assert!(path.is_dir());
    // The way is cleared: the next save writes it.
    std::fs::remove_dir(&path).unwrap();
    key(&mut page, "ctrl-s");
    assert!(!any_dirty(&page));
    assert_eq!(
        super::page::without_stamp(std::fs::read_to_string(&path).unwrap()),
        "More One.\n"
    );
}

fn close(page: &Page) -> bool {
    VisualTestContext::from_window(page.handle, &page.cx).simulate_close()
}

/// How many scenes the prompt about unsaved scenes names, while it shows.
fn prompt(page: &Page) -> Option<usize> {
    page.view.read_with(&page.cx, |main, _| {
        main.save_prompt.as_ref().map(|p| p.failed)
    })
}

fn press_in_prompt(page: &mut Page, button: &'static str) {
    use gpui_kit::AppContext as _;
    use gpui_kit::test::TestWindowExt as _;
    page.cx
        .update_window(page.handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(button, cx);
        })
        .unwrap();
    page.cx.run_until_parked();
}

#[test]
fn a_close_with_changes_that_cannot_be_written_asks_and_closes_only_when_told() {
    let mut page = open(&[("a.md".into(), "One.\n".into())]);
    activate(&mut page);
    type_text(&mut page, "More ");
    let path = block_the_file(&page);
    assert!(!close(&page), "the close waits for an answer");
    assert_eq!(prompt(&page), Some(1));
    assert!(any_dirty(&page));
    // A second close meanwhile does nothing.
    assert!(!close(&page));
    assert_eq!(prompt(&page), Some(1));
    // Cancel: the project stays open with its text.
    press_in_prompt(&mut page, "dialog-cancel");
    assert_eq!(prompt(&page), None);
    assert!(any_dirty(&page));
    assert!(page.folder.path().join(".story/.lock").exists());
    // Close Anyway: the window goes, the way still blocked.
    assert!(!close(&page));
    press_in_prompt(&mut page, "dialog-middle");
    assert!(!page.folder.path().join(".story/.lock").exists());
    assert!(path.is_dir());
}

#[test]
fn retry_save_goes_on_with_the_close_once_the_way_is_clear() {
    let mut page = open(&[("a.md".into(), "One.\n".into())]);
    activate(&mut page);
    type_text(&mut page, "More ");
    let path = block_the_file(&page);
    assert!(!close(&page));
    // Still blocked: the prompt stays.
    press_in_prompt(&mut page, "dialog-primary");
    assert_eq!(prompt(&page), Some(1));
    std::fs::remove_dir(&path).unwrap();
    press_in_prompt(&mut page, "dialog-primary");
    assert_eq!(prompt(&page), None);
    assert_eq!(
        super::page::without_stamp(std::fs::read_to_string(&path).unwrap()),
        "More One.\n"
    );
    assert!(!page.folder.path().join(".story/.lock").exists(), "closed");
}
