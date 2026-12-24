//! Things the program can be told to do that have no key and no button.
//! Tests send them to a window; a driver build also binds keys for them.

use crate::theme::ThemeName;

/// Shows another theme. Nothing is saved.
#[derive(Clone, PartialEq, Debug, gpui_kit::Action)]
#[action(namespace = estel, no_json)]
pub struct SetTheme(pub ThemeName);

gpui_kit::actions!(estel, [SaveAll]);
