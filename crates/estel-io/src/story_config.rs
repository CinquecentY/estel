//! `.story/project.yaml`: what one story keeps for itself. Today that is the
//! settings the story changes, under `settings:`; every other key is kept as
//! it is.
//!
//! The file is made at the story's first own setting. A file that cannot be
//! read is never written, moved or deleted: the story uses Global Defaults
//! until the file reads again.

use std::path::Path;

use crate::fs::read_text;
use crate::manifest::Extra;
use crate::settings::SettingsMap;

/// The name of the file in `.story/`.
pub const FILE_NAME: &str = "project.yaml";

/// What the file holds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StoryConfig {
    /// The story's own settings.
    pub settings: SettingsMap,
    pub extra: Extra,
}

/// The result of reading the file.
#[derive(Debug, Clone, PartialEq)]
pub enum StoryRead {
    Readable(StoryConfig),
    /// There is no file yet.
    Missing,
    /// The file is there but cannot be read; it must be left as it is.
    Damaged(String),
}

impl StoryConfig {
    /// Reads the file at `path`.
    pub fn read(path: &Path) -> StoryRead {
        match std::fs::symlink_metadata(path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return StoryRead::Missing;
            }
            _ => {}
        }
        match read_text(path) {
            Ok(text) => Self::parse(&text).map_or_else(
                |reason| StoryRead::Damaged(format!("{}: {reason}", path.display())),
                StoryRead::Readable,
            ),
            Err(error) => StoryRead::Damaged(error.to_string()),
        }
    }

    /// Reads the text of the file.
    pub fn parse(text: &str) -> Result<Self, String> {
        if text.trim().is_empty() {
            return Ok(Self::default());
        }
        let raw: serde_json::Value =
            serde_saphyr::from_str(text).map_err(|error| error.to_string())?;
        let mut object = match raw {
            serde_json::Value::Null => return Ok(Self::default()),
            serde_json::Value::Object(object) => object,
            other => return Err(format!("the file holds {other}, which is not a map")),
        };
        let settings = match object.remove("settings") {
            Some(raw) => SettingsMap::parse(&raw)?,
            None => SettingsMap::default(),
        };
        Ok(Self {
            settings,
            extra: object.into_iter().collect(),
        })
    }

    /// The text of the file: `settings:` only when the story has settings
    /// of its own, every other key as it was. Nothing at all is an empty
    /// file.
    pub fn to_text(&self) -> String {
        let mut object: serde_json::Map<String, serde_json::Value> = self
            .extra
            .iter()
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect();
        if !self.settings.is_empty() {
            object.insert("settings".into(), self.settings.to_json());
        }
        if object.is_empty() {
            return String::new();
        }
        serde_saphyr::to_string(&serde_json::Value::Object(object))
            .expect("a map of plain values always writes")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Key, Value};

    #[test]
    fn the_file_is_readable_missing_or_damaged() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        assert_eq!(StoryConfig::read(&path), StoryRead::Missing);
        for (text, readable) in [
            ("", true),
            ("settings:\n  font_size: 20\n", true),
            ("settings:\n", true),
            ("cover: a.jpg\n", true),
            ("settings:\n  font_size: 99\n", true),
            ("settings:\n  theme: neon\n", false),
            ("settings: 4\n", false),
            ("- a\n- b\n", false),
            ("settings: [\n", false),
        ] {
            std::fs::write(&path, text).unwrap();
            let read = StoryConfig::read(&path);
            assert_eq!(
                matches!(read, StoryRead::Readable(_)),
                readable,
                "{text:?}: {read:?}"
            );
        }
        std::fs::write(&path, [0xff_u8, 0x00]).unwrap();
        assert!(matches!(StoryConfig::read(&path), StoryRead::Damaged(_)));
        let as_folder = folder.path().join("folder");
        std::fs::create_dir(&as_folder).unwrap();
        assert!(matches!(
            StoryConfig::read(&as_folder),
            StoryRead::Damaged(_)
        ));
    }

    #[test]
    fn only_the_storys_own_settings_and_the_other_keys_are_written() {
        let mut config =
            StoryConfig::parse("cover: a.jpg\nsettings:\n  sky: blue\n  font_size: 20\n").unwrap();
        let text = config.to_text();
        assert!(text.contains("cover: a.jpg"), "{text}");
        assert!(text.contains("font_size: 20"), "{text}");
        assert!(text.contains("sky: blue"), "{text}");
        assert!(!text.contains("version"), "{text}");
        // The last own setting goes: `settings:` keeps only the unknown key.
        config.settings.remove(Key::FontSize);
        assert!(config.to_text().contains("sky: blue"));
        config.settings.extra.clear();
        let text = config.to_text();
        assert!(!text.contains("settings"), "{text}");
        assert!(text.contains("cover: a.jpg"), "{text}");
        assert_eq!(StoryConfig::parse(&text).unwrap(), config);
        // Nothing at all is an empty file, which reads back as nothing.
        config.extra.clear();
        assert_eq!(config.to_text(), "");
        let mut fresh = StoryConfig::default();
        fresh.settings.insert(
            Key::ParagraphStyle,
            Value::Paragraph(crate::settings::ParagraphKey::BookIndent),
        );
        assert_eq!(
            fresh.to_text(),
            "settings:\n  paragraph_style: book-indent\n"
        );
    }
}
