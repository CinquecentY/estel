//! `.story/.lock`: a system lock on one file while a project is open.
//!
//! Only the system lock decides whether a project is open. The text inside
//! the file says who opened it, for a person reading it; nothing reads it
//! back. A file left behind by a crash, or by another system, holds no lock
//! and never blocks.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;
use thiserror::Error;

/// The lock could not be taken.
#[derive(Debug, Error)]
pub enum LockError {
    /// Another Estel holds it: the project is open there.
    #[error("{} is held by another Estel", path.display())]
    Held { path: PathBuf },
    /// The file cannot be made or locked: the folder cannot be written to.
    #[error("cannot lock {}: {source}", path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

/// What the file says, for a person reading it.
#[derive(Debug, Serialize)]
struct LockInfo {
    pid: u32,
    opened_at: String,
    host: String,
}

/// The held lock of one project. Dropping it removes the file, while it is
/// still held, and then lets go of the lock.
#[derive(Debug)]
pub struct ProjectLock {
    path: PathBuf,
    file: Option<File>,
}

impl ProjectLock {
    /// Takes the lock on `path`, making the file when it is not there.
    pub fn acquire(path: &Path) -> Result<Self, LockError> {
        let fail = |source| LockError::Io {
            path: path.to_path_buf(),
            source,
        };
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(fail)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return Err(LockError::Held {
                    path: path.to_path_buf(),
                });
            }
            Err(TryLockError::Error(source)) => return Err(fail(source)),
        }
        let mut lock = Self {
            path: path.to_path_buf(),
            file: Some(file),
        };
        // The text is information only; a failure to write it changes nothing.
        let _ = lock.write_info();
        Ok(lock)
    }

    fn write_info(&mut self) -> std::io::Result<()> {
        let info = LockInfo {
            pid: std::process::id(),
            opened_at: jiff::Timestamp::now().to_string(),
            host: host_name(),
        };
        let text = serde_json::to_string(&info).expect("plain data always serializes");
        let file = self.file.as_mut().expect("held");
        file.set_len(0)?;
        // A locked file is written through the handle that holds the lock.
        std::io::Seek::rewind(file)?;
        file.write_all(text.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Lets go of the lock as a crash would: the file stays. For tests that
    /// stand for a stopped program.
    #[doc(hidden)]
    pub fn abandon(mut self) {
        self.file = None;
    }
}

impl Drop for ProjectLock {
    fn drop(&mut self) {
        if let Some(file) = self.file.take() {
            // Removed while still held, so no other start can take the lock on
            // the old file between the two steps.
            let _ = std::fs::remove_file(&self.path);
            drop(file);
        }
    }
}

/// The name of this computer, or nothing when the system does not say.
fn host_name() -> String {
    #[cfg(windows)]
    let name = std::env::var("COMPUTERNAME").unwrap_or_default();
    #[cfg(not(windows))]
    let name = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    name.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_exists_while_the_lock_is_held_and_is_gone_after() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(".lock");
        let lock = ProjectLock::acquire(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        // Windows does not let another handle read a locked range.
        if !text.is_empty() {
            let info: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert_eq!(info["pid"], std::process::id());
            assert!(info["opened_at"].is_string());
            assert!(info["host"].is_string());
        }
        assert!(path.exists());
        drop(lock);
        assert!(!path.exists());
    }

    #[test]
    fn a_held_lock_refuses_a_second_one_and_leaves_the_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(".lock");
        let first = ProjectLock::acquire(&path).unwrap();
        assert!(matches!(
            ProjectLock::acquire(&path),
            Err(LockError::Held { .. })
        ));
        assert!(path.exists(), "the refused start removes nothing");
        drop(first);
        ProjectLock::acquire(&path).unwrap();
    }

    #[test]
    fn a_file_left_by_a_crash_or_another_system_never_blocks() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(".lock");
        std::fs::write(
            &path,
            "{\"pid\": 1, \"opened_at\": \"x\", \"host\": \"elsewhere\"}",
        )
        .unwrap();
        let lock = ProjectLock::acquire(&path).unwrap();
        lock.abandon();
        assert!(path.exists(), "a crash leaves the file");
        let again = ProjectLock::acquire(&path).unwrap();
        drop(again);
        assert!(!path.exists());
    }

    #[test]
    fn a_folder_that_is_not_there_cannot_be_locked() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("missing").join(".lock");
        assert!(matches!(
            ProjectLock::acquire(&path),
            Err(LockError::Io { .. })
        ));
        assert!(!folder.path().join("missing").exists());
    }
}
