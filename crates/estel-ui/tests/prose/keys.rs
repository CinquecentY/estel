//! The keys of the page: each one reaches the page's handler, no other one
//! does, and none of the toolkit's own bindings takes one of them.

use estel_ui::{CopySelection, MoveCaret, SelectAll};
use gpui_kit::{Action, KeyContext, Keystroke};

use super::caret::{ends, head, key, open, scenes};
use super::page::Page;

/// The thirty keys of the page.
const KEYS: [&str; 30] = [
    "left",
    "shift-left",
    "right",
    "shift-right",
    "ctrl-left",
    "ctrl-shift-left",
    "ctrl-right",
    "ctrl-shift-right",
    "home",
    "shift-home",
    "end",
    "shift-end",
    "ctrl-up",
    "ctrl-shift-up",
    "ctrl-down",
    "ctrl-shift-down",
    "up",
    "shift-up",
    "down",
    "shift-down",
    "pageup",
    "shift-pageup",
    "pagedown",
    "shift-pagedown",
    "ctrl-home",
    "ctrl-shift-home",
    "ctrl-end",
    "ctrl-shift-end",
    "ctrl-a",
    "ctrl-c",
];

fn page_actions() -> [&'static str; 3] {
    [
        MoveCaret::name_for_type(),
        SelectAll::name_for_type(),
        CopySelection::name_for_type(),
    ]
}

/// What the page's key chain is, from the window down to the page.
fn chain() -> Vec<KeyContext> {
    ["Root", "EstelWindow", "ProseEditor"]
        .map(|name| KeyContext::parse(name).expect("a context"))
        .to_vec()
}

#[test]
fn every_key_of_the_page_is_taken_by_the_page_before_any_toolkit_binding() {
    let page = open(&scenes());
    let chain = chain();
    let mut shadowed = Vec::new();
    page.cx.update(|cx| {
        let keymap = cx.key_bindings();
        let keymap = keymap.borrow();
        for typed in KEYS {
            let stroke = Keystroke::parse(typed).expect("a key");
            let (found, _) = keymap.bindings_for_input(&[stroke], &chain);
            let first = found
                .first()
                .unwrap_or_else(|| panic!("{typed} is bound to nothing"));
            assert!(
                page_actions().contains(&first.action().name()),
                "{typed} goes to {}",
                first.action().name()
            );
            for other in found.iter().skip(1) {
                shadowed.push(format!("{typed}: {}", other.action().name()));
            }
        }
        // And every key the page binds is one of these thirty.
        let ours = keymap
            .bindings()
            .filter(|binding| page_actions().contains(&binding.action().name()))
            .count();
        assert_eq!(ours, KEYS.len());
    });
    println!("shadowed bindings: {shadowed:?}");
    assert_eq!(
        shadowed,
        ["ctrl-c: input::Copy"],
        "only the copy of the toolkit's root is shadowed, as meant"
    );
}

#[test]
fn no_key_of_the_page_is_bound_outside_the_page() {
    let page = open(&scenes());
    // A chain without the page: none of the thirty keys is taken.
    let outside = [chain()[0].clone(), chain()[1].clone()];
    page.cx.update(|cx| {
        let keymap = cx.key_bindings();
        let keymap = keymap.borrow();
        for typed in KEYS {
            let stroke = Keystroke::parse(typed).expect("a key");
            let (found, _) = keymap.bindings_for_input(&[stroke], &outside);
            assert!(
                found
                    .iter()
                    .all(|binding| !page_actions().contains(&binding.action().name())),
                "{typed} is bound outside the page"
            );
        }
    });
}

#[test]
fn each_caret_key_changes_the_selection_from_the_middle_of_the_page() {
    let mut page = open(&long_scenes());
    for typed in KEYS.iter().take(28) {
        // From the middle of the page, every key has somewhere to go.
        key(&mut page, "ctrl-home");
        key(&mut page, "ctrl-down ctrl-down right right right right");
        let before = ends(&page);
        key(&mut page, typed);
        assert_ne!(ends(&page), before, "{typed} did nothing in the middle");
    }
}

fn long_scenes() -> Vec<(String, String)> {
    (0..3)
        .map(|scene| {
            let text: String = (0..30)
                .map(|n| format!("Scene {scene} paragraph {n}, with a handful of words in it.\n\n"))
                .collect();
            (format!("s{scene}.md"), text)
        })
        .collect()
}

#[test]
fn ctrl_c_reaches_the_page_and_not_the_root_copy_of_the_toolkit() {
    use std::rc::Rc;
    let mut page = open(&scenes());
    let clipboard = Rc::new(estel_io::clipboard::MemoryClipboard::new());
    let shared = clipboard.clone();
    page.cx
        .update(|cx| cx.set_global(estel_ui::ClipboardGlobal(shared)));
    key(&mut page, "shift-right shift-right ctrl-c");
    assert_eq!(
        clipboard.last().map(|content| content.text).as_deref(),
        Some("Ti")
    );
}

#[test]
fn other_keys_do_not_reach_the_page() {
    let mut page: Page = open(&scenes());
    key(&mut page, "right right");
    let before = (ends(&page), head(&page));
    for typed in ["ctrl-k", "ctrl-f"] {
        key(&mut page, typed);
        assert_eq!((ends(&page), head(&page)), before, "{typed}");
    }
}

/// The nineteen keys of the editing contract, each with the action it must
/// reach first, in the chain from the window down to the page.
const EDIT_KEYS: [(&str, &str); 19] = [
    ("enter", "estel::InsertNewline"),
    ("shift-enter", "estel::InsertSoftBreak"),
    ("backspace", "estel::DeleteBackward"),
    ("delete", "estel::DeleteForward"),
    ("ctrl-backspace", "estel::DeleteWordBackward"),
    ("ctrl-delete", "estel::DeleteWordForward"),
    ("tab", "estel::IndentItem"),
    ("shift-tab", "estel::OutdentItem"),
    ("ctrl-b", "estel::ToggleBold"),
    ("ctrl-i", "estel::ToggleItalic"),
    ("ctrl-shift-x", "estel::ToggleStrike"),
    ("ctrl-x", "estel::CutSelection"),
    ("ctrl-v", "estel::Paste"),
    ("ctrl-shift-v", "estel::PasteAsPlainText"),
    ("ctrl-z", "estel::Undo"),
    ("ctrl-y", "estel::Redo"),
    ("ctrl-shift-z", "estel::Redo"),
    ("ctrl-s", "estel::SaveAll"),
    ("escape", "estel::CollapseMarker"),
];

/// The toolkit's own bindings that the page's keys sit in front of, as the
/// check found them in the running toolkit.
const SHADOWED: [&str; 3] = [
    "ctrl-c: input::Copy",
    "tab: root::Tab",
    "shift-tab: root::TabPrev",
];

#[test]
fn the_editing_keys_reach_the_page_first_and_the_toolkit_ones_they_shadow_are_known() {
    let page = open(&scenes());
    let chain = chain();
    let mut shadowed: Vec<String> = Vec::new();
    let mut default_bindings = 0;
    page.cx.update(|cx| {
        let keymap = cx.key_bindings();
        let keymap = keymap.borrow();
        default_bindings = keymap
            .bindings()
            .filter(|binding| !binding.action().name().starts_with("estel::"))
            .count();
        for (typed, action) in EDIT_KEYS {
            let stroke = Keystroke::parse(typed).expect("a key");
            let (found, _) = keymap.bindings_for_input(&[stroke], &chain);
            let first = found
                .first()
                .unwrap_or_else(|| panic!("{typed} is bound to nothing"));
            assert_eq!(first.action().name(), action, "{typed}");
            for other in found.iter().skip(1) {
                shadowed.push(format!("{typed}: {}", other.action().name()));
            }
        }
        for typed in ["ctrl-a", "ctrl-c"] {
            let stroke = Keystroke::parse(typed).expect("a key");
            let (found, _) = keymap.bindings_for_input(&[stroke], &chain);
            for other in found.iter().skip(1) {
                shadowed.push(format!("{typed}: {}", other.action().name()));
            }
        }
    });
    println!("toolkit bindings counted: {default_bindings}");
    println!("shadowed: {shadowed:?}");
    shadowed.sort();
    shadowed.dedup();
    let mut known: Vec<String> = SHADOWED.iter().map(|s| (*s).to_owned()).collect();
    known.sort();
    assert_eq!(shadowed, known);
}

#[test]
fn saving_has_its_key_in_the_window_and_the_editing_keys_only_in_the_page() {
    let page = open(&scenes());
    let outside = [chain()[0].clone(), chain()[1].clone()];
    page.cx.update(|cx| {
        let keymap = cx.key_bindings();
        let keymap = keymap.borrow();
        for (typed, action) in EDIT_KEYS {
            let stroke = Keystroke::parse(typed).expect("a key");
            let (found, _) = keymap.bindings_for_input(&[stroke], &outside);
            let ours = found
                .iter()
                .any(|binding| binding.action().name() == action);
            // Saving and the first stroke of a chord (`Ctrl+K B` toggles
            // the left dock) work wherever the focus is in the window.
            assert_eq!(
                ours,
                matches!(typed, "ctrl-s" | "ctrl-k"),
                "{typed} outside the page"
            );
        }
        let ours_for = |typed: &'static str| -> Vec<String> {
            let stroke = Keystroke::parse(typed).expect("a key");
            let (found, _) = keymap.bindings_for_input(&[stroke], &chain());
            found
                .iter()
                .map(|binding| binding.action().name().to_owned())
                .filter(|name| name.starts_with("estel::"))
                .collect()
        };
        // Ctrl+F opens Find wherever the focus is in the window.
        assert_eq!(ours_for("ctrl-f"), ["estel::Find"]);
        // Ctrl+K only waits for the second stroke of a chord.
        let mut chord = ours_for("ctrl-k");
        chord.dedup();
        assert_eq!(chord, ["estel::StartChord"]);
    });
}
