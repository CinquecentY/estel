//! A story's own settings, kept in `.story/project.yaml`: read once when the
//! project opens, written through the project's write gate at each change.
//! A file that could not be read is never written, so the writer's file
//! stays as it was; the story uses Global Defaults meanwhile.

use estel_io::project::STORY_DIR;
use estel_io::settings::SettingsMap;
use estel_io::story_config::{self, StoryConfig, StoryRead};

use super::WorkspaceSession;
use crate::document_store::StoreError;

/// What the session knows of the story's own settings.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum StorySettings {
    /// No project is open.
    #[default]
    NoProject,
    /// The story has no settings file yet.
    Missing,
    Readable(StoryConfig),
    /// The file could not be read; it is left as it is.
    Damaged(String),
}

/// Why a story's settings were not written.
#[derive(Debug, thiserror::Error)]
pub enum StoryWriteError {
    #[error("the story's settings file cannot be read, so it is not written")]
    Damaged,
    #[error("no project is open")]
    NoProject,
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl StorySettings {
    /// The story's own values: none when the file is missing or damaged.
    pub fn overrides(&self) -> Option<&SettingsMap> {
        match self {
            Self::Readable(config) => Some(&config.settings),
            _ => None,
        }
    }

    /// The story can take settings of its own: a project is open and its
    /// file is missing or could be read.
    pub fn is_writable(&self) -> bool {
        matches!(self, Self::Missing | Self::Readable(_))
    }
}

impl WorkspaceSession {
    /// Reads the story's settings file of the project in `root`, under the
    /// lock. A file reached through a link counts as one that cannot be
    /// read.
    pub(super) fn read_story_settings(&self, root: &std::path::Path) -> StorySettings {
        let path = root.join(STORY_DIR).join(story_config::FILE_NAME);
        if let Err(error) = self.store.gate().check(&path) {
            return StorySettings::Damaged(error.to_string());
        }
        match StoryConfig::read(&path) {
            StoryRead::Readable(config) => StorySettings::Readable(config),
            StoryRead::Missing => StorySettings::Missing,
            StoryRead::Damaged(reason) => {
                eprintln!(
                    "estel: {reason}; the story uses Global Defaults and the file is left as it is"
                );
                StorySettings::Damaged(reason)
            }
        }
    }

    /// The story's own settings, as read at open and changed since.
    pub fn story_settings(&self) -> &StorySettings {
        &self.story
    }

    /// Gives the story `settings` as its own and writes the file at once,
    /// keeping every other key it held. When the write fails the change
    /// still holds for this session and the error says why. A damaged file
    /// is never written.
    pub fn set_story_overrides(&mut self, settings: SettingsMap) -> Result<(), StoryWriteError> {
        let mut config = match &self.story {
            StorySettings::NoProject => return Err(StoryWriteError::NoProject),
            StorySettings::Damaged(_) => return Err(StoryWriteError::Damaged),
            StorySettings::Missing => StoryConfig::default(),
            StorySettings::Readable(config) => config.clone(),
        };
        let Some(folder) = &self.folder else {
            return Err(StoryWriteError::NoProject);
        };
        let path = folder.join(STORY_DIR).join(story_config::FILE_NAME);
        config.settings = settings;
        let written = self.store.write(&path, &config.to_text());
        self.story = StorySettings::Readable(config);
        written.map_err(StoryWriteError::from)
    }
}
