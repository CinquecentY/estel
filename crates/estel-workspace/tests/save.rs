//! A save that fails leaves the scene changed, the folder as it was and the
//! next save to try again.

use std::path::Path;

use estel_workspace::DocumentStore;

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn changed_scene(text: &str) -> (tempfile::TempDir, DocumentStore, estel_workspace::DocId) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.md"), text).unwrap();
    let mut store = DocumentStore::new();
    let id = store.open(&dir.path().join("a.md")).unwrap();
    store.get_mut(id).unwrap().version += 1;
    (dir, store, id)
}

#[test]
fn a_directory_in_the_place_of_the_file_fails_and_keeps_the_scene_changed() {
    let (dir, mut store, id) = changed_scene("Text.\n");
    let path = dir.path().join("a.md");
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    let before = names(dir.path());
    let failed = store.save_dirty();
    assert_eq!(failed.len(), 1);
    assert!(failed[0].1.to_string().contains("a.md"));
    assert!(store.get(id).unwrap().is_dirty());
    assert!(path.is_dir());
    assert_eq!(names(dir.path()), before, "no temporary file is left");
    // The next save tries again, and succeeds once the way is clear.
    assert_eq!(store.save_dirty().len(), 1);
    std::fs::remove_dir(&path).unwrap();
    assert!(store.save_dirty().is_empty());
    assert!(!store.get(id).unwrap().is_dirty());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "Text.\n");
}

#[test]
fn a_read_only_file_fails_leaves_its_bytes_and_no_temporary_file() {
    let (dir, mut store, id) = changed_scene("Text.\n");
    let path = dir.path().join("a.md");
    let mut permissions = std::fs::metadata(&path).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&path, permissions).unwrap();
    let before = names(dir.path());
    let failed = store.save_dirty();
    // Where the system lets a read-only file be replaced there is nothing to
    // fail; where it does not, the scene must stay changed.
    if failed.is_empty() {
        eprintln!("this system replaces a read-only file; nothing to check");
        return;
    }
    assert!(failed[0].1.to_string().contains("a.md"));
    assert!(store.get(id).unwrap().is_dirty());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "Text.\n");
    assert_eq!(names(dir.path()), before);
    let mut permissions = std::fs::metadata(&path).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&path, permissions).unwrap();
    assert!(store.save_dirty().is_empty());
    assert!(!store.get(id).unwrap().is_dirty());
}
