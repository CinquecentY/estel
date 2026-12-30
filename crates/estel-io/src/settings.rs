//! The writer's settings as both settings files hold them: the full set of
//! Global Defaults under `settings:` in `config.yaml`, and a story's own
//! values under `settings:` in `.story/project.yaml`.
//!
//! One rule reads both. A key Estel does not know is kept as it is. A known
//! key whose value has the wrong type, or names something Estel does not
//! know, makes the whole file unreadable. A number outside its range is set
//! to the nearest limit. A font name is any name; whether the system has the
//! font is decided where the page is drawn.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::manifest::Extra;

/// Every setting the files know, in the order the window shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Key {
    Theme,
    ProseFont,
    FontSize,
    LineHeight,
    ColumnWidth,
    ParagraphStyle,
    SmartTypography,
    AutosaveDelay,
    FormattingToolbar,
    TypewriterCentering,
}

/// The themes a file can name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ThemeKey {
    #[default]
    SlateDark,
    WarmLight,
    SepiaDark,
}

/// The paragraph styles a file can name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ParagraphKey {
    #[default]
    WebSerialBlock,
    BookIndent,
}

/// Where the formatting tools show.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Toolbar {
    #[default]
    Bar,
    Bubble,
    Off,
}

/// The value of one setting.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Theme(ThemeKey),
    Font(String),
    Number(f64),
    Paragraph(ParagraphKey),
    Flag(bool),
    Toolbar(Toolbar),
}

/// The range of a number setting: its limits, its default and how many
/// decimal places it keeps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    pub min: f64,
    pub max: f64,
    pub default: f64,
    pub decimals: u8,
}

/// The prose font of a new install.
pub const DEFAULT_FONT: &str = "Merriweather";

impl ThemeKey {
    pub const ALL: [ThemeKey; 3] = [Self::SlateDark, Self::WarmLight, Self::SepiaDark];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::SlateDark => "slate-dark",
            Self::WarmLight => "warm-light",
            Self::SepiaDark => "sepia-dark",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|key| key.slug() == slug)
    }
}

impl ParagraphKey {
    pub const ALL: [ParagraphKey; 2] = [Self::WebSerialBlock, Self::BookIndent];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::WebSerialBlock => "web-serial-block",
            Self::BookIndent => "book-indent",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|key| key.slug() == slug)
    }
}

impl Toolbar {
    pub const ALL: [Toolbar; 3] = [Self::Bar, Self::Bubble, Self::Off];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Bar => "bar",
            Self::Bubble => "bubble",
            Self::Off => "off",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|key| key.slug() == slug)
    }
}

impl Key {
    pub const ALL: [Key; 10] = [
        Self::Theme,
        Self::ProseFont,
        Self::FontSize,
        Self::LineHeight,
        Self::ColumnWidth,
        Self::ParagraphStyle,
        Self::SmartTypography,
        Self::AutosaveDelay,
        Self::FormattingToolbar,
        Self::TypewriterCentering,
    ];

    /// The settings the window shows in this build. Only these get a dot
    /// and count in a story's tab.
    pub const SHOWN: [Key; 10] = [
        Self::Theme,
        Self::ProseFont,
        Self::FontSize,
        Self::LineHeight,
        Self::ColumnWidth,
        Self::ParagraphStyle,
        Self::FormattingToolbar,
        Self::SmartTypography,
        Self::TypewriterCentering,
        Self::AutosaveDelay,
    ];

    /// The key's name in the files.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Theme => "theme",
            Self::ProseFont => "prose_font",
            Self::FontSize => "font_size",
            Self::LineHeight => "line_height",
            Self::ColumnWidth => "column_width",
            Self::ParagraphStyle => "paragraph_style",
            Self::SmartTypography => "smart_typography",
            Self::AutosaveDelay => "autosave_delay",
            Self::FormattingToolbar => "formatting_toolbar",
            Self::TypewriterCentering => "typewriter_centering",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|key| key.name() == name)
    }

    /// The range of a number setting; none for the others.
    pub fn range(self) -> Option<Range> {
        let range = |min, max, default, decimals| {
            Some(Range {
                min,
                max,
                default,
                decimals,
            })
        };
        match self {
            Self::FontSize => range(12.0, 28.0, 16.5, 1),
            Self::LineHeight => range(1.2, 2.4, 1.75, 2),
            Self::ColumnWidth => range(45.0, 90.0, 66.0, 0),
            Self::AutosaveDelay => range(1.0, 30.0, 2.0, 0),
            _ => None,
        }
    }

    /// `raw` rounded to the key's step and then set to the nearest limit:
    /// the one rule for a number read from a file and a number typed into a
    /// field. None for a key that is not a number, and for a value that is
    /// not a number at all.
    pub fn clamp(self, raw: f64) -> Option<f64> {
        let range = self.range()?;
        if raw.is_nan() {
            return None;
        }
        let scale = 10_f64.powi(i32::from(range.decimals));
        let rounded = if raw.is_finite() {
            (raw * scale).round() / scale
        } else {
            raw
        };
        Some(rounded.clamp(range.min, range.max))
    }

    /// What the writer typed into the field of a number setting, as the
    /// value it sets; None when it is not a number, and the field then puts
    /// back the value in effect.
    pub fn entry(self, text: &str) -> Option<f64> {
        let number: f64 = text.trim().parse().ok()?;
        if !number.is_finite() {
            return None;
        }
        self.clamp(number)
    }

    /// How a number shows in its field: as short as it can be.
    pub fn format(self, number: f64) -> String {
        format!("{number}")
    }

    /// The value `raw` from a file gives this key, or why it cannot.
    fn parse(self, raw: &serde_json::Value) -> Result<Value, String> {
        let wrong = || format!("{} holds {raw}, which it cannot be", self.name());
        let slug = || raw.as_str().ok_or_else(wrong);
        match self {
            Self::Theme => ThemeKey::from_slug(slug()?)
                .map(Value::Theme)
                .ok_or_else(wrong),
            Self::ParagraphStyle => ParagraphKey::from_slug(slug()?)
                .map(Value::Paragraph)
                .ok_or_else(wrong),
            // A bare `off` is a no in YAML; for this key it can only mean Off.
            Self::FormattingToolbar if raw == &serde_json::Value::Bool(false) => {
                Ok(Value::Toolbar(Toolbar::Off))
            }
            Self::FormattingToolbar => Toolbar::from_slug(slug()?)
                .map(Value::Toolbar)
                .ok_or_else(wrong),
            Self::ProseFont => {
                let name = slug()?.trim();
                if name.is_empty() {
                    Err(wrong())
                } else {
                    Ok(Value::Font(name.to_owned()))
                }
            }
            Self::SmartTypography | Self::TypewriterCentering => {
                raw.as_bool().map(Value::Flag).ok_or_else(wrong)
            }
            Self::FontSize | Self::LineHeight | Self::ColumnWidth | Self::AutosaveDelay => raw
                .as_f64()
                .and_then(|number| self.clamp(number))
                .map(Value::Number)
                .ok_or_else(wrong),
        }
    }

    /// `value` as the files write it.
    fn to_json(self, value: &Value) -> serde_json::Value {
        match value {
            Value::Theme(theme) => theme.slug().into(),
            Value::Paragraph(style) => style.slug().into(),
            Value::Toolbar(toolbar) => toolbar.slug().into(),
            Value::Font(name) => name.clone().into(),
            Value::Flag(on) => (*on).into(),
            Value::Number(number) if number.fract() == 0.0 => (*number as i64).into(),
            Value::Number(number) => serde_json::Number::from_f64(*number)
                .map_or(serde_json::Value::Null, serde_json::Value::Number),
        }
    }
}

/// What one file's `settings:` holds: the known settings it names, and
/// every other key as it was.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SettingsMap {
    values: BTreeMap<Key, Value>,
    pub extra: Extra,
}

impl SettingsMap {
    /// Reads a `settings:` map. Nothing under the key reads as an empty map.
    pub fn parse(raw: &serde_json::Value) -> Result<Self, String> {
        let mut map = Self::default();
        let object = match raw {
            serde_json::Value::Null => return Ok(map),
            serde_json::Value::Object(object) => object,
            other => return Err(format!("settings holds {other}, which is not a map")),
        };
        for (name, value) in object {
            match Key::from_name(name) {
                Some(key) => {
                    map.values.insert(key, key.parse(value)?);
                }
                None => {
                    map.extra.insert(name.clone(), value.clone());
                }
            }
        }
        Ok(map)
    }

    /// The map as the files write it.
    pub fn to_json(&self) -> serde_json::Value {
        let mut object: serde_json::Map<String, serde_json::Value> = self
            .extra
            .iter()
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect();
        for (key, value) in &self.values {
            object.insert(key.name().to_owned(), key.to_json(value));
        }
        serde_json::Value::Object(object)
    }

    pub fn get(&self, key: Key) -> Option<&Value> {
        self.values.get(&key)
    }

    pub fn holds(&self, key: Key) -> bool {
        self.values.contains_key(&key)
    }

    pub fn insert(&mut self, key: Key, value: Value) {
        self.values.insert(key, value);
    }

    pub fn remove(&mut self, key: Key) {
        self.values.remove(&key);
    }

    /// Whether the map holds nothing at all, unknown keys included.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty() && self.extra.is_empty()
    }

    /// How many of the settings the window shows the map holds: the dots of
    /// a story's tab and the number in its pill.
    pub fn shown_count(&self) -> usize {
        Key::SHOWN.iter().filter(|key| self.holds(**key)).count()
    }

    /// A story sets `key` to `value`: kept as the story's own value unless
    /// it equals `global`'s, which removes it, so the file holds only what
    /// the story changes.
    pub fn set_override(&mut self, key: Key, value: Value, global: &Settings) {
        if global.get(key) == value {
            self.remove(key);
        } else {
            self.insert(key, value);
        }
    }
}

impl Serialize for SettingsMap {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_json().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SettingsMap {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = serde_json::Value::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

/// A full set of settings: what is in effect at one place.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub theme: ThemeKey,
    pub prose_font: String,
    pub font_size: f64,
    pub line_height: f64,
    pub column_width: f64,
    pub paragraph_style: ParagraphKey,
    pub smart_typography: bool,
    pub autosave_delay: f64,
    pub formatting_toolbar: Toolbar,
    pub typewriter_centering: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let default = |key: Key| key.range().map_or(0.0, |range| range.default);
        Self {
            theme: ThemeKey::default(),
            prose_font: DEFAULT_FONT.to_owned(),
            font_size: default(Key::FontSize),
            line_height: default(Key::LineHeight),
            column_width: default(Key::ColumnWidth),
            paragraph_style: ParagraphKey::default(),
            smart_typography: true,
            autosave_delay: default(Key::AutosaveDelay),
            formatting_toolbar: Toolbar::default(),
            typewriter_centering: false,
        }
    }
}

impl Settings {
    /// The value of `key`.
    pub fn get(&self, key: Key) -> Value {
        match key {
            Key::Theme => Value::Theme(self.theme),
            Key::ProseFont => Value::Font(self.prose_font.clone()),
            Key::FontSize => Value::Number(self.font_size),
            Key::LineHeight => Value::Number(self.line_height),
            Key::ColumnWidth => Value::Number(self.column_width),
            Key::ParagraphStyle => Value::Paragraph(self.paragraph_style),
            Key::SmartTypography => Value::Flag(self.smart_typography),
            Key::AutosaveDelay => Value::Number(self.autosave_delay),
            Key::FormattingToolbar => Value::Toolbar(self.formatting_toolbar),
            Key::TypewriterCentering => Value::Flag(self.typewriter_centering),
        }
    }

    /// Sets `key` to `value`; a value of the wrong kind changes nothing.
    pub fn set(&mut self, key: Key, value: &Value) {
        match (key, value) {
            (Key::Theme, Value::Theme(theme)) => self.theme = *theme,
            (Key::ProseFont, Value::Font(name)) => self.prose_font = name.clone(),
            (Key::FontSize, Value::Number(n)) => self.font_size = *n,
            (Key::LineHeight, Value::Number(n)) => self.line_height = *n,
            (Key::ColumnWidth, Value::Number(n)) => self.column_width = *n,
            (Key::ParagraphStyle, Value::Paragraph(style)) => self.paragraph_style = *style,
            (Key::SmartTypography, Value::Flag(on)) => self.smart_typography = *on,
            (Key::AutosaveDelay, Value::Number(n)) => self.autosave_delay = *n,
            (Key::FormattingToolbar, Value::Toolbar(toolbar)) => {
                self.formatting_toolbar = *toolbar;
            }
            (Key::TypewriterCentering, Value::Flag(on)) => self.typewriter_centering = *on,
            _ => {}
        }
    }

    /// These settings with every value `map` holds put over them.
    pub fn overlaid(&self, map: &SettingsMap) -> Self {
        let mut settings = self.clone();
        for (key, value) in &map.values {
            settings.set(*key, value);
        }
        settings
    }
}

#[cfg(test)]
mod tests;
