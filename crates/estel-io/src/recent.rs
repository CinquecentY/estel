//! `recent_projects.json`: the projects opened lately, newest first, with
//! the path, the story's title and when it was opened.
//!
//! A file that is missing or cannot be read is an empty list, never an
//! error; it is left as it is until the next project opens, when a fresh
//! list takes its place. A clean close never writes such a file, and
//! changes only the entry of the project it closes.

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
    /// What the launcher's backdrop shows of the project. One that cannot
    /// be read is none.
    #[serde(
        default,
        deserialize_with = "backdrop_or_none",
        skip_serializing_if = "Option::is_none"
    )]
    pub backdrop: Option<Backdrop>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// What the launcher's backdrop shows of a project: the title of the scene
/// that held the caret at the last clean close, some of its text, and the
/// outline around it. Keys it does not know are not kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Backdrop {
    pub scene: String,
    pub text: String,
    /// A line that cannot be read is left out.
    #[serde(deserialize_with = "lines_that_read")]
    pub outline: Vec<OutlineLine>,
}

/// One line of a backdrop's outline. The containers above the scene come
/// first, so a line's depth follows from the order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutlineLine {
    pub kind: Kind,
    pub title: String,
    pub words: u64,
    /// The scene that held the caret.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub current: bool,
}

/// What an outline line stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Arc,
    Chapter,
    Scene,
}

/// What a clean close does with an entry's backdrop.
#[derive(Debug, Clone, PartialEq)]
pub enum Snippet {
    Set(Backdrop),
    /// The scene is still unsaved: the backdrop stays as it was.
    Keep,
    /// The project has no scene: the backdrop goes.
    Clear,
}

/// What a clean close did to the list.
#[derive(Debug, Clone, PartialEq)]
pub enum Closed {
    /// The entry was changed and the list written; the list as written.
    Written(Vec<RecentProject>),
    /// The list holds no entry for the project; nothing was written.
    NotListed,
    /// There is no list; nothing was written.
    Missing,
    /// The list cannot be read; nothing was written.
    Unreadable,
}

/// The most a backdrop may take in the list, written out.
pub const BACKDROP_LIMIT: usize = 4095;

impl Backdrop {
    /// The backdrop cut until it takes at most [`BACKDROP_LIMIT`] bytes in
    /// the list's file: first outline lines from the end farther from the
    /// current one (the later end when both are as far), then paragraphs of
    /// the text from its start, then characters from the end of the scene's
    /// title.
    pub fn fitted(mut self) -> Backdrop {
        while self.over() > 0 && !self.outline.is_empty() {
            let last = self.outline.len() - 1;
            match self.outline.iter().position(|line| line.current) {
                Some(current) if current > last - current => self.outline.remove(0),
                _ => self.outline.remove(last),
            };
        }
        while self.over() > 0 && !self.text.is_empty() {
            match self.text.find("\n\n") {
                Some(at) => drop(self.text.drain(..at + 2)),
                None => self.text.clear(),
            }
        }
        while self.over() > 0 && !self.scene.is_empty() {
            let keep = self.scene.len().saturating_sub(self.over());
            self.scene.truncate(self.scene.floor_char_boundary(keep));
        }
        self
    }

    /// How many bytes more than [`BACKDROP_LIMIT`] the backdrop takes as it
    /// stands in the list's file, written as [`write`] writes it.
    fn over(&self) -> usize {
        #[derive(Serialize)]
        struct Entry<'a> {
            backdrop: &'a Backdrop,
        }
        const KEY: &str = "\"backdrop\": ";
        let Ok(text) = list_text(&[Entry { backdrop: self }]) else {
            return usize::MAX;
        };
        let start = text.find(KEY).map_or(0, |at| at + KEY.len());
        let end = text.rfind("\n  }").unwrap_or(text.len());
        end.saturating_sub(start).saturating_sub(BACKDROP_LIMIT)
    }
}

/// A list as its file holds it.
fn list_text<T: Serialize>(list: &[T]) -> serde_json::Result<String> {
    serde_json::to_string_pretty(list)
}

/// What a change of the list did.
#[derive(Debug, Clone, PartialEq)]
pub enum Changed {
    /// The list as written.
    Written(Vec<RecentProject>),
    /// Nothing to change; the list as it is.
    Kept(Vec<RecentProject>),
    /// There is no list and nothing to add; nothing was written.
    Missing,
    /// The list cannot be read; nothing was written.
    Unreadable,
}

/// The one way the list is written: `edit` gets the list as the file holds
/// it now (empty when there is none, or the file holds only white space),
/// so what another window wrote stays,
/// and gives the list to write, or none when nothing changes. A list that
/// cannot be read is never written over.
pub fn change(
    path: &Path,
    edit: impl FnOnce(Vec<RecentProject>) -> Option<Vec<RecentProject>>,
) -> Result<Changed, FileError> {
    let (list, missing) = match std::fs::read(path) {
        Ok(bytes) if bytes.trim_ascii().is_empty() => (Vec::new(), true),
        Ok(bytes) => match serde_json::from_slice::<Vec<RecentProject>>(&bytes) {
            Ok(list) => (list, false),
            Err(_) => return Ok(Changed::Unreadable),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (Vec::new(), true),
        Err(_) => return Ok(Changed::Unreadable),
    };
    let kept = (!missing).then(|| list.clone());
    match edit(list) {
        Some(list) => {
            write(path, &list)?;
            Ok(Changed::Written(list))
        }
        None => Ok(kept.map_or(Changed::Missing, Changed::Kept)),
    }
}

/// Changes the entry of the project in `folder`, if the list in `path` still
/// holds one, to `words` and `time` and the backdrop as `snippet` says, and
/// writes the list. A list that is missing, cannot be read or no longer
/// holds the project is left as it is.
pub fn closed(
    path: &Path,
    folder: &Path,
    words: Option<u64>,
    time: String,
    snippet: Snippet,
) -> Result<Closed, FileError> {
    let target = resolved(folder);
    let changed = change(path, |mut list| {
        let entry = list
            .iter_mut()
            .find(|entry| resolved(&entry.path) == target)?;
        entry.word_count = words;
        entry.time = time;
        match snippet {
            Snippet::Set(backdrop) => entry.backdrop = Some(backdrop.fitted()),
            Snippet::Keep => {}
            Snippet::Clear => entry.backdrop = None,
        }
        Some(list)
    })?;
    Ok(match changed {
        Changed::Written(list) => Closed::Written(list),
        Changed::Kept(_) => Closed::NotListed,
        Changed::Missing => Closed::Missing,
        Changed::Unreadable => Closed::Unreadable,
    })
}

fn backdrop_or_none<'de, D: Deserializer<'de>>(value: D) -> Result<Option<Backdrop>, D::Error> {
    Ok(
        serde_json::from_value(serde_json::Value::deserialize(value)?)
            .ok()
            .map(Backdrop::fitted),
    )
}

fn lines_that_read<'de, D: Deserializer<'de>>(value: D) -> Result<Vec<OutlineLine>, D::Error> {
    let lines = Vec::<serde_json::Value>::deserialize(value)?;
    Ok(lines
        .into_iter()
        .filter_map(|line| serde_json::from_value(line).ok())
        .collect())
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
/// is the same entry, kept under the spelling given here, with its keys
/// and its backdrop.
pub fn touched(
    mut list: Vec<RecentProject>,
    folder: &Path,
    title: &str,
    words: Option<u64>,
    time: String,
) -> Vec<RecentProject> {
    let target = resolved(folder);
    let (extra, backdrop) = match list
        .iter()
        .position(|entry| resolved(&entry.path) == target)
    {
        Some(at) => {
            let entry = list.remove(at);
            (entry.extra, entry.backdrop)
        }
        None => (Extra::new(), None),
    };
    list.insert(
        0,
        RecentProject {
            path: folder.to_path_buf(),
            title: title.to_owned(),
            time,
            word_count: words,
            backdrop,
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
    let text = list_text(list).map_err(|e| fail(std::io::Error::other(e)))?;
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

    /// An empty file, or one of white space only, is a missing list: the
    /// next project opened writes a list there. A file with anything else
    /// that cannot be read stays as it is.
    #[test]
    fn an_empty_list_file_counts_as_missing_and_a_damaged_one_stays() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        let add = |list| Some(touched(list, dir.path(), "Alpha", None, "t".into()));
        for empty in [&b""[..], b"  \n\t \r\n"] {
            std::fs::write(&path, empty).unwrap();
            assert_eq!(change(&path, |_| None).unwrap(), Changed::Missing);
            assert!(matches!(change(&path, add).unwrap(), Changed::Written(_)));
            assert_eq!(read(&path).len(), 1, "{empty:?}");
        }
        std::fs::write(&path, b" [ ").unwrap();
        assert_eq!(change(&path, add).unwrap(), Changed::Unreadable);
        assert_eq!(std::fs::read(&path).unwrap(), b" [ ");
    }

    /// A list that cannot be read for another reason than being missing,
    /// here a folder in its place, is never written over.
    #[test]
    fn a_list_that_cannot_be_read_is_left_unwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        std::fs::create_dir(&path).unwrap();
        let add = |list| Some(touched(list, dir.path(), "Alpha", None, "t".into()));
        assert_eq!(change(&path, add).unwrap(), Changed::Unreadable);
        assert!(path.is_dir());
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
