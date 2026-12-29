//! What the program's log file is told while a project opens and works:
//! one line each, by the project's folder, holding a fixed reason and paths
//! inside the project, and nothing read from inside a file.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use estel_io::creation::{Kind, Origin};
use estel_io::journal::{PENDING, recovery_dir};
use estel_workspace::WorkspaceSession;

/// The log folder of this test program, set once for all its tests; the
/// program's own log is never written.
fn logs() -> &'static Path {
    static FOLDER: OnceLock<tempfile::TempDir> = OnceLock::new();
    let folder = FOLDER.get_or_init(|| tempfile::tempdir().unwrap());
    estel_io::log::set_folder(Some(folder.path().to_path_buf()));
    folder.path()
}

/// The lines the log holds for `project`, the part after its folder.
fn lines_of(project: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(logs().join(estel_io::log::FILE_NAME)).unwrap_or_default();
    let mark = format!(" {}: ", project.display());
    text.lines()
        .filter_map(|line| line.split_once(&mark).map(|(_, rest)| rest.to_owned()))
        .collect()
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

const SECRETS: [&str; 4] = ["Moonlit", "Secret", "Hidden", "words"];

fn kept_out(lines: &[String]) {
    for line in lines {
        for secret in SECRETS {
            assert!(!line.contains(secret), "{line}");
        }
    }
}

fn project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    write(
        &root,
        ".story/manifest.yaml",
        "title: Log
manuscript:
  - id: ch_1
    label: Chapter
    title: Moonlit Secret
    folder: manuscript/One
    children:
      - { id: s1, path: manuscript/One/a.md }
      - { id: s2, path: manuscript/One/b.md }
",
    );
    write(
        &root,
        "manuscript/One/a.md",
        "---\nid: s1\ntitle: Moonlit Secret\n---\n\nHidden words.\n",
    );
    write(
        &root,
        "manuscript/One/b.md",
        "---\nid: s2\ntitle: [Moonlit Secret\n---\n\nHidden words.\n",
    );
    write(&root, "manuscript/loose.md", "Hidden words.\n");
    (dir, root)
}

#[test]
fn an_open_logs_the_unlisted_file_and_the_skipped_scene_by_path_and_reason() {
    logs();
    let (_dir, root) = project();
    let (mut session, skipped) = WorkspaceSession::open_project(&root).unwrap();
    assert_eq!(skipped.len(), 1);
    let lines = lines_of(&root);
    assert!(
        lines.contains(
            &"manuscript/loose.md is in no chapter or arc of the reading order and was left as it is"
                .to_owned()
        ),
        "{lines:?}"
    );
    assert!(
        lines.contains(
            &"manuscript/One/b.md has damaged frontmatter; the scene was not opened and is left as it is"
                .to_owned()
        ),
        "{lines:?}"
    );
    assert_eq!(lines.len(), 2, "{lines:?}");
    kept_out(&lines);
    session.release();
}

#[test]
fn a_logged_scene_gives_its_path_and_nothing_read_from_its_file() {
    logs();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    write(
        &root,
        ".story/manifest.yaml",
        "title: Log\nmanuscript: []\n",
    );
    let path = "manuscript/stray.md";
    for secret in SECRETS {
        assert!(!path.contains(secret));
    }
    write(
        &root,
        path,
        "---\ntitle: Moonlit Secret\n---\n\nHidden words.\n",
    );
    let (mut session, _) = WorkspaceSession::open_project(&root).unwrap();
    let lines = lines_of(&root);
    assert_eq!(
        lines,
        ["manuscript/stray.md is in no chapter or arc of the reading order and was left as it is"]
    );
    kept_out(&lines);
    session.release();
}

#[test]
fn a_listed_scene_whose_file_is_gone_is_logged_by_path() {
    logs();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    write(
        &root,
        ".story/manifest.yaml",
        "title: Log
manuscript:
  - id: ch_1
    label: Chapter
    title: Moonlit Secret
    folder: manuscript/One
    children:
      - { id: s1, path: manuscript/One/a.md }
      - { id: s2, path: manuscript/One/gone.md }
",
    );
    write(
        &root,
        "manuscript/One/a.md",
        "---\nid: s1\ntitle: Moonlit Secret\n---\n\nHidden words.\n",
    );
    let (mut session, skipped) = WorkspaceSession::open_project(&root).unwrap();
    assert!(skipped.is_empty());
    let lines = lines_of(&root);
    assert_eq!(
        lines,
        ["manuscript/One/gone.md is listed in the reading order but is not there; it stays listed"]
    );
    kept_out(&lines);
    session.release();
}

#[test]
fn a_creation_that_stops_is_logged_without_the_typed_name() {
    logs();
    let (_dir, root) = project();
    let (mut session, _) = WorkspaceSession::open_project(&root).unwrap();
    let before = lines_of(&root).len();
    let made = session.create(
        Kind::Scene,
        &Origin::Row("no_such_row".into()),
        Some("Moonlit Secret"),
    );
    assert!(made.is_err());
    let lines = lines_of(&root);
    assert_eq!(
        &lines[before..],
        ["a new scene was not made: it had no place"]
    );
    kept_out(&lines);
    session.release();
}

#[test]
fn a_damaged_journal_file_is_logged_by_the_open_itself() {
    logs();
    let dir = tempfile::tempdir().unwrap();
    let secret = (
        "a.md",
        "---\nid: scn_0000000a\ntitle: Moonlit Secret\n---\n\nHidden words.\n",
    );
    estel_io::project::write_plain_project(dir.path(), "Test", &[secret]).unwrap();
    let pending = recovery_dir(dir.path()).join(PENDING);
    std::fs::create_dir_all(&pending).unwrap();
    std::fs::write(
        pending.join("scn_0000000a_20261229T185100Z_00000000.json"),
        "{\"text\":\"Hidden words. Moonlit Secret\"",
    )
    .unwrap();
    let (mut session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let lines = lines_of(dir.path());
    assert_eq!(
        lines,
        [
            ".story/recovery/pending/scn_0000000a_20261229T185100Z_00000000.json moved to \
          .story/recovery/corrupt/scn_0000000a_20261229T185100Z_00000000.json: \
          cut off or not a recovery entry"
        ]
    );
    kept_out(&lines);
    session.release();
}

#[test]
fn a_new_scene_made_but_not_opened_is_logged_as_made() {
    let root = Path::new("C:/Story");
    let error = estel_workspace::CreateError::Unopened(estel_workspace::StoreError::Outside {
        path: root.join("manuscript/One/x.md"),
    });
    assert_eq!(
        error.log_line(Kind::Scene, root),
        "a new scene was made and listed, but could not be opened: \
         manuscript/One/x.md is reached through a link"
    );
    assert!(!error.to_string().contains("not made"), "{error}");
}

#[test]
fn a_mirror_after_the_writer_has_ended_is_logged_once() {
    logs();
    let (_dir, root) = project();
    let (mut session, _) = WorkspaceSession::open_project(&root).unwrap();
    let gate = session.store().gate().clone();
    let writer = estel_workspace::writer::Writer::start(&root, gate, None);
    writer.halt();
    // The halt ends the thread; a wait returns once it has.
    writer.wait();
    let snapshot = || estel_workspace::writer::Snapshot {
        scene: "s1".into(),
        path: "manuscript/One/a.md".into(),
        file: root.join("manuscript/One/a.md"),
        revision: 1,
        base_hash: "0".into(),
        doc: estel_core::SceneDoc::parse("Hidden words.\n").unwrap(),
        stamp: None,
    };
    let before = lines_of(&root).len();
    writer.mirror(snapshot());
    writer.mirror(snapshot());
    let lines = lines_of(&root);
    assert_eq!(
        &lines[before..],
        [
            ".story/recovery/live/s1.json was not written: the journal has stopped; \
          the unsaved text stays in memory"
        ]
    );
    assert_eq!(writer.failures_logged(), 1);
    kept_out(&lines);
    drop(writer);
    session.release();
}
