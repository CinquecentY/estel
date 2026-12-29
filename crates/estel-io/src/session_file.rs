//! `.story/workspace.json`: what was open and where, when the project was
//! last closed. The one project file that may fall back to defaults: a file
//! that cannot be read means a fresh start, and nothing else changes.

use serde::{Deserialize, Serialize};

/// The whole session. Keys Estel does not know are ignored.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceFile {
    pub panes: Vec<Pane>,
    pub active_pane: usize,
    /// The left dock. One that cannot be read is the default, and the rest
    /// of the file still counts.
    #[serde(deserialize_with = "lenient")]
    pub left_dock: LeftDock,
    /// The ids of the containers folded in the Manuscript tree. A value
    /// that cannot be read leaves every container open.
    #[serde(deserialize_with = "lenient")]
    pub collapsed: Vec<String>,
    /// Whether the story timeline is hidden in the window. A value that
    /// cannot be read shows it.
    #[serde(deserialize_with = "lenient")]
    pub timeline_collapsed: bool,
}

/// Whether the left dock is open and how wide the writer made it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LeftDock {
    pub open: bool,
    pub width: f64,
}

impl Default for LeftDock {
    /// A new project: open, 244 px wide.
    fn default() -> Self {
        Self {
            open: true,
            width: 244.0,
        }
    }
}

/// Reads a value, or gives its default when the value is not of its shape.
fn lenient<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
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
    /// Reads the text of a file; `None` when it is not a session.
    pub fn parse(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }

    /// The file's text.
    pub fn to_text(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).expect("plain data always serializes");
        text.push('\n');
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// The session in the file at `path`, or the defaults.
    fn read(path: &Path) -> WorkspaceFile {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| WorkspaceFile::parse(&text))
            .unwrap_or_default()
    }

    /// One pane showing the manuscript.
    fn of_manuscript(
        scroll: Option<Scroll>,
        caret: Option<Caret>,
        left_dock: LeftDock,
    ) -> WorkspaceFile {
        WorkspaceFile {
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
            left_dock,
            collapsed: vec!["con_1".into()],
            timeline_collapsed: false,
        }
    }

    fn manuscript_tab(file: &WorkspaceFile) -> Option<&Tab> {
        file.panes
            .first()?
            .tabs
            .iter()
            .find(|tab| tab.kind == MANUSCRIPT)
    }

    #[test]
    fn a_session_reads_back_as_written() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("workspace.json");
        let file = of_manuscript(
            Some(Scroll {
                scene: "scn_1".into(),
                offset: 120.5,
            }),
            Some(Caret {
                scene: "scn_2".into(),
                anchor: 3,
                head: 7,
            }),
            LeftDock {
                open: false,
                width: 300.0,
            },
        );
        std::fs::write(&path, file.to_text()).unwrap();
        assert_eq!(read(&path), file);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"kind\": \"manuscript\""), "{text}");
        assert!(!text.contains("version"), "{text}");
        assert!(text.contains("\"left_dock\""), "{text}");
        assert!(text.contains("\"collapsed\""), "{text}");
    }

    #[test]
    fn folds_that_cannot_be_read_leave_everything_open_and_the_rest_still_counts() {
        for folds in ["3", "\"con_1\"", "[1, 2]", "null", "{}"] {
            let file = WorkspaceFile::parse(&format!(
                r#"{{ "left_dock": {{ "open": false, "width": 200 }}, "collapsed": {folds} }}"#
            ))
            .unwrap();
            assert!(file.collapsed.is_empty(), "{folds}");
            assert!(!file.left_dock.open, "{folds}");
        }
        let file = WorkspaceFile::parse(r#"{ "collapsed": ["con_a", "con_b"] }"#).unwrap();
        assert_eq!(file.collapsed, ["con_a", "con_b"]);
        assert!(WorkspaceFile::parse("{}").unwrap().collapsed.is_empty());
    }

    #[test]
    fn a_left_dock_that_cannot_be_read_is_the_default_and_the_rest_still_counts() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("workspace.json");
        assert_eq!(WorkspaceFile::default().left_dock, LeftDock::default());
        for dock in [
            "3",
            "\"wide\"",
            "{ \"open\": \"yes\", \"width\": 200 }",
            "null",
        ] {
            std::fs::write(
                &path,
                format!(
                    r#"{{ "panes": [ {{ "tabs": [ {{ "kind": "manuscript",
                         "caret": {{ "scene": "scn_1", "anchor": 2, "head": 4 }} }} ] }} ],
                         "left_dock": {dock} }}"#
                ),
            )
            .unwrap();
            let file = read(&path);
            assert_eq!(file.left_dock, LeftDock::default(), "{dock}");
            assert_eq!(
                manuscript_tab(&file).unwrap().caret.as_ref().unwrap().head,
                4
            );
        }
        std::fs::write(
            &path,
            r#"{ "left_dock": { "open": false, "width": 199.5 } }"#,
        )
        .unwrap();
        assert_eq!(
            read(&path).left_dock,
            LeftDock {
                open: false,
                width: 199.5
            }
        );
    }

    #[test]
    fn the_timeline_is_shown_unless_the_file_says_it_is_hidden() {
        let read = |text: &str| WorkspaceFile::parse(text).unwrap().timeline_collapsed;
        assert!(!read("{}"));
        assert!(!read(r#"{ "timeline_collapsed": "yes" }"#));
        assert!(!read(r#"{ "timeline_collapsed": null }"#));
        assert!(read(r#"{ "timeline_collapsed": true }"#));
        let file = WorkspaceFile {
            timeline_collapsed: true,
            ..WorkspaceFile::default()
        };
        assert!(
            WorkspaceFile::parse(&file.to_text())
                .unwrap()
                .timeline_collapsed
        );
    }

    #[test]
    fn a_missing_or_damaged_file_gives_the_defaults_and_stays_as_it_is() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("workspace.json");
        assert_eq!(read(&path), WorkspaceFile::default());
        for text in ["{ not json", "[1, 2]", "", "{\"panes\": 3}"] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(read(&path), WorkspaceFile::default());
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
        let file = read(&path);
        let tab = manuscript_tab(&file).unwrap();
        assert_eq!(tab.scroll, None);
        assert_eq!(tab.caret, None);
        assert!(!tab.preview);
    }
}
