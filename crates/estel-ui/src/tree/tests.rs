use estel_workspace::WorkspaceSession;
use estel_workspace::outline::Scope;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, TestAppContext, VisualTestContext, px, size};

use super::{TreeView, next_revision};
use crate::theme::ThemeName;
use crate::{ToggleLeftDock, open_main_window};

fn write(root: &std::path::Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A project of two arcs of one chapter and one scene each, every title
/// starting with `word`; `session` as its `workspace.json` when given.
fn project(word: &str, session: Option<&str>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut manifest = String::from("title: T\nmanuscript:\n");
    for a in 1..=2 {
        manifest.push_str(&format!(
            "  - id: arc_{a}\n    label: Arc\n    title: {word} Arc {a}\n    folder: manuscript/A{a}\n    children:\n      - id: ch_{a}\n        label: Chapter\n        title: {word} Chapter {a}\n        folder: manuscript/A{a}/C\n        children:\n          - {{ id: s{a}, path: manuscript/A{a}/C/s.md }}\n"
        ));
        write(
            root,
            &format!("manuscript/A{a}/C/s.md"),
            &format!("---\nid: s{a}\ntitle: {word} Scene {a}\n---\n\nText.\n"),
        );
    }
    write(root, ".story/manifest.yaml", &manifest);
    if let Some(text) = session {
        write(root, ".story/workspace.json", text);
    }
    dir
}

#[gpui_kit::test]
async fn a_project_opened_in_place_of_another_gets_a_tree_of_its_own(cx: &mut TestAppContext) {
    cx.update(crate::prepare_app);
    let first = project("Amber", None);
    let second = project(
        "Birch",
        Some(
            r#"{ "panes": [ { "tabs": [ { "kind": "manuscript" } ] } ], "collapsed": ["arc_2"] }"#,
        ),
    );
    let (session, _) = WorkspaceSession::open_project(first.path()).unwrap();
    let (handle, view) = cx
        .update(|cx| open_main_window(cx, ThemeName::SlateDark, session))
        .await
        .unwrap();
    VisualTestContext::from_window(handle, cx).simulate_resize(size(px(1440.0), px(900.0)));
    let draw = |cx: &mut TestAppContext| {
        cx.update_window(handle, |_, window, cx| window.render_frame(cx))
            .unwrap()
    };
    let labels = |cx: &mut TestAppContext| -> Vec<String> {
        view.read_with(cx, |main, _| {
            main.tree
                .rows()
                .iter()
                .map(|row| row.label.clone())
                .collect()
        })
    };
    // The first project: filtered, a container folded, the dock closed.
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |main, cx| {
            main.tree.model.toggle("arc_1");
            main.tree_changed();
            main.open_filter(window, cx);
        })
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        let field = view.read(cx).tree.filter().unwrap().clone();
        field.update(cx, |field, cx| field.set_value("Amber", window, cx));
    })
    .unwrap();
    draw(cx);
    assert!(labels(cx).iter().any(|label| label.contains("Amber")));
    cx.dispatch_action(handle, ToggleLeftDock);
    draw(cx);
    // The second project in the same window: Close Project, then the
    // steps a chosen folder takes.
    let folder = second.path().to_path_buf();
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |main, cx| {
            main.close_to_launcher(window, cx);
            main.open_chosen(folder, window, cx)
        })
    })
    .unwrap();
    if !view.read_with(cx, |main, _| main.shell().left.open) {
        cx.dispatch_action(handle, ToggleLeftDock);
    }
    draw(cx);
    let rows = labels(cx);
    assert!(view.read_with(cx, |main, _| main.tree.filter().is_none()));
    assert!(
        !rows.iter().any(|label| label.contains("Amber")),
        "{rows:?}"
    );
    assert_eq!(
        rows,
        [
            "Full Manuscript",
            "Arc I: Birch Arc 1",
            "Chapter 1: Birch Chapter 1",
            "01. Birch Scene 1",
            "Arc II: Birch Arc 2",
        ]
    );
    assert_eq!(
        view.read_with(cx, |main, _| main.tree.model.focus().cloned()),
        None::<Scope>
    );
}

#[test]
fn the_key_the_rows_are_built_for_never_repeats() {
    let mut seen = std::collections::HashSet::new();
    for _ in 0..1000 {
        assert!(seen.insert(next_revision()));
    }
    let one = TreeView::new(Vec::new());
    let two = TreeView::new(Vec::new());
    assert_ne!(one.revision, two.revision);
}
