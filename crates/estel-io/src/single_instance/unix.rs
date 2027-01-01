//! The channel elsewhere: a socket in the user's runtime folder, open to
//! its owner only, made, and a dead one replaced, only under a lock on a
//! file beside it that the running program holds for its whole life.

use std::fs::{File, OpenOptions, Permissions, TryLockError};
use std::io::ErrorKind;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

use super::ANSWER_WITHIN;

/// Why a channel could not be reached or made.
#[derive(Debug)]
pub(super) enum Reach {
    /// Nobody holds it.
    Missing,
    /// A program holds its lock and is just starting or ending.
    Busy,
    /// The system offers no private place for it.
    NotOurs,
}

pub(super) type Connection = UnixStream;

/// The user's runtime folder, when it admits nobody else.
fn runtime_folder() -> Option<PathBuf> {
    let folder = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    private(&folder).then_some(folder)
}

/// Whether `folder` is a folder that admits nobody but its owner.
fn private(folder: &Path) -> bool {
    std::fs::metadata(folder).is_ok_and(|meta| meta.is_dir() && meta.mode() & 0o077 == 0)
}

fn socket(folder: &Path, key: &str) -> PathBuf {
    folder.join(format!("estel-{key}.sock"))
}

fn lock(folder: &Path, key: &str) -> PathBuf {
    folder.join(format!("estel-{key}.lock"))
}

/// Opens the channel as a client.
pub(super) fn connect(key: &str) -> Result<Connection, Reach> {
    connect_in(&runtime_folder().ok_or(Reach::NotOurs)?, key)
}

fn connect_in(folder: &Path, key: &str) -> Result<Connection, Reach> {
    if !private(folder) {
        return Err(Reach::NotOurs);
    }
    UnixStream::connect(socket(folder, key)).map_err(|error| match error.kind() {
        ErrorKind::NotFound | ErrorKind::ConnectionRefused => Reach::Missing,
        _ => Reach::NotOurs,
    })
}

/// The listening side of the channel and the lock that makes it this
/// program's.
pub(super) struct Server {
    listener: UnixListener,
    _held: File,
}

impl Server {
    /// Makes the channel; refused while another program holds its lock.
    pub(super) fn make(key: &str) -> Result<Self, Reach> {
        Self::make_in(&runtime_folder().ok_or(Reach::NotOurs)?, key)
    }

    /// Makes the channel in `folder`. Only the holder of the lock removes
    /// a socket, so a socket left by a program that ended goes, and a
    /// running program's never does.
    fn make_in(folder: &Path, key: &str) -> Result<Self, Reach> {
        if !private(folder) {
            return Err(Reach::NotOurs);
        }
        let held = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock(folder, key))
            .map_err(|_| Reach::NotOurs)?;
        match held.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(Reach::Busy),
            Err(TryLockError::Error(_)) => return Err(Reach::NotOurs),
        }
        let path = socket(folder, key);
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(_) => return Err(Reach::NotOurs),
        }
        let listener = UnixListener::bind(&path).map_err(|_| Reach::Busy)?;
        std::fs::set_permissions(&path, Permissions::from_mode(0o600))
            .map_err(|_| Reach::NotOurs)?;
        Ok(Self {
            listener,
            _held: held,
        })
    }

    /// Waits for the next start; a start that sends nothing is given up
    /// after the bound. `None` when the start broke off before it was
    /// taken; an error when the socket itself fails, say for want of file
    /// handles: then the channel cannot go on.
    pub(super) fn accept(&mut self) -> std::io::Result<Option<Connection>> {
        let stream = match self.listener.accept() {
            Ok((stream, _)) => stream,
            Err(error) if error.kind() == ErrorKind::ConnectionAborted => return Ok(None),
            Err(error) => return Err(error),
        };
        Ok(stream
            .set_read_timeout(Some(ANSWER_WITHIN))
            .is_ok()
            .then_some(stream))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(mode: u32) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), Permissions::from_mode(mode)).unwrap();
        dir
    }

    #[test]
    fn the_socket_is_open_to_its_owner_only_and_only_in_a_private_folder() {
        for (mode, made) in [
            (0o700, true),
            (0o750, false),
            (0o755, false),
            (0o770, false),
            (0o701, false),
        ] {
            let dir = folder(mode);
            let server = Server::make_in(dir.path(), "rights");
            assert_eq!(server.is_ok(), made, "{mode:o}");
            assert_eq!(connect_in(dir.path(), "rights").is_ok(), made, "{mode:o}");
            if made {
                let meta = std::fs::metadata(socket(dir.path(), "rights")).unwrap();
                assert_eq!(meta.mode() & 0o777, 0o600, "{mode:o}");
            }
        }
    }

    #[test]
    fn a_socket_left_by_an_ended_program_is_replaced_and_a_held_one_never() {
        let dir = folder(0o700);
        drop(UnixListener::bind(socket(dir.path(), "left")).unwrap());
        assert!(matches!(
            connect_in(dir.path(), "left"),
            Err(Reach::Missing)
        ));
        let mut first = Server::make_in(dir.path(), "left").unwrap();
        assert!(matches!(
            Server::make_in(dir.path(), "left"),
            Err(Reach::Busy)
        ));
        let client = connect_in(dir.path(), "left").unwrap();
        drop(client);
        assert!(
            matches!(first.accept(), Ok(Some(_))),
            "the running program's socket stays"
        );
    }

    #[test]
    fn two_starts_at_once_make_one_channel() {
        let dir = folder(0o700);
        let path = dir.path();
        let made = std::thread::scope(|scope| {
            let one = scope.spawn(|| Server::make_in(path, "both"));
            let two = scope.spawn(|| Server::make_in(path, "both"));
            [one.join().unwrap(), two.join().unwrap()]
        });
        assert_eq!(made.iter().filter(|made| made.is_ok()).count(), 1);
    }
}
