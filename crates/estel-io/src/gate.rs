//! The one way anything is written into a project. Every write, new file,
//! new folder, move and removal passes here: nothing once the project is
//! closed, and nothing reached through a link from the project folder.
//!
//! The gate can be cloned and sent to another thread; all clones share one
//! closed flag, so closing one closes them all.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

use thiserror::Error;

use crate::fs::{FileError, Reach, make_folder, reach, write_atomic, write_new};

/// Why the gate let nothing through.
#[derive(Debug, Error)]
pub enum GateError {
    #[error("{} was not written: the project is closed", path.display())]
    Closed { path: PathBuf },
    #[error("{} is reached through a link and is neither read nor written", path.display())]
    Outside { path: PathBuf },
    #[error(transparent)]
    File(#[from] FileError),
}

#[derive(Debug, Clone)]
pub struct WriteGate {
    /// The project folder, when there is one: nothing outside it, and
    /// nothing reached through a link, is touched.
    root: Option<PathBuf>,
    closed: Arc<AtomicBool>,
    /// For tests that stand for a program stopped between two writes: how
    /// many more changes are let through; below zero, no limit.
    allowance: Arc<AtomicI64>,
}

impl WriteGate {
    /// A gate for a project folder, or for loose files when `root` is none.
    pub fn new(root: Option<&Path>) -> Self {
        Self {
            root: root.map(Path::to_path_buf),
            closed: Arc::default(),
            allowance: Arc::new(AtomicI64::new(-1)),
        }
    }

    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    /// From now on every change is refused, through every clone.
    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// Lets `changes` more changes through and then refuses everything, as
    /// a program stopped at that moment would. For tests only.
    #[doc(hidden)]
    pub fn stop_after(&self, changes: u32) {
        self.allowance.store(i64::from(changes), Ordering::SeqCst);
    }

    /// Whether `path` may be read: it is not reached through a link.
    pub fn check(&self, path: &Path) -> Result<(), GateError> {
        match &self.root {
            Some(root) if reach(root, path) == Reach::Outside => Err(GateError::Outside {
                path: path.to_path_buf(),
            }),
            _ => Ok(()),
        }
    }

    /// Whether a change of `path` may go ahead: the project is open, the
    /// path is not reached through a link, and a stopped test lets it.
    fn admit(&self, path: &Path) -> Result<(), GateError> {
        let closed = || GateError::Closed {
            path: path.to_path_buf(),
        };
        if self.is_closed() {
            return Err(closed());
        }
        self.check(path)?;
        let left = self.allowance.load(Ordering::SeqCst);
        if left == 0 {
            self.close();
            return Err(closed());
        }
        if left > 0 {
            self.allowance.store(left - 1, Ordering::SeqCst);
        }
        Ok(())
    }

    /// Replaces `path` in one atomic step.
    pub fn write(&self, path: &Path, contents: impl AsRef<[u8]>) -> Result<(), GateError> {
        self.admit(path)?;
        write_atomic(path, contents)?;
        Ok(())
    }

    /// Writes the new file `path`, never over one that is there.
    pub fn write_new(&self, path: &Path, contents: impl AsRef<[u8]>) -> Result<(), GateError> {
        self.admit(path)?;
        write_new(path, contents)?;
        Ok(())
    }

    /// Makes the new folder `path`, never one that is there; the folders
    /// on the way are checked again once made.
    pub fn make_folder(&self, path: &Path) -> Result<(), GateError> {
        self.admit(path)?;
        make_folder(path)?;
        self.check(path)
    }

    /// Makes `path` and the folders on the way that are missing; a folder
    /// already there is fine. Checked again once made.
    pub fn make_folders(&self, path: &Path) -> Result<(), GateError> {
        if std::fs::metadata(path).is_ok_and(|meta| meta.is_dir()) {
            return self.check(path);
        }
        self.admit(path)?;
        std::fs::create_dir_all(path).map_err(|source| FileError::Write {
            path: path.to_path_buf(),
            source,
        })?;
        self.check(path)
    }

    /// Moves the file at `from` to `to`, making the folders on the way. The
    /// bytes are moved as they are.
    pub fn move_aside(&self, from: &Path, to: &Path) -> Result<(), GateError> {
        self.admit(from)?;
        self.check(to)?;
        let failed = |source: io::Error| {
            GateError::File(FileError::Write {
                path: to.to_path_buf(),
                source,
            })
        };
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(failed)?;
        }
        // The folders just made are checked again before the move.
        self.check(to)?;
        std::fs::rename(from, to).map_err(failed)
    }

    /// Puts the bytes of `from` at the new name `to`, never over a file that
    /// is there (an error of the kind `AlreadyExists`); `from` stays. A hard
    /// link where the disk has them, otherwise a copy written as a new file.
    pub fn link_new(&self, from: &Path, to: &Path) -> Result<(), GateError> {
        self.check(from)?;
        self.admit(to)?;
        let failed = |source: io::Error| {
            GateError::File(FileError::Write {
                path: to.to_path_buf(),
                source,
            })
        };
        match std::fs::hard_link(from, to) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(failed(error)),
            Err(_) => {
                let bytes = std::fs::read(from).map_err(|source| FileError::Read {
                    path: from.to_path_buf(),
                    source,
                })?;
                write_new(to, bytes)?;
                Ok(())
            }
        }
    }

    /// Removes the file `path`. A file that is not there is fine.
    pub fn remove(&self, path: &Path) -> Result<(), GateError> {
        self.admit(path)?;
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(source) => Err(GateError::File(FileError::Write {
                path: path.to_path_buf(),
                source,
            })),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{GateError, WriteGate};

    #[test]
    fn clones_share_the_closed_flag() {
        let folder = tempfile::tempdir().unwrap();
        let gate = WriteGate::new(Some(folder.path()));
        let other = gate.clone();
        gate.close();
        assert!(matches!(
            other.write(&folder.path().join("a.md"), "x"),
            Err(GateError::Closed { .. })
        ));
        assert!(!folder.path().join("a.md").exists());
    }

    #[test]
    fn a_stopped_gate_lets_the_given_number_of_changes_through() {
        let folder = tempfile::tempdir().unwrap();
        let gate = WriteGate::new(Some(folder.path()));
        gate.stop_after(2);
        gate.write(&folder.path().join("a"), "1").unwrap();
        gate.write(&folder.path().join("b"), "2").unwrap();
        assert!(gate.write(&folder.path().join("c"), "3").is_err());
        assert!(gate.is_closed());
        assert!(!folder.path().join("c").exists());
    }

    #[test]
    fn a_new_link_never_replaces_a_file_and_keeps_the_bytes() {
        let folder = tempfile::tempdir().unwrap();
        let gate = WriteGate::new(Some(folder.path()));
        let from = folder.path().join("from.json");
        let to = folder.path().join("to.json");
        std::fs::write(&from, [0x7b, 0xff]).unwrap();
        std::fs::write(&to, "keep").unwrap();
        assert!(gate.link_new(&from, &to).is_err());
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "keep");
        let fresh = folder.path().join("fresh.json");
        gate.link_new(&from, &fresh).unwrap();
        assert_eq!(std::fs::read(&fresh).unwrap(), [0x7b, 0xff]);
        assert_eq!(std::fs::read(&from).unwrap(), [0x7b, 0xff]);
    }

    type Change = fn(&WriteGate, &Path, &Path) -> Result<(), GateError>;

    /// Every change the gate makes, from the folder `from` (holding the file
    /// `there`) to the folder `to`.
    const CHANGES: [(&str, Change); 8] = [
        ("write", |gate, _, to| gate.write(&to.join("new"), "x")),
        ("write_new", |gate, _, to| {
            gate.write_new(&to.join("new"), "x")
        }),
        ("make_folder", |gate, _, to| {
            gate.make_folder(&to.join("new"))
        }),
        ("make_folders", |gate, _, to| {
            gate.make_folders(&to.join("new").join("more"))
        }),
        ("move_aside", |gate, from, to| {
            gate.move_aside(&from.join("there"), &to.join("new"))
        }),
        ("link_new", |gate, from, to| {
            gate.link_new(&from.join("there"), &to.join("new"))
        }),
        ("remove", |gate, from, _| gate.remove(&from.join("there"))),
        ("replace", |gate, from, _| {
            gate.write(&from.join("there"), "y")
        }),
    ];

    /// Every file and folder under `folder`, with the bytes of the files.
    fn tree(folder: &Path) -> Vec<(String, Option<Vec<u8>>)> {
        let mut found = Vec::new();
        for item in std::fs::read_dir(folder).unwrap().flatten() {
            let path = item.path();
            let name = path.to_string_lossy().into_owned();
            if path.is_dir() {
                found.push((name, None));
                found.extend(tree(&path));
            } else {
                found.push((name, Some(std::fs::read(&path).unwrap())));
            }
        }
        found.sort();
        found
    }

    #[test]
    fn every_change_is_refused_once_closed_and_through_a_link() {
        for (name, change) in CHANGES {
            // Closed: nothing changes in the project.
            let folder = tempfile::tempdir().unwrap();
            std::fs::write(folder.path().join("there"), "kept").unwrap();
            let gate = WriteGate::new(Some(folder.path()));
            gate.close();
            let before = tree(folder.path());
            let refused = change(&gate, folder.path(), folder.path());
            assert!(matches!(refused, Err(GateError::Closed { .. })), "{name}");
            assert_eq!(tree(folder.path()), before, "{name}");

            // Through a link, from it and into it: nothing changes behind it.
            let outside = tempfile::tempdir().unwrap();
            std::fs::write(outside.path().join("there"), "kept").unwrap();
            let link = folder.path().join("link");
            junction(&link, outside.path());
            let gate = WriteGate::new(Some(folder.path()));
            let before = (tree(folder.path()), tree(outside.path()));
            let inside = folder.path().to_path_buf();
            let ways = if matches!(name, "move_aside" | "link_new") {
                vec![(&link, &link), (&inside, &link), (&link, &inside)]
            } else {
                vec![(&link, &link)]
            };
            for (from, to) in ways {
                let refused = change(&gate, from, to);
                assert!(matches!(refused, Err(GateError::Outside { .. })), "{name}");
                assert_eq!(
                    (tree(folder.path()), tree(outside.path())),
                    before,
                    "{name}"
                );
            }
        }
    }

    fn junction(at: &Path, to: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(to, at).unwrap();
        #[cfg(windows)]
        {
            let native = |path: &Path| path.to_string_lossy().replace('/', "\\");
            let made = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(native(at))
                .arg(native(to))
                .output()
                .unwrap();
            assert!(made.status.success(), "a junction is needed here");
        }
    }

    #[test]
    fn removing_a_missing_file_is_fine() {
        let folder = tempfile::tempdir().unwrap();
        let gate = WriteGate::new(Some(folder.path()));
        gate.remove(&folder.path().join("none")).unwrap();
    }
}
