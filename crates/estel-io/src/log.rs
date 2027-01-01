//! `logs/estel.log`: one line per event, appended. A line holds the time,
//! the project folder, a fixed reason and the paths of the journal files
//! concerned; never any text of a story and never a title.
//!
//! The folder is set once by the program at start. Until then nothing is
//! logged, so a test or a run with its settings elsewhere never writes the
//! real log.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The name of the log file inside its folder.
pub const FILE_NAME: &str = "estel.log";
/// Above this size the file is renamed to `estel.log.1` before the next
/// line; one older file is kept.
pub const MOST_BYTES: u64 = 1024 * 1024;

static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Sets the folder the program logs into, once; later calls change nothing.
pub fn set_folder(folder: Option<PathBuf>) {
    let _ = FOLDER.set(folder);
}

/// The folder the program logs into, once it is set and when it has one.
pub fn folder() -> Option<&'static Path> {
    FOLDER.get()?.as_deref()
}

/// Writes `line` into the program's log, when it has one. A log that
/// cannot be written is passed over.
pub fn line(project: &Path, line: &str) {
    if let Some(Some(folder)) = FOLDER.get() {
        let _ = append(folder, project, line);
    }
}

/// Appends one line for `project` to the log in `folder`.
pub fn append(folder: &Path, project: &Path, line: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let file = folder.join(FILE_NAME);
    if std::fs::metadata(&file).is_ok_and(|meta| meta.len() > MOST_BYTES) {
        std::fs::rename(&file, folder.join(format!("{FILE_NAME}.1")))?;
    }
    let time = jiff::Timestamp::now().strftime("%Y-%m-%dT%H:%M:%SZ");
    let mut out = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)?;
    // One write for the whole line, so lines from two threads never mix.
    out.write_all(format!("{time} {}: {line}\n", project.display()).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::{FILE_NAME, MOST_BYTES, append};

    #[test]
    fn lines_are_appended_and_a_full_log_is_set_aside_once() {
        let folder = tempfile::tempdir().unwrap();
        let logs = folder.path().join("logs");
        let project = std::path::Path::new("C:/Story");
        append(&logs, project, "first").unwrap();
        append(&logs, project, "second").unwrap();
        let text = std::fs::read_to_string(logs.join(FILE_NAME)).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with("C:/Story: first"), "{}", lines[0]);
        std::fs::write(logs.join(FILE_NAME), vec![b'x'; MOST_BYTES as usize + 1]).unwrap();
        append(&logs, project, "third").unwrap();
        let kept = std::fs::metadata(logs.join(format!("{FILE_NAME}.1"))).unwrap();
        assert_eq!(kept.len(), MOST_BYTES + 1);
        let text = std::fs::read_to_string(logs.join(FILE_NAME)).unwrap();
        assert_eq!(text.lines().count(), 1);
    }
}
