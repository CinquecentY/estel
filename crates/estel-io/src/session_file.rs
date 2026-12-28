//! `.story/workspace.json`: what was open and where, when the project was
//! last closed. The one project file that may fall back to defaults: a file
//! that cannot be read means a fresh start, and nothing else changes.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::fs::{FileError, write_atomic};

/// The whole session. Keys Estel does not know are ignored.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceFile {
    pub panes: Vec<Pane>,
    pub active_pane: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pane {
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub recent: Vec<usize>,
}

/// One tab.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tab {
    /// `scene`, `container` or `manuscript`.
    pub kind: String,
    /// The scene or container shown; none for the manuscript.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub preview: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scroll: Option<Scroll>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caret: Option<Caret>,
}

/// Where the tab is scrolled to: the first scene on screen and how far the
/// top of the view is below that scene's top, in pixels.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Scroll {
    pub scene: String,
    pub offset: f64,
}

/// The selection of a tab, in one scene: byte offsets into the text of the
/// scene's blocks, counted with one byte between two blocks.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Caret {
    pub scene: String,
    pub anchor: usize,
    pub head: usize,
}

/// The kind of tab that shows the whole manuscript.
pub const MANUSCRIPT: &str = "manuscript";

impl WorkspaceFile {
    /// Reads the file, or gives the defaults when it is missing or cannot
    /// be read. The file is never changed here.
    pub fn read_or_default(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_default()
    }

    /// The file's text.
    pub fn to_text(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).expect("plain data always serializes");
        text.push('\n');
        text
    }

    /// Writes the file in one atomic step.
    pub fn write(&self, path: &Path) -> Result<(), FileError> {
        write_atomic(path, &self.to_text())
    }

    /// The tab of the manuscript in the active pane, if there is one.
    pub fn manuscript_tab(&self) -> Option<&Tab> {
        self.panes
            .get(self.active_pane)
            .and_then(|pane| pane.tabs.iter().find(|tab| tab.kind == MANUSCRIPT))
    }

    /// A session of one pane that shows the manuscript.
    pub fn of_manuscript(scroll: Option<Scroll>, caret: Option<Caret>) -> Self {
        Self {
            panes: vec![Pane {
                tabs: vec![Tab {
                    kind: MANUSCRIPT.to_owned(),
                    id: None,
                    preview: false,
                    scroll,
                    caret,
                }],
                active: 0,
                recent: vec![0],
            }],
            active_pane: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_reads_back_as_written() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("workspace.json");
        let file = WorkspaceFile::of_manuscript(
            Some(Scroll {
                scene: "scn_1".into(),
                offset: 120.5,
            }),
            Some(Caret {
                scene: "scn_2".into(),
                anchor: 3,
                head: 7,
            }),
        );
        file.write(&path).unwrap();
        assert_eq!(WorkspaceFile::read_or_default(&path), file);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"kind\": \"manuscript\""), "{text}");
        assert!(!text.contains("version"), "{text}");
    }

    #[test]
    fn a_missing_or_damaged_file_gives_the_defaults_and_stays_as_it_is() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("workspace.json");
        assert_eq!(
            WorkspaceFile::read_or_default(&path),
            WorkspaceFile::default()
        );
        for text in ["{ not json", "[1, 2]", "", "{\"panes\": 3}"] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(
                WorkspaceFile::read_or_default(&path),
                WorkspaceFile::default()
            );
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        }
    }

    #[test]
    fn missing_keys_are_defaults_and_unknown_keys_are_ignored() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("workspace.json");
        std::fs::write(
            &path,
            r#"{ "panes": [ { "tabs": [ { "kind": "manuscript", "later": 1 } ] } ],
                 "left_dock": { "open": true, "width": 244 }, "mode": "draft" }"#,
        )
        .unwrap();
        let file = WorkspaceFile::read_or_default(&path);
        let tab = file.manuscript_tab().unwrap();
        assert_eq!(tab.scroll, None);
        assert_eq!(tab.caret, None);
        assert!(!tab.preview);
    }
}
