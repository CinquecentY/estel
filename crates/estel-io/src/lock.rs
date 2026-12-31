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

use crate::gate::WriteGate;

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
/// still held and its path still names it, and then lets go of the lock.
#[derive(Debug)]
pub struct ProjectLock {
    path: PathBuf,
    file: Option<File>,
    /// The project folder: the file is removed through its write gate, so
    /// never through a link.
    root: Option<PathBuf>,
}

impl ProjectLock {
    /// Takes the lock on `path`, making the file when it is not there.
    pub fn acquire(path: &Path) -> Result<Self, LockError> {
        Self::acquire_for(None, path)
    }

    /// [`Self::acquire`] for the project at `root`.
    pub fn acquire_in(root: &Path, path: &Path) -> Result<Self, LockError> {
        Self::acquire_for(Some(root), path)
    }

    fn acquire_for(root: Option<&Path>, path: &Path) -> Result<Self, LockError> {
        Self::acquire_checked(root, path, still_named)
    }

    /// Takes the lock, then makes sure the path still names the locked
    /// file; one removed meanwhile is let go of and the lock taken again, a
    /// few times at most.
    fn acquire_checked(
        root: Option<&Path>,
        path: &Path,
        named: fn(&File, &Path) -> Named,
    ) -> Result<Self, LockError> {
        let fail = |source| LockError::Io {
            path: path.to_path_buf(),
            source,
        };
        for _ in 0..TRIES {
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
            match named(&file, path) {
                Named::Same => {}
                Named::Other => continue,
                Named::Unknown => {
                    let line = format!(
                        "cannot tell whether {} is still the locked file; the lock is kept",
                        path.display()
                    );
                    eprintln!("estel: {line}");
                    crate::log::line(root.unwrap_or(path), &line);
                }
            }
            let mut lock = Self {
                path: path.to_path_buf(),
                file: Some(file),
                root: root.map(Path::to_path_buf),
            };
            // The text is information only; a failure to write it changes nothing.
            let _ = lock.write_info();
            return Ok(lock);
        }
        Err(LockError::Held {
            path: path.to_path_buf(),
        })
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
            // the old file between the two steps; and only while the path still
            // names it, so another holder's file stays.
            if still_named(&file, &self.path) == Named::Same {
                let _ = WriteGate::new(self.root.as_deref()).remove(&self.path);
            }
            drop(file);
        }
    }
}

/// What the path names once its file is locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Named {
    /// The file the lock is on.
    Same,
    /// Nothing, or another file: the locked file was removed meanwhile.
    Other,
    /// The system does not say.
    Unknown,
}

/// How often a start takes the lock again after finding it on a removed file.
const TRIES: u32 = 3;

/// Whether `path` still names `file`, by the file's device and number: a
/// second lock would not tell on a network share, where `flock` is a lock of
/// the whole process and closing any handle of the file lets go of it.
#[cfg(unix)]
fn still_named(file: &File, path: &Path) -> Named {
    use std::os::unix::fs::MetadataExt;
    let id = |meta: std::fs::Metadata| (meta.dev(), meta.ino());
    named_by(file.metadata().map(id), std::fs::metadata(path).map(id))
}

#[cfg(unix)]
fn named_by<T: PartialEq>(held: std::io::Result<T>, at_path: std::io::Result<T>) -> Named {
    match (held, at_path) {
        (Ok(held), Ok(at_path)) if held == at_path => Named::Same,
        (Ok(_), Ok(_)) => Named::Other,
        (_, Err(error)) if error.kind() == std::io::ErrorKind::NotFound => Named::Other,
        _ => Named::Unknown,
    }
}

/// Whether `path` still names the locked file: a lock on a second handle of
/// it is refused only then, as a lock belongs to its handle.
#[cfg(windows)]
fn still_named(_file: &File, path: &Path) -> Named {
    let probe = OpenOptions::new().read(true).write(true).open(path);
    named_by_probe(probe.map(|second| second.try_lock()))
}

#[cfg(windows)]
fn named_by_probe(probe: std::io::Result<Result<(), TryLockError>>) -> Named {
    match probe {
        Ok(Err(TryLockError::WouldBlock)) => Named::Same,
        Ok(Ok(())) => Named::Other,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Named::Other,
        _ => Named::Unknown,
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

    #[test]
    fn the_file_is_not_removed_through_a_link_swapped_in_while_open() {
        let root = tempfile::tempdir().unwrap();
        let story = root.path().join(".story");
        std::fs::create_dir_all(&story).unwrap();
        let path = story.join(".lock");
        let lock = ProjectLock::acquire_in(root.path(), &path).unwrap();
        // While the project is open, `.story` becomes a link to a folder
        // that holds a `.lock` of its own.
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join(".lock"), "theirs").unwrap();
        let moved = root.path().join("moved");
        let renamed = std::fs::rename(&story, &moved);
        #[cfg(unix)]
        renamed
            .as_ref()
            .expect("the folder moves while its file is open");
        if renamed.is_err() {
            // Windows keeps the folder of an open file in place: no swap
            // can happen there.
            drop(lock);
            return;
        }
        crate::fs::link_for_test(&story, outside.path());
        drop(lock);
        assert_eq!(
            std::fs::read_to_string(outside.path().join(".lock")).unwrap(),
            "theirs"
        );
    }

    /// The lock's file renamed away while held and a new file put at its
    /// path: letting go removes nothing that is not the lock's own file.
    #[test]
    fn letting_go_leaves_a_file_that_took_the_lock_s_place() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(".lock");
        let lock = ProjectLock::acquire(&path).unwrap();
        let moved = std::fs::rename(&path, folder.path().join("old"));
        if let Err(error) = moved {
            if cfg!(unix) {
                panic!("{error}");
            }
            eprintln!("skipped: the system keeps the open file's name ({error})");
            return;
        }
        std::fs::write(&path, "theirs").unwrap();
        drop(lock);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "theirs");
    }

    /// What the check after locking finds, for each state of the path.
    #[test]
    fn the_lock_is_kept_only_on_the_file_its_path_names() {
        #[derive(Debug, Clone, Copy)]
        enum Then {
            Untouched,
            Removed,
            Replaced,
        }
        for (then, expected) in [
            (Then::Untouched, Named::Same),
            (Then::Removed, Named::Other),
            (Then::Replaced, Named::Other),
        ] {
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join(".lock");
            let held = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&path)
                .unwrap();
            held.try_lock().unwrap();
            let changed = match then {
                Then::Untouched => Ok(()),
                Then::Removed => std::fs::remove_file(&path),
                Then::Replaced => {
                    std::fs::remove_file(&path).and_then(|()| std::fs::write(&path, "new"))
                }
            };
            if let Err(error) = changed {
                // Only where the system keeps an open file's name in place.
                if cfg!(unix) {
                    panic!("{then:?}: {error}");
                }
                eprintln!("{then:?} skipped: the system keeps the open file's name ({error})");
                continue;
            }
            assert_eq!(still_named(&held, &path), expected, "{then:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn on_unix_the_check_compares_the_file_numbers() {
        use std::io::{Error, ErrorKind};
        let gone = || Err(Error::from(ErrorKind::NotFound));
        let refused = || Err(Error::from(ErrorKind::PermissionDenied));
        let cases: [(
            std::io::Result<(u64, u64)>,
            std::io::Result<(u64, u64)>,
            Named,
        ); 6] = [
            (Ok((1, 7)), Ok((1, 7)), Named::Same),
            (Ok((1, 7)), Ok((1, 8)), Named::Other),
            (Ok((1, 7)), Ok((2, 7)), Named::Other),
            (Ok((1, 7)), gone(), Named::Other),
            (Ok((1, 7)), refused(), Named::Unknown),
            (refused(), Ok((1, 7)), Named::Unknown),
        ];
        for (held, at_path, expected) in cases {
            let shown = format!("{held:?} {at_path:?}");
            assert_eq!(named_by(held, at_path), expected, "{shown}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_the_check_is_a_second_lock_that_must_be_refused() {
        use std::io::{Error, ErrorKind};
        let cases: [(std::io::Result<Result<(), TryLockError>>, Named); 5] = [
            (Ok(Err(TryLockError::WouldBlock)), Named::Same),
            (Ok(Ok(())), Named::Other),
            (Err(Error::from(ErrorKind::NotFound)), Named::Other),
            (
                Err(Error::from(ErrorKind::PermissionDenied)),
                Named::Unknown,
            ),
            (
                Ok(Err(TryLockError::Error(Error::from(ErrorKind::Other)))),
                Named::Unknown,
            ),
        ];
        for (probe, expected) in cases {
            let shown = format!("{probe:?}");
            assert_eq!(named_by_probe(probe), expected, "{shown}");
        }
    }

    thread_local! {
        static CHECKS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }

    fn never_named(_: &File, _: &Path) -> Named {
        CHECKS.set(CHECKS.get() + 1);
        Named::Other
    }

    fn cannot_tell(_: &File, _: &Path) -> Named {
        CHECKS.set(CHECKS.get() + 1);
        Named::Unknown
    }

    /// A path that never names the file taken is tried three times and then
    /// refused as held; a check that cannot be made never refuses.
    #[test]
    fn starting_again_is_bounded_and_an_unknown_answer_opens() {
        for (check, taken, checks) in [
            (never_named as fn(&File, &Path) -> Named, false, 3),
            (cannot_tell, true, 1),
            (still_named, true, 0),
        ] {
            CHECKS.set(0);
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join(".lock");
            let result = ProjectLock::acquire_checked(None, &path, check);
            assert_eq!(result.is_ok(), taken, "taken");
            if !taken {
                assert!(matches!(result, Err(LockError::Held { .. })));
            }
            assert_eq!(CHECKS.get(), checks, "checks");
        }
    }
}
