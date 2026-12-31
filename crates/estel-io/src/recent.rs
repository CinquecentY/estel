//! `recent_projects.json`: the projects opened lately, newest first, with
//! the path, the story's title and when it was opened.
//!
//! A file that is missing or cannot be read is an empty list, never an
//! error; it is left as it is until the next project opens, when a fresh
//! list takes its place.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};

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
    /// The manuscript's words when the project was last open. A value
    /// that is not a whole number is no count.
    #[serde(
        default,
        deserialize_with = "count_or_none",
        skip_serializing_if = "Option::is_none"
    )]
    pub word_count: Option<u64>,
    #[serde(flatten)]
    pub extra: Extra,
}

fn count_or_none<'de, D: Deserializer<'de>>(value: D) -> Result<Option<u64>, D::Error> {
    Ok(serde_json::Value::deserialize(value)?.as_u64())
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

/// `list` with the project in `folder` at its top, open `time` with
/// `words` in its manuscript. The same folder reached by another spelling
/// is the same entry, kept under the spelling given here.
pub fn touched(
    mut list: Vec<RecentProject>,
    folder: &Path,
    title: &str,
    words: Option<u64>,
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
            word_count: words,
            extra,
        },
    );
    list
}

/// `list` without the entry kept under `path`. Only the list changes.
pub fn removed(mut list: Vec<RecentProject>, path: &Path) -> Vec<RecentProject> {
    list.retain(|entry| entry.path != path);
    list
}

/// The units an age is counted in, from the smallest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgeUnit {
    Minutes,
    Hours,
    Days,
    Weeks,
    Months,
    Years,
}

/// How long ago something was: a whole count of the largest unit that
/// fits, at least one minute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Age {
    pub count: i64,
    pub unit: AgeUnit,
}

/// How long ago `time` was at `now`, both as the list writes times; under a
/// minute counts as one. `None` when either cannot be read.
pub fn age(time: &str, now: &str) -> Option<Age> {
    let then: jiff::Timestamp = time.parse().ok()?;
    let now: jiff::Timestamp = now.parse().ok()?;
    let minutes = (now.as_second() - then.as_second()).max(0) / 60;
    let (count, unit) = match minutes {
        m if m < 60 => (m.max(1), AgeUnit::Minutes),
        m if m < 60 * 24 => (m / 60, AgeUnit::Hours),
        m if m < 60 * 24 * 7 => (m / (60 * 24), AgeUnit::Days),
        m if m < 60 * 24 * 30 => (m / (60 * 24 * 7), AgeUnit::Weeks),
        m if m < 60 * 24 * 365 => (m / (60 * 24 * 30), AgeUnit::Months),
        m => (m / (60 * 24 * 365), AgeUnit::Years),
    };
    Some(Age { count, unit })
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
        let list = touched(Vec::new(), &a, "Alpha", None, "t1".into());
        let mut list = touched(list, &b, "Beta", Some(9), "t2".into());
        list[1].extra.insert("cover".into(), serde_json::json!("x"));
        // The same folder by another spelling.
        let again = dir.path().join("B").join("..").join("A");
        let list = touched(list, &again, "Alpha 2", Some(4), "t3".into());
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
        let list = touched(Vec::new(), dir.path(), "Iron & Rust", None, now());
        write(&path, &list).unwrap();
        assert_eq!(read(&path), list);
        let text = std::fs::read_to_string(&path).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let mut keys: Vec<&String> = value[0].as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["path", "time", "title"]);
        assert!(!text.contains("version"));
    }

    #[test]
    fn a_word_count_that_is_no_whole_number_reads_as_none_and_others_keys_stay() {
        let text = r#"[
            {"path": "a", "title": "A", "time": "t", "word_count": 64280},
            {"path": "b", "title": "B", "time": "t", "word_count": -3},
            {"path": "c", "title": "C", "time": "t", "word_count": "many", "cover": 1},
            {"path": "d", "title": "D", "time": "t", "word_count": 2.5},
            {"path": "e", "title": "E", "time": "t"}
        ]"#;
        let list: Vec<RecentProject> = serde_json::from_str(text).unwrap();
        let counts: Vec<_> = list.iter().map(|entry| entry.word_count).collect();
        assert_eq!(counts, [Some(64280), None, None, None, None]);
        assert_eq!(list[2].extra["cover"], serde_json::json!(1));
        let written = serde_json::to_value(&list).unwrap();
        assert_eq!(written[0]["word_count"], serde_json::json!(64280));
        assert!(written[4].get("word_count").is_none());
    }

    #[test]
    fn removing_an_entry_keeps_the_others_in_order() {
        let list = touched(Vec::new(), Path::new("a"), "A", None, "t".into());
        let list = touched(list, Path::new("b"), "B", None, "t".into());
        let list = touched(list, Path::new("c"), "C", None, "t".into());
        let titles: Vec<_> = removed(list, Path::new("b"))
            .into_iter()
            .map(|entry| entry.title)
            .collect();
        assert_eq!(titles, ["C", "A"]);
    }

    #[test]
    fn an_age_reads_in_the_largest_whole_unit() {
        let now = "2026-12-31T12:00:00Z";
        use AgeUnit::*;
        let at = |count, unit| Some(Age { count, unit });
        for (then, shown) in [
            ("2026-12-31T12:00:00Z", at(1, Minutes)),
            ("2026-12-31T12:00:30Z", at(1, Minutes)),
            ("2026-12-31T11:01:00Z", at(59, Minutes)),
            ("2026-12-31T10:00:00Z", at(2, Hours)),
            ("2026-12-30T12:00:01Z", at(23, Hours)),
            ("2026-12-28T12:00:00Z", at(3, Days)),
            ("2026-12-17T12:00:00Z", at(2, Weeks)),
            ("2026-12-01T12:00:00Z", at(1, Months)),
            ("2025-12-31T12:00:00Z", at(1, Years)),
            ("not a time", None),
        ] {
            assert_eq!(age(then, now), shown, "{then}");
        }
    }
}
