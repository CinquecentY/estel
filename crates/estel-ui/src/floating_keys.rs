//! Which of the window's shortcuts act while something floats over it: one
//! rule for every surface. Saving always acts. The two palette keys act
//! unless a dialog waits for an answer. Every other window shortcut acts
//! only while nothing floats.

use estel_workspace::overlay::Floating;
use gpui_kit::{Context, Window};

use crate::MainWindow;

/// What floats over the window, for its shortcuts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Over {
    Nothing,
    /// A menu, or a new row being named.
    Menu,
    Settings,
    Palette,
    /// A dialog or prompt that waits for an answer.
    Answer,
}

/// A window shortcut, by what the rule does with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKey {
    Save,
    Palette,
    Other,
}

/// Whether a window shortcut of kind `key` acts while `over` floats.
pub fn window_key_acts(over: Over, key: WindowKey) -> bool {
    match key {
        WindowKey::Save => true,
        WindowKey::Palette => over != Over::Answer,
        WindowKey::Other => over == Over::Nothing,
    }
}

impl MainWindow {
    /// What floats over the window now.
    pub fn over(&self) -> Over {
        match self.overlays.controller.floating() {
            // About takes the window's shortcuts as Settings does.
            Some(Floating::Settings | Floating::About) => Over::Settings,
            Some(Floating::Palette) => Over::Palette,
            Some(Floating::Dialog) => Over::Answer,
            None if self.overlays.menu.is_some() || self.naming().is_some() => Over::Menu,
            None => Over::Nothing,
        }
    }

    /// Whether a window shortcut of kind `key` acts now.
    pub(crate) fn key_acts(&self, key: WindowKey) -> bool {
        window_key_acts(self.over(), key)
    }

    /// Closes whatever floats before a tab closes, the project changes or
    /// the window closes: a menu, the palette, and Settings with the number
    /// being typed committed to its own field. A dialog that waits for an
    /// answer stays.
    pub(crate) fn close_what_floats(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        self.close_palette_now(window, cx);
        self.close_settings_now(window, cx);
        self.close_about(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_always_acts_the_palette_keys_unless_a_dialog_waits_and_the_rest_only_over_nothing() {
        let table = [
            (Over::Nothing, [true, true, true]),
            (Over::Menu, [true, true, false]),
            (Over::Settings, [true, true, false]),
            (Over::Palette, [true, true, false]),
            (Over::Answer, [true, false, false]),
        ];
        let keys = [WindowKey::Save, WindowKey::Palette, WindowKey::Other];
        for (over, expected) in table {
            let got = keys.map(|key| window_key_acts(over, key));
            assert_eq!(got, expected, "{over:?}");
        }
    }
}
