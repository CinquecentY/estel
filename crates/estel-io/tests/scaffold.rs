//! Making a new project: what its folder holds, the folders it never writes
//! into, and what a creation stopped at each step leaves.

use std::collections::BTreeMap;
use std::path::Path;

use estel_io::scaffold::{
    CreateError, FolderState, Step, create_project, create_project_stopping, folder_state, steps,
};

/// Every file and folder under `root`: its path with `/`, and a file's
/// bytes (a folder has none).
fn listing(root: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    fn walk(root: &Path, at: &Path, out: &mut BTreeMap<String, Option<Vec<u8>>>) {
        for entry in std::fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if path.is_dir() {
                out.insert(name, None);
                walk(root, &path, out);
            } else {
                out.insert(name, Some(std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

const TEMPLATES: &str = "- id: character
  name: Character
  folder: Characters
  colour: canon-character
- id: location
  name: Location
  folder: Locations
  colour: canon-location
- id: item
  name: Item
  folder: Items
  colour: canon-item
- id: lore
  name: Lore
  folder: Lore
  colour: canon-lore
- id: faction
  name: Faction
  folder: Factions
  colour: canon-faction
";

#[test]
fn a_new_project_holds_its_empty_folders_and_two_story_files() {
    let parent = tempfile::tempdir().unwrap();
    let root = create_project(parent.path(), "The Salt Ledger", "The Salt Ledger").unwrap();
    assert_eq!(root, parent.path().join("The Salt Ledger"));
    let got = listing(&root);
    let names: Vec<&str> = got.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            ".story",
            ".story/manifest.yaml",
            ".story/templates.yaml",
            "archive",
            "assets",
            "assets/canon",
            "canon",
            "manuscript",
            "notes",
        ]
    );
    let text = |name: &str| String::from_utf8(got[name].clone().unwrap()).unwrap();
    assert_eq!(
        text(".story/manifest.yaml"),
        "title: The Salt Ledger\nmanuscript: []\nchronology_order: []\n"
    );
    assert_eq!(text(".story/templates.yaml"), TEMPLATES);
    // It opens as a project with no scene.
    let opened = estel_io::project::open(&root).unwrap();
    assert!(opened.manifest.manuscript.is_empty());
    assert_eq!(opened.manifest.title, "The Salt Ledger");
}

#[test]
fn an_empty_folder_of_that_name_is_used_and_a_full_one_is_never_written() {
    let parent = tempfile::tempdir().unwrap();
    let empty = parent.path().join("Iron & Rust");
    std::fs::create_dir(&empty).unwrap();
    assert_eq!(folder_state(&empty), FolderState::Empty);
    create_project(parent.path(), "Iron & Rust", "Iron & Rust").unwrap();
    assert!(empty.join(".story/manifest.yaml").is_file());

    for put in [".hidden", "notes.md"] {
        let full = parent.path().join(format!("Full {put}"));
        std::fs::create_dir(&full).unwrap();
        std::fs::write(full.join(put), "mine").unwrap();
        assert_eq!(folder_state(&full), FolderState::Taken);
        let before = listing(parent.path());
        let error = create_project(parent.path(), &format!("Full {put}"), "x").unwrap_err();
        assert!(matches!(error, CreateError::Taken { .. }), "{error}");
        assert_eq!(listing(parent.path()), before);
    }
    let file = parent.path().join("A File");
    std::fs::write(&file, "x").unwrap();
    assert_eq!(folder_state(&file), FolderState::Taken);
    assert_eq!(
        folder_state(&parent.path().join("Nothing")),
        FolderState::Free
    );
}

#[test]
fn a_place_that_is_gone_is_not_made_again() {
    let parent = tempfile::tempdir().unwrap();
    let gone = parent.path().join("Gone");
    assert!(create_project(&gone, "Story", "Story").is_err());
    assert!(!gone.exists());
}

#[test]
fn a_link_at_the_name_is_taken() {
    let parent = tempfile::tempdir().unwrap();
    let target = parent.path().join("target");
    std::fs::create_dir(&target).unwrap();
    let link = parent.path().join("Link");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, &link).unwrap();
    #[cfg(windows)]
    {
        let native = |path: &Path| path.to_string_lossy().replace('/', "\\");
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(native(&link))
            .arg(native(&target))
            .output()
            .unwrap();
        assert!(made.status.success());
    }
    assert_eq!(folder_state(&link), FolderState::Taken);
    assert!(create_project(parent.path(), "Link", "x").is_err());
    assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0);
}

#[test]
fn a_creation_stopped_at_any_step_leaves_the_parent_as_it_was() {
    for (at, step) in steps().into_iter().enumerate() {
        for existing in [false, true] {
            let parent = tempfile::tempdir().unwrap();
            std::fs::write(parent.path().join("other.md"), "keep").unwrap();
            if existing {
                std::fs::create_dir(parent.path().join("Story")).unwrap();
            }
            let before = listing(parent.path());
            let result = create_project_stopping(parent.path(), "Story", "Story", |now| {
                if now == step {
                    Err(std::io::Error::other("stopped"))
                } else {
                    Ok(())
                }
            });
            assert!(result.is_err(), "step {at}");
            assert_eq!(listing(parent.path()), before, "step {at} {step:?}");
        }
    }
}

#[test]
fn what_another_put_in_meanwhile_is_never_taken_away() {
    // A file put into a new folder while the creation runs: that folder
    // stays, with the file, and no manifest is written.
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("Story");
    let result = create_project_stopping(parent.path(), "Story", "Story", |now| {
        if now == Step::Folder("notes") {
            std::fs::write(root.join("manuscript").join("theirs.md"), "theirs").unwrap();
        }
        if now == Step::Manifest {
            return Err(std::io::Error::other("stopped"));
        }
        Ok(())
    });
    assert!(result.is_err());
    let got = listing(parent.path());
    let names: Vec<&str> = got.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        ["Story", "Story/manuscript", "Story/manuscript/theirs.md"]
    );

    // A templates file changed by someone else after it was written stays.
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("Story");
    let result = create_project_stopping(parent.path(), "Story", "Story", |now| {
        if now == Step::Manifest {
            std::fs::write(root.join(".story/templates.yaml"), "theirs").unwrap();
            return Err(std::io::Error::other("stopped"));
        }
        Ok(())
    });
    assert!(result.is_err());
    assert_eq!(
        std::fs::read(root.join(".story/templates.yaml")).unwrap(),
        b"theirs"
    );

    // A folder that fills while the creation runs is not made a project.
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("Story");
    std::fs::create_dir(&root).unwrap();
    let result = create_project_stopping(parent.path(), "Story", "Story", |now| {
        if now == Step::Templates {
            std::fs::write(root.join("theirs.md"), "theirs").unwrap();
        }
        Ok(())
    });
    assert!(matches!(result, Err(CreateError::Taken { .. })));
    let got = listing(parent.path());
    let names: Vec<&str> = got.keys().map(String::as_str).collect();
    assert_eq!(names, ["Story", "Story/theirs.md"]);
}
