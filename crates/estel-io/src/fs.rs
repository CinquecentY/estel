//! Reading and writing one file.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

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
/// folder, is flushed to disk, and is then renamed over the target. A rename
/// refused while another program holds the target is tried again for about
/// a second. If any step fails the target is as it was and the temporary
/// file is removed.
pub fn write_atomic(path: &Path, contents: impl AsRef<[u8]>) -> Result<(), FileError> {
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
        .write_all(contents.as_ref())
        .and_then(|()| temporary.flush())
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(fail)?;
    // The temporary file starts private; give the file its old permissions.
    let mut read_only = false;
    if let Ok(existing) = std::fs::metadata(path) {
        read_only = existing.permissions().readonly();
        temporary
            .as_file()
            .set_permissions(existing.permissions())
            .map_err(fail)?;
    }
    // Only the replace is tried again, with the same finished file: the
    // target is always either all old or all new.
    let mut tries = 0;
    loop {
        let refused = match temporary.persist(path) {
            Ok(_) => return Ok(()),
            Err(refused) => refused,
        };
        match again(refusal_of(&refused.error), read_only, tries) {
            Some(pause) => std::thread::sleep(pause),
            // Dropping the file given back removes it.
            None => return Err(fail(refused.error)),
        }
        temporary = refused.file;
        tries += 1;
    }
}

/// Why the system refused to put a finished file in place of another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refusal {
    /// Another program has the file open without sharing it.
    Sharing,
    /// Another program holds a lock on part of the file.
    Lock,
    /// Access denied: a read-only file, or one another program holds open.
    Denied,
    Other,
}

/// The pauses between tries of a refused replace, about a second in all.
const PAUSES: [Duration; 5] = [
    Duration::from_millis(50),
    Duration::from_millis(100),
    Duration::from_millis(150),
    Duration::from_millis(250),
    Duration::from_millis(450),
];

/// What `error` means; only Windows refuses to replace a file another
/// program holds, so elsewhere every refusal is [`Refusal::Other`].
fn refusal_of(error: &io::Error) -> Refusal {
    if !cfg!(windows) {
        return Refusal::Other;
    }
    match error.raw_os_error() {
        Some(32) => Refusal::Sharing,
        Some(33) => Refusal::Lock,
        Some(5) => Refusal::Denied,
        _ => Refusal::Other,
    }
}

/// After `tries` refused tries, the pause before the next one; `None` to
/// report the refusal. Only a refusal that can pass by itself is tried
/// again: never a read-only target.
fn again(refusal: Refusal, read_only: bool, tries: usize) -> Option<Duration> {
    let passes = match refusal {
        Refusal::Sharing | Refusal::Lock => true,
        Refusal::Denied => !read_only,
        Refusal::Other => false,
    };
    PAUSES.get(tries).copied().filter(|_| passes)
}

/// Writes a new file at `path` in one step, as [`write_atomic`] does, but
/// never over a file that is there: when one is, nothing changes and the
/// error is of the kind [`io::ErrorKind::AlreadyExists`].
pub fn write_new(path: &Path, contents: impl AsRef<[u8]>) -> Result<(), FileError> {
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
        .write_all(contents.as_ref())
        .and_then(|()| temporary.flush())
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(fail)?;
    temporary
        .persist_noclobber(path)
        .map_err(|error| fail(error.error))?;
    Ok(())
}

/// Makes the new folder `path`, and every folder on the way to it that is
/// not there yet. A folder already at `path` is an error of the kind
/// [`io::ErrorKind::AlreadyExists`]: a new folder never takes over one that
/// holds someone's files.
pub fn make_folder(path: &Path) -> Result<(), FileError> {
    let fail = |source| FileError::Write {
        path: path.to_path_buf(),
        source,
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(fail)?;
    }
    std::fs::create_dir(path).map_err(fail)
}

/// Whether a write failed because a file of that name is there.
pub fn already_there(error: &FileError) -> bool {
    matches!(error, FileError::Write { source, .. } if source.kind() == io::ErrorKind::AlreadyExists)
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
    /// Nothing is there yet, and every part of the way that is there is
    /// ordinary. A write may make the file.
    Missing,
    /// A link is on the way, or the path ends outside the project. Estel
    /// never reads, writes, locks, hides or deletes it.
    Outside,
}

/// Where `path`, a path under the project folder `root`, leads. This is the
/// one place that decides it, and every path Estel touches in a project
/// passes here first.
///
/// Estel never follows a link below the project folder: a link at any part
/// of the way from `root` to the end of `path` makes it [`Reach::Outside`].
/// As a second guard, the real place of the path must lie under the real
/// place of `root`. The project folder itself may be reached through links.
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
            // The rest of the way does not exist: a write may make the leaf;
            // a missing folder on the way makes that write fail by itself.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Reach::Missing,
            Err(_) => return Reach::Outside,
            Ok(meta) if is_link(meta.file_type()) => return Reach::Outside,
            Ok(_) => {}
        }
    }
    match (std::fs::canonicalize(root), std::fs::canonicalize(path)) {
        (Ok(root), Ok(path)) if path.starts_with(&root) => Reach::Inside,
        _ => Reach::Outside,
    }
}

/// A link is a symbolic link or a junction, as the standard library tells
/// them apart from other files: on Windows a reparse point whose tag names
/// another place. Files and folders a cloud service keeps in sync carry
/// reparse points of other kinds and are ordinary files and folders.
fn is_link(file_type: std::fs::FileType) -> bool {
    file_type.is_symlink()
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

/// Whether `a` and `b` name the same folder, however each is spelled: each
/// as [`resolved`] gives it.
pub fn same_folder(a: &Path, b: &Path) -> bool {
    resolved(a) == resolved(b)
}

/// `path` as the system resolves it. A path that is not there yet is the
/// nearest folder above it that is, resolved, with the rest as written; a
/// path with no such folder is as given.
pub fn resolved(path: &Path) -> PathBuf {
    if let Ok(full) = std::fs::canonicalize(path) {
        return full;
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if !parent.as_os_str().is_empty() => resolved(parent).join(name),
        _ => path.to_path_buf(),
    }
}

/// Makes `at` a link to the folder `to` for a test: a symbolic link on
/// Unix, a junction on Windows, which needs no privilege. Panics when the
/// link cannot be made, so that no test passes without it.
#[cfg(test)]
pub(crate) fn link_for_test(at: &Path, to: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).expect("a symbolic link to a folder");
    #[cfg(windows)]
    {
        let native = |path: &Path| path.to_string_lossy().replace('/', "\\");
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(native(at))
            .arg(native(to))
            .output()
            .expect("cmd runs");
        assert!(made.status.success(), "a junction is needed here");
    }
}

#[cfg(test)]
mod retry_tests;

#[cfg(test)]
mod tests {
    use super::{
        FileError, is_leftover_temp, new_temp_folder, read_text, same_folder, write_atomic,
    };

    /// One folder by other spellings is the same folder; letters of another
    /// case are the same folder only where the system does not tell them
    /// apart; a folder that is not there is the nearest folder that is,
    /// resolved, and the rest as written.
    #[test]
    fn a_folder_is_the_same_by_any_spelling_the_system_resolves() {
        let root = tempfile::tempdir().unwrap();
        let story = root.path().join("Story");
        std::fs::create_dir(&story).unwrap();
        std::fs::create_dir(root.path().join("Other")).unwrap();
        let gone = root.path().join("Gone");
        let cases = [
            (story.clone(), true),
            (root.path().join("Story").join("..").join("Story"), true),
            (root.path().join(".").join("Story"), true),
            (root.path().join("story"), cfg!(windows)),
            (root.path().join("STORY"), cfg!(windows)),
            (root.path().join("Other"), false),
            (gone.clone(), false),
        ];
        for (other, same) in cases {
            assert_eq!(same_folder(&story, &other), same, "{}", other.display());
            assert_eq!(same_folder(&other, &story), same, "{}", other.display());
        }
        assert!(same_folder(&gone, &gone));
        assert!(!same_folder(&gone, &root.path().join("Elsewhere")));
        // A folder not made yet is the same through any spelling of the
        // nearest folder that is there; another name under it is not.
        let later = story.join("Later");
        for (other, same) in [
            (
                root.path()
                    .join("Story")
                    .join("..")
                    .join("Story")
                    .join("Later"),
                true,
            ),
            (root.path().join(".").join("Story").join("Later"), true),
            (story.join("Later").join("Inside"), false),
            (story.join("Sooner"), false),
            (root.path().join("Other").join("Later"), false),
        ] {
            assert_eq!(same_folder(&later, &other), same, "{}", other.display());
            assert_eq!(same_folder(&other, &later), same, "{}", other.display());
        }
    }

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
    fn only_a_symbolic_link_or_a_junction_is_a_link() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.md");
        std::fs::write(&file, "x").unwrap();
        let inner = folder.path().join("inner");
        std::fs::create_dir(&inner).unwrap();
        for ordinary in [&file, &inner] {
            let kind = std::fs::symlink_metadata(ordinary).unwrap().file_type();
            assert!(!super::is_link(kind), "{}", ordinary.display());
            assert_eq!(super::reach(folder.path(), ordinary), super::Reach::Inside);
        }
        assert_eq!(
            super::reach(folder.path(), &folder.path().join("none.md")),
            super::Reach::Missing
        );
        let link = folder.path().join("link");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&inner, &link).unwrap();
        #[cfg(windows)]
        {
            let native = |path: &std::path::Path| path.to_string_lossy().replace('/', "\\");
            let made = std::process::Command::new("cmd")
                .arg("/c")
                .arg("mklink")
                .arg("/J")
                .arg(native(&link))
                .arg(native(&inner))
                .output()
                .unwrap();
            assert!(
                made.status.success(),
                "LINK NOT MADE: a junction is needed here"
            );
        }
        let kind = std::fs::symlink_metadata(&link).unwrap().file_type();
        assert!(
            super::is_link(kind),
            "a junction or symbolic link is a link"
        );
        assert_eq!(super::reach(folder.path(), &link), super::Reach::Outside);
        assert_eq!(
            super::reach(folder.path(), &link.join("a.md")),
            super::Reach::Outside
        );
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
    fn a_new_file_never_replaces_one_that_is_there() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("Scene.md");
        super::write_new(&path, "first").unwrap();
        assert_eq!(read_text(&path).unwrap(), "first");
        let error = super::write_new(&path, "second").unwrap_err();
        assert!(super::already_there(&error), "{error}");
        assert_eq!(read_text(&path).unwrap(), "first");
        assert_eq!(names(folder.path()), ["Scene.md"]);
    }

    #[test]
    fn a_folder_is_made_with_the_folders_on_the_way() {
        let folder = tempfile::tempdir().unwrap();
        let deep = folder.path().join("manuscript").join("Arc").join("Chapter");
        super::make_folder(&deep).unwrap();
        assert!(deep.is_dir());
        let again = super::make_folder(&deep).unwrap_err();
        assert!(super::already_there(&again), "{again}");
    }

    #[test]
    fn a_missing_file_is_an_error_that_names_it() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("none.md");
        let message = read_text(&path).unwrap_err().to_string();
        assert!(message.contains("none.md"), "{message}");
    }
}
