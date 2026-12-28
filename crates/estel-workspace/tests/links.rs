//! Estel never follows a link below the project folder. For each place a
//! link can stand, the project is opened, another scene is edited, saved and
//! the project closed: nothing outside the project changes, nothing appears
//! there, and the outcome is the one for that place.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use common::{type_at_end, write};
use estel_io::project::OpenError;
use estel_workspace::shell::ShellState;
use estel_workspace::{PageState, WorkspaceSession};
use gpui_kit::{AppContext, TestAppContext};

/// Every file under `root` with its bytes and modification time.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
    fn walk(dir: &Path, into: &mut BTreeMap<PathBuf, (Vec<u8>, SystemTime)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, into);
            } else {
                let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
                into.insert(path.clone(), (std::fs::read(&path).unwrap(), modified));
            }
        }
    }
    let mut files = BTreeMap::new();
    walk(root, &mut files);
    files
}

/// Makes `link` a link to the folder `target`: a symbolic link where the
/// system allows one, else a junction. Panics, saying so, when neither works.
fn link_folder(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).expect("a symbolic link to a folder");
    #[cfg(windows)]
    if std::os::windows::fs::symlink_dir(target, link).is_err() {
        // `cmd` reads a `/` inside a path as the start of an option.
        let native = |path: &Path| path.to_string_lossy().replace('/', "\\");
        let made = std::process::Command::new("cmd")
            .arg("/c")
            .arg("mklink")
            .arg("/J")
            .arg(native(link))
            .arg(native(target))
            .output()
            .expect("cmd runs");
        assert!(
            made.status.success(),
            "LINK NOT MADE: neither a folder link nor a junction can be made here: {} {}",
            String::from_utf8_lossy(&made.stdout),
            String::from_utf8_lossy(&made.stderr)
        );
    }
}

/// Makes `link` a link to the file `target`, or says loudly that this
/// machine cannot and returns false.
fn link_file(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(target, link);
    if let Err(error) = &made {
        eprintln!(
            "LINK NOT MADE: this machine cannot make a link to a file ({error}); {} is NOT checked here",
            link.display()
        );
    }
    made.is_ok()
}

const MANIFEST: &str = "title: Links
manuscript:
  - id: con_00000001
    label: Chapter
    title: ''
    folder: manuscript/Chapter
    children:
      - { id: scn_0000000a, path: manuscript/Chapter/a.md }
      - { id: scn_0000000b, path: manuscript/Chapter/b.md }
  - id: con_00000002
    label: Chapter
    title: Linked
    folder: manuscript/Linked
    children:
      - { id: scn_0000000c, path: manuscript/Linked/c.md }
chronology_order: []
";

/// A project with two scenes in one chapter, one in a second chapter, and a
/// scene file no listing names yet, so that an open rewrites the reading
/// order.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".story/manifest.yaml", MANIFEST);
    write(
        dir.path(),
        "manuscript/Chapter/a.md",
        "---\nid: scn_0000000a\n---\n\nA.\n",
    );
    write(
        dir.path(),
        "manuscript/Chapter/b.md",
        "---\nid: scn_0000000b\n---\n\nB.\n",
    );
    write(dir.path(), "manuscript/Chapter/new.md", "Untracked.\n");
    write(
        dir.path(),
        "manuscript/Linked/c.md",
        "---\nid: scn_0000000c\n---\n\nC.\n",
    );
    dir
}

/// Moves the file or folder at `inside` (under the project) to `outside`
/// and puts a link in its place. False when the link cannot be made here.
fn replace_with_link(inside: &Path, outside: &Path) -> bool {
    std::fs::create_dir_all(outside.parent().unwrap()).unwrap();
    if inside.exists() {
        std::fs::rename(inside, outside).unwrap();
    }
    if outside.is_dir() {
        link_folder(outside, inside);
        true
    } else {
        if !outside.exists() {
            std::fs::write(outside, "{}").unwrap();
        }
        link_file(outside, inside)
    }
}

#[derive(Debug, PartialEq)]
enum Outcome {
    Damaged,
    Unwritable,
    Opened { scenes: usize },
}

/// Puts a link at `place` (a path under the project, or a folder made into
/// a link where the real one should be), runs open, an edit, a save and a
/// close, and checks that nothing outside changed. `None` when this machine
/// cannot make that link.
fn run(place: &str, folder_link_for_a_file: bool, cx: &mut TestAppContext) -> Option<Outcome> {
    let dir = project();
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("target");
    let inside = dir.path().join(place);
    if folder_link_for_a_file {
        // A folder link where a file should be.
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("keep.txt"), "outside\n").unwrap();
        if inside.exists() {
            std::fs::remove_file(&inside).unwrap();
        }
        link_folder(&target, &inside);
    } else if !replace_with_link(&inside, &target) {
        return None;
    }
    let before = snapshot(outside.path());
    let outcome = match WorkspaceSession::open_project(dir.path()) {
        Err(OpenError::Damaged { .. }) => Outcome::Damaged,
        Err(OpenError::Unwritable { .. }) => Outcome::Unwritable,
        Err(other) => panic!("{place}: {other}"),
        Ok((session, _)) => {
            let docs = session.store().ids().to_vec();
            let session = cx.new(|_| session);
            if let Some(doc) = docs.first() {
                type_at_end(&session, *doc, "!", cx);
            }
            session.update(cx, |s, _| {
                let _ = s.save_dirty();
                let _ = s.write_workspace(
                    &estel_workspace::tabs::Workspace::default(),
                    |_| PageState::default(),
                    &ShellState::default(),
                );
                s.release();
            });
            Outcome::Opened { scenes: docs.len() }
        }
    };
    assert_eq!(
        snapshot(outside.path()),
        before,
        "{place}: a file outside the project changed or appeared"
    );
    Some(outcome)
}

#[gpui_kit::test]
async fn a_link_at_any_place_below_the_project_is_never_followed(cx: &mut TestAppContext) {
    // Each place with a file link, and with a folder link (a junction on
    // Windows) standing where the file should be.
    let cases: [(&str, bool, Outcome); 11] = [
        (".story", false, Outcome::Damaged),
        (".story/manifest.yaml", false, Outcome::Damaged),
        (".story/manifest.yaml", true, Outcome::Damaged),
        (".story/.lock", false, Outcome::Unwritable),
        (".story/.lock", true, Outcome::Unwritable),
        (
            ".story/workspace.json",
            false,
            Outcome::Opened { scenes: 4 },
        ),
        (".story/workspace.json", true, Outcome::Opened { scenes: 4 }),
        ("manuscript", false, Outcome::Opened { scenes: 0 }),
        ("manuscript/Linked", false, Outcome::Opened { scenes: 3 }),
        (
            "manuscript/Chapter/b.md",
            false,
            Outcome::Opened { scenes: 3 },
        ),
        (
            "manuscript/Chapter/b.md",
            true,
            Outcome::Opened { scenes: 3 },
        ),
    ];
    let mut not_made = Vec::new();
    for (place, folder_link, expected) in cases {
        match run(place, folder_link, cx) {
            Some(outcome) => assert_eq!(outcome, expected, "{place}"),
            None => not_made.push(place),
        }
    }
    if !not_made.is_empty() {
        eprintln!(
            "LINK NOT MADE for {not_made:?}: a file link at those places is NOT checked on this machine"
        );
    }
}

#[test]
fn a_linked_session_file_is_neither_read_nor_written() {
    let dir = project();
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(outside.path().join("target")).unwrap();
    link_folder(
        &outside.path().join("target"),
        &dir.path().join(".story/workspace.json"),
    );
    let (mut session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    assert_eq!(common::restored_page(&session), PageState::default());
    assert!(
        session
            .write_workspace(
                &estel_workspace::tabs::Workspace::default(),
                |_| PageState::default(),
                &ShellState::default()
            )
            .is_err()
    );
    session.release();
    assert_eq!(
        std::fs::read_dir(outside.path().join("target"))
            .unwrap()
            .count(),
        0
    );
}
