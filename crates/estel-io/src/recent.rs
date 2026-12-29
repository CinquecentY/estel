//! `recent_projects.json`: the projects opened lately, newest first, with
//! the path, the story's title and when it was opened.
//!
//! A file that is missing or cannot be read is an empty list, never an
//! error; it is left as it is until the next project opens, when a fresh
//! list takes its place.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::fs::{FileError, write_atomic};
use crate::manifest::Extra;

/// The name of the file in the config folder.
pub const FILE_NAME: &str = "recent_projects.json";

/// One project of the list. Keys Estel does not know are kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecentProject {
    pub path: PathBuf,
    pub title: String,
    /// When it was last opened, as an RFC 3339 time.
    pub time: String,
    #[serde(flatten)]
    pub extra: Extra,
}

/// The list in `path`; empty when it is missing or cannot be read.
pub fn read(path: &Path) -> Vec<RecentProject> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// The place a folder resolves to, as the project lock finds it; the path
/// as given when it cannot be resolved.
fn resolved(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// `list` with the project in `folder` at its top, opened `time`. The same
/// folder reached by another spelling is the same entry, kept under the
/// spelling given here.
pub fn touched(
    mut list: Vec<RecentProject>,
    folder: &Path,
    title: &str,
    time: String,
) -> Vec<RecentProject> {
    let target = resolved(folder);
    let extra = match list
        .iter()
        .position(|entry| resolved(&entry.path) == target)
    {
        Some(at) => list.remove(at).extra,
        None => Extra::new(),
    };
    list.insert(
        0,
        RecentProject {
            path: folder.to_path_buf(),
            title: title.to_owned(),
            time,
            extra,
        },
    );
    list
}

/// The time now, as the list writes it.
pub fn now() -> String {
    jiff::Timestamp::now().to_string()
}

/// Writes `list` to `path` in one step, making its folder first.
pub fn write(path: &Path, list: &[RecentProject]) -> Result<(), FileError> {
    let fail = |source| FileError::Write {
        path: path.to_path_buf(),
        source,
    };
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(fail)?;
    }
    let text = serde_json::to_string_pretty(list).map_err(|e| fail(std::io::Error::other(e)))?;
    write_atomic(path, &(text + "\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_or_unreadable_list_is_empty_and_left_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        assert!(read(&path).is_empty());
        std::fs::write(&path, b"{not json").unwrap();
        assert!(read(&path).is_empty());
        assert_eq!(std::fs::read(&path).unwrap(), b"{not json");
    }

    #[test]
    fn an_opened_project_goes_to_the_top_once_and_unknown_keys_stay() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("A"), dir.path().join("B"));
        std::fs::create_dir(&a).unwrap();
        std::fs::create_dir(&b).unwrap();
        let list = touched(Vec::new(), &a, "Alpha", "t1".into());
        let mut list = touched(list, &b, "Beta", "t2".into());
        list[1].extra.insert("cover".into(), serde_json::json!("x"));
        // The same folder by another spelling.
        let again = dir.path().join("B").join("..").join("A");
        let list = touched(list, &again, "Alpha 2", "t3".into());
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].path, again);
        assert_eq!(list[0].title, "Alpha 2");
        assert_eq!(list[0].time, "t3");
        assert_eq!(list[0].extra["cover"], serde_json::json!("x"));
        assert_eq!(list[1].title, "Beta");
    }

    #[test]
    fn the_list_reads_back_as_written_with_no_version_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config").join(FILE_NAME);
        let list = touched(Vec::new(), dir.path(), "Iron & Rust", now());
        write(&path, &list).unwrap();
        assert_eq!(read(&path), list);
        let text = std::fs::read_to_string(&path).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let mut keys: Vec<&String> = value[0].as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["path", "time", "title"]);
        assert!(!text.contains("version"));
    }
}
