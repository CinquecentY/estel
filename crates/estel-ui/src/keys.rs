//! The program's keys: the caret's, the editing keys and the shell's.

use gpui_kit::{App, KeyBinding};

use crate::prose::nav::Step;
use crate::{
    CollapseMarker, CopySelection, CutSelection, DeleteBackward, DeleteForward, DeleteWordBackward,
    DeleteWordForward, FocusNextRegion, FocusPreviousRegion, IndentItem, InsertNewline,
    InsertSoftBreak, MoveCaret, NewProject, OpenContextMenu, OpenProjectFolder, OutdentItem, Paste,
    PasteAsPlainText, Redo, SaveAll, SelectAll, StartChord, ToggleBold, ToggleItalic,
    ToggleLeftDock, ToggleMarkerNotes, ToggleStrike, Undo,
};
use crate::{EDITOR_CONTEXT, WINDOW_CONTEXT, shell};

/// The caret keys: each of the steps with its key, with and without Shift,
/// and the keys for select-all and copy. Nothing is bound for Escape, Tab,
/// cut, paste or kill-line.
pub(crate) fn bind_caret_keys(cx: &mut App) {
    const STEPS: [(&str, &str, Step); 14] = [
        ("left", "shift-left", Step::Left),
        ("right", "shift-right", Step::Right),
        ("ctrl-left", "ctrl-shift-left", Step::WordStart),
        ("ctrl-right", "ctrl-shift-right", Step::WordEnd),
        ("home", "shift-home", Step::RowStart),
        ("end", "shift-end", Step::RowEnd),
        ("ctrl-up", "ctrl-shift-up", Step::ParagraphUp),
        ("ctrl-down", "ctrl-shift-down", Step::ParagraphDown),
        ("up", "shift-up", Step::RowUp),
        ("down", "shift-down", Step::RowDown),
        ("pageup", "shift-pageup", Step::PageUp),
        ("pagedown", "shift-pagedown", Step::PageDown),
        ("ctrl-home", "ctrl-shift-home", Step::SceneOrPageStart),
        ("ctrl-end", "ctrl-shift-end", Step::SceneOrPageEnd),
    ];
    let mut bindings = Vec::with_capacity(2 * STEPS.len() + 2);
    for (key, shifted, step) in STEPS {
        bindings.push(KeyBinding::new(
            key,
            MoveCaret {
                step,
                extend: false,
            },
            Some(EDITOR_CONTEXT),
        ));
        bindings.push(KeyBinding::new(
            shifted,
            MoveCaret { step, extend: true },
            Some(EDITOR_CONTEXT),
        ));
    }
    bindings.push(KeyBinding::new("ctrl-a", SelectAll, Some(EDITOR_CONTEXT)));
    bindings.push(KeyBinding::new(
        "escape",
        CollapseMarker,
        Some(EDITOR_CONTEXT),
    ));
    bindings.push(KeyBinding::new(
        "shift-f10",
        OpenContextMenu,
        Some(EDITOR_CONTEXT),
    ));
    bindings.push(KeyBinding::new(
        "menu",
        OpenContextMenu,
        Some(EDITOR_CONTEXT),
    ));
    bindings.push(KeyBinding::new(
        "ctrl-c",
        CopySelection,
        Some(EDITOR_CONTEXT),
    ));
    cx.bind_keys(bindings);
}

/// The editing keys, and the key that saves. The page's own keys are in the
/// context of the editor; saving is in the window's, so it works wherever the
/// focus is in the window.
pub(crate) fn bind_edit_keys(cx: &mut App) {
    fn editor(key: &'static str, action: impl gpui_kit::Action) -> KeyBinding {
        KeyBinding::new(key, action, Some(EDITOR_CONTEXT))
    }
    cx.bind_keys([
        editor("enter", InsertNewline),
        editor("shift-enter", InsertSoftBreak),
        editor("backspace", DeleteBackward),
        editor("delete", DeleteForward),
        editor("ctrl-backspace", DeleteWordBackward),
        editor("ctrl-delete", DeleteWordForward),
        editor("tab", IndentItem),
        editor("shift-tab", OutdentItem),
        editor("ctrl-b", ToggleBold),
        editor("ctrl-i", ToggleItalic),
        editor("ctrl-shift-x", ToggleStrike),
        editor("ctrl-x", CutSelection),
        editor("ctrl-v", Paste),
        editor("ctrl-shift-v", PasteAsPlainText),
        editor("ctrl-z", Undo),
        editor("ctrl-y", Redo),
        editor("ctrl-shift-z", Redo),
        // `ctrl-k` has an action of its own, which does nothing, so that the
        // toolkit gives the first stroke of the chord its time limit.
        editor("ctrl-k", StartChord),
        editor("ctrl-k m", ToggleMarkerNotes),
        KeyBinding::new("ctrl-s", SaveAll, Some(WINDOW_CONTEXT)),
        KeyBinding::new("ctrl-n", NewProject, Some(WINDOW_CONTEXT)),
        KeyBinding::new("ctrl-o", OpenProjectFolder, Some(WINDOW_CONTEXT)),
        // The shell's keys work wherever the focus is in the window.
        KeyBinding::new("ctrl-k", StartChord, Some(WINDOW_CONTEXT)),
        KeyBinding::new("ctrl-k b", ToggleLeftDock, Some(WINDOW_CONTEXT)),
        KeyBinding::new("f6", FocusNextRegion, Some(WINDOW_CONTEXT)),
        KeyBinding::new("shift-f6", FocusPreviousRegion, Some(WINDOW_CONTEXT)),
        KeyBinding::new("enter", ToggleLeftDock, Some(shell::RAIL_CONTEXT)),
        KeyBinding::new("space", ToggleLeftDock, Some(shell::RAIL_CONTEXT)),
    ]);
}
