//! The keys the program binds, once for Windows and Linux and once for
//! macOS, and how a shortcut is shown: as caps outside menus, as plain text
//! in menus, and as a spoken label. The keys a window binds and the keys it
//! shows both come from here, so no system shows a key that is not bound.

use gpui_kit::{App, Global, KeyBinding, SharedString};

use crate::actions::{Find, PeekScroll, Quit, ToggleZenMode};
use crate::peek::{PEEK_CONTEXT, PeekStep};
use crate::prose::nav::Step;
use crate::tree::{NAME_CONTEXT, StayInNameField};
use crate::{
    CloseTab, CommandPalette, CopySelection, CutSelection, DeleteWordBackward, DeleteWordForward,
    EDITOR_CONTEXT, FocusFirstPane, FocusSecondPane, MoveCaret, NewProject, NextRecentTab, NextTab,
    OpenProjectFolder, OpenSettings, Paste, PasteAsPlainText, PreviousRecentTab, PreviousTab,
    QuickOpen, Redo, SaveAll, SelectAll, StartChord, ToggleBold, ToggleItalic, ToggleLeftDock,
    ToggleMarkerNotes, ToggleStrike, Undo, WINDOW_CONTEXT,
};

/// The system whose keys are bound and shown, chosen once at launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    WindowsLinux,
    Mac,
}

/// A shortcut the program shows somewhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Bold,
    Italic,
    Strikethrough,
    CloseTab,
    NewProject,
    OpenProjectFolder,
    OpenSettings,
    Quit,
    QuickOpen,
    CommandPalette,
    Find,
    ToggleLeftDock,
    ZenMode,
}

/// One binding: its keys on Windows and Linux and on macOS, its key
/// context, what it runs, and the shortcut it is shown as, if any.
pub struct Entry {
    pub keys: &'static str,
    pub mac: &'static str,
    pub context: &'static str,
    pub bind: fn(&'static str, Option<&str>) -> KeyBinding,
    pub shown: Option<Shortcut>,
}

/// An entry that runs `$action`, shown as `$shown` when given.
macro_rules! entry {
    ($keys:literal, $mac:literal, $context:expr, $action:expr $(, $shown:expr)?) => {
        Entry {
            keys: $keys,
            mac: $mac,
            context: $context,
            bind: |keys, context| KeyBinding::new(keys, $action, context),
            shown: entry!(@shown $($shown)?),
        }
    };
    (@shown) => { None };
    (@shown $shown:expr) => { Some($shown) };
}

/// Every binding with a modifier, and `F11`. On macOS `ctrl` becomes `cmd`, except
/// that tab switching stays on `ctrl` (the system keeps Command-Tab) and the
/// word keys use Option, as the system's text fields do.
pub static KEYMAP: &[Entry] = &[
    entry!(
        "ctrl-left",
        "alt-left",
        EDITOR_CONTEXT,
        MoveCaret {
            step: Step::WordStart,
            extend: false
        }
    ),
    entry!(
        "ctrl-shift-left",
        "alt-shift-left",
        EDITOR_CONTEXT,
        MoveCaret {
            step: Step::WordStart,
            extend: true
        }
    ),
    entry!(
        "ctrl-right",
        "alt-right",
        EDITOR_CONTEXT,
        MoveCaret {
            step: Step::WordEnd,
            extend: false
        }
    ),
    entry!(
        "ctrl-shift-right",
        "alt-shift-right",
        EDITOR_CONTEXT,
        MoveCaret {
            step: Step::WordEnd,
            extend: true
        }
    ),
    entry!(
        "ctrl-up",
        "cmd-up",
        EDITOR_CONTEXT,
        MoveCaret {
            step: Step::ParagraphUp,
            extend: false
        }
    ),
    entry!(
        "ctrl-shift-up",
        "cmd-shift-up",
        EDITOR_CONTEXT,
        MoveCaret {
            step: Step::ParagraphUp,
            extend: true
        }
    ),
    entry!(
        "ctrl-down",
        "cmd-down",
        EDITOR_CONTEXT,
        MoveCaret {
            step: Step::ParagraphDown,
            extend: false
        }
    ),
    entry!(
        "ctrl-shift-down",
        "cmd-shift-down",
        EDITOR_CONTEXT,
        MoveCaret {
            step: Step::ParagraphDown,
            extend: true
        }
    ),
    entry!(
        "ctrl-home",
        "cmd-home",
        EDITOR_CONTEXT,
        MoveCaret {
            step: Step::SceneOrPageStart,
            extend: false
        }
    ),
    entry!(
        "ctrl-shift-home",
        "cmd-shift-home",
        EDITOR_CONTEXT,
        MoveCaret {
            step: Step::SceneOrPageStart,
            extend: true
        }
    ),
    entry!(
        "ctrl-end",
        "cmd-end",
        EDITOR_CONTEXT,
        MoveCaret {
            step: Step::SceneOrPageEnd,
            extend: false
        }
    ),
    entry!(
        "ctrl-shift-end",
        "cmd-shift-end",
        EDITOR_CONTEXT,
        MoveCaret {
            step: Step::SceneOrPageEnd,
            extend: true
        }
    ),
    entry!("ctrl-a", "cmd-a", EDITOR_CONTEXT, SelectAll),
    entry!("ctrl-c", "cmd-c", EDITOR_CONTEXT, CopySelection),
    entry!(
        "ctrl-backspace",
        "alt-backspace",
        EDITOR_CONTEXT,
        DeleteWordBackward
    ),
    entry!(
        "ctrl-delete",
        "alt-delete",
        EDITOR_CONTEXT,
        DeleteWordForward
    ),
    entry!(
        "ctrl-b",
        "cmd-b",
        EDITOR_CONTEXT,
        ToggleBold,
        Shortcut::Bold
    ),
    entry!(
        "ctrl-i",
        "cmd-i",
        EDITOR_CONTEXT,
        ToggleItalic,
        Shortcut::Italic
    ),
    entry!(
        "ctrl-shift-x",
        "cmd-shift-x",
        EDITOR_CONTEXT,
        ToggleStrike,
        Shortcut::Strikethrough
    ),
    entry!("ctrl-x", "cmd-x", EDITOR_CONTEXT, CutSelection),
    entry!("ctrl-v", "cmd-v", EDITOR_CONTEXT, Paste),
    entry!(
        "ctrl-shift-v",
        "cmd-shift-v",
        EDITOR_CONTEXT,
        PasteAsPlainText
    ),
    entry!("ctrl-z", "cmd-z", EDITOR_CONTEXT, Undo),
    entry!("ctrl-y", "cmd-y", EDITOR_CONTEXT, Redo),
    entry!("ctrl-shift-z", "cmd-shift-z", EDITOR_CONTEXT, Redo),
    // `ctrl-k` has an action of its own, which does nothing, so that the
    // toolkit gives the first stroke of the chord its time limit.
    entry!("ctrl-k", "cmd-k", EDITOR_CONTEXT, StartChord),
    entry!("ctrl-k m", "cmd-k m", EDITOR_CONTEXT, ToggleMarkerNotes),
    // Saving and the shell's keys work wherever the focus is in the window.
    entry!("ctrl-s", "cmd-s", WINDOW_CONTEXT, SaveAll),
    entry!(
        "ctrl-n",
        "cmd-n",
        WINDOW_CONTEXT,
        NewProject,
        Shortcut::NewProject
    ),
    entry!(
        "ctrl-o",
        "cmd-o",
        WINDOW_CONTEXT,
        OpenProjectFolder,
        Shortcut::OpenProjectFolder
    ),
    entry!(
        "ctrl-,",
        "cmd-,",
        WINDOW_CONTEXT,
        OpenSettings,
        Shortcut::OpenSettings
    ),
    entry!("ctrl-q", "cmd-q", WINDOW_CONTEXT, Quit, Shortcut::Quit),
    entry!(
        "ctrl-p",
        "cmd-p",
        WINDOW_CONTEXT,
        QuickOpen,
        Shortcut::QuickOpen
    ),
    entry!(
        "ctrl-shift-p",
        "cmd-shift-p",
        WINDOW_CONTEXT,
        CommandPalette,
        Shortcut::CommandPalette
    ),
    entry!("ctrl-k", "cmd-k", WINDOW_CONTEXT, StartChord),
    entry!(
        "ctrl-k b",
        "cmd-k b",
        WINDOW_CONTEXT,
        ToggleLeftDock,
        Shortcut::ToggleLeftDock
    ),
    entry!("ctrl-f", "cmd-f", WINDOW_CONTEXT, Find, Shortcut::Find),
    entry!(
        "ctrl-k z",
        "cmd-k z",
        WINDOW_CONTEXT,
        ToggleZenMode,
        Shortcut::ZenMode
    ),
    // macOS keeps F11 for Show Desktop.
    entry!("f11", "ctrl-cmd-f", WINDOW_CONTEXT, ToggleZenMode),
    entry!(
        "ctrl-w",
        "cmd-w",
        WINDOW_CONTEXT,
        CloseTab,
        Shortcut::CloseTab
    ),
    entry!("ctrl-tab", "ctrl-tab", WINDOW_CONTEXT, NextRecentTab),
    entry!(
        "ctrl-shift-tab",
        "ctrl-shift-tab",
        WINDOW_CONTEXT,
        PreviousRecentTab
    ),
    entry!("ctrl-pagedown", "cmd-pagedown", WINDOW_CONTEXT, NextTab),
    entry!("ctrl-pageup", "cmd-pageup", WINDOW_CONTEXT, PreviousTab),
    entry!("ctrl-1", "cmd-1", WINDOW_CONTEXT, FocusFirstPane),
    entry!("ctrl-2", "cmd-2", WINDOW_CONTEXT, FocusSecondPane),
    // The page's chord does nothing in the name field, and its second key
    // is no text there.
    entry!("ctrl-k m", "cmd-k m", NAME_CONTEXT, StayInNameField),
    // Raw Markdown Peek goes to its ends.
    entry!(
        "ctrl-home",
        "cmd-home",
        PEEK_CONTEXT,
        PeekScroll(PeekStep::Start)
    ),
    entry!(
        "ctrl-end",
        "cmd-end",
        PEEK_CONTEXT,
        PeekScroll(PeekStep::End)
    ),
];

/// One cap: a word, or a Phosphor icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cap {
    Word(SharedString),
    Icon(&'static str),
}

/// A piece of a menu's shortcut text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuPiece {
    Text(String),
    Icon(&'static str),
}

/// A shortcut as it shows: the caps of each step, a menu's text, and what
/// a screen reader says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub steps: Vec<Vec<Cap>>,
    pub menu: Vec<MenuPiece>,
    pub spoken: String,
}

impl Shown {
    /// The menu's text as plain words, for a sentence: on macOS each
    /// modifier icon becomes its sign.
    pub fn plain(&self) -> String {
        self.menu
            .iter()
            .map(|piece| match piece {
                MenuPiece::Text(text) => text.as_str(),
                MenuPiece::Icon("control") => "\u{2303}",
                MenuPiece::Icon("option") => "\u{2325}",
                MenuPiece::Icon("arrow-fat-up") => "\u{21e7}",
                MenuPiece::Icon("command") => "\u{2318}",
                MenuPiece::Icon(_) => "",
            })
            .collect()
    }
}

/// A key the program has no name for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownKey(pub String);

/// The modifiers in the order each system shows them: the toolkit's name,
/// then on Windows and Linux the word, on macOS the icon, and what each is
/// called aloud on the two systems. `cmd` has no word: Windows and Linux
/// bind none.
const MODIFIERS: [(&str, Option<&str>, &str, &str, &str); 4] = [
    ("ctrl", Some("Ctrl"), "control", "Control", "Control"),
    ("alt", Some("Alt"), "option", "Alt", "Option"),
    ("shift", Some("Shift"), "arrow-fat-up", "Shift", "Shift"),
    ("cmd", None, "command", "", "Command"),
];

/// The cap and the spoken name of a key that is not a modifier: a letter,
/// as its capital, a digit, the comma, Escape, a page key, or F11.
fn key_name(key: &str, platform: Platform) -> Option<(SharedString, SharedString)> {
    match key {
        "escape" => Some((
            match platform {
                Platform::WindowsLinux => "Esc",
                Platform::Mac => "esc",
            }
            .into(),
            "Escape".into(),
        )),
        "," => Some((",".into(), "Comma".into())),
        "pageup" => Some(("PgUp".into(), "Page Up".into())),
        "pagedown" => Some(("PgDn".into(), "Page Down".into())),
        "f11" => Some(("F11".into(), "F11".into())),
        _ if key.len() == 1 && key.bytes().all(|byte| (b'1'..=b'9').contains(&byte)) => {
            let digit = SharedString::from(key.to_owned());
            Some((digit.clone(), digit))
        }
        _ if key.len() == 1 && key.bytes().all(|byte| byte.is_ascii_lowercase()) => {
            let capital = SharedString::from(key.to_ascii_uppercase());
            Some((capital.clone(), capital))
        }
        _ => None,
    }
}

/// `keys`, written as the toolkit writes them, as they show on `platform`.
pub fn shown_keys(keys: &str, platform: Platform) -> Result<Shown, UnknownKey> {
    let unknown = || UnknownKey(keys.to_owned());
    let mut steps = Vec::new();
    let mut menu_steps: Vec<Vec<MenuPiece>> = Vec::new();
    let mut spoken_steps = Vec::new();
    for stroke in keys.split_whitespace() {
        let mut parts: Vec<&str> = stroke.split('-').collect();
        let key = parts.pop().ok_or_else(unknown)?;
        // Each part must be a modifier, and no modifier may come twice.
        let known = |part: &&str| MODIFIERS.iter().any(|m| m.0 == *part);
        let twice = |(index, part): (usize, &&str)| parts[..index].contains(part);
        if !parts.iter().all(known) || parts.iter().enumerate().any(twice) {
            return Err(unknown());
        }
        let (cap, aloud) = key_name(key, platform).ok_or_else(unknown)?;
        let mut caps = Vec::new();
        let mut menu = Vec::new();
        let mut words = Vec::new();
        let mut text = String::new();
        for (name, word, icon, windows, mac) in MODIFIERS {
            if !parts.contains(&name) {
                continue;
            }
            match platform {
                Platform::WindowsLinux => {
                    let word = word.ok_or_else(unknown)?;
                    caps.push(Cap::Word(word.into()));
                    text.push_str(word);
                    text.push('+');
                    words.push(windows);
                }
                Platform::Mac => {
                    caps.push(Cap::Icon(icon));
                    menu.push(MenuPiece::Icon(icon));
                    words.push(mac);
                }
            }
        }
        text.push_str(&cap);
        caps.push(Cap::Word(cap));
        menu.push(MenuPiece::Text(text));
        words.push(aloud.as_ref());
        steps.push(caps);
        menu_steps.push(menu);
        spoken_steps.push(words.join(" "));
    }
    if steps.is_empty() {
        return Err(unknown());
    }
    // In a menu the steps stand one space apart; text next to text joins.
    let mut menu: Vec<MenuPiece> = Vec::new();
    for (index, step) in menu_steps.into_iter().enumerate() {
        for piece in step {
            match (piece, menu.last_mut()) {
                (MenuPiece::Text(text), Some(MenuPiece::Text(last))) => {
                    if index > 0 && !last.is_empty() {
                        last.push(' ');
                    }
                    last.push_str(&text);
                }
                (MenuPiece::Text(text), _) if index > 0 => {
                    menu.push(MenuPiece::Text(format!(" {text}")));
                }
                (piece, _) => menu.push(piece),
            }
        }
    }
    Ok(Shown {
        steps,
        menu,
        spoken: spoken_steps.join(", then "),
    })
}

/// `shortcut` as it shows on `platform`: the first binding the keymap has
/// for it, with that system's keys.
pub fn shown(shortcut: Shortcut, platform: Platform) -> Shown {
    let entry = KEYMAP
        .iter()
        .find(|entry| entry.shown == Some(shortcut))
        .expect("every shown shortcut is in the keymap");
    let keys = match platform {
        Platform::WindowsLinux => entry.keys,
        Platform::Mac => entry.mac,
    };
    shown_keys(keys, platform).expect("every shown shortcut has names for its keys")
}

/// The keys of `action` as they show on `platform`: the first binding the
/// keymap has for it, when it has one with names for its keys.
pub fn shown_for(action: &dyn gpui_kit::Action, platform: Platform) -> Option<Shown> {
    KEYMAP.iter().find_map(|entry| {
        let keys = match platform {
            Platform::WindowsLinux => entry.keys,
            Platform::Mac => entry.mac,
        };
        let binding = (entry.bind)(keys, Some(entry.context));
        binding
            .action()
            .partial_eq(action)
            .then(|| shown_keys(keys, platform).ok())
            .flatten()
    })
}

/// Binds every entry with its keys on `platform`.
pub fn bind_all(cx: &mut App, platform: Platform) {
    cx.bind_keys(KEYMAP.iter().map(|entry| {
        let keys = match platform {
            Platform::WindowsLinux => entry.keys,
            Platform::Mac => entry.mac,
        };
        (entry.bind)(keys, Some(entry.context))
    }));
}

impl Platform {
    /// The system this program was built for.
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else {
            Self::WindowsLinux
        }
    }

    /// The system whose keys the program shows: the one set at launch.
    pub fn of(cx: &App) -> Self {
        cx.try_global::<Self>()
            .copied()
            .unwrap_or_else(Self::current)
    }
}

impl Global for Platform {}

#[cfg(test)]
mod tests;
