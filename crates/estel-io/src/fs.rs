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
    let mut temporary = tempfile::Builder::new()
        .prefix(TEMP_PREFIX)
        .suffix(TEMP_SUFFIX)
        .rand_bytes(TEMP_RANDOM)
        .tempfile_in(folder)
        .map_err(fail)?;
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

const TEMP_PREFIX: &str = ".estel-save-";
const TEMP_SUFFIX: &str = ".tmp";
const TEMP_RANDOM: usize = 6;

/// Whether `name` is the name of a temporary file [`write_atomic`] makes:
/// `.estel-save-`, six letters or digits, `.tmp`. A write that was stopped
/// can leave one behind; no other name ever matches, and none ends in `.md`.
pub fn is_leftover_temp(name: &str) -> bool {
    name.strip_prefix(TEMP_PREFIX)
        .and_then(|rest| rest.strip_suffix(TEMP_SUFFIX))
        .is_some_and(|middle| {
            middle.len() == TEMP_RANDOM && middle.bytes().all(|b| b.is_ascii_alphanumeric())
        })
}

/// Gives a folder the hidden attribute of Windows. Elsewhere a leading dot
/// hides it and nothing is done.
pub fn hide(path: &Path) -> Result<(), FileError> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use std::os::windows::fs::MetadataExt;
        use windows::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_HIDDEN, FILE_FLAGS_AND_ATTRIBUTES, SetFileAttributesW,
        };
        let fail = |source| FileError::Write {
            path: path.to_path_buf(),
            source,
        };
        let attributes = std::fs::metadata(path).map_err(fail)?.file_attributes();
        if attributes & FILE_ATTRIBUTE_HIDDEN.0 != 0 {
            return Ok(());
        }
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: `wide` is a NUL-terminated UTF-16 path that lives across the call.
        unsafe {
            SetFileAttributesW(
                windows::core::PCWSTR(wide.as_ptr()),
                FILE_FLAGS_AND_ATTRIBUTES(attributes | FILE_ATTRIBUTE_HIDDEN.0),
            )
        }
        .map_err(|error| fail(std::io::Error::from_raw_os_error(error.code().0 & 0xFFFF)))?;
    }
    #[cfg(not(windows))]
    let _ = path;
    Ok(())
}

/// Where a path inside a project leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// An ordinary file or folder of the project.
    Inside,
    /// Nothing is there; every part of the way that is there is ordinary.
    Missing,
    /// A link, a junction or another redirection is on the way, or the path
    /// ends outside the project. Estel never reads or writes it.
    Outside,
}

/// Where `path`, a path under the project folder `root`, leads. Estel never
/// follows a link inside a project: a symbolic link, a junction or any other
/// redirection between `root` and the end of `path` makes it
/// [`Reach::Outside`], as does a path whose real place is not under the real
/// place of `root`. The project folder itself may be reached through a link.
pub fn reach(root: &Path, path: &Path) -> Reach {
    let Ok(rest) = path.strip_prefix(root) else {
        return Reach::Outside;
    };
    let mut at = root.to_path_buf();
    for part in rest.components() {
        let std::path::Component::Normal(name) = part else {
            return Reach::Outside;
        };
        at.push(name);
        match std::fs::symlink_metadata(&at) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Reach::Missing,
            Err(_) => return Reach::Outside,
            Ok(meta) if is_redirection(&meta) => return Reach::Outside,
            Ok(_) => {}
        }
    }
    match (std::fs::canonicalize(root), std::fs::canonicalize(path)) {
        (Ok(root), Ok(path)) if path.starts_with(&root) => Reach::Inside,
        _ => Reach::Outside,
    }
}

/// Whether a file or folder is a link, a junction or another redirection.
fn is_redirection(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & REPARSE_POINT != 0 {
            return true;
        }
    }
    meta.file_type().is_symlink()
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
    use super::{FileError, is_leftover_temp, new_temp_folder, read_text, write_atomic};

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
    fn the_temporary_file_has_the_one_name_a_leftover_is_known_by() {
        assert!(is_leftover_temp(".estel-save-a1B2c3.tmp"));
        for name in [
            ".estel-save-a1B2c3.tmp.md",
            ".estel-save-a1B2c.tmp",
            ".estel-save-a1B2c3d.tmp",
            ".estel-save-a1-2c3.tmp",
            "estel-save-a1B2c3.tmp",
            ".estel-save-a1B2c3.TMP",
            "a.md",
            ".tmpAbc123",
        ] {
            assert!(!is_leftover_temp(name), "{name}");
        }
        // While a write is on its way, the folder holds a file of that name.
        let folder = tempfile::tempdir().unwrap();
        let temporary = tempfile::Builder::new()
            .prefix(super::TEMP_PREFIX)
            .suffix(super::TEMP_SUFFIX)
            .rand_bytes(super::TEMP_RANDOM)
            .tempfile_in(folder.path())
            .unwrap();
        let name = temporary.path().file_name().unwrap().to_str().unwrap();
        assert!(is_leftover_temp(name), "{name}");
    }

    #[test]
    fn hiding_a_folder_twice_is_fine() {
        let folder = tempfile::tempdir().unwrap();
        let story = folder.path().join(".story");
        std::fs::create_dir(&story).unwrap();
        super::hide(&story).unwrap();
        super::hide(&story).unwrap();
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            let attributes = std::fs::metadata(&story).unwrap().file_attributes();
            assert_ne!(attributes & 0x2, 0, "the hidden attribute is set");
        }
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
