//! Opening a project reads every scene once: in the reading order's order,
//! never through a link, and with the same result for a file that cannot be
//! read as one scene at a time gave.

mod common;

use std::path::Path;

use common::write;
use estel_workspace::WorkspaceSession;

/// Makes `link` a link to the folder `target`: a symbolic link where the
/// system allows one, else a junction.
fn link_folder(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).expect("a symbolic link to a folder");
    #[cfg(windows)]
    if std::os::windows::fs::symlink_dir(target, link).is_err() {
        let native = |path: &Path| path.to_string_lossy().replace('/', "\\");
        let made = std::process::Command::new("cmd")
            .arg("/c")
            .arg("mklink")
            .arg("/J")
            .arg(native(link))
            .arg(native(target))
            .output()
            .expect("cmd runs");
        assert!(made.status.success(), "no folder link can be made here");
    }
}

/// The scene ids of the open documents, in the order the store holds them.
fn order(session: &WorkspaceSession) -> Vec<String> {
    session
        .store()
        .ids()
        .iter()
        .map(|doc| session.store().get(*doc).unwrap().scene_id.clone().unwrap())
        .collect()
}

#[test]
fn the_scenes_come_in_the_reading_orders_order() {
    let dir = tempfile::tempdir().unwrap();
    // Listed in an order that is neither the names' nor the files'.
    let ids: Vec<String> = (0..40)
        .map(|n| format!("scn_{:08}", (n * 7) % 40))
        .collect();
    let mut manifest = String::from(
        "title: Order\nmanuscript:\n  - id: con_00000001\n    label: Chapter\n    title: ''\n    folder: manuscript/Chapter\n    children:\n",
    );
    for id in &ids {
        manifest.push_str(&format!(
            "      - {{ id: {id}, path: manuscript/Chapter/{id}.md }}\n"
        ));
        write(
            dir.path(),
            &format!("manuscript/Chapter/{id}.md"),
            &format!("---\nid: {id}\n---\n\nScene {id}.\n"),
        );
    }
    manifest.push_str("chronology_order: []\n");
    write(dir.path(), ".story/manifest.yaml", &manifest);
    let (session, skipped) = WorkspaceSession::open_project(dir.path()).unwrap();
    assert!(skipped.is_empty());
    assert_eq!(order(&session), ids);
}

const MIXED: &str = "title: Mixed
manuscript:
  - id: con_00000001
    label: Chapter
    title: ''
    folder: manuscript/Chapter
    children:
      - { id: scn_00000001, path: manuscript/Chapter/a.md }
      - { id: scn_00000002, path: manuscript/Chapter/damaged.md }
      - { id: scn_00000003, path: manuscript/Chapter/b.md }
      - { id: scn_00000004, path: manuscript/Chapter/missing.md }
      - { id: scn_00000005, path: manuscript/Chapter/unreadable.md }
      - { id: scn_00000006, path: manuscript/Chapter/c.md }
chronology_order: []
";

#[test]
fn damaged_missing_and_unreadable_scenes_are_skipped_as_before_and_named() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, ".story/manifest.yaml", MIXED);
    write(
        root,
        "manuscript/Chapter/a.md",
        "---\nid: scn_00000001\n---\n\nA.\n",
    );
    write(
        root,
        "manuscript/Chapter/damaged.md",
        "---\nid: [unclosed\n---\n\nD.\n",
    );
    write(
        root,
        "manuscript/Chapter/b.md",
        "---\nid: scn_00000003\n---\n\nB.\n",
    );
    std::fs::write(
        root.join("manuscript/Chapter/unreadable.md"),
        [0xFF, 0xFE, 0x00, 0xC3],
    )
    .unwrap();
    write(
        root,
        "manuscript/Chapter/c.md",
        "---\nid: scn_00000006\n---\n\nC.\n",
    );
    let before = common::tree(root);
    let (mut session, skipped) = WorkspaceSession::open_project(root).unwrap();
    assert_eq!(
        order(&session),
        ["scn_00000001", "scn_00000003", "scn_00000006"]
    );
    let named: Vec<(String, String)> = skipped
        .iter()
        .map(|file| {
            (
                file.path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                file.reason.to_string(),
            )
        })
        .collect();
    assert_eq!(named.len(), 2, "{named:?}");
    assert_eq!(named[0].0, "damaged.md");
    assert!(
        named[0]
            .1
            .contains("damaged frontmatter and is left as it is"),
        "{}",
        named[0].1
    );
    assert_eq!(named[1].0, "unreadable.md");
    assert!(named[1].1.contains("unreadable.md"), "{}", named[1].1);
    // The skipped files and the reading order are left as they were.
    session.release();
    let after = common::tree(root);
    for name in ["damaged.md", "unreadable.md"] {
        let key = format!("manuscript/Chapter/{name}");
        assert_eq!(after.get(&key), before.get(&key), "{name}");
    }
    assert_eq!(
        after.get(".story/manifest.yaml"),
        before.get(".story/manifest.yaml")
    );
}

const LINKED: &str = "title: Linked
manuscript:
  - id: con_00000001
    label: Chapter
    title: ''
    folder: manuscript/Chapter
    children:
      - { id: scn_00000001, path: manuscript/Chapter/a.md }
      - { id: scn_00000002, path: manuscript/Chapter/inner/listed.md }
chronology_order: []
";

#[test]
fn nothing_below_a_linked_folder_is_read_listed_or_not() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, ".story/manifest.yaml", LINKED);
    write(
        root,
        "manuscript/Chapter/a.md",
        "---\nid: scn_00000001\n---\n\nA.\n",
    );
    // Outside the project: one file the reading order lists through the
    // link, one it does not.
    write(
        outside.path(),
        "listed.md",
        "---\nid: scn_00000002\n---\n\nListed.\n",
    );
    write(outside.path(), "unlisted.md", "Unlisted.\n");
    link_folder(outside.path(), &root.join("manuscript/Chapter/inner"));
    let before = common::tree(outside.path());
    let (mut session, skipped) = WorkspaceSession::open_project(root).unwrap();
    // Only the scene inside the project is open.
    assert_eq!(order(&session), ["scn_00000001"]);
    // The listed path the walk did not find runs through the link: it is
    // refused as a scene that is not there (named on standard error), and
    // never read.
    assert!(skipped.is_empty(), "{skipped:?}");
    // The unlisted file below the link was not taken into the reading order.
    let manifest = std::fs::read_to_string(root.join(".story/manifest.yaml")).unwrap();
    assert!(!manifest.contains("unlisted"), "{manifest}");
    session.release();
    assert_eq!(common::tree(outside.path()), before);
}

#[test]
fn the_walks_mark_of_one_file_lets_no_other_path_skip_the_link_check() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, ".story/manifest.yaml", LINKED);
    write(
        root,
        "manuscript/Chapter/a.md",
        "---\nid: scn_00000001\n---\n\nA.\n",
    );
    write(
        outside.path(),
        "listed.md",
        "---\nid: scn_00000002\n---\n\nListed.\n",
    );
    link_folder(outside.path(), &root.join("manuscript/Chapter/inner"));
    let opened = estel_io::project::open(root).unwrap();
    let found = opened
        .scenes
        .iter()
        .find(|scene| scene.walked.is_some())
        .expect("the file inside was found by the walk");
    let walked = found.walked.as_ref();
    assert!(estel_workspace::DocumentStore::read_scene(Some(root), &found.path, walked).is_ok());
    // The mark of that file does not open the file below the link.
    let linked = root.join("manuscript/Chapter/inner/listed.md");
    assert!(
        estel_workspace::DocumentStore::read_scene(Some(root), &linked, walked).is_err(),
        "a path below a link is refused whatever mark comes with it"
    );
    // Nor in another letter case, through `..`, or from the project folder.
    for other in [
        root.join("manuscript/Chapter/INNER/listed.md"),
        root.join("manuscript/Chapter/inner/../inner/listed.md"),
        std::path::PathBuf::from("manuscript/Chapter/inner/listed.md"),
    ] {
        assert!(
            estel_workspace::DocumentStore::read_scene(Some(root), &other, walked).is_err(),
            "{}",
            other.display()
        );
    }
}
