use gpui_kit::Action;

use super::{Cap, KEYMAP, MenuPiece, Platform, Shortcut, UnknownKey, shown, shown_keys};
use crate::actions::PeekScroll;
use crate::peek::PeekStep;
use crate::prose::nav::Step;
use crate::tree::NAME_CONTEXT;
use crate::{
    CloseTab, CommandPalette, CopySelection, CutSelection, DeleteWordBackward, DeleteWordForward,
    EDITOR_CONTEXT, FocusFirstPane, FocusSecondPane, MoveCaret, NewProject, NextRecentTab, NextTab,
    OpenProjectFolder, OpenSettings, Paste, PasteAsPlainText, PreviousRecentTab, PreviousTab,
    QuickOpen, Redo, SaveAll, SelectAll, StartChord, ToggleBold, ToggleItalic, ToggleLeftDock,
    ToggleMarkerNotes, ToggleStrike, Undo, WINDOW_CONTEXT,
};

fn caret(step: Step, extend: bool) -> Box<dyn Action> {
    Box::new(MoveCaret { step, extend })
}

/// Every binding with a modifier as it was bound before the keys came
/// together in one table: its keys on Windows and Linux, on macOS, what it
/// runs and where.
fn expected() -> Vec<(&'static str, &'static str, Box<dyn Action>, &'static str)> {
    let (ed, win, name) = (EDITOR_CONTEXT, WINDOW_CONTEXT, NAME_CONTEXT);
    vec![
        ("ctrl-left", "alt-left", caret(Step::WordStart, false), ed),
        (
            "ctrl-shift-left",
            "alt-shift-left",
            caret(Step::WordStart, true),
            ed,
        ),
        ("ctrl-right", "alt-right", caret(Step::WordEnd, false), ed),
        (
            "ctrl-shift-right",
            "alt-shift-right",
            caret(Step::WordEnd, true),
            ed,
        ),
        ("ctrl-up", "cmd-up", caret(Step::ParagraphUp, false), ed),
        (
            "ctrl-shift-up",
            "cmd-shift-up",
            caret(Step::ParagraphUp, true),
            ed,
        ),
        (
            "ctrl-down",
            "cmd-down",
            caret(Step::ParagraphDown, false),
            ed,
        ),
        (
            "ctrl-shift-down",
            "cmd-shift-down",
            caret(Step::ParagraphDown, true),
            ed,
        ),
        (
            "ctrl-home",
            "cmd-home",
            caret(Step::SceneOrPageStart, false),
            ed,
        ),
        (
            "ctrl-shift-home",
            "cmd-shift-home",
            caret(Step::SceneOrPageStart, true),
            ed,
        ),
        (
            "ctrl-end",
            "cmd-end",
            caret(Step::SceneOrPageEnd, false),
            ed,
        ),
        (
            "ctrl-shift-end",
            "cmd-shift-end",
            caret(Step::SceneOrPageEnd, true),
            ed,
        ),
        ("ctrl-a", "cmd-a", Box::new(SelectAll), ed),
        ("ctrl-c", "cmd-c", Box::new(CopySelection), ed),
        (
            "ctrl-backspace",
            "alt-backspace",
            Box::new(DeleteWordBackward),
            ed,
        ),
        ("ctrl-delete", "alt-delete", Box::new(DeleteWordForward), ed),
        ("ctrl-b", "cmd-b", Box::new(ToggleBold), ed),
        ("ctrl-i", "cmd-i", Box::new(ToggleItalic), ed),
        ("ctrl-shift-x", "cmd-shift-x", Box::new(ToggleStrike), ed),
        ("ctrl-x", "cmd-x", Box::new(CutSelection), ed),
        ("ctrl-v", "cmd-v", Box::new(Paste), ed),
        (
            "ctrl-shift-v",
            "cmd-shift-v",
            Box::new(PasteAsPlainText),
            ed,
        ),
        ("ctrl-z", "cmd-z", Box::new(Undo), ed),
        ("ctrl-y", "cmd-y", Box::new(Redo), ed),
        ("ctrl-shift-z", "cmd-shift-z", Box::new(Redo), ed),
        ("ctrl-k", "cmd-k", Box::new(StartChord), ed),
        ("ctrl-k m", "cmd-k m", Box::new(ToggleMarkerNotes), ed),
        ("ctrl-s", "cmd-s", Box::new(SaveAll), win),
        ("ctrl-n", "cmd-n", Box::new(NewProject), win),
        ("ctrl-o", "cmd-o", Box::new(OpenProjectFolder), win),
        ("ctrl-,", "cmd-,", Box::new(OpenSettings), win),
        ("ctrl-q", "cmd-q", Box::new(crate::actions::Quit), win),
        ("ctrl-p", "cmd-p", Box::new(QuickOpen), win),
        ("ctrl-shift-p", "cmd-shift-p", Box::new(CommandPalette), win),
        ("ctrl-k", "cmd-k", Box::new(StartChord), win),
        ("ctrl-k b", "cmd-k b", Box::new(ToggleLeftDock), win),
        ("ctrl-f", "cmd-f", Box::new(crate::actions::Find), win),
        (
            "ctrl-k z",
            "cmd-k z",
            Box::new(crate::actions::ToggleZenMode),
            win,
        ),
        (
            "f11",
            "ctrl-cmd-f",
            Box::new(crate::actions::ToggleZenMode),
            win,
        ),
        ("ctrl-w", "cmd-w", Box::new(CloseTab), win),
        ("ctrl-tab", "ctrl-tab", Box::new(NextRecentTab), win),
        (
            "ctrl-shift-tab",
            "ctrl-shift-tab",
            Box::new(PreviousRecentTab),
            win,
        ),
        ("ctrl-pagedown", "cmd-pagedown", Box::new(NextTab), win),
        ("ctrl-pageup", "cmd-pageup", Box::new(PreviousTab), win),
        ("ctrl-1", "cmd-1", Box::new(FocusFirstPane), win),
        ("ctrl-2", "cmd-2", Box::new(FocusSecondPane), win),
        (
            "ctrl-k m",
            "cmd-k m",
            Box::new(crate::tree::StayInNameField),
            name,
        ),
        (
            "ctrl-home",
            "cmd-home",
            Box::new(PeekScroll(PeekStep::Start)),
            crate::peek::PEEK_CONTEXT,
        ),
        (
            "ctrl-end",
            "cmd-end",
            Box::new(PeekScroll(PeekStep::End)),
            crate::peek::PEEK_CONTEXT,
        ),
    ]
}

#[test]
fn the_keymap_binds_every_modifier_key_as_before_and_its_mac_form() {
    let expected = expected();
    assert_eq!(KEYMAP.len(), expected.len());
    for (entry, (keys, mac, action, context)) in KEYMAP.iter().zip(&expected) {
        assert_eq!(
            (entry.keys, entry.mac, entry.context),
            (*keys, *mac, *context)
        );
        for written in [entry.keys, entry.mac] {
            let binding = (entry.bind)(written, Some(entry.context));
            assert!(
                binding.action().partial_eq(action.as_ref()),
                "{keys} runs {} instead of {}",
                binding.action().name(),
                action.name()
            );
        }
    }
}

#[test]
fn on_mac_ctrl_becomes_cmd_except_tab_switching_and_the_word_keys() {
    for entry in KEYMAP {
        let stays = entry.keys.ends_with("-tab");
        let word = ["left", "right", "backspace", "delete"]
            .iter()
            .any(|key| entry.keys.ends_with(&format!("-{key}")));
        // macOS keeps F11 for Show Desktop and takes its own full-screen
        // key instead.
        assert!(!entry.mac.contains("f11"), "{}", entry.keys);
        let mac = if entry.keys == "f11" {
            "ctrl-cmd-f".to_owned()
        } else if stays {
            entry.keys.to_owned()
        } else if word {
            entry.keys.replacen("ctrl", "alt", 1)
        } else {
            entry.keys.replace("ctrl", "cmd")
        };
        assert_eq!(entry.mac, mac, "{}", entry.keys);
    }
}

fn words(steps: &[&[&'static str]]) -> Vec<Vec<Cap>> {
    steps
        .iter()
        .map(|step| step.iter().map(|word| Cap::Word((*word).into())).collect())
        .collect()
}

fn text(menu: &str) -> Vec<MenuPiece> {
    vec![MenuPiece::Text(menu.to_owned())]
}

/// A shortcut on a system, with its caps, menu text and spoken label.
type Case = (
    Shortcut,
    Platform,
    Vec<Vec<Cap>>,
    Vec<MenuPiece>,
    &'static str,
);

/// Every shortcut the program shows, on both systems, in its three forms.
#[test]
fn every_shown_shortcut_has_its_caps_menu_text_and_spoken_label() {
    use Cap::{Icon, Word};
    use Platform::{Mac, WindowsLinux};
    let cmd = || Icon("command");
    let shift = || Icon("arrow-fat-up");
    let cases: Vec<Case> = vec![
        (
            Shortcut::Bold,
            WindowsLinux,
            words(&[&["Ctrl", "B"]]),
            text("Ctrl+B"),
            "Control B",
        ),
        (
            Shortcut::Italic,
            WindowsLinux,
            words(&[&["Ctrl", "I"]]),
            text("Ctrl+I"),
            "Control I",
        ),
        (
            Shortcut::Strikethrough,
            WindowsLinux,
            words(&[&["Ctrl", "Shift", "X"]]),
            text("Ctrl+Shift+X"),
            "Control Shift X",
        ),
        (
            Shortcut::CloseTab,
            WindowsLinux,
            words(&[&["Ctrl", "W"]]),
            text("Ctrl+W"),
            "Control W",
        ),
        (
            Shortcut::NewProject,
            WindowsLinux,
            words(&[&["Ctrl", "N"]]),
            text("Ctrl+N"),
            "Control N",
        ),
        (
            Shortcut::OpenProjectFolder,
            WindowsLinux,
            words(&[&["Ctrl", "O"]]),
            text("Ctrl+O"),
            "Control O",
        ),
        (
            Shortcut::OpenSettings,
            WindowsLinux,
            words(&[&["Ctrl", ","]]),
            text("Ctrl+,"),
            "Control Comma",
        ),
        (
            Shortcut::Quit,
            WindowsLinux,
            words(&[&["Ctrl", "Q"]]),
            text("Ctrl+Q"),
            "Control Q",
        ),
        (
            Shortcut::QuickOpen,
            WindowsLinux,
            words(&[&["Ctrl", "P"]]),
            text("Ctrl+P"),
            "Control P",
        ),
        (
            Shortcut::CommandPalette,
            WindowsLinux,
            words(&[&["Ctrl", "Shift", "P"]]),
            text("Ctrl+Shift+P"),
            "Control Shift P",
        ),
        (
            Shortcut::QuickOpen,
            Mac,
            vec![vec![cmd(), Word("P".into())]],
            vec![MenuPiece::Icon("command"), MenuPiece::Text("P".into())],
            "Command P",
        ),
        (
            Shortcut::CommandPalette,
            Mac,
            vec![vec![shift(), cmd(), Word("P".into())]],
            vec![
                MenuPiece::Icon("arrow-fat-up"),
                MenuPiece::Icon("command"),
                MenuPiece::Text("P".into()),
            ],
            "Shift Command P",
        ),
        (
            Shortcut::Bold,
            Mac,
            vec![vec![cmd(), Word("B".into())]],
            vec![MenuPiece::Icon("command"), MenuPiece::Text("B".into())],
            "Command B",
        ),
        (
            Shortcut::Italic,
            Mac,
            vec![vec![cmd(), Word("I".into())]],
            vec![MenuPiece::Icon("command"), MenuPiece::Text("I".into())],
            "Command I",
        ),
        (
            Shortcut::Strikethrough,
            Mac,
            vec![vec![shift(), cmd(), Word("X".into())]],
            vec![
                MenuPiece::Icon("arrow-fat-up"),
                MenuPiece::Icon("command"),
                MenuPiece::Text("X".into()),
            ],
            "Shift Command X",
        ),
        (
            Shortcut::CloseTab,
            Mac,
            vec![vec![cmd(), Word("W".into())]],
            vec![MenuPiece::Icon("command"), MenuPiece::Text("W".into())],
            "Command W",
        ),
        (
            Shortcut::NewProject,
            Mac,
            vec![vec![cmd(), Word("N".into())]],
            vec![MenuPiece::Icon("command"), MenuPiece::Text("N".into())],
            "Command N",
        ),
        (
            Shortcut::OpenProjectFolder,
            Mac,
            vec![vec![cmd(), Word("O".into())]],
            vec![MenuPiece::Icon("command"), MenuPiece::Text("O".into())],
            "Command O",
        ),
        (
            Shortcut::OpenSettings,
            Mac,
            vec![vec![cmd(), Word(",".into())]],
            vec![MenuPiece::Icon("command"), MenuPiece::Text(",".into())],
            "Command Comma",
        ),
        (
            Shortcut::Quit,
            Mac,
            vec![vec![cmd(), Word("Q".into())]],
            vec![MenuPiece::Icon("command"), MenuPiece::Text("Q".into())],
            "Command Q",
        ),
    ];
    let cases = cases.into_iter().chain([
        (
            Shortcut::ZenMode,
            WindowsLinux,
            words(&[&["Ctrl", "K"], &["Z"]]),
            text("Ctrl+K Z"),
            "Control K, then Z",
        ),
        (
            Shortcut::ZenMode,
            Mac,
            vec![vec![cmd(), Word("K".into())], vec![Word("Z".into())]],
            vec![MenuPiece::Icon("command"), MenuPiece::Text("K Z".into())],
            "Command K, then Z",
        ),
    ]);
    for (shortcut, platform, steps, menu, spoken) in cases {
        let shown = shown(shortcut, platform);
        assert_eq!(shown.steps, steps, "{shortcut:?} on {platform:?}");
        assert_eq!(shown.menu, menu, "{shortcut:?} on {platform:?}");
        assert_eq!(shown.spoken, spoken, "{shortcut:?} on {platform:?}");
    }
}

#[test]
fn every_shown_shortcut_is_bound_on_both_systems_as_it_shows() {
    for shortcut in [
        Shortcut::Bold,
        Shortcut::Italic,
        Shortcut::Strikethrough,
        Shortcut::CloseTab,
        Shortcut::NewProject,
        Shortcut::OpenProjectFolder,
        Shortcut::OpenSettings,
        Shortcut::Quit,
        Shortcut::QuickOpen,
        Shortcut::CommandPalette,
        Shortcut::Find,
        Shortcut::ToggleLeftDock,
        Shortcut::ZenMode,
    ] {
        let entries: Vec<_> = KEYMAP
            .iter()
            .filter(|entry| entry.shown == Some(shortcut))
            .collect();
        assert_eq!(entries.len(), 1, "{shortcut:?}");
        for (written, platform) in [
            (entries[0].keys, Platform::WindowsLinux),
            (entries[0].mac, Platform::Mac),
        ] {
            assert_eq!(shown_keys(written, platform), Ok(shown(shortcut, platform)));
        }
    }
}

#[test]
fn two_steps_show_an_arrow_between_them_and_read_with_then() {
    let windows = shown_keys("ctrl-k b", Platform::WindowsLinux).unwrap();
    assert_eq!(windows.steps, words(&[&["Ctrl", "K"], &["B"]]));
    assert_eq!(windows.menu, text("Ctrl+K B"));
    assert_eq!(windows.spoken, "Control K, then B");
    let mac = shown_keys("cmd-k b", Platform::Mac).unwrap();
    assert_eq!(
        mac.steps,
        vec![
            vec![Cap::Icon("command"), Cap::Word("K".into())],
            vec![Cap::Word("B".into())]
        ]
    );
    assert_eq!(
        mac.menu,
        vec![MenuPiece::Icon("command"), MenuPiece::Text("K B".into()),]
    );
    assert_eq!(mac.spoken, "Command K, then B");
}

#[test]
fn modifiers_keep_their_order_on_each_system() {
    let windows = shown_keys("shift-alt-ctrl-b", Platform::WindowsLinux).unwrap();
    assert_eq!(windows.steps, words(&[&["Ctrl", "Alt", "Shift", "B"]]));
    assert_eq!(windows.menu, text("Ctrl+Alt+Shift+B"));
    assert_eq!(windows.spoken, "Control Alt Shift B");
    let mac = shown_keys("cmd-shift-alt-ctrl-b", Platform::Mac).unwrap();
    assert_eq!(
        mac.steps,
        vec![vec![
            Cap::Icon("control"),
            Cap::Icon("option"),
            Cap::Icon("arrow-fat-up"),
            Cap::Icon("command"),
            Cap::Word("B".into()),
        ]]
    );
    assert_eq!(mac.spoken, "Control Option Shift Command B");
}

#[test]
fn escape_reads_esc_and_on_mac_lower_case() {
    let windows = shown_keys("escape", Platform::WindowsLinux).unwrap();
    assert_eq!(windows.steps, words(&[&["Esc"]]));
    assert_eq!(windows.menu, text("Esc"));
    assert_eq!(windows.spoken, "Escape");
    let mac = shown_keys("escape", Platform::Mac).unwrap();
    assert_eq!(mac.steps, words(&[&["esc"]]));
    assert_eq!(mac.menu, text("esc"));
    assert_eq!(mac.spoken, "Escape");
}

#[test]
fn a_key_without_a_name_is_refused_not_guessed() {
    for keys in [
        "ctrl-left",
        "f2",
        "ctrl-;",
        "ctrl-0",
        "home",
        "cmd-b",
        "ctrl-",
        "ctrl-B",
    ] {
        assert_eq!(
            shown_keys(keys, Platform::WindowsLinux).map(|_| ()),
            Err(UnknownKey(keys.to_owned())),
            "{keys}"
        );
    }
    assert!(shown_keys("win-b", Platform::Mac).is_err());
}

#[test]
fn a_modifier_written_twice_is_refused() {
    for keys in ["ctrl-ctrl-b", "ctrl-shift-shift-x", "ctrl-k ctrl-ctrl-b"] {
        for platform in [Platform::WindowsLinux, Platform::Mac] {
            assert_eq!(
                shown_keys(keys, platform).map(|_| ()),
                Err(UnknownKey(keys.to_owned())),
                "{keys} on {platform:?}"
            );
        }
    }
    assert!(shown_keys("cmd-cmd-b", Platform::Mac).is_err());
}

#[test]
fn digits_and_the_page_keys_have_names() {
    let one = shown_keys("ctrl-1", Platform::WindowsLinux).unwrap();
    assert_eq!(one.steps, words(&[&["Ctrl", "1"]]));
    assert_eq!(one.menu, text("Ctrl+1"));
    assert_eq!(one.spoken, "Control 1");
    let down = shown_keys("ctrl-pagedown", Platform::WindowsLinux).unwrap();
    assert_eq!(down.steps, words(&[&["Ctrl", "PgDn"]]));
    assert_eq!(down.menu, text("Ctrl+PgDn"));
    assert_eq!(down.spoken, "Control Page Down");
    let up = shown_keys("cmd-pageup", Platform::Mac).unwrap();
    assert_eq!(
        up.steps,
        vec![vec![Cap::Icon("command"), Cap::Word("PgUp".into())]]
    );
    assert_eq!(up.spoken, "Command Page Up");
    assert_eq!(
        shown_keys("ctrl-2", Platform::WindowsLinux).unwrap().spoken,
        "Control 2"
    );
}

#[test]
fn the_keys_of_an_action_are_its_first_binding() {
    use super::shown_for;
    let redo = shown_for(&Redo, Platform::WindowsLinux).unwrap();
    assert_eq!(redo.menu, text("Ctrl+Y"));
    let save = shown_for(&SaveAll, Platform::Mac).unwrap();
    assert_eq!(save.spoken, "Command S");
    assert_eq!(
        shown_for(&QuickOpen, Platform::WindowsLinux),
        Some(shown(Shortcut::QuickOpen, Platform::WindowsLinux))
    );
    assert_eq!(shown_for(&crate::SplitPane, Platform::WindowsLinux), None);
}
