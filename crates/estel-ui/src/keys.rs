//! The program's keys without a modifier that differs between systems: the
//! caret's, the editing keys and the shell's. Those with `Ctrl` are in the
//! keymap.

use gpui_kit::{App, KeyBinding};

use crate::prose::nav::Step;
use crate::{
    CollapseMarker, DeleteBackward, DeleteForward, FocusNextRegion, FocusPreviousRegion,
    IndentItem, InsertNewline, InsertSoftBreak, MoveCaret, OpenContextMenu, OutdentItem,
    ToggleLeftDock,
};
use crate::{EDITOR_CONTEXT, WINDOW_CONTEXT, shell};

/// The caret keys: each of the steps with its key, with and without Shift.
/// Nothing is bound for Tab or kill-line.
pub(crate) fn bind_caret_keys(cx: &mut App) {
    const STEPS: [(&str, &str, Step); 8] = [
        ("left", "shift-left", Step::Left),
        ("right", "shift-right", Step::Right),
        ("home", "shift-home", Step::RowStart),
        ("end", "shift-end", Step::RowEnd),
        ("up", "shift-up", Step::RowUp),
        ("down", "shift-down", Step::RowDown),
        ("pageup", "shift-pageup", Step::PageUp),
        ("pagedown", "shift-pagedown", Step::PageDown),
    ];
    let mut bindings = Vec::with_capacity(2 * STEPS.len() + 3);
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
    cx.bind_keys(bindings);
}

/// The editing keys, in the context of the editor, and the shell's, in the
/// window's.
pub(crate) fn bind_edit_keys(cx: &mut App) {
    fn editor(key: &'static str, action: impl gpui_kit::Action) -> KeyBinding {
        KeyBinding::new(key, action, Some(EDITOR_CONTEXT))
    }
    cx.bind_keys([
        editor("enter", InsertNewline),
        editor("shift-enter", InsertSoftBreak),
        editor("backspace", DeleteBackward),
        editor("delete", DeleteForward),
        editor("tab", IndentItem),
        editor("shift-tab", OutdentItem),
        // The shell's keys work wherever the focus is in the window.
        KeyBinding::new("f6", FocusNextRegion, Some(WINDOW_CONTEXT)),
        KeyBinding::new("shift-f6", FocusPreviousRegion, Some(WINDOW_CONTEXT)),
        KeyBinding::new("enter", ToggleLeftDock, Some(shell::RAIL_CONTEXT)),
        KeyBinding::new("space", ToggleLeftDock, Some(shell::RAIL_CONTEXT)),
    ]);
}
