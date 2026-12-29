//! A project opened as a session: what is written, when, and what stays.

mod common;

use std::time::Duration;

use common::{chapter, project, tree, type_at_end, write};
use estel_io::manifest::Manifest;
use estel_workspace::shell::ShellState;
use estel_workspace::{AUTOSAVE_DELAY, Autosave, PageState, WorkspaceSession};
use gpui_kit::{AppContext, TestAppContext};

fn manifest_of(root: &std::path::Path) -> Manifest {
    Manifest::parse(&std::fs::read_to_string(root.join(".story/manifest.yaml")).unwrap()).unwrap()
}

#[test]
fn the_sample_opens_in_name_order_as_a_project_of_its_own_and_saves_to_the_same_bytes() {
    let (mut session, folder, skipped) = WorkspaceSession::open_sample().unwrap();
    assert!(skipped.is_empty());
    assert!(
        folder
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("estel-sample-")
    );
    assert!(folder.join(".story/manifest.yaml").exists());
    assert!(folder.join(".story/.lock").exists());
    let before = tree(&folder);
    let names: Vec<String> = session
        .store()
        .ids()
        .iter()
        .map(|id| {
            let path = &session.store().get(*id).unwrap().path;
            path.file_name().unwrap().to_string_lossy().into_owned()
        })
        .collect();
    assert_eq!(
        names,
        [
            "01-the-lamp.md",
            "02-the-ledger.md",
            "03-the-signal.md",
            "04-morning.md"
        ]
    );
    assert!(session.save_all().is_empty());
    assert_eq!(tree(&folder), before);
    // A second start gets another folder, so the first one's lock is no
    // obstacle.
    let (other, second, _) = WorkspaceSession::open_sample().unwrap();
    assert_ne!(folder, second);
    drop((session, other));
    std::fs::remove_dir_all(&folder).unwrap();
    std::fs::remove_dir_all(&second).unwrap();
}

#[test]
fn a_project_of_odd_files_saves_without_losing_a_word_or_touching_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    estel_io::project::write_plain_project(
        dir.path(),
        "Odd",
        &[
            (
                "a.md",
                "---\r\nid: a\r\nai_exclude: true\r\nnote: kept  # as is\r\n---\r\n\r\n\r\nOne __bold__ word.\r\n\r\n\r\n* star\r\n* list\r\n",
            ),
            ("b.md", "---\nid: b\n---\n\nNo frontmatter here.\n\n---\n\nA second scene.\n"),
            ("broken.md", "---\nid: broken\nnever closed\n"),
        ],
    )
    .unwrap();
    write(dir.path(), "manuscript/Chapter/picture.png", "\u{1}\u{2}");
    write(dir.path(), "manuscript/Chapter/notes.txt", "keep me\n");
    let (mut session, skipped) = WorkspaceSession::open_project(dir.path()).unwrap();
    assert_eq!(skipped.len(), 1);
    assert!(skipped[0].path.ends_with("broken.md"));
    let before = tree(dir.path());
    assert!(session.save_all().is_empty());
    let after = tree(dir.path());
    let changed: Vec<&String> = after
        .iter()
        .filter(|(path, bytes)| before.get(*path) != Some(bytes))
        .map(|(path, _)| path)
        .collect();
    assert_eq!(changed, ["manuscript/Chapter/a.md"]);
    assert_eq!(
        String::from_utf8(after["manuscript/Chapter/a.md"].clone()).unwrap(),
        "---\nid: a\nai_exclude: true\nnote: kept  # as is\n---\n\nOne __bold__ word.\n\n* star\n* list\n"
    );
    // The damaged scene keeps its place in the reading order.
    let paths: Vec<String> = manifest_of(dir.path())
        .scenes()
        .iter()
        .map(|s| s.path.clone())
        .collect();
    assert!(paths.contains(&"manuscript/Chapter/broken.md".to_owned()));
}

#[gpui_kit::test]
async fn an_untracked_file_is_shown_and_gets_its_id_only_at_its_first_edited_save(
    cx: &mut TestAppContext,
) {
    let (dir, session) = project(&[("a.md", "First.\n"), ("b.md", "Second.\n")]);
    let ids = session.store().ids().to_vec();
    let listed: Vec<String> = manifest_of(dir.path())
        .scenes()
        .iter()
        .map(|s| s.id.clone())
        .collect();
    let session = cx.new(|_| session);
    // Unedited: nothing is written.
    session.update(cx, |s, _| assert!(s.save_dirty().is_empty()));
    assert_eq!(
        std::fs::read_to_string(chapter(dir.path()).join("a.md")).unwrap(),
        "First.\n"
    );
    type_at_end(&session, ids[0], "!", cx);
    session.update(cx, |s, _| assert!(s.save_dirty().is_empty()));
    assert_eq!(
        std::fs::read_to_string(chapter(dir.path()).join("a.md")).unwrap(),
        format!("---\nid: {}\ntitle: a\n---\n\nFirst.!\n", listed[0])
    );
    assert_eq!(
        std::fs::read_to_string(chapter(dir.path()).join("b.md")).unwrap(),
        "Second.\n"
    );
    // A second edited save writes the same id again, nothing new.
    type_at_end(&session, ids[0], "?", cx);
    session.update(cx, |s, _| assert!(s.save_dirty().is_empty()));
    let text = std::fs::read_to_string(chapter(dir.path()).join("a.md")).unwrap();
    assert_eq!(text.matches("id: ").count(), 1, "{text}");
}

#[gpui_kit::test]
async fn a_doubled_id_is_replaced_at_the_first_edited_save_and_another_own_id_never(
    cx: &mut TestAppContext,
) {
    let dir = tempfile::tempdir().unwrap();
    estel_io::project::write_plain_project(dir.path(), "Ids", &[]).unwrap();
    write(
        dir.path(),
        ".story/manifest.yaml",
        "title: Ids\nmanuscript:\n  - id: con_00000001\n    label: Chapter\n    title: ''\n    folder: manuscript/Chapter\n    children:\n      - { id: scn_00000001, path: manuscript/Chapter/a.md }\n      - { id: scn_00000002, path: manuscript/Chapter/b.md }\n      - { id: scn_00000003, path: manuscript/Chapter/c.md }\nchronology_order: []\n",
    );
    write(
        dir.path(),
        "manuscript/Chapter/a.md",
        "---\nid: scn_00000001\n---\n\nA.\n",
    );
    // b's file carries a's id: the reading order's id goes in at its first
    // edited save.
    write(
        dir.path(),
        "manuscript/Chapter/b.md",
        "---\nid: scn_00000001\n---\n\nB.\n",
    );
    // c's file carries an id no scene has: it is never rewritten.
    write(
        dir.path(),
        "manuscript/Chapter/c.md",
        "---\nid: scn_0000ffff\n---\n\nC.\n",
    );
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let ids = session.store().ids().to_vec();
    let session = cx.new(|_| session);
    for doc in &ids[1..] {
        type_at_end(&session, *doc, "!", cx);
    }
    session.update(cx, |s, _| assert!(s.save_dirty().is_empty()));
    let read = |name: &str| std::fs::read_to_string(chapter(dir.path()).join(name)).unwrap();
    assert!(
        read("b.md").starts_with("---\nid: scn_00000002\n"),
        "{}",
        read("b.md")
    );
    assert!(
        read("c.md").starts_with("---\nid: scn_0000ffff\n"),
        "{}",
        read("c.md")
    );
    assert_eq!(read("a.md"), "---\nid: scn_00000001\n---\n\nA.\n");
}

#[gpui_kit::test]
async fn a_missing_scene_stays_in_the_reading_order_through_edits_and_close(
    cx: &mut TestAppContext,
) {
    let (dir, session) = project(&[("a.md", "A.\n"), ("b.md", "B.\n")]);
    drop(session);
    std::fs::remove_file(chapter(dir.path()).join("b.md")).unwrap();
    let before = std::fs::read(dir.path().join(".story/manifest.yaml")).unwrap();
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    assert_eq!(session.store().ids().len(), 1);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    type_at_end(&session, doc, "!", cx);
    session.update(cx, |s, _| {
        assert!(s.save_dirty().is_empty());
        s.write_workspace(
            &estel_workspace::tabs::Workspace::default(),
            |_| PageState::default(),
            &ShellState::default(),
        )
        .unwrap();
        s.release();
    });
    assert_eq!(
        std::fs::read(dir.path().join(".story/manifest.yaml")).unwrap(),
        before
    );
    assert!(!dir.path().join(".story/.lock").exists());
}

#[test]
fn the_page_is_written_on_close_and_found_again_on_open() {
    let (dir, mut session) = project(&[("a.md", "A.\n\nMore.\n"), ("b.md", "B.\n")]);
    let ids = session.store().ids().to_vec();
    let page = PageState {
        scroll: Some((ids[1], 12.5)),
        caret: Some((ids[0], 2, 5)),
    };
    session
        .write_workspace(
            &estel_workspace::tabs::Workspace::default(),
            |_| page,
            &ShellState::default(),
        )
        .unwrap();
    session.release();
    drop(session);
    let text = std::fs::read_to_string(dir.path().join(".story/workspace.json")).unwrap();
    assert!(text.contains("\"kind\": \"manuscript\""), "{text}");
    let (again, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let ids = again.store().ids().to_vec();
    assert_eq!(
        common::restored_page(&again),
        PageState {
            scroll: Some((ids[1], 12.5)),
            caret: Some((ids[0], 2, 5)),
        }
    );
}

#[test]
fn a_tab_whose_scene_is_gone_is_skipped_and_the_rest_restored() {
    let (dir, mut session) = project(&[("a.md", "A.\n"), ("b.md", "B.\n")]);
    let ids = session.store().ids().to_vec();
    session
        .write_workspace(
            &estel_workspace::tabs::Workspace::default(),
            |_| PageState {
                scroll: Some((ids[1], 40.0)),
                caret: Some((ids[0], 1, 1)),
            },
            &ShellState::default(),
        )
        .unwrap();
    session.release();
    drop(session);
    std::fs::remove_file(chapter(dir.path()).join("b.md")).unwrap();
    let (again, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let page = common::restored_page(&again);
    assert_eq!(page.scroll, None, "the scene is gone");
    assert_eq!(page.caret, Some((again.store().ids()[0], 1, 1)));
}

#[test]
fn a_damaged_session_file_means_a_fresh_start_and_is_put_aside_as_it_is() {
    let (dir, session) = project(&[("a.md", "A.\n")]);
    drop(session);
    write(dir.path(), ".story/workspace.json", "{ not json");
    let (again, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    assert_eq!(common::restored_page(&again), PageState::default());
    assert!(!dir.path().join(".story/workspace.json").exists());
    let corrupt = dir.path().join(".story/recovery/corrupt");
    let kept: Vec<_> = std::fs::read_dir(&corrupt).unwrap().collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(
        std::fs::read_to_string(kept[0].as_ref().unwrap().path()).unwrap(),
        "{ not json"
    );
}

#[gpui_kit::test]
async fn changed_scenes_are_saved_two_seconds_after_the_last_change(cx: &mut TestAppContext) {
    let (dir, session) = project(&[("a.md", "---\nid: x\n---\n\nA.\n"), ("b.md", "B.\n")]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    let busy = std::rc::Rc::new(std::cell::Cell::new(false));
    let watch = busy.clone();
    let autosave = cx.new(|cx| Autosave::new(session.clone(), move |_| watch.get(), cx));
    let read = || std::fs::read_to_string(chapter(dir.path()).join("a.md")).unwrap();
    let step = |cx: &mut TestAppContext, millis: u64| {
        cx.executor().advance_clock(Duration::from_millis(millis));
        cx.run_until_parked();
    };
    type_at_end(&session, doc, "1", cx);
    step(cx, 1500);
    assert_eq!(
        read(),
        "---\nid: x\n---\n\nA.\n",
        "not before the pause ends"
    );
    // A second change starts the pause again.
    type_at_end(&session, doc, "2", cx);
    step(cx, 1500);
    assert!(!read().contains("A.12"));
    step(cx, 600);
    assert_eq!(read(), "---\nid: x\n---\n\nA.12\n");
    assert!(!autosave.read_with(cx, |a, _| a.is_pending()));
    // b was never changed and is never written.
    assert_eq!(
        std::fs::read_to_string(chapter(dir.path()).join("b.md")).unwrap(),
        "B.\n"
    );
    // While an input method composes, no save is made.
    busy.set(true);
    type_at_end(&session, doc, "3", cx);
    step(cx, AUTOSAVE_DELAY.as_millis() as u64 * 3);
    assert!(!read().contains("A.123"));
    busy.set(false);
    step(cx, AUTOSAVE_DELAY.as_millis() as u64 + 100);
    assert_eq!(read(), "---\nid: x\n---\n\nA.123\n");
}

#[gpui_kit::test]
async fn after_the_lock_is_let_go_no_way_of_saving_writes_anything(cx: &mut TestAppContext) {
    let (dir, session) = project(&[
        ("a.md", "---\nid: a\n---\n\nA.\n"),
        ("b.md", "---\nid: b\n---\n\nB.\n"),
    ]);
    let ids = session.store().ids().to_vec();
    let session = cx.new(|_| session);
    for doc in &ids {
        type_at_end(&session, *doc, "!", cx);
    }
    session.update(cx, |s, _| s.release());
    let before = tree(dir.path());
    session.update(cx, |s, _| {
        assert!(s.save(ids[0]).is_err(), "save");
        assert_eq!(s.save_dirty().len(), 2, "save_dirty");
        assert_eq!(s.save_all().len(), 2, "save_all");
        assert!(
            s.write_workspace(
                &estel_workspace::tabs::Workspace::default(),
                |_| PageState::default(),
                &ShellState::default()
            )
            .is_err(),
            "write_workspace"
        );
        assert!(s.is_dirty(ids[0]), "the text stays changed in the window");
    });
    assert_eq!(tree(dir.path()), before);
    assert!(!dir.path().join(".story/workspace.json").exists());
}

#[gpui_kit::test]
async fn a_scene_file_swapped_for_a_link_while_open_is_not_written(cx: &mut TestAppContext) {
    let (dir, session) = project(&[("a.md", "---\nid: a\n---\n\nA.\n")]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    type_at_end(&session, doc, "!", cx);
    // The chapter folder is replaced by a link to a folder outside.
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "a.md", "Outside.\n");
    let chapter = chapter(dir.path());
    std::fs::rename(&chapter, dir.path().join("manuscript/Moved")).unwrap();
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
    session.update(cx, |s, _| {
        let failed = s.save_dirty();
        assert_eq!(failed.len(), 1);
        assert!(s.is_dirty(doc));
    });
    assert_eq!(
        std::fs::read_to_string(outside.path().join("a.md")).unwrap(),
        "Outside.\n"
    );
}

#[test]
fn the_session_knows_the_storys_title_and_an_empty_one_has_none() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    estel_io::project::write_plain_project(folder.path(), "Iron & Rust", &[("a.md", "One.\n")])
        .expect("a project");
    let (session, _) =
        estel_workspace::WorkspaceSession::open_project(folder.path()).expect("a project");
    assert_eq!(session.title(), Some("Iron & Rust"));
    assert_eq!(estel_workspace::WorkspaceSession::empty().title(), None);
}

#[test]
fn the_left_dock_is_written_on_close_and_found_again_on_open() {
    let (dir, session) = project(&[("a.md", "A.\n")]);
    assert_eq!(session.restored_shell(), ShellState::default());
    let mut shell = ShellState::default();
    shell.left.open = false;
    shell.left.size = 312.0;
    session
        .write_workspace(
            &estel_workspace::tabs::Workspace::default(),
            |_| PageState::default(),
            &shell,
        )
        .unwrap();
    drop(session);
    let text = std::fs::read_to_string(dir.path().join(".story/workspace.json")).unwrap();
    assert!(text.contains("\"left_dock\""), "{text}");
    let (again, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    assert_eq!(again.restored_shell(), shell);
    drop(again);
    write(
        dir.path(),
        ".story/workspace.json",
        r#"{ "left_dock": { "open": true, "width": 9000 } }"#,
    );
    let (wide, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    assert_eq!(wide.restored_shell().left.size, 380.0);
}

#[test]
fn a_hidden_timeline_stays_hidden_after_reopening() {
    let (dir, session) = project(&[("a.md", "A.\n")]);
    assert!(!session.restored_shell().timeline_collapsed);
    let shell = ShellState {
        timeline_collapsed: true,
        ..ShellState::default()
    };
    session
        .write_workspace(
            &estel_workspace::tabs::Workspace::default(),
            |_| PageState::default(),
            &shell,
        )
        .unwrap();
    drop(session);
    let (again, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    assert!(again.restored_shell().timeline_collapsed);
}
