//! A scene's day label set from the app: only its line of the front matter
//! changes on disk, through the store's one write gate; unsaved edits stay
//! in memory and are saved later with the new block; a reopened project
//! shows the label.

mod common;

use common::{chapter, project, type_at_end};
use estel_workspace::{DocId, WorkspaceSession};
use gpui_kit::{AppContext, TestAppContext};

const SCENE: &str = "---\r\nid: scn_0000000a\r\n# kept comment\r\ntitle: The Arrival\r\nzeta: [1, 2]\r\n---\r\n\r\nFirst line.\r\n\r\nSecond *line*.\r\n";

fn first(session: &WorkspaceSession) -> DocId {
    session.store().ids()[0]
}

fn file(dir: &tempfile::TempDir) -> std::path::PathBuf {
    chapter(dir.path()).join("a.md")
}

fn after_fence(text: &str) -> &str {
    let at = text.match_indices("---").nth(1).unwrap().0;
    &text[at + 3..]
}

#[gpui_kit::test]
async fn only_the_label_line_changes_and_a_reopened_project_shows_it(cx: &mut TestAppContext) {
    let (dir, session) = project(&[("a.md", SCENE)]);
    let doc = first(&session);
    let session = cx.new(|_| session);
    let written = session.update(cx, |s, _| s.set_chronology(doc, Some("Day 14 — Dusk")));
    assert!(written.unwrap());
    let text = std::fs::read_to_string(file(&dir)).unwrap();
    assert_eq!(
        text,
        "---\r\nid: scn_0000000a\r\n# kept comment\r\ntitle: The Arrival\r\nchronology: Day 14 — Dusk\r\nzeta: [1, 2]\r\n---\r\n\r\nFirst line.\r\n\r\nSecond *line*.\r\n"
    );
    assert_eq!(after_fence(&text), after_fence(SCENE));
    session.read_with(cx, |s, _| {
        assert_eq!(s.chronology(doc).as_deref(), Some("Day 14 — Dusk"));
        // Nothing the writer typed is waiting, and nothing new is.
        assert!(!s.is_dirty(doc));
    });
    // The same label again writes nothing.
    let modified = std::fs::metadata(file(&dir)).unwrap().modified().unwrap();
    let again = session.update(cx, |s, _| s.set_chronology(doc, Some(" Day 14 — Dusk ")));
    assert!(!again.unwrap());
    assert_eq!(
        std::fs::metadata(file(&dir)).unwrap().modified().unwrap(),
        modified
    );
    session.update(cx, |s, _| s.release());
    let (reopened, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    assert_eq!(
        reopened.chronology(first(&reopened)).as_deref(),
        Some("Day 14 — Dusk")
    );
}

#[gpui_kit::test]
async fn unsaved_edits_stay_in_memory_and_are_saved_later_with_the_label(cx: &mut TestAppContext) {
    for label_first in [true, false] {
        let (dir, session) =
            project(&[("a.md", "---\nid: scn_0000000a\ntitle: T\n---\n\nBody.\n")]);
        let doc = first(&session);
        let session = cx.new(|_| session);
        type_at_end(&session, doc, " More", cx);
        if !label_first {
            // A save first, then the label, then more typing.
            assert!(session.update(cx, |s, _| s.save_dirty()).is_empty());
            type_at_end(&session, doc, " Again", cx);
        }
        session
            .update(cx, |s, _| s.set_chronology(doc, Some("Day 2")))
            .unwrap();
        let on_disk = std::fs::read_to_string(file(&dir)).unwrap();
        let old_body = if label_first {
            "Body.\n"
        } else {
            "Body. More\n"
        };
        assert_eq!(
            on_disk,
            format!("---\nid: scn_0000000a\ntitle: T\nchronology: Day 2\n---\n\n{old_body}")
        );
        session.read_with(cx, |s, _| assert!(s.is_dirty(doc)));
        assert!(session.update(cx, |s, _| s.save_dirty()).is_empty());
        let saved = std::fs::read_to_string(file(&dir)).unwrap();
        let new_body = if label_first {
            "Body. More"
        } else {
            "Body. More Again"
        };
        assert_eq!(
            saved,
            format!("---\nid: scn_0000000a\ntitle: T\nchronology: Day 2\n---\n\n{new_body}\n")
        );
    }
}

#[gpui_kit::test]
async fn an_empty_label_removes_the_line(cx: &mut TestAppContext) {
    let (dir, session) = project(&[(
        "a.md",
        "---\nid: scn_0000000a\ntitle: T\nchronology: Day 3\nz: 1\n---\n\nBody.\n",
    )]);
    let doc = first(&session);
    let session = cx.new(|_| session);
    assert!(
        session
            .update(cx, |s, _| s.set_chronology(doc, Some("  ")))
            .unwrap()
    );
    assert_eq!(
        std::fs::read_to_string(file(&dir)).unwrap(),
        "---\nid: scn_0000000a\ntitle: T\nz: 1\n---\n\nBody.\n"
    );
    session.read_with(cx, |s, _| assert_eq!(s.chronology(doc), None));
}

#[gpui_kit::test]
async fn a_closed_project_writes_nothing_and_keeps_the_label(cx: &mut TestAppContext) {
    let (dir, session) = project(&[(
        "a.md",
        "---\nid: scn_0000000a\ntitle: T\nchronology: Day 3\n---\n\nBody.\n",
    )]);
    let doc = first(&session);
    let session = cx.new(|_| session);
    let before = std::fs::read(file(&dir)).unwrap();
    session.update(cx, |s, _| s.release());
    assert!(
        session
            .update(cx, |s, _| s.set_chronology(doc, Some("Day 4")))
            .is_err()
    );
    assert_eq!(std::fs::read(file(&dir)).unwrap(), before);
    session.read_with(cx, |s, _| {
        assert_eq!(s.chronology(doc).as_deref(), Some("Day 3"))
    });
}

#[gpui_kit::test]
async fn a_file_gone_from_disk_writes_nothing_and_keeps_the_label(cx: &mut TestAppContext) {
    let (dir, session) = project(&[("a.md", "---\nid: scn_0000000a\ntitle: T\n---\n\nBody.\n")]);
    let doc = first(&session);
    let session = cx.new(|_| session);
    std::fs::remove_file(file(&dir)).unwrap();
    assert!(
        session
            .update(cx, |s, _| s.set_chronology(doc, Some("Day 4")))
            .is_err()
    );
    assert!(!file(&dir).exists());
    session.read_with(cx, |s, _| assert_eq!(s.chronology(doc), None));
}

#[test]
fn nearby_labels_are_three_before_and_three_after_each_once() {
    let scene = |n: usize, label: Option<&str>| {
        let line = label
            .map(|l| format!("chronology: {l}\n"))
            .unwrap_or_default();
        (
            format!("s{n:02}.md"),
            format!("---\nid: scn_000000{n:02}\ntitle: S{n}\n{line}---\n\nText {n}.\n"),
        )
    };
    let labels = [
        Some("Day 1"),
        Some("Day 13"),
        Some("Day 14 — Dawn"),
        Some("Day 14 — Dusk"),
        None,
        Some("Day 14 — Dawn"),
        Some("Day 15"),
        Some("Day 16"),
        Some("Day 17"),
    ];
    let files: Vec<(String, String)> = labels
        .iter()
        .enumerate()
        .map(|(n, label)| scene(n + 1, *label))
        .collect();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let (_dir, session) = project(&files);
    let doc = session.store().of_scene("scn_00000005").unwrap();
    assert_eq!(
        session.nearby_chronology(doc),
        [
            "Day 13",
            "Day 14 — Dawn",
            "Day 14 — Dusk",
            "Day 15",
            "Day 16"
        ]
    );
}

#[gpui_kit::test]
async fn a_scene_reached_through_a_link_is_refused_and_nothing_is_written(cx: &mut TestAppContext) {
    let (dir, session) = project(&[("a.md", "---\nid: scn_0000000a\ntitle: T\n---\n\nBody.\n")]);
    let doc = first(&session);
    let session = cx.new(|_| session);
    // The chapter folder is replaced by a link to a folder outside that
    // holds the same file.
    let outside = tempfile::tempdir().unwrap();
    let text = "---\nid: scn_0000000a\ntitle: T\n---\n\nBody.\n";
    let target = outside.path().join("a.md");
    std::fs::write(&target, text).unwrap();
    let chapter = chapter(dir.path());
    let moved = dir.path().join("manuscript").join("Moved");
    std::fs::rename(&chapter, &moved).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.path(), &chapter).unwrap();
    #[cfg(windows)]
    {
        let made = std::process::Command::new("cmd")
            .arg("/c")
            .arg("mklink")
            .arg("/J")
            .arg(&chapter)
            .arg(outside.path())
            .output()
            .unwrap();
        assert!(
            made.status.success(),
            "LINK NOT MADE: a junction is needed for this test"
        );
    }
    assert_eq!(std::fs::read_to_string(file(&dir)).unwrap(), text);
    let written = session.update(cx, |s, _| s.set_chronology(doc, Some("Day 4")));
    assert!(written.is_err());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), text);
    assert_eq!(std::fs::read_to_string(moved.join("a.md")).unwrap(), text);
    session.read_with(cx, |s, _| assert_eq!(s.chronology(doc), None));
}

#[gpui_kit::test]
async fn a_read_only_file_keeps_its_old_label_and_bytes(cx: &mut TestAppContext) {
    let text = "---\nid: scn_0000000a\nchronology: Day 1\n---\n\nBody.\n";
    let (dir, session) = project(&[("a.md", text)]);
    let doc = first(&session);
    let session = cx.new(|_| session);
    let Some(_refusing) = refuse_writes(&file(&dir)) else {
        // Permissions do not bind here (a run as root): nothing to check.
        return;
    };
    let written = session.update(cx, |s, _| s.set_chronology(doc, Some("Day 2")));
    assert!(written.is_err());
    assert_eq!(std::fs::read_to_string(file(&dir)).unwrap(), text);
    session.read_with(cx, |s, _| {
        assert_eq!(s.chronology(doc).as_deref(), Some("Day 1"));
    });
}

/// Puts a path's permissions back when dropped, also when a test fails.
struct Restore(std::path::PathBuf, std::fs::Permissions);

impl Drop for Restore {
    fn drop(&mut self) {
        let _ = std::fs::set_permissions(&self.0, self.1.clone());
    }
}

/// Makes the system refuse to replace `file` until the guard drops. On
/// Windows the file's read-only attribute refuses it; on Unix a replace
/// needs only the folder, so the folder loses its write permission. `None`
/// when the system still lets a write through (Unix as root).
fn refuse_writes(file: &std::path::Path) -> Option<Restore> {
    #[cfg(windows)]
    {
        let old = std::fs::metadata(file).unwrap().permissions();
        let mut permissions = old.clone();
        permissions.set_readonly(true);
        std::fs::set_permissions(file, permissions).unwrap();
        Some(Restore(file.to_path_buf(), old))
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let folder = file.parent().unwrap();
        let old = std::fs::metadata(folder).unwrap().permissions();
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o555)).unwrap();
        let guard = Restore(folder.to_path_buf(), old);
        let probe = folder.join(".probe");
        if std::fs::write(&probe, "x").is_ok() {
            let _ = std::fs::remove_file(&probe);
            return None;
        }
        Some(guard)
    }
}

#[gpui_kit::test]
async fn a_file_without_front_matter_and_a_pending_id_gets_both_in_the_end(
    cx: &mut TestAppContext,
) {
    let (dir, session) = project(&[("a.md", "Body.\n")]);
    let doc = first(&session);
    let session = cx.new(|_| session);
    session.read_with(cx, |s, _| {
        assert!(s.store().get(doc).unwrap().stamp.is_some(), "an id waits");
    });
    session
        .update(cx, |s, _| s.set_chronology(doc, Some("Day 1")))
        .unwrap();
    // Only the label is written now; the body keeps its bytes.
    assert_eq!(
        std::fs::read_to_string(file(&dir)).unwrap(),
        "---\nchronology: Day 1\n---\n\nBody.\n"
    );
    // The next save of an edit gives the file its id and keeps the label.
    type_at_end(&session, doc, " More", cx);
    assert!(session.update(cx, |s, _| s.save_dirty()).is_empty());
    let saved = std::fs::read_to_string(file(&dir)).unwrap();
    assert!(saved.contains("chronology: Day 1\n"), "{saved}");
    assert!(saved.contains("id: scn_"), "{saved}");
    assert!(saved.ends_with("Body. More\n"), "{saved}");
    session.update(cx, |s, _| s.release());
    let (reopened, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    assert_eq!(
        reopened.chronology(first(&reopened)).as_deref(),
        Some("Day 1")
    );
}
