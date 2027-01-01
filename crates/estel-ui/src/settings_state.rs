//! The settings a window is in: three layers and the one rule that puts
//! them together. Global Defaults come from `config.yaml`, the story's own
//! values from `.story/project.yaml` (none on the Launcher, none while the
//! file cannot be read), and a theme or paragraph style named on the command
//! line holds for that run until the writer changes that setting.

use estel_io::settings::{Key, ParagraphKey, Settings, SettingsMap, ThemeKey, Value};
use estel_workspace::StorySettings;

use crate::prose::look::{ProseLook, prose_family};
use crate::prose::typography::{ParagraphStyle, Typography};
use crate::theme::ThemeName;

/// What the command line named for this run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Switches {
    pub theme: Option<ThemeName>,
    pub paragraph_style: Option<ParagraphStyle>,
}

impl Switches {
    /// The writer changed `key` in the window: a switch for it holds no
    /// more.
    pub fn release(&mut self, key: Key) {
        match key {
            Key::Theme => self.theme = None,
            Key::ParagraphStyle => self.paragraph_style = None,
            _ => {}
        }
    }
}

/// The two scopes of the Settings window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Global,
    Story,
}

/// The settings in effect: the story's own value over the global one, and a
/// switch of the command line over both.
pub fn effective(global: &Settings, story: Option<&SettingsMap>, switches: &Switches) -> Settings {
    let mut settings = match story {
        Some(story) => global.overlaid(story),
        None => global.clone(),
    };
    if let Some(theme) = switches.theme {
        settings.theme = theme_key(theme);
    }
    if let Some(style) = switches.paragraph_style {
        settings.paragraph_style = paragraph_key(style);
    }
    settings
}

/// The story's own values as a layer: none when there is no project or
/// the file could not be read.
pub fn story_layer(story: &StorySettings) -> Option<&SettingsMap> {
    story.overrides()
}

pub fn theme_name(key: ThemeKey) -> ThemeName {
    match key {
        ThemeKey::SlateDark => ThemeName::SlateDark,
        ThemeKey::WarmLight => ThemeName::WarmLight,
        ThemeKey::SepiaDark => ThemeName::SepiaDark,
    }
}

pub fn theme_key(name: ThemeName) -> ThemeKey {
    match name {
        ThemeName::SlateDark => ThemeKey::SlateDark,
        ThemeName::WarmLight => ThemeKey::WarmLight,
        ThemeName::SepiaDark => ThemeKey::SepiaDark,
    }
}

pub fn paragraph_style(key: ParagraphKey) -> ParagraphStyle {
    match key {
        ParagraphKey::WebSerialBlock => ParagraphStyle::WebSerialBlock,
        ParagraphKey::BookIndent => ParagraphStyle::BookIndent,
    }
}

pub fn paragraph_key(style: ParagraphStyle) -> ParagraphKey {
    match style {
        ParagraphStyle::WebSerialBlock => ParagraphKey::WebSerialBlock,
        ParagraphStyle::BookIndent => ParagraphKey::BookIndent,
    }
}

/// How pages set their prose for `settings`, with `installed` telling
/// whether the system has a font.
pub fn look_of(settings: &Settings, installed: impl Fn(&str) -> bool) -> ProseLook {
    ProseLook {
        typography: Typography::from_settings(
            settings.font_size as f32,
            settings.line_height as f32,
            settings.column_width as f32,
        ),
        family: prose_family(&settings.prose_font, installed),
        style: paragraph_style(settings.paragraph_style),
        smart_typography: settings.smart_typography,
    }
}

/// The story's own values after the writer sets `key` to `value` in its
/// tab: an override unless it equals the global value.
pub fn story_with(
    story: Option<&SettingsMap>,
    key: Key,
    value: Value,
    global: &Settings,
) -> SettingsMap {
    let mut map = story.cloned().unwrap_or_default();
    map.set_override(key, value, global);
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    fn story(pairs: &[(Key, Value)]) -> SettingsMap {
        let mut map = SettingsMap::default();
        for (key, value) in pairs {
            map.insert(*key, value.clone());
        }
        map
    }

    /// The one rule for what is in effect, for every shown key and every way
    /// the layers can stand.
    #[test]
    fn the_switch_wins_over_the_story_which_wins_over_global_defaults() {
        let sepia = Value::Theme(ThemeKey::SepiaDark);
        let warm = Value::Theme(ThemeKey::WarmLight);
        let saved_global = {
            let mut s = Settings::default();
            s.set(Key::Theme, &warm);
            s
        };
        // Every shown key: global only, the story's own, reset, damaged
        // story, Launcher.
        let own: [(Key, Value); 10] = [
            (Key::Theme, sepia.clone()),
            (Key::ProseFont, Value::Font("Inter".into())),
            (Key::FontSize, Value::Number(20.0)),
            (Key::LineHeight, Value::Number(2.0)),
            (Key::ColumnWidth, Value::Number(60.0)),
            (
                Key::ParagraphStyle,
                Value::Paragraph(ParagraphKey::BookIndent),
            ),
            (
                Key::FormattingToolbar,
                Value::Toolbar(estel_io::settings::Toolbar::Bubble),
            ),
            (Key::SmartTypography, Value::Flag(false)),
            (Key::TypewriterCentering, Value::Flag(true)),
            (Key::AutosaveDelay, Value::Number(5.0)),
        ];
        assert_eq!(own.clone().map(|(k, _)| k), Key::SHOWN);
        let none = Switches::default();
        for (key, value) in &own {
            let global = Settings::default();
            let with_own = story(&[(*key, value.clone())]);
            assert_eq!(effective(&global, None, &none).get(*key), global.get(*key));
            assert_eq!(effective(&global, Some(&with_own), &none).get(*key), *value);
            let reset = SettingsMap::default();
            assert_eq!(
                effective(&global, Some(&reset), &none).get(*key),
                global.get(*key)
            );
            // A damaged story file and the Launcher give no layer.
            let damaged = StorySettings::Damaged("x".into());
            assert_eq!(story_layer(&damaged), None);
            assert_eq!(story_layer(&StorySettings::NoProject), None);
        }
        // The command line: switch only, saved only, both, both then a
        // change in the window.
        let switch = Switches {
            theme: Some(ThemeName::SepiaDark),
            paragraph_style: Some(ParagraphStyle::BookIndent),
        };
        let fresh = Settings::default();
        let on = effective(&fresh, None, &switch);
        assert_eq!(
            (on.theme, on.paragraph_style),
            (ThemeKey::SepiaDark, ParagraphKey::BookIndent)
        );
        assert_eq!(
            effective(&saved_global, None, &none).theme,
            ThemeKey::WarmLight
        );
        assert_eq!(
            effective(&saved_global, None, &switch).theme,
            ThemeKey::SepiaDark
        );
        let mut released = switch;
        released.release(Key::Theme);
        assert_eq!(
            effective(&saved_global, None, &released).theme,
            ThemeKey::WarmLight
        );
        assert_eq!(
            effective(&saved_global, None, &released).paragraph_style,
            ParagraphKey::BookIndent,
            "only the changed setting is let go"
        );
        // The switch wins over a story's own theme too.
        let with_story = story(&[(Key::Theme, warm)]);
        assert_eq!(
            effective(&fresh, Some(&with_story), &switch).theme,
            ThemeKey::SepiaDark
        );
    }

    #[test]
    fn the_look_follows_every_prose_setting() {
        let settings = Settings {
            font_size: 20.0,
            line_height: 2.0,
            column_width: 60.0,
            prose_font: "A Font Nobody Has".into(),
            paragraph_style: ParagraphKey::BookIndent,
            smart_typography: false,
            ..Settings::default()
        };
        let look = look_of(&settings, |_| false);
        assert_eq!(look.typography, Typography::from_settings(20.0, 2.0, 60.0));
        assert_eq!(look.family.as_ref(), "Merriweather");
        assert_eq!(look.style, ParagraphStyle::BookIndent);
        assert!(!look.smart_typography);
        assert_eq!(
            look_of(&Settings::default(), |_| true),
            ProseLook::standard(ParagraphStyle::WebSerialBlock)
        );
    }

    #[test]
    fn a_story_value_equal_to_global_defaults_is_no_override() {
        let global = Settings::default();
        let map = story_with(None, Key::FontSize, Value::Number(16.5), &global);
        assert!(map.is_empty());
        let map = story_with(Some(&map), Key::FontSize, Value::Number(18.0), &global);
        assert_eq!(map.shown_count(), 1);
    }
}
