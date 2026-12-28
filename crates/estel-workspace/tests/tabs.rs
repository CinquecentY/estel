//! Tabs of a project: what each scope shows, what a tab is called, what the
//! session file keeps of the panes, and one history behind every view.

mod common;

use common::{tree, type_at_end, write};
use estel_workspace::outline::Scope;
use estel_workspace::shell::ShellState;
use estel_workspace::tabs::{Opening, Workspace};
use estel_workspace::{PageState, WorkspaceSession};
use gpui_kit::{AppContext, TestAppContext};

const MANIFEST: &str = "title: Tabs
manuscript:
  - id: ch_1
    label: Chapter
    title: The Gate
    folder: manuscript/One
    children:
      - { id: s1, path: manuscript/One/a.md }
      - { id: s2, path: manuscript/One/b.md }
  - id: ch_2
    label: Chapter
    folder: manuscript/Two
    children:
      - { id: s3, path: manuscript/Two/c.md }
";

/// A project of two chapters, the first with two scenes.
fn two_chapters() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, ".story/manifest.yaml", MANIFEST);
    write(
        root,
        "manuscript/One/a.md",
        "---\nid: s1\ntitle: Inside the Vault\n---\n\nAlpha.\n",
    );
    write(root, "manuscript/One/b.md", "---\nid: s2\n---\n\nBeta.\n");
    write(
        root,
        "manuscript/Two/c.md",
        "---\nid: s3\ntitle: Gamma\n---\n\nGamma.\n",
    );
    dir
}

fn open(root: &std::path::Path) -> WorkspaceSession {
    let (session, skipped) = WorkspaceSession::open_project(root).unwrap();
    assert!(skipped.is_empty());
    session
}

#[test]
fn each_scope_shows_its_scenes_in_reading_order_under_its_label() {
    let dir = two_chapters();
    let session = open(dir.path());
    let all = session.store().ids().to_vec();
    assert_eq!(session.docs_of(&Scope::Manuscript), all);
    assert_eq!(session.docs_of(&Scope::Container("ch_1".into())), all[..2]);
    assert_eq!(session.docs_of(&Scope::Scene("s3".into())), [all[2]]);
    assert!(session.docs_of(&Scope::Scene("gone".into())).is_empty());
    let label = |scope: Scope| session.label_of(&scope);
    assert_eq!(label(Scope::Manuscript), "Full Manuscript");
    assert_eq!(
        label(Scope::Container("ch_1".into())),
        "Chapter 1: The Gate"
    );
    assert_eq!(label(Scope::Container("ch_2".into())), "Chapter 2");
    assert_eq!(label(Scope::Scene("s1".into())), "01. Inside the Vault");
    // No title in the file: the file's name stands for it until the
    // writer's first edited save writes one.
    assert_eq!(label(Scope::Scene("s2".into())), "02. b");
    assert_eq!(label(Scope::Scene("s3".into())), "01. Gamma");
}

#[test]
fn the_panes_and_tabs_read_back_as_written() {
    let dir = two_chapters();
    let session = open(dir.path());
    let docs = session.store().ids().to_vec();
    let mut workspace = Workspace::default();
    workspace.open(0, Scope::Scene("s2".into()), Opening::Preview);
    workspace.split();
    workspace.open(1, Scope::Container("ch_1".into()), Opening::Permanent);
    let pages = |tab: estel_workspace::tabs::TabId| PageState {
        scroll: Some((docs[tab.0 as usize % 3], 10.0 * tab.0 as f64)),
        caret: Some((docs[1], 1, 3)),
    };
    session
        .write_workspace(&workspace, pages, &ShellState::default())
        .unwrap();
    drop(session);
    let again = open(dir.path());
    let (restored, places) = again.restored_tabs();
    assert_eq!(restored.panes().len(), 2);
    assert_eq!(restored.active_pane(), workspace.active_pane());
    for pane in 0..2 {
        let scopes = |w: &Workspace| -> Vec<(Scope, bool)> {
            w.panes()[pane]
                .tabs()
                .iter()
                .map(|t| (t.scope.clone(), t.preview))
                .collect()
        };
        assert_eq!(scopes(&restored), scopes(&workspace));
        assert_eq!(
            restored.panes()[pane].active(),
            workspace.panes()[pane].active()
        );
    }
    // The places come back by the scene's id, in this session's documents.
    let old: Vec<_> = workspace.tab_ids();
    for (new, old) in restored.tab_ids().into_iter().zip(old) {
        let mut want = pages(old);
        want.scroll = want
            .scroll
            .map(|(_, offset)| (again.store().ids()[old.0 as usize % 3], offset));
        want.caret = want.caret.map(|(_, a, h)| (again.store().ids()[1], a, h));
        assert_eq!(places[&new], want);
    }
    let text = std::fs::read_to_string(dir.path().join(".story/workspace.json")).unwrap();
    assert!(!text.contains("version"), "{text}");
}

#[test]
fn a_tab_whose_scene_is_gone_is_skipped_and_a_place_in_a_gone_scene_opens_at_the_top() {
    let dir = two_chapters();
    write(
        dir.path(),
        ".story/workspace.json",
        r#"{ "panes": [ { "tabs": [
              { "kind": "scene", "id": "s3", "preview": false },
              { "kind": "container", "id": "ch_1", "preview": false,
                "scroll": { "scene": "s3", "offset": 40.0 },
                "caret": { "scene": "s3", "anchor": 1, "head": 1 } },
              { "kind": "container", "id": "ch_9", "preview": false } ],
              "active": 1, "recent": [1, 0] } ], "active_pane": 0 }"#,
    );
    std::fs::remove_file(dir.path().join("manuscript/Two/c.md")).unwrap();
    let session = open(dir.path());
    let (workspace, places) = session.restored_tabs();
    let tabs = workspace.panes()[0].tabs();
    assert_eq!(tabs.len(), 1);
    assert_eq!(tabs[0].scope, Scope::Container("ch_1".into()));
    assert_eq!(places[&tabs[0].id], PageState::default());
}

#[test]
fn a_session_file_that_cannot_be_read_is_put_aside_whole_and_the_tabs_start_fresh() {
    let dir = two_chapters();
    let damaged = b"{ \"panes\": [ { \"tabs\": 3 ";
    std::fs::write(dir.path().join(".story/workspace.json"), damaged).unwrap();
    let before = tree(dir.path());
    let session = open(dir.path());
    let (workspace, _) = session.restored_tabs();
    assert_eq!(workspace, Workspace::default());
    let after = tree(dir.path());
    assert!(!after.contains_key(".story/workspace.json"));
    let aside: Vec<_> = after
        .iter()
        .filter(|(name, _)| name.starts_with(".story/recovery/corrupt/workspace-"))
        .collect();
    assert_eq!(aside.len(), 1, "{:?}", after.keys());
    assert_eq!(aside[0].1.as_slice(), damaged);
    assert!(aside[0].0.ends_with(".json"));
    // Nothing else changed.
    let mut rest = after.clone();
    rest.remove(aside[0].0);
    let mut was = before.clone();
    was.remove(".story/workspace.json");
    assert_eq!(rest, was);
    // A missing file is no damage: nothing is put aside.
    let dir = two_chapters();
    let before = tree(dir.path());
    let session = open(dir.path());
    assert_eq!(session.restored_tabs().0, Workspace::default());
    assert_eq!(tree(dir.path()), before);
}

#[gpui_kit::test]
async fn a_scene_tab_undoes_only_its_scene_and_the_chapter_tab_the_latest_of_its_scenes(
    cx: &mut TestAppContext,
) {
    let dir = two_chapters();
    let session = cx.new(|_| open(dir.path()));
    let (s1, s2) = session.read_with(cx, |s, _| {
        (
            s.docs_of(&Scope::Scene("s1".into()))[0],
            s.docs_of(&Scope::Scene("s2".into()))[0],
        )
    });
    let text = |doc, cx: &mut TestAppContext| {
        session.read_with(cx, |s, _| {
            s.store().get(doc).unwrap().doc.blocks[0].text().to_owned()
        })
    };
    type_at_end(&session, s1, " one", cx);
    session.update(cx, |s, _| s.close_group());
    type_at_end(&session, s2, " two", cx);
    session.update(cx, |s, _| s.close_group());
    let chapter = session.read_with(cx, |s, _| s.docs_of(&Scope::Container("ch_1".into())));
    // The scene tab of s1 reaches past the newer edit of s2.
    session.update(cx, |s, cx| s.undo(&[s1], None, cx)).unwrap();
    assert_eq!(text(s1, cx), "Alpha.");
    assert_eq!(text(s2, cx), "Beta. two");
    // Redo from the chapter's view brings it back; the chapter then undoes
    // its newest edit, the one in s2.
    session
        .update(cx, |s, cx| s.redo(&chapter, None, cx))
        .unwrap();
    assert_eq!(text(s1, cx), "Alpha. one");
    session
        .update(cx, |s, cx| s.undo(&chapter, None, cx))
        .unwrap();
    assert_eq!(text(s2, cx), "Beta.");
    // A new edit after an undo empties the redo of that scene.
    type_at_end(&session, s2, " three", cx);
    assert!(session.read_with(cx, |s, _| s.peek_redo(&[s2])).is_none());
    assert!(session.read_with(cx, |s, _| s.is_dirty(s2)));
}

#[test]
fn a_damaged_session_file_that_cannot_be_put_aside_is_never_written_over() {
    let dir = two_chapters();
    let damaged = b"{ \"panes\": [ broken";
    std::fs::write(dir.path().join(".story/workspace.json"), damaged).unwrap();
    // A file where the folder for damaged files would go: the move fails.
    std::fs::write(dir.path().join(".story/recovery"), b"in the way").unwrap();
    let session = open(dir.path());
    assert_eq!(session.restored_tabs().0, Workspace::default());
    let mut workspace = Workspace::default();
    workspace.split();
    session
        .write_workspace(&workspace, |_| PageState::default(), &ShellState::default())
        .unwrap();
    assert_eq!(
        std::fs::read(dir.path().join(".story/workspace.json")).unwrap(),
        damaged
    );
}

#[test]
fn the_folds_are_written_with_the_session_and_come_back() {
    let dir = two_chapters();
    let mut session = open(dir.path());
    assert!(session.folds().is_empty());
    session.set_folds(vec!["ch_1".into(), "con_gone".into()]);
    session
        .write_workspace(
            &Workspace::default(),
            |_| PageState::default(),
            &ShellState::default(),
        )
        .unwrap();
    let text = std::fs::read_to_string(dir.path().join(".story/workspace.json")).unwrap();
    // A container no longer in the reading order is not kept.
    assert!(
        text.contains("\"ch_1\"") && !text.contains("con_gone"),
        "{text}"
    );
    session.release();
    drop(session);
    let session = open(dir.path());
    assert_eq!(session.folds(), ["ch_1"]);
}

#[test]
fn the_tree_rows_are_the_reading_order_with_an_untracked_file_last_in_its_chapter() {
    use estel_workspace::tree::ManuscriptTree;
    let dir = two_chapters();
    write(dir.path(), "manuscript/One/zz new.md", "Found later.\n");
    write(dir.path(), "manuscript/One/notes.txt", "not a scene\n");
    write(dir.path(), "manuscript/One/cover.png", "not a scene\n");
    let session = open(dir.path());
    let rows =
        ManuscriptTree::default().rows(session.outline().items(), |scope| session.row_label(scope));
    let labels: Vec<_> = rows.iter().map(|row| row.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Full Manuscript",
            "Chapter 1: The Gate",
            "01. Inside the Vault",
            "02. b",
            "03. zz new",
            "Chapter 2",
            "01. Gamma",
        ]
    );
    assert!(
        !labels
            .iter()
            .any(|label| label.contains(".story") || label.contains(".md"))
    );
    assert_eq!(rows[4].depth, 1);
}
