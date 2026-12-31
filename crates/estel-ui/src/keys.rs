//! The program's keys without a modifier that differs between systems: the
//! caret's, the editing keys and the shell's. Those with `Ctrl` are in the
//! keymap.

use std::cell::Cell;

use gpui_kit::{App, KeyBinding, Window};

use crate::keymap::{self, Platform};
use crate::prose::nav::Step;
use crate::{
    CollapseMarker, DeleteBackward, DeleteForward, FocusNextRegion, FocusPreviousRegion,
    IndentItem, InsertNewline, InsertSoftBreak, MoveCaret, OpenContextMenu, OutdentItem, PressRail,
    RailDown, RailUp,
};
use crate::{EDITOR_CONTEXT, WINDOW_CONTEXT, kit, shell, tab_strip, tree};

/// Every key the program binds, in this order: the keymap with this
/// system's keys, then the caret's and the editing keys, the menu's, the
/// toast's, the tab strip's and the tree's.
pub(crate) fn bind_all(cx: &mut App) {
    let platform = Platform::current();
    cx.set_global(platform);
    keymap::bind_all(cx, platform);
    bind_caret_keys(cx);
    bind_edit_keys(cx);
    kit::menu::bind_keys(cx);
    kit::toast::bind_keys(cx);
    tab_strip::bind_keys(cx);
    tree::bind_keys(cx);
    crate::peek::bind_keys(cx);
    crate::launcher::keys::bind_keys(cx);
    cx.intercept_keystrokes(|event, window, cx| {
        LAST_WAS_TAB.set(event.keystroke.key == "tab");
        LAST_PRESS_WAS_KEY.set(true);
        let before = window.focused(cx).map(|focus| focus.downgrade());
        FOCUS_BEFORE_KEY.with(|focus| *focus.borrow_mut() = before);
    })
    .detach();
}

/// Whether the key `key`, now dealt with, lights the focus ring: `Tab` and
/// `Shift+Tab` always do, an arrow only when it moved the focus to another
/// stop. No other key lights it; a list whose arrows move inside its one
/// stop lights it itself.
pub(crate) fn lights_ring(key: &str, window: &Window, cx: &App) -> bool {
    let arrow = matches!(key, "up" | "down" | "left" | "right");
    key == "tab"
        || arrow
            && FOCUS_BEFORE_KEY.with(|before| {
                let now = window.focused(cx);
                match (before.borrow().as_ref(), now.as_ref()) {
                    (Some(before), Some(now)) => before != now,
                    (None, None) => false,
                    _ => true,
                }
            })
}

thread_local! {
    /// The last key the windows received was Tab, with or without Shift.
    static LAST_WAS_TAB: Cell<bool> = const { Cell::new(false) };
    /// The last press the windows received was a key, not the pointer's.
    static LAST_PRESS_WAS_KEY: Cell<bool> = const { Cell::new(false) };
    /// What had the focus when the last key arrived.
    static FOCUS_BEFORE_KEY: std::cell::RefCell<Option<gpui_kit::WeakFocusHandle>> =
        const { std::cell::RefCell::new(None) };
}

/// Whether what runs now was started by a key: the last press the windows
/// received was a key's, not the pointer's.
pub(crate) fn last_press_was_key() -> bool {
    LAST_PRESS_WAS_KEY.get()
}

/// Every press of the pointer in `window`, wherever it lands, is the last
/// press from then on. Registered by each page as it is painted.
pub(crate) fn watch_pointer_presses(window: &mut Window) {
    window.on_mouse_event(|_: &gpui_kit::MouseDownEvent, phase, _, _| {
        if phase == gpui_kit::DispatchPhase::Capture {
            LAST_PRESS_WAS_KEY.set(false);
        }
    });
}

/// Whether focus that moves now came by traversal: the last input was the
/// keyboard and its key was Tab. `Esc` or a command that gives the focus
/// back is not traversal.
pub(crate) fn by_traversal(window: &Window) -> bool {
    window.last_input_was_keyboard() && LAST_WAS_TAB.get()
}

/// The caret keys: each of the steps with its key, with and without Shift.
/// Nothing is bound for Tab or kill-line.
fn bind_caret_keys(cx: &mut App) {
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
fn bind_edit_keys(cx: &mut App) {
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
        KeyBinding::new("enter", PressRail, Some(shell::RAIL_CONTEXT)),
        KeyBinding::new("space", PressRail, Some(shell::RAIL_CONTEXT)),
        KeyBinding::new("up", RailUp, Some(shell::RAIL_CONTEXT)),
        KeyBinding::new("down", RailDown, Some(shell::RAIL_CONTEXT)),
    ]);
}
