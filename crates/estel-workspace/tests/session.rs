//! The session as a shared entity: edits seen by every watcher, the history
//! that spans scenes, the state of each scene against its file.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use estel_core::edit::{Cursor, Point, Selection, splice};
use estel_workspace::{
    ChangeKind, DocId, DocSelection, Intent, SessionEvent, Stamp, WorkspaceSession,
};
use gpui_kit::{AppContext, Entity, TestAppContext};

type Seen = Rc<RefCell<Vec<(&'static str, ChangeKind, String)>>>;

fn folder(files: &[(&str, &str)]) -> (tempfile::TempDir, WorkspaceSession) {
    let dir = tempfile::tempdir().unwrap();
    estel_io::project::write_plain_project(dir.path(), "Test", files).unwrap();
    let (session, skipped) = WorkspaceSession::open_project(dir.path()).unwrap();
    assert!(skipped.is_empty());
    (dir, session)
}

fn caret(doc: DocId, session: &WorkspaceSession, index: usize, byte: usize) -> DocSelection {
    let block = &session.store().get(doc).unwrap().doc.blocks[index];
    let cursor = Cursor {
        block: block.id,
        byte,
    };
    DocSelection {
        doc,
        anchor: cursor,
        head: cursor,
    }
}

/// Types `text` at the end of the first block of `doc`.
fn type_at_end(
    session: &Entity<WorkspaceSession>,
    doc: DocId,
    text: &str,
    cx: &mut TestAppContext,
) -> DocSelection {
    session.update(cx, |session, cx| {
        let blocks = session.store().get(doc).unwrap().doc.blocks.clone();
        let byte = blocks[0].text().len();
        let selection = Selection::caret(Point { index: 0, byte });
        let before = caret(doc, session, 0, byte);
        let edit = splice(&blocks, selection, text, None).expect("typing changes the text");
        let stamp = Stamp {
            origin: None,
            now: Instant::now(),
        };
        session
            .apply_edit(doc, edit, Intent::Atomic, before, stamp, cx)
            .expect("the edit applies")
    })
}

fn text_of(session: &Entity<WorkspaceSession>, doc: DocId, cx: &TestAppContext) -> String {
    session.read_with(cx, |session, _| {
        session.store().get(doc).unwrap().doc.blocks[0]
            .text()
            .to_owned()
    })
}

#[gpui_kit::test]
async fn an_edit_is_seen_by_two_watchers_with_its_change_and_its_origin(cx: &mut TestAppContext) {
    let (_dir, session) = folder(&[("a.md", "One.\n")]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    let seen: Seen = Rc::default();
    for name in ["first", "second"] {
        let seen = seen.clone();
        cx.update(|cx| {
            cx.subscribe(&session, move |_, event: &SessionEvent, _| {
                let SessionEvent::Changed { change, kind, .. } = event;
                seen.borrow_mut()
                    .push((name, *kind, change.inserted[0].text().to_owned()));
            })
            .detach();
        });
    }
    type_at_end(&session, doc, " More.", cx);
    assert_eq!(
        *seen.borrow(),
        [
            ("first", ChangeKind::Edited, "One. More.".to_owned()),
            ("second", ChangeKind::Edited, "One. More.".to_owned())
        ]
    );
}

#[gpui_kit::test]
async fn the_version_rises_with_every_change_and_undo_to_the_saved_text_is_still_changed(
    cx: &mut TestAppContext,
) {
    let (dir, session) = folder(&[("a.md", "One.\n")]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    let version =
        |cx: &TestAppContext| session.read_with(cx, |s, _| s.store().get(doc).unwrap().version);
    let dirty = |cx: &TestAppContext| session.read_with(cx, |s, _| s.is_dirty(doc));
    assert!(!dirty(cx));
    type_at_end(&session, doc, "x", cx);
    assert_eq!((version(cx), dirty(cx)), (1, true));
    session.update(cx, |s, cx| {
        s.save_dirty();
        assert!(!s.is_dirty(doc));
        s.undo(&[doc], None, cx).expect("something to undo");
    });
    assert_eq!(text_of(&session, doc, cx), "One.");
    assert_eq!((version(cx), dirty(cx)), (2, true), "back to the old text");
    session.update(cx, |s, cx| {
        s.redo(&[doc], None, cx).expect("something to redo");
    });
    assert_eq!((version(cx), dirty(cx)), (3, true));
    // Saving the undone text writes the same bytes again.
    session.update(cx, |s, cx| {
        s.undo(&[doc], None, cx);
        assert!(s.save_dirty().is_empty());
    });
    assert_eq!(body(&chapter(&dir).join("a.md")), "One.\n");
}

fn chapter(dir: &tempfile::TempDir) -> std::path::PathBuf {
    dir.path().join("manuscript").join("Chapter")
}

/// The text of a file after its frontmatter, which a first edited save adds
/// to a file that has none.
fn body(path: &std::path::Path) -> String {
    let text = std::fs::read_to_string(path).unwrap();
    let rest = text
        .strip_prefix("---\n")
        .expect("a stamped file has frontmatter");
    let end = rest.find("\n---\n\n").expect("closed frontmatter");
    let yaml = &rest[..end];
    assert!(yaml.starts_with("id: scn_"), "{yaml}");
    rest[end + 6..].to_owned()
}

#[gpui_kit::test]
async fn saving_writes_only_the_changed_scenes_and_never_an_untouched_empty_one(
    cx: &mut TestAppContext,
) {
    // The bytes of these two files are not what the writer would write.
    let odd_empty = "---\nid: e\n---\n";
    let odd_text = "Two.\n\n\n\nThree.\n";
    let (dir, session) = folder(&[("a.md", "One.\n"), ("b.md", odd_text), ("c.md", odd_empty)]);
    let ids = session.store().ids().to_vec();
    let session = cx.new(|_| session);
    type_at_end(&session, ids[0], "!", cx);
    let failed = session.update(cx, |s, _| s.save_dirty());
    assert!(failed.is_empty());
    let read = |name: &str| std::fs::read_to_string(chapter(&dir).join(name)).unwrap();
    assert_eq!(body(&chapter(&dir).join("a.md")), "One.!\n");
    assert_eq!(read("b.md"), odd_text);
    assert_eq!(read("c.md"), odd_empty);
    // Nothing changed since: nothing is written, even over a changed file.
    std::fs::write(chapter(&dir).join("a.md"), "Someone else.\n").unwrap();
    session.update(cx, |s, _| assert!(s.save_dirty().is_empty()));
    assert_eq!(read("a.md"), "Someone else.\n");
}

#[gpui_kit::test]
async fn undo_across_three_scenes_follows_the_scenes_that_are_shown(cx: &mut TestAppContext) {
    let (_dir, session) = folder(&[("a.md", "A\n"), ("b.md", "B\n"), ("c.md", "C\n")]);
    let ids = session.store().ids().to_vec();
    let session = cx.new(|_| session);
    for (doc, text) in [(0, "1"), (1, "2"), (2, "3"), (1, "4"), (0, "5")] {
        type_at_end(&session, ids[doc], text, cx);
    }
    let texts = |cx: &TestAppContext| -> Vec<String> {
        ids.iter().map(|d| text_of(&session, *d, cx)).collect()
    };
    assert_eq!(texts(cx), ["A15", "B24", "C3"]);
    // Only the second scene is shown: its newest step first.
    session.update(cx, |s, cx| s.undo(&[ids[1]], None, cx).unwrap());
    assert_eq!(texts(cx), ["A15", "B2", "C3"]);
    // All shown: the newest of all.
    session.update(cx, |s, cx| s.undo(&ids, None, cx).unwrap());
    assert_eq!(texts(cx), ["A1", "B2", "C3"]);
    // Redo of the scenes shown takes the oldest undone one.
    session.update(cx, |s, cx| s.redo(&ids, None, cx).unwrap());
    assert_eq!(texts(cx), ["A1", "B24", "C3"]);
    // A new edit of a scene ends only what it had undone.
    session.update(cx, |s, cx| s.undo(&ids, None, cx).unwrap());
    type_at_end(&session, ids[2], "!", cx);
    session.update(cx, |s, cx| {
        s.undo(&[ids[2]], None, cx).unwrap();
        s.undo(&[ids[2]], None, cx).unwrap();
        assert!(s.undo(&[ids[2]], None, cx).is_none());
    });
    assert_eq!(texts(cx), ["A1", "B2", "C"]);
}

#[gpui_kit::test]
async fn a_history_that_does_not_fit_the_text_changes_nothing_and_is_cleared(
    cx: &mut TestAppContext,
) {
    let (_dir, session) = folder(&[("a.md", "A\n")]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    type_at_end(&session, doc, "1", cx);
    // The blocks are replaced behind the history's back.
    session.update(cx, |session, cx| {
        let blocks = session.store().get(doc).unwrap().doc.blocks.clone();
        let edit = splice(
            &blocks,
            Selection::caret(Point { index: 0, byte: 2 }),
            "2",
            None,
        )
        .unwrap();
        // Applied without a step: the history cannot know of it.
        session.apply_untracked(doc, &edit, None, &[], cx).unwrap();
        assert!(session.undo(&[doc], None, cx).is_none());
        assert!(session.history().transactions().is_empty());
    });
    assert_eq!(text_of(&session, doc, cx), "A12");
}

#[gpui_kit::test]
async fn with_nothing_to_undo_or_redo_nothing_changes(cx: &mut TestAppContext) {
    let (_dir, session) = folder(&[("a.md", "A\n")]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    session.update(cx, |s, cx| {
        assert!(s.undo(&[doc], None, cx).is_none());
        assert!(s.redo(&[doc], None, cx).is_none());
        assert_eq!(s.store().get(doc).unwrap().version, 0);
    });
}

#[gpui_kit::test]
async fn an_edit_that_turns_paragraphs_into_scene_breaks_is_one_step_that_joins_nothing(
    cx: &mut TestAppContext,
) {
    let (_dir, session) = folder(&[("a.md", "One.\n\nAAA\n\nTwo.\n\nBBB\n\nThree.\n")]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    // Typing first, so there is a step the breaks could join.
    type_at_end(&session, doc, "!", cx);
    let kinds = |cx: &TestAppContext| {
        session.read_with(cx, |session, _| {
            session
                .store()
                .get(doc)
                .unwrap()
                .doc
                .blocks
                .iter()
                .map(|b| b.kind())
                .collect::<Vec<_>>()
        })
    };
    let before = kinds(cx);
    let steps =
        |cx: &TestAppContext| session.read_with(cx, |s, _| s.history().transactions().len());
    let counted = steps(cx);
    session.update(cx, |session, cx| {
        let blocks = session.store().get(doc).unwrap().doc.blocks.clone();
        let breaks: Vec<usize> = blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| b.text() == "AAA" || b.text() == "BBB")
            .map(|(i, _)| i)
            .collect();
        assert_eq!(breaks.len(), 2);
        let edit = estel_core::edit::make_scene_breaks(&blocks, &breaks).expect("an edit");
        let before = caret(doc, session, 0, 0);
        let stamp = Stamp {
            origin: None,
            now: Instant::now(),
        };
        session
            .apply_edit(doc, edit, Intent::Atomic, before, stamp, cx)
            .expect("the edit applies");
    });
    assert_eq!(steps(cx), counted + 1);
    let after = kinds(cx);
    assert_eq!(
        after
            .iter()
            .filter(|k| **k == estel_core::BlockKind::SceneDivider)
            .count(),
        before
            .iter()
            .filter(|k| **k == estel_core::BlockKind::SceneDivider)
            .count()
            + 2
    );
    session.update(cx, |s, cx| {
        s.undo(&[doc], None, cx).expect("something to undo");
    });
    assert_eq!(kinds(cx), before, "one undo gives back both paragraphs");
    assert_eq!(steps(cx), counted + 1, "the undone step is kept for redo");
    session.update(cx, |s, cx| {
        s.undo(&[doc], None, cx)
            .expect("the typing is its own step");
    });
    assert_eq!(text_of(&session, doc, cx), "One.");
}
