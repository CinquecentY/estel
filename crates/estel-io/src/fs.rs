//! Reading and writing one file.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use thiserror::Error;

/// A file could not be read or written. The error names the file.
#[derive(Debug, Error)]
pub enum FileError {
    #[error("cannot read {}: {source}", path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("{} is not valid UTF-8 text", path.display())]
    NotUtf8 { path: PathBuf },
    #[error("cannot write {}: {source}", path.display())]
    Write { path: PathBuf, source: io::Error },
}

/// Reads a whole file as UTF-8. A file with other bytes is an error: nothing
/// is ever replaced with a stand-in character.
pub fn read_text(path: &Path) -> Result<String, FileError> {
    let bytes = std::fs::read(path).map_err(|source| FileError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    String::from_utf8(bytes).map_err(|_| FileError::NotUtf8 {
        path: path.to_path_buf(),
    })
}

/// Replaces `path` in one step: the text goes to a temporary file in the same
/// folder, is flushed to disk, and is then renamed over the target. If any
/// step fails the target is as it was and the temporary file is removed.
pub fn write_atomic(path: &Path, contents: &str) -> Result<(), FileError> {
    let fail = |source| FileError::Write {
        path: path.to_path_buf(),
        source,
    };
    let folder = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let mut temporary = tempfile::NamedTempFile::new_in(folder).map_err(fail)?;
    temporary
        .write_all(contents.as_bytes())
        .and_then(|()| temporary.flush())
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(fail)?;
    // The temporary file starts private; give the file its old permissions.
    if let Ok(existing) = std::fs::metadata(path) {
        temporary
            .as_file()
            .set_permissions(existing.permissions())
            .map_err(fail)?;
    }
    temporary.persist(path).map_err(|error| fail(error.error))?;
    Ok(())
}

/// Makes a new, empty folder with a name that has not been used, under the
/// system's temporary folder, and keeps it after the program ends.
pub fn new_temp_folder(prefix: &str) -> Result<PathBuf, FileError> {
    tempfile::Builder::new()
        .prefix(prefix)
        .tempdir()
        .map(tempfile::TempDir::keep)
        .map_err(|source| FileError::Write {
            path: std::env::temp_dir(),
            source,
        })
}

#[cfg(test)]
mod tests {
    use super::{FileError, new_temp_folder, read_text, write_atomic};

    fn names(folder: &std::path::Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn writing_replaces_the_file_and_leaves_no_temporary_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("scene.md");
        std::fs::write(&path, "old").unwrap();
        write_atomic(&path, "new text\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new text\n");
        assert_eq!(names(folder.path()), ["scene.md"]);
    }

    #[test]
    fn writing_creates_a_file_that_did_not_exist() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("fresh.md");
        write_atomic(&path, "x").unwrap();
        assert_eq!(read_text(&path).unwrap(), "x");
    }

    #[test]
    fn a_failed_rename_leaves_the_target_and_no_temporary_file() {
        let folder = tempfile::tempdir().unwrap();
        // A folder cannot be replaced by a file, so the rename must fail.
        let path = folder.path().join("scene.md");
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("inside.md"), "keep").unwrap();
        let error = write_atomic(&path, "new").unwrap_err();
        assert!(matches!(error, FileError::Write { .. }));
        assert_eq!(names(folder.path()), ["scene.md"]);
        assert_eq!(
            std::fs::read_to_string(path.join("inside.md")).unwrap(),
            "keep"
        );
    }

    #[test]
    fn a_file_that_is_not_utf8_is_an_error_and_stays_as_it_is() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("odd.md");
        std::fs::write(&path, [0x66, 0xff, 0x6f]).unwrap();
        assert!(matches!(read_text(&path), Err(FileError::NotUtf8 { .. })));
        assert_eq!(std::fs::read(&path).unwrap(), [0x66, 0xff, 0x6f]);
    }

    #[test]
    fn a_new_temp_folder_is_empty_and_different_each_time() {
        let first = new_temp_folder("estel-test-").unwrap();
        let second = new_temp_folder("estel-test-").unwrap();
        assert_ne!(first, second);
        assert_eq!(std::fs::read_dir(&first).unwrap().count(), 0);
        std::fs::remove_dir(&first).unwrap();
        std::fs::remove_dir(&second).unwrap();
    }

    #[test]
    fn a_missing_file_is_an_error_that_names_it() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("none.md");
        let message = read_text(&path).unwrap_err().to_string();
        assert!(message.contains("none.md"), "{message}");
    }
}
