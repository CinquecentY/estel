//! Opening project folders: what is read, what is written, and what is
//! never touched.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use estel_io::manifest::{Manifest, Node};
use estel_io::project::{OpenError, open, write_plain_project};

/// Every file and folder under `root` (but the lock file, which Windows does
/// not let another handle read while it is held), with the bytes of files.
fn tree(root: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    fn walk(root: &Path, dir: &Path, into: &mut BTreeMap<String, Option<Vec<u8>>>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if name == ".story/.lock" {
                continue;
            }
            if path.is_dir() {
                into.insert(name, None);
                walk(root, &path, into);
            } else {
                into.insert(name, Some(std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut files = BTreeMap::new();
    walk(root, root, &mut files);
    files
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

const MANIFEST: &str = "\
title: Iron & Rust
manuscript:
  - id: con_00000001
    label: Arc
    title: Arc One
    folder: manuscript/Arc One
    auto_number: true
    exclude_from_story: false
    children:
      - id: con_00000002
        label: Chapter
        title: Chapter One
        folder: manuscript/Arc One/Chapter One
        auto_number: true
        exclude_from_story: false
        children:
          - { id: scn_00000001, path: manuscript/Arc One/Chapter One/The Arrival.md }
chronology_order: []
";

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".story/manifest.yaml", MANIFEST);
    write(
        dir.path(),
        "manuscript/Arc One/Chapter One/The Arrival.md",
        "---\nid: scn_00000001\ntitle: The Arrival\n---\n\nThey came at dusk.\n",
    );
    dir
}

fn manifest_of(root: &Path) -> Manifest {
    Manifest::parse(&std::fs::read_to_string(root.join(".story/manifest.yaml")).unwrap()).unwrap()
}

fn paths_in_order(root: &Path) -> Vec<String> {
    manifest_of(root)
        .scenes()
        .iter()
        .map(|s| s.path.clone())
        .collect()
}

#[test]
fn a_project_opens_with_its_scenes_in_reading_order_and_changes_nothing() {
    let dir = project();
    let before = tree(dir.path());
    let opened = open(dir.path()).unwrap();
    assert_eq!(opened.scenes.len(), 1);
    assert_eq!(opened.scenes[0].id, "scn_00000001");
    assert!(
        opened.scenes[0]
            .path
            .ends_with(Path::new("manuscript/Arc One/Chapter One/The Arrival.md"))
    );
    assert!(!opened.manifest_written);
    assert!(dir.path().join(".story/.lock").exists());
    assert_eq!(tree(dir.path()), before);
    drop(opened);
    assert!(!dir.path().join(".story/.lock").exists());
    assert_eq!(tree(dir.path()), before);
}

#[test]
fn a_folder_without_a_manifest_is_not_read_or_changed() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", "Some text.\n");
    write(dir.path(), ".git/HEAD", "ref: refs/heads/main\n");
    write(dir.path(), ".story/notes.txt", "not a manifest\n");
    let before = tree(dir.path());
    assert!(matches!(
        open(dir.path()),
        Err(OpenError::NotProject { .. })
    ));
    assert_eq!(tree(dir.path()), before);
    // An empty folder stays empty.
    let empty = tempfile::tempdir().unwrap();
    assert!(matches!(
        open(empty.path()),
        Err(OpenError::NotProject { .. })
    ));
    assert_eq!(std::fs::read_dir(empty.path()).unwrap().count(), 0);
}

#[test]
fn a_path_that_is_not_a_folder_is_not_found_and_nothing_is_made() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("gone");
    assert!(matches!(open(&missing), Err(OpenError::NotFound { .. })));
    assert!(!missing.exists());
    write(dir.path(), "file.md", "x");
    assert!(matches!(
        open(&dir.path().join("file.md")),
        Err(OpenError::NotFound { .. })
    ));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn a_damaged_manifest_stops_the_open_and_every_byte_stays() {
    let cases: &[&[u8]] = &[
        b"",
        b"title: x\n",
        b"title: [unclosed\n",
        b"\xff\xfe not text",
        b"title: x\nmanuscript:\n  - { id: scn_1, path: /etc/passwd }\n",
        b"title: x\nmanuscript:\n  - { id: scn_1, path: \"manuscript/../../x.md\" }\n",
        b"title: x\nmanuscript:\n  - { id: scn_1, path: \"C:/x.md\" }\n",
        b"title: x\nmanuscript:\n  - { id: scn_1, path: \"manuscript\\\\x.md\" }\n",
        b"title: x\nmanuscript:\n  - { id: con_1, folder: notes, children: [] }\n",
    ];
    for bytes in cases {
        let dir = project();
        std::fs::write(dir.path().join(".story/manifest.yaml"), bytes).unwrap();
        write(
            dir.path(),
            "manuscript/Arc One/Chapter One/new.md",
            "untracked\n",
        );
        let before = tree(dir.path());
        let error = open(dir.path()).unwrap_err();
        assert!(
            matches!(&error, OpenError::Damaged { file, .. } if file.ends_with("manifest.yaml")),
            "{:?}: {error}",
            String::from_utf8_lossy(bytes)
        );
        assert_eq!(tree(dir.path()), before);
        assert!(!dir.path().join(".story/.lock").exists());
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            let attributes = std::fs::metadata(dir.path().join(".story"))
                .unwrap()
                .file_attributes();
            assert_eq!(
                attributes & 0x2,
                0,
                "nothing is set on a project that did not open"
            );
        }
    }
}

#[test]
fn a_project_open_elsewhere_is_refused_and_nothing_changes() {
    let dir = project();
    write(
        dir.path(),
        "manuscript/Arc One/Chapter One/new.md",
        "untracked\n",
    );
    let first = open(dir.path()).unwrap();
    let before = tree(dir.path());
    assert!(matches!(
        open(dir.path()),
        Err(OpenError::AlreadyOpen { .. })
    ));
    assert_eq!(tree(dir.path()), before);
    assert!(dir.path().join(".story/.lock").exists());
    drop(first);
    open(dir.path()).unwrap();
}

#[test]
fn a_lock_file_left_by_a_crash_does_not_block() {
    let dir = project();
    write(
        dir.path(),
        ".story/.lock",
        "{\"pid\":999999,\"opened_at\":\"2020-01-01T00:00:00Z\",\"host\":\"gone\"}",
    );
    let opened = open(dir.path()).unwrap();
    opened.lock.abandon();
    assert!(dir.path().join(".story/.lock").exists());
    let again = open(dir.path()).unwrap();
    drop(again);
    assert!(!dir.path().join(".story/.lock").exists());
}

#[test]
fn a_lock_that_cannot_be_made_stops_the_open_and_changes_nothing() {
    let dir = project();
    write(
        dir.path(),
        "manuscript/Arc One/Chapter One/new.md",
        "untracked\n",
    );
    std::fs::create_dir(dir.path().join(".story/.lock")).unwrap();
    let before = tree(dir.path());
    assert!(matches!(
        open(dir.path()),
        Err(OpenError::Unwritable { .. })
    ));
    assert_eq!(tree(dir.path()), before);
}

#[test]
fn an_untracked_file_goes_to_the_end_of_its_chapter_and_its_bytes_stay() {
    let dir = project();
    let chapter = "manuscript/Arc One/Chapter One";
    write(dir.path(), &format!("{chapter}/b.md"), "Second.\r\n");
    write(dir.path(), &format!("{chapter}/A.md"), "First.\n");
    write(dir.path(), &format!("{chapter}/deeper/c.md"), "Third.\n");
    let before = tree(dir.path());
    let opened = open(dir.path()).unwrap();
    assert!(opened.manifest_written);
    assert_eq!(
        paths_in_order(dir.path()),
        [
            format!("{chapter}/The Arrival.md"),
            format!("{chapter}/A.md"),
            format!("{chapter}/b.md"),
            format!("{chapter}/deeper/c.md"),
        ]
    );
    let after = tree(dir.path());
    for (path, bytes) in &before {
        if path != ".story/manifest.yaml" {
            assert_eq!(after.get(path), Some(bytes), "{path}");
        }
    }
    assert_eq!(opened.scenes.len(), 4);
    // The next open finds nothing new and writes nothing.
    drop(opened);
    let written = tree(dir.path());
    let again = open(dir.path()).unwrap();
    assert!(!again.manifest_written);
    assert_eq!(tree(dir.path()), written);
}

#[test]
fn a_file_in_an_arc_without_a_chapter_folder_goes_to_the_arc() {
    let dir = project();
    write(dir.path(), "manuscript/Arc One/Interlude.md", "Between.\n");
    open(dir.path()).unwrap();
    let manifest = manifest_of(dir.path());
    let Node::Container(arc) = &manifest.manuscript[0] else {
        panic!()
    };
    let Some(Node::Scene(last)) = arc.children.last() else {
        panic!("a scene at the arc's end")
    };
    assert_eq!(last.path, "manuscript/Arc One/Interlude.md");
}

#[test]
fn a_file_no_container_holds_stays_unlisted_and_untouched() {
    let dir = project();
    write(dir.path(), "manuscript/Loose.md", "Loose.\n");
    write(dir.path(), "manuscript/Elsewhere/Stray.md", "Stray.\n");
    let before = tree(dir.path());
    let opened = open(dir.path()).unwrap();
    assert!(!opened.manifest_written);
    assert_eq!(opened.unlisted.len(), 2);
    assert_eq!(tree(dir.path()), before);
}

#[test]
fn an_untracked_file_keeps_its_own_id_unless_another_scene_has_it() {
    let dir = project();
    let chapter = "manuscript/Arc One/Chapter One";
    write(
        dir.path(),
        &format!("{chapter}/a.md"),
        "---\nid: scn_0000aaaa\n---\n\nOwn id.\n",
    );
    write(
        dir.path(),
        &format!("{chapter}/b.md"),
        "---\nid: scn_00000001\n---\n\nTaken id.\n",
    );
    write(
        dir.path(),
        &format!("{chapter}/c.md"),
        "---\nid: scn_0000aaaa\n---\n\nSame as a.\n",
    );
    write(dir.path(), &format!("{chapter}/d.md"), "No frontmatter.\n");
    write(
        dir.path(),
        &format!("{chapter}/e.md"),
        "---\nid: broken\nno closing fence\n",
    );
    let opened = open(dir.path()).unwrap();
    let ids: Vec<String> = opened.scenes.iter().map(|s| s.id.clone()).collect();
    assert_eq!(ids[0], "scn_00000001");
    assert_eq!(ids[1], "scn_0000aaaa", "a keeps its own");
    let unique: HashSet<&String> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "{ids:?}");
    for id in &ids[2..] {
        assert!(id.starts_with("scn_") && id.len() == 12, "{id}");
        assert!(id[4..].chars().all(|c| c.is_ascii_hexdigit()), "{id}");
    }
    let all = manifest_of(dir.path()).ids();
    assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len());
}

#[test]
fn a_doubled_id_on_another_path_gets_a_fresh_one_and_a_doubled_path_opens_once() {
    let dir = project();
    let chapter = "manuscript/Arc One/Chapter One";
    write(dir.path(), &format!("{chapter}/Two.md"), "Two.\n");
    let text = MANIFEST.replace(
        "          - { id: scn_00000001, path: manuscript/Arc One/Chapter One/The Arrival.md }\n",
        "          - { id: scn_00000001, path: manuscript/Arc One/Chapter One/The Arrival.md }\n          - { id: scn_00000001, path: manuscript/Arc One/Chapter One/The Arrival.md }\n          - { id: scn_00000001, path: manuscript/Arc One/Chapter One/Two.md }\n",
    );
    write(dir.path(), ".story/manifest.yaml", &text);
    let opened = open(dir.path()).unwrap();
    assert!(opened.manifest_written);
    assert_eq!(opened.scenes.len(), 2, "the doubled path is one file");
    assert_eq!(opened.scenes[0].id, "scn_00000001");
    assert_ne!(opened.scenes[1].id, "scn_00000001");
    assert_eq!(
        manifest_of(dir.path()).scenes().len(),
        3,
        "nothing is removed"
    );
}

#[test]
fn a_missing_scene_keeps_its_place_in_the_manifest() {
    let dir = project();
    std::fs::remove_file(
        dir.path()
            .join("manuscript/Arc One/Chapter One/The Arrival.md"),
    )
    .unwrap();
    write(
        dir.path(),
        "manuscript/Arc One/Chapter One/new.md",
        "New.\n",
    );
    let opened = open(dir.path()).unwrap();
    assert!(opened.scenes[0].missing);
    assert!(!opened.scenes[1].missing);
    assert_eq!(
        paths_in_order(dir.path())[0],
        "manuscript/Arc One/Chapter One/The Arrival.md"
    );
}

#[test]
fn other_files_and_the_summaries_folder_are_never_touched() {
    let dir = project();
    write(
        dir.path(),
        "manuscript/Arc One/Chapter One/notes.txt",
        "keep\n",
    );
    write(
        dir.path(),
        "manuscript/Arc One/Chapter One/draft.docx",
        "keep\n",
    );
    write(dir.path(), "manuscript/Arc One/cover.png", "keep\n");
    write(dir.path(), ".story/summaries/arc.md", "a summary\n");
    write(dir.path(), "notes/Stash.md", "stash\n");
    let before = tree(dir.path());
    let opened = open(dir.path()).unwrap();
    assert!(!opened.manifest_written);
    assert_eq!(opened.scenes.len(), 1);
    drop(opened);
    assert_eq!(tree(dir.path()), before);
    // A project without the folder never gets it.
    let plain = project();
    drop(open(plain.path()).unwrap());
    assert!(!plain.path().join(".story/summaries").exists());
}

#[test]
fn leftover_temporary_files_are_removed_and_nothing_else() {
    let dir = project();
    write(dir.path(), ".story/.estel-save-Ab12Cd.tmp", "half");
    write(
        dir.path(),
        "manuscript/Arc One/Chapter One/.estel-save-Zz9900.tmp",
        "half",
    );
    let neighbours = [
        ".story/.estel-save-Ab12Cd.tmp.bak",
        ".story/estel-save-Ab12Cd.tmp",
        ".story/summaries/.estel-save-Ab12Cd.tmp",
        "manuscript/Arc One/Chapter One/.estel-save-Ab12C.tmp",
        "manuscript/Arc One/Chapter One/.tmpAb12Cd",
        "notes/.estel-save-Ab12Cd.tmp",
    ];
    for path in neighbours {
        write(dir.path(), path, "keep");
    }
    open(dir.path()).unwrap();
    assert!(!dir.path().join(".story/.estel-save-Ab12Cd.tmp").exists());
    assert!(
        !dir.path()
            .join("manuscript/Arc One/Chapter One/.estel-save-Zz9900.tmp")
            .exists()
    );
    for path in neighbours {
        assert_eq!(
            std::fs::read_to_string(dir.path().join(path)).unwrap(),
            "keep",
            "{path}"
        );
    }
}

#[test]
fn a_listed_name_found_under_another_case_is_that_file() {
    let dir = project();
    let chapter = dir.path().join("manuscript/Arc One/Chapter One");
    std::fs::rename(
        chapter.join("The Arrival.md"),
        chapter.join("the arrival.md"),
    )
    .unwrap();
    let opened = open(dir.path()).unwrap();
    assert!(!opened.manifest_written, "no untracked file appears");
    assert_eq!(opened.scenes.len(), 1);
    assert!(!opened.scenes[0].missing);
    assert!(opened.scenes[0].path.ends_with("the arrival.md"));
}

#[cfg(not(windows))]
#[test]
fn two_files_that_differ_by_case_are_two_files() {
    let dir = project();
    write(
        dir.path(),
        "manuscript/Arc One/Chapter One/the arrival.md",
        "Other.\n",
    );
    let opened = open(dir.path()).unwrap();
    assert!(opened.manifest_written);
    assert_eq!(opened.scenes.len(), 2);
}

#[test]
fn a_moved_project_opens_with_everything() {
    let dir = project();
    write(
        dir.path(),
        "manuscript/Arc One/Chapter One/new.md",
        "New.\n",
    );
    drop(open(dir.path()).unwrap());
    let before = tree(dir.path());
    let elsewhere = tempfile::tempdir().unwrap();
    let moved = elsewhere.path().join("Moved Story");
    std::fs::rename(dir.path(), &moved).unwrap_or_else(|_| copy_tree(dir.path(), &moved));
    let opened = open(&moved).unwrap();
    assert_eq!(opened.scenes.len(), 2);
    assert!(
        opened
            .scenes
            .iter()
            .all(|s| !s.missing && s.path.starts_with(&moved))
    );
    drop(opened);
    assert_eq!(tree(&moved), before);
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_tree(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

#[test]
fn no_file_carries_a_version_and_the_story_folder_is_hidden() {
    let dir = project();
    write(
        dir.path(),
        "manuscript/Arc One/Chapter One/new.md",
        "New.\n",
    );
    let opened = open(dir.path()).unwrap();
    let manifest = std::fs::read_to_string(dir.path().join(".story/manifest.yaml")).unwrap();
    assert!(!manifest.contains("version"), "{manifest}");
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let attributes = std::fs::metadata(dir.path().join(".story"))
            .unwrap()
            .file_attributes();
        assert_ne!(attributes & 0x2, 0);
    }
    drop(opened);
}

#[test]
fn a_plain_project_lists_its_files_in_name_order() {
    let dir = tempfile::tempdir().unwrap();
    write_plain_project(dir.path(), "Sample", &[("b.md", "B.\n"), ("a.md", "A.\n")]).unwrap();
    let opened = open(dir.path()).unwrap();
    let names: Vec<_> = opened
        .scenes
        .iter()
        .map(|s| s.path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["a.md", "b.md"]);
    assert_eq!(opened.manifest.title, "Sample");
}

/// Makes `link` point at the folder `target`: a symbolic link where the
/// system allows one, else (on Windows) a junction. Panics, saying why, when
/// neither can be made, so a link test never passes without a link.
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
            made.status.success() && link.exists(),
            "LINK NOT MADE: this machine can make neither a folder link nor a junction, so the link rule is not checked: {}",
            String::from_utf8_lossy(&made.stderr)
        );
    }
}

/// Makes `link` point at the file `target`, or says loudly that this
/// machine cannot and returns false.
fn link_file(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(target, link);
    if let Err(error) = &made {
        eprintln!(
            "LINK NOT MADE: this machine cannot make a link to a file ({error}); the linked-file case is NOT checked here"
        );
    }
    made.is_ok()
}

fn stamp_of(path: &Path) -> (Vec<u8>, std::time::SystemTime) {
    (
        std::fs::read(path).unwrap(),
        std::fs::metadata(path).unwrap().modified().unwrap(),
    )
}

#[test]
fn a_scene_reached_through_a_linked_folder_is_missing_and_never_read() {
    let outside = tempfile::tempdir().unwrap();
    write(
        outside.path(),
        "x.md",
        "---\nid: scn_0000000a\n---\n\nOutside text.\n",
    );
    write(outside.path(), "y.md", "Untracked outside.\n");
    let before = stamp_of(&outside.path().join("x.md"));
    let dir = project();
    let chapter = dir.path().join("manuscript/Arc One/Chapter One");
    link_folder(outside.path(), &chapter.join("Link"));
    let text = MANIFEST.replace(
        "          - { id: scn_00000001, path: manuscript/Arc One/Chapter One/The Arrival.md }\n",
        "          - { id: scn_00000001, path: manuscript/Arc One/Chapter One/The Arrival.md }\n          - { id: scn_0000000a, path: manuscript/Arc One/Chapter One/Link/x.md }\n",
    );
    write(dir.path(), ".story/manifest.yaml", &text);
    let manifest_before = std::fs::read(dir.path().join(".story/manifest.yaml")).unwrap();
    let opened = open(dir.path()).unwrap();
    assert_eq!(opened.scenes.len(), 2);
    assert!(!opened.scenes[0].missing, "the rest of the project opens");
    assert!(opened.scenes[1].missing, "a linked scene counts as missing");
    assert!(
        !opened.manifest_written,
        "the file behind the link is not listed as new"
    );
    drop(opened);
    assert_eq!(
        std::fs::read(dir.path().join(".story/manifest.yaml")).unwrap(),
        manifest_before
    );
    assert_eq!(stamp_of(&outside.path().join("x.md")), before);
}

#[test]
fn a_container_folder_that_is_a_link_holds_no_readable_scene() {
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "Chapter One/The Arrival.md", "Outside.\n");
    let before = stamp_of(&outside.path().join("Chapter One/The Arrival.md"));
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".story/manifest.yaml", MANIFEST);
    std::fs::create_dir_all(dir.path().join("manuscript")).unwrap();
    link_folder(outside.path(), &dir.path().join("manuscript/Arc One"));
    let opened = open(dir.path()).unwrap();
    assert!(opened.scenes[0].missing);
    drop(opened);
    assert_eq!(
        stamp_of(&outside.path().join("Chapter One/The Arrival.md")),
        before
    );
}

#[test]
fn a_scene_file_that_is_a_link_is_missing_and_never_read() {
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "x.md", "Outside.\n");
    let before = stamp_of(&outside.path().join("x.md"));
    let dir = project();
    let scene = dir
        .path()
        .join("manuscript/Arc One/Chapter One/The Arrival.md");
    std::fs::remove_file(&scene).unwrap();
    if !link_file(&outside.path().join("x.md"), &scene) {
        return;
    }
    let opened = open(dir.path()).unwrap();
    assert!(opened.scenes[0].missing);
    drop(opened);
    assert_eq!(stamp_of(&outside.path().join("x.md")), before);
}

#[test]
fn a_project_reached_through_a_link_opens() {
    let dir = project();
    let elsewhere = tempfile::tempdir().unwrap();
    let link = elsewhere.path().join("Story Link");
    link_folder(dir.path(), &link);
    let opened = open(&link).unwrap();
    assert!(!opened.scenes[0].missing);
}

#[test]
fn an_untracked_file_goes_to_the_container_whose_folder_is_nearest() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        ".story/manifest.yaml",
        "title: Nest\nmanuscript:\n  - id: con_00000001\n    folder: manuscript/Arc\n    children: []\n  - id: con_00000002\n    folder: manuscript/Arc/Chapter\n    children: []\n  - id: con_00000003\n    folder: manuscript/Chap\n    children: []\n  - id: con_00000004\n    folder: manuscript/Chapter\n    children: []\n  - id: con_00000005\n    folder: manuscript/Outer\n    children:\n      - id: con_00000006\n        folder: manuscript/Outer/Inner\n        children: []\n",
    );
    for path in [
        "manuscript/Arc/Chapter/a.md",
        "manuscript/Arc/b.md",
        "manuscript/Chapter/c.md",
        "manuscript/Chap/d.md",
        "manuscript/Outer/Inner/deep/e.md",
        "manuscript/Outer/f.md",
    ] {
        write(dir.path(), path, "Text.\n");
    }
    open(dir.path()).unwrap();
    let manifest = manifest_of(dir.path());
    let mut holder = std::collections::HashMap::new();
    fn walk(nodes: &[Node], parent: &str, into: &mut std::collections::HashMap<String, String>) {
        for node in nodes {
            match node {
                Node::Scene(scene) => {
                    into.insert(scene.path.clone(), parent.to_owned());
                }
                Node::Container(container) => walk(&container.children, &container.id, into),
            }
        }
    }
    walk(&manifest.manuscript, "", &mut holder);
    assert_eq!(holder["manuscript/Arc/Chapter/a.md"], "con_00000002");
    assert_eq!(holder["manuscript/Arc/b.md"], "con_00000001");
    assert_eq!(holder["manuscript/Chapter/c.md"], "con_00000004");
    assert_eq!(holder["manuscript/Chap/d.md"], "con_00000003");
    assert_eq!(holder["manuscript/Outer/Inner/deep/e.md"], "con_00000006");
    assert_eq!(holder["manuscript/Outer/f.md"], "con_00000005");
}

#[test]
fn only_a_file_the_walk_found_is_marked_as_walked() {
    let outside = tempfile::tempdir().unwrap();
    write(
        outside.path(),
        "x.md",
        "---\nid: scn_0000000a\n---\n\nOutside text.\n",
    );
    let dir = project();
    let chapter = dir.path().join("manuscript/Arc One/Chapter One");
    link_folder(outside.path(), &chapter.join("Link"));
    let text = MANIFEST.replace(
        "          - { id: scn_00000001, path: manuscript/Arc One/Chapter One/The Arrival.md }\n",
        "          - { id: scn_00000001, path: manuscript/Arc One/Chapter One/The Arrival.md }\n          - { id: scn_0000000b, path: manuscript/Arc One/Chapter One/Gone.md }\n          - { id: scn_0000000a, path: manuscript/Arc One/Chapter One/Link/x.md }\n",
    );
    write(dir.path(), ".story/manifest.yaml", &text);
    let opened = open(dir.path()).unwrap();
    let scene = |id: &str| {
        opened
            .scenes
            .iter()
            .find(|scene| scene.id == id)
            .unwrap_or_else(|| panic!("{id} is listed"))
    };
    // Found by the walk: marked, for that very file.
    let found = scene("scn_00000001");
    assert_eq!(
        found.walked.as_ref().map(|walked| walked.path()),
        Some(found.path.as_path())
    );
    // Listed but not on disk: not marked.
    assert!(scene("scn_0000000b").walked.is_none());
    // Below a linked folder: not marked.
    assert!(scene("scn_0000000a").walked.is_none());
}
