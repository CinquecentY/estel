//! The Manuscript tree in the left dock: its rows, opening from it, its keys,
//! the filter, the pinned row and the folds the project keeps.

use estel_ui::theme::{Theme, ThemeName, Token};
use estel_ui::tree::{caret_id, row_id};
use estel_ui::{MainWindow, SetTheme, open_main_window};
use estel_workspace::WorkspaceSession;
use estel_workspace::outline::Scope;
use estel_workspace::shell::Rect;
use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Entity, Hsla, TestAppContext, VisualTestContext, fill,
    point, px, size,
};

const MANIFEST: &str = "title: Tree
manuscript:
  - id: arc_1
    label: Arc
    title: The Rust Road
    folder: manuscript/Road
    children:
      - id: ch_1
        label: Chapter
        title: The Gate
        folder: manuscript/Road/Gate
        children:
          - { id: s1, path: manuscript/Road/Gate/a.md }
  - id: arc_2
    label: Arc
    title: Deep Vaults
    folder: manuscript/Vaults
    children:
      - id: ch_2
        label: Chapter
        title: The Deep Vault
        folder: manuscript/Vaults/Deep
        children:
          - { id: s2, path: manuscript/Vaults/Deep/a.md }
          - { id: s3, path: manuscript/Vaults/Deep/b.md }
      - id: ch_3
        label: Chapter
        title: Ashfall
        folder: manuscript/Vaults/Ash
        children:
          - { id: t1, path: manuscript/Vaults/Ash/1.md }
          - { id: t2, path: manuscript/Vaults/Ash/2.md }
          - { id: t3, path: manuscript/Vaults/Ash/3.md }
          - { id: t4, path: manuscript/Vaults/Ash/4.md }
          - { id: t5, path: manuscript/Vaults/Ash/5.md }
          - { id: t6, path: manuscript/Vaults/Ash/6.md }
          - { id: t7, path: manuscript/Vaults/Ash/7.md }
          - { id: t8, path: manuscript/Vaults/Ash/8.md }
";

fn write(root: &std::path::Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, ".story/manifest.yaml", MANIFEST);
    write(
        root,
        "manuscript/Road/Gate/a.md",
        "---\nid: s1\ntitle: Before the Road\n---\n\nAlpha.\n",
    );
    write(
        root,
        "manuscript/Vaults/Deep/a.md",
        "---\nid: s2\ntitle: Before the Seal\n---\n\nBeta.\n",
    );
    write(
        root,
        "manuscript/Vaults/Deep/b.md",
        "---\nid: s3\ntitle: Inside the Vault\n---\n\nGamma.\n",
    );
    for n in 1..=8 {
        write(
            root,
            &format!("manuscript/Vaults/Ash/{n}.md"),
            &format!("---\nid: t{n}\ntitle: Ash {n}\n---\n\nAsh {n}.\n"),
        );
    }
    dir
}

struct Win {
    folder: tempfile::TempDir,
    handle: AnyWindowHandle,
    view: Entity<MainWindow>,
}

async fn open_folder(cx: &mut TestAppContext, folder: tempfile::TempDir) -> Win {
    cx.update(gpui_kit::init);
    cx.update(estel_ui::prepare_app);
    let (session, _) = WorkspaceSession::open_project(folder.path()).expect("a project");
    let (handle, view) = cx
        .update(|cx| open_main_window(cx, ThemeName::SlateDark, session))
        .await
        .expect("the main window opens");
    let win = Win {
        folder,
        handle,
        view,
    };
    VisualTestContext::from_window(win.handle, cx).simulate_resize(size(px(1440.0), px(900.0)));
    draw(cx, &win);
    win
}

async fn open(cx: &mut TestAppContext) -> Win {
    open_folder(cx, project()).await
}

fn draw(cx: &mut TestAppContext, win: &Win) {
    cx.update_window(win.handle, |_, window, cx| window.render_frame(cx))
        .expect("the window is open");
}

fn with<R>(
    cx: &mut TestAppContext,
    win: &Win,
    body: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App) -> R,
) -> R {
    cx.update_window(win.handle, |_, window, cx| {
        window.render_frame(cx);
        let result = body(window, cx);
        window.render_frame(cx);
        result
    })
    .expect("the window is open")
}

fn press(cx: &mut TestAppContext, win: &Win, keys: &str) {
    with(cx, win, |window, cx| {
        for key in keys.split(' ') {
            window.press(key, cx);
        }
    });
}

fn click(cx: &mut TestAppContext, win: &Win, id: impl Into<gpui_kit::ElementId>) {
    let id = id.into();
    with(cx, win, |window, cx| window.click(id, cx));
}

fn double_click(cx: &mut TestAppContext, win: &Win, id: impl Into<gpui_kit::ElementId>) {
    let id = id.into();
    with(cx, win, |window, cx| window.double_click(id, cx));
}

fn rect_of(cx: &mut TestAppContext, win: &Win, id: impl Into<gpui_kit::ElementId>) -> Option<Rect> {
    let id = id.into();
    with(cx, win, |window, _| {
        window.try_find(id).map(|found| {
            let b = found.bounds();
            Rect::new(
                f32::from(b.origin.x),
                f32::from(b.origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height),
            )
        })
    })
}

/// The rows as the tree last drew them, each indented by its depth.
fn rows(cx: &mut TestAppContext, win: &Win) -> Vec<String> {
    draw(cx, win);
    win.view.read_with(cx, |main, _| {
        main.tree
            .rows()
            .iter()
            .map(|row| format!("{}{}", "  ".repeat(row.depth), row.label))
            .collect()
    })
}

fn scene(id: &str) -> Scope {
    Scope::Scene(id.into())
}

fn row(scope: &Scope) -> gpui_kit::ElementId {
    row_id(scope).into()
}

/// The scopes of the active pane's tabs and which are previews.
fn tabs(cx: &mut TestAppContext, win: &Win) -> Vec<(Scope, bool)> {
    win.view.read_with(cx, |main, _| {
        let pane = main.panes.workspace.active_pane();
        main.panes.workspace.panes()[pane]
            .tabs()
            .iter()
            .map(|tab| (tab.scope.clone(), tab.preview))
            .collect()
    })
}

fn active_scope(cx: &mut TestAppContext, win: &Win) -> Option<Scope> {
    win.view.read_with(cx, |main, _| {
        main.panes
            .workspace
            .active_tab()
            .map(|tab| tab.scope.clone())
    })
}

fn tree_focused(cx: &mut TestAppContext, win: &Win) -> bool {
    with(cx, win, |window, cx| {
        win.view.read(cx).dock_focus().is_focused(window)
    })
}

fn page_focused(cx: &mut TestAppContext, win: &Win) -> bool {
    with(cx, win, |window, cx| {
        win.view
            .read(cx)
            .prose()
            .read(cx)
            .focus_handle()
            .is_focused(window)
    })
}

fn focus_tree(cx: &mut TestAppContext, win: &Win) {
    with(cx, win, |window, cx| {
        let focus = win.view.read(cx).dock_focus().clone();
        window.focus(&focus, cx);
    });
}

fn focus_row(cx: &mut TestAppContext, win: &Win) -> Option<Scope> {
    win.view
        .read_with(cx, |main, _| main.tree.model.focus().cloned())
}

/// Every file of the project and its bytes, `.story/workspace.json` left
/// out.
fn files(win: &Win) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![win.folder.path().to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if !path.ends_with("workspace.json") && !path.ends_with(".lock") {
                out.push((path.display().to_string(), std::fs::read(&path).unwrap()));
            }
        }
    }
    out.sort();
    out
}

fn colour(theme: ThemeName, token: Token) -> Hsla {
    Hsla::from(Theme::new(theme).color(token).rgba())
}

/// Whether a quad of `colour` was painted at `rect`.
fn painted_at(cx: &mut TestAppContext, win: &Win, rect: Rect, colour: Hsla) -> bool {
    let want = fill(Bounds::default(), colour).background;
    with(cx, win, |window, _| {
        let scale = window.scale_factor();
        window.painted_quads().iter().any(|quad| {
            let b = quad.bounds;
            quad.background == want
                && (b.origin.x.0 / scale - rect.x).abs() < 0.6
                && (b.origin.y.0 / scale - rect.y).abs() < 0.6
                && (b.size.width.0 / scale - rect.width).abs() < 0.6
                && (b.size.height.0 / scale - rect.height).abs() < 0.6
        })
    })
}

#[gpui_kit::test]
async fn the_tree_shows_the_pinned_row_then_the_reading_order_by_label_and_depth(
    cx: &mut TestAppContext,
) {
    let win = open(cx).await;
    assert_eq!(
        rows(cx, &win)[..9],
        [
            "Full Manuscript",
            "Arc I: The Rust Road",
            "  Chapter 1: The Gate",
            "    01. Before the Road",
            "Arc II: Deep Vaults",
            "  Chapter 2: The Deep Vault",
            "    01. Before the Seal",
            "    02. Inside the Vault",
            "  Chapter 3: Ashfall",
        ]
    );
    // Rows 26 px high, one pixel apart; the hairline between the pinned row
    // and the first arc.
    let pinned = rect_of(cx, &win, row(&Scope::Manuscript)).unwrap();
    let arc = rect_of(cx, &win, row(&Scope::Container("arc_1".into()))).unwrap();
    let chapter = rect_of(cx, &win, row(&Scope::Container("ch_1".into()))).unwrap();
    let scene_row = rect_of(cx, &win, row(&scene("s1"))).unwrap();
    assert_eq!(chapter.y - arc.y, 27.0);
    assert_eq!(scene_row.y - chapter.y, 27.0);
    let hairline = rect_of(cx, &win, "tree-hairline").unwrap();
    assert!(hairline.y >= pinned.y + pinned.height - 0.01 && hairline.y < arc.y);
    // 14 px further in for each level.
    let caret_arc = rect_of(cx, &win, caret_id("arc_1")).unwrap();
    let caret_chapter = rect_of(cx, &win, caret_id("ch_1")).unwrap();
    assert_eq!(caret_chapter.x - caret_arc.x, 14.0);
    assert_eq!(caret_arc.height, 26.0);
    assert_eq!(caret_arc.width, 12.0);
}

#[gpui_kit::test]
async fn ten_single_clicks_leave_one_preview_tab_and_the_focus_in_the_tree(
    cx: &mut TestAppContext,
) {
    let win = open(cx).await;
    let ids = ["s1", "s2", "s3", "t1", "t2", "t3", "t4", "t5", "t6", "t7"];
    for id in ids {
        click(cx, &win, row(&scene(id)));
        assert_eq!(active_scope(cx, &win), Some(scene(id)));
        assert!(tree_focused(cx, &win), "{id}");
    }
    let open = tabs(cx, &win);
    assert_eq!(open.iter().filter(|(_, preview)| *preview).count(), 1);
    assert_eq!(open, [(Scope::Manuscript, false), (scene("t7"), true)]);
    // A click on a scene the pane shows already focuses its tab.
    click(cx, &win, row(&Scope::Manuscript));
    assert_eq!(active_scope(cx, &win), Some(Scope::Manuscript));
    assert_eq!(tabs(cx, &win).len(), 2);
}

#[gpui_kit::test]
async fn a_double_click_on_the_row_or_the_tab_or_typing_makes_the_tab_stay(
    cx: &mut TestAppContext,
) {
    let win = open(cx).await;
    double_click(cx, &win, row(&scene("s2")));
    assert_eq!(tabs(cx, &win)[1], (scene("s2"), false));
    assert!(page_focused(cx, &win));
    // A double-click on a container opens it for good and does not fold it.
    double_click(cx, &win, row(&Scope::Container("ch_3".into())));
    assert!(tabs(cx, &win).contains(&(Scope::Container("ch_3".into()), false)));
    assert!(rows(cx, &win).contains(&"    01. Ash 1".to_owned()));
    // The tab's own double-click.
    click(cx, &win, row(&scene("s3")));
    let id = win
        .view
        .read_with(cx, |main, _| main.panes.workspace.active_tab().unwrap().id);
    with(cx, &win, |window, cx| {
        window.double_click(("tab", id.0 as usize), cx)
    });
    assert!(tabs(cx, &win).contains(&(scene("s3"), false)));
    // Typing right after a single click goes nowhere: the focus is in the
    // tree, and no scene changes.
    click(cx, &win, row(&scene("t1")));
    assert!(tabs(cx, &win).contains(&(scene("t1"), true)));
    let before = text_of(cx, &win, "t1");
    with(cx, &win, |window, cx| window.input("x", cx));
    assert_eq!(text_of(cx, &win, "t1"), before);
    assert!(tabs(cx, &win).contains(&(scene("t1"), true)));
    // A click into the page, then typing: the preview stays.
    click(cx, &win, "prose-editor");
    with(cx, &win, |window, cx| window.input("x", cx));
    cx.run_until_parked();
    assert_ne!(text_of(cx, &win, "t1"), before);
    assert!(tabs(cx, &win).contains(&(scene("t1"), false)));
    // Enter on a row, then typing, does the same.
    focus_tree(cx, &win);
    press(cx, &win, "down enter");
    let opened = active_scope(cx, &win).unwrap();
    with(cx, &win, |window, cx| window.input("y", cx));
    cx.run_until_parked();
    assert!(tabs(cx, &win).contains(&(opened, false)));
}

/// The text of a scene's first block.
fn text_of(cx: &mut TestAppContext, win: &Win, scene_id: &str) -> String {
    win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let doc = session.docs_of(&scene(scene_id))[0];
        session.store().get(doc).unwrap().doc.blocks[0]
            .text()
            .to_owned()
    })
}

#[gpui_kit::test]
async fn typing_in_the_page_keeps_the_built_rows_and_a_fold_a_filter_or_a_new_scene_changes_what_it_must(
    cx: &mut TestAppContext,
) {
    let win = open(cx).await;
    double_click(cx, &win, row(&Scope::Container("ch_2".into())));
    // Words enough that the other scene's bar is at its least: more words
    // then change no bar's height.
    with(cx, &win, |window, cx| window.input(&"word ".repeat(30), cx));
    cx.run_until_parked();
    draw(cx, &win);
    let kept = win.view.read_with(cx, |main, _| main.tree.built_rows());
    with(cx, &win, |window, cx| window.input("Some words.", cx));
    cx.run_until_parked();
    draw(cx, &win);
    let after = win.view.read_with(cx, |main, _| main.tree.built_rows());
    assert!(
        std::rc::Rc::ptr_eq(&kept, &after),
        "typing rebuilt the rows"
    );
    // The caret moving into the next scene changes the active row, not the
    // rows.
    let active_before = rect_of(cx, &win, row(&scene("s2"))).unwrap();
    // The first press goes to the end of the scene, the second to the page's.
    press(cx, &win, "ctrl-end ctrl-end");
    let after = win.view.read_with(cx, |main, _| main.tree.built_rows());
    assert!(std::rc::Rc::ptr_eq(&kept, &after));
    let active = colour(ThemeName::SlateDark, Token::BgActive);
    let shape = |rect: Rect| Rect::new(rect.x + 6.0, rect.y, rect.width - 12.0, 26.0);
    let s3 = rect_of(cx, &win, row(&scene("s3"))).unwrap();
    assert!(painted_at(cx, &win, shape(s3), active));
    assert!(!painted_at(cx, &win, shape(active_before), active));
    // A fold rebuilds them.
    click(cx, &win, caret_id("arc_1"));
    let folded = win.view.read_with(cx, |main, _| main.tree.built_rows());
    assert!(!std::rc::Rc::ptr_eq(&kept, &folded));
    assert!(!rows(cx, &win).contains(&"    01. Before the Road".to_owned()));
    // So does each keystroke in the filter.
    focus_tree(cx, &win);
    press(cx, &win, "/");
    with(cx, &win, |window, cx| window.input("a", cx));
    let one = win.view.read_with(cx, |main, _| main.tree.built_rows());
    with(cx, &win, |window, cx| window.input("s", cx));
    let two = win.view.read_with(cx, |main, _| main.tree.built_rows());
    assert!(!std::rc::Rc::ptr_eq(&one, &two));
    assert!(rows(cx, &win).iter().any(|row| row.ends_with("Ash 1")));
}

#[gpui_kit::test]
async fn a_restored_tab_deep_in_a_long_tree_brings_its_row_into_view(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut manifest = String::from("title: Long\nmanuscript:\n");
    for c in 0..120 {
        manifest.push_str(&format!(
            "  - id: c{c}\n    label: Chapter\n    folder: manuscript/C{c}\n    children:\n"
        ));
        for s in 0..3 {
            let path = format!("manuscript/C{c}/s{s}.md");
            manifest.push_str(&format!("      - {{ id: s{c}_{s}, path: {path} }}\n"));
            write(
                root,
                &path,
                &format!("---\nid: s{c}_{s}\ntitle: S{s}\n---\n\nText.\n"),
            );
        }
    }
    write(root, ".story/manifest.yaml", &manifest);
    write(
        root,
        ".story/workspace.json",
        r#"{ "panes": [ { "tabs": [ { "kind": "scene", "id": "s110_1", "preview": false } ] } ] }"#,
    );
    let win = open_folder(cx, dir).await;
    draw(cx, &win);
    let found = rect_of(cx, &win, row(&scene("s110_1"))).expect("the row is built, so on screen");
    let body = rect_of(cx, &win, "dock-body").unwrap();
    assert!(found.y >= body.y && found.y + found.height <= body.y + body.height + 0.5);
}

#[gpui_kit::test]
async fn esc_in_the_filter_puts_the_focus_row_back_where_it_was(cx: &mut TestAppContext) {
    let win = open(cx).await;
    focus_tree(cx, &win);
    press(cx, &win, "down down down");
    let before = focus_row(cx, &win);
    assert_eq!(before, Some(scene("s1")));
    press(cx, &win, "/");
    with(cx, &win, |window, cx| window.input("ash", cx));
    press(cx, &win, "escape");
    assert!(tree_focused(cx, &win));
    assert_eq!(focus_row(cx, &win), before);
}

#[gpui_kit::test]
async fn the_focus_ring_shows_after_keys_and_not_after_a_click(cx: &mut TestAppContext) {
    let win = open(cx).await;
    click(cx, &win, row(&scene("s2")));
    assert!(tree_focused(cx, &win));
    assert_eq!(focus_row(cx, &win), Some(scene("s2")));
    assert!(
        rect_of(cx, &win, "tree-ring").is_none(),
        "no ring after a click"
    );
    press(cx, &win, "down");
    let ring = rect_of(cx, &win, "tree-ring").expect("a ring after a key");
    let s3 = rect_of(cx, &win, row(&scene("s3"))).unwrap();
    assert!(ring.y >= s3.y && ring.y < s3.y + s3.height);
    click(cx, &win, caret_id("arc_1"));
    assert!(rect_of(cx, &win, "tree-ring").is_none(), "a press hides it");
    press(cx, &win, "home");
    assert!(rect_of(cx, &win, "tree-ring").is_some());
    // A press on the tree's empty space below the rows hides it too.
    let body = rect_of(cx, &win, "dock-body").unwrap();
    with(cx, &win, |window, cx| {
        window.drag(
            point(px(body.x + 100.0), px(body.y + body.height - 20.0)),
            point(px(body.x + 100.0), px(body.y + body.height - 20.0)),
            cx,
        )
    });
    assert!(
        rect_of(cx, &win, "tree-ring").is_none(),
        "a press on empty space"
    );
    press(cx, &win, "home");
    assert!(rect_of(cx, &win, "tree-ring").is_some());
    // Back from the filter with Esc.
    click(cx, &win, row(&scene("s3")));
    press(cx, &win, "/");
    press(cx, &win, "escape");
    assert!(rect_of(cx, &win, "tree-ring").is_some());
}

#[gpui_kit::test]
async fn the_filter_field_shows_the_keyboard_focus(cx: &mut TestAppContext) {
    let win = open(cx).await;
    focus_tree(cx, &win);
    press(cx, &win, "/");
    let field = rect_of(cx, &win, "tree-filter").unwrap();
    let ring = rect_of(cx, &win, "tree-filter-ring").expect("a ring round the field");
    let glow = rect_of(cx, &win, "tree-filter-glow").expect("a glow round the ring");
    // The ring 1 px outside the field and 2 px wide; the glow 3 px beyond.
    assert_eq!(
        ring,
        Rect::new(
            field.x - 3.0,
            field.y - 3.0,
            field.width + 6.0,
            field.height + 6.0
        )
    );
    assert_eq!(
        glow,
        Rect::new(
            field.x - 6.0,
            field.y - 6.0,
            field.width + 12.0,
            field.height + 12.0
        )
    );
    // Inside the dock, below its header.
    let dock = rect_of(cx, &win, "left-dock").unwrap();
    let header = rect_of(cx, &win, "dock-header").unwrap();
    assert!(glow.x >= dock.x && glow.x + glow.width <= dock.x + dock.width);
    assert!(glow.y >= header.y + header.height);
    // Without the focus, neither.
    press(cx, &win, "down");
    assert!(rect_of(cx, &win, "tree-filter-ring").is_none());
    assert!(rect_of(cx, &win, "tree-filter-glow").is_none());
}

#[gpui_kit::test]
async fn a_click_on_a_caret_folds_only_and_a_click_on_the_row_opens_only(cx: &mut TestAppContext) {
    let win = open(cx).await;
    // Hovering a row moves nothing.
    let layout: Vec<_> = ["arc_1", "ch_1", "arc_2"]
        .iter()
        .map(|id| rect_of(cx, &win, row(&Scope::Container((*id).into()))))
        .collect();
    with(cx, &win, |window, cx| {
        window.hover(row(&Scope::Container("ch_1".into())), cx)
    });
    let hovered: Vec<_> = ["arc_1", "ch_1", "arc_2"]
        .iter()
        .map(|id| rect_of(cx, &win, row(&Scope::Container((*id).into()))))
        .collect();
    assert_eq!(layout, hovered);
    let before = tabs(cx, &win);
    click(cx, &win, caret_id("arc_2"));
    assert_eq!(tabs(cx, &win), before);
    assert!(!rows(cx, &win).contains(&"  Chapter 2: The Deep Vault".to_owned()));
    assert_eq!(focus_row(cx, &win), Some(Scope::Container("arc_2".into())));
    click(cx, &win, caret_id("arc_2"));
    assert!(rows(cx, &win).contains(&"  Chapter 2: The Deep Vault".to_owned()));
    click(cx, &win, row(&Scope::Container("ch_2".into())));
    assert_eq!(
        active_scope(cx, &win),
        Some(Scope::Container("ch_2".into()))
    );
    assert!(rows(cx, &win).contains(&"    02. Inside the Vault".to_owned()));
}

#[gpui_kit::test]
async fn the_tree_is_walked_folded_and_opened_with_the_arrow_keys_and_enter(
    cx: &mut TestAppContext,
) {
    let win = open(cx).await;
    focus_tree(cx, &win);
    draw(cx, &win);
    // The focus row starts on the active row: the manuscript's tab.
    assert_eq!(focus_row(cx, &win), Some(Scope::Manuscript));
    press(cx, &win, "down down");
    assert_eq!(focus_row(cx, &win), Some(Scope::Container("ch_1".into())));
    press(cx, &win, "left");
    assert!(!rows(cx, &win).contains(&"    01. Before the Road".to_owned()));
    press(cx, &win, "right");
    assert!(rows(cx, &win).contains(&"    01. Before the Road".to_owned()));
    press(cx, &win, "right");
    assert_eq!(focus_row(cx, &win), Some(scene("s1")));
    press(cx, &win, "left");
    assert_eq!(focus_row(cx, &win), Some(Scope::Container("ch_1".into())));
    press(cx, &win, "left left");
    assert_eq!(focus_row(cx, &win), Some(Scope::Container("arc_1".into())));
    press(cx, &win, "left");
    assert_eq!(
        rows(cx, &win)[1..3],
        ["Arc I: The Rust Road", "Arc II: Deep Vaults"]
    );
    press(cx, &win, "end");
    assert_eq!(focus_row(cx, &win), Some(scene("t8")));
    press(cx, &win, "home");
    assert_eq!(focus_row(cx, &win), Some(Scope::Manuscript));
    press(cx, &win, "pagedown");
    assert_eq!(
        focus_row(cx, &win),
        Some(scene("t8")),
        "a page holds every row here"
    );
    press(cx, &win, "up enter");
    assert_eq!(active_scope(cx, &win), Some(scene("t7")));
    assert!(tabs(cx, &win).contains(&(scene("t7"), true)));
    assert!(page_focused(cx, &win));
}

#[gpui_kit::test]
async fn the_pinned_row_does_nothing_on_f2_delete_or_a_drag(cx: &mut TestAppContext) {
    let win = open(cx).await;
    let before = files(&win);
    focus_tree(cx, &win);
    press(cx, &win, "home f2 delete backspace");
    assert_eq!(rows(cx, &win)[0], "Full Manuscript");
    let pinned = rect_of(cx, &win, row(&Scope::Manuscript)).unwrap();
    let target = rect_of(cx, &win, row(&scene("s3"))).unwrap();
    with(cx, &win, |window, cx| {
        window.drag(
            point(px(pinned.x + 40.0), px(pinned.y + 18.0)),
            point(px(target.x + 40.0), px(target.y + 13.0)),
            cx,
        )
    });
    assert_eq!(rows(cx, &win)[0], "Full Manuscript");
    assert_eq!(rows(cx, &win)[7], "    02. Inside the Vault");
    assert_eq!(files(&win), before);
}

#[gpui_kit::test]
async fn the_dock_header_changes_nothing_when_hovered_or_clicked(cx: &mut TestAppContext) {
    let win = open(cx).await;
    let header = rect_of(cx, &win, "dock-header").unwrap();
    let before = (tabs(cx, &win), rows(cx, &win));
    with(cx, &win, |window, cx| window.hover("dock-header", cx));
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(800));
    assert!(rect_of(cx, &win, "tooltip").is_none());
    assert!(!painted_at(
        cx,
        &win,
        header,
        colour(ThemeName::SlateDark, Token::BgHover)
    ));
    click(cx, &win, "dock-header");
    assert_eq!((tabs(cx, &win), rows(cx, &win)), before);
}

#[gpui_kit::test]
async fn slash_opens_the_filter_in_the_tree_and_types_a_slash_in_the_page(cx: &mut TestAppContext) {
    let win = open(cx).await;
    // In the page a slash is text.
    with(cx, &win, |window, cx| {
        let focus = win.view.read(cx).prose().read(cx).focus_handle().clone();
        window.focus(&focus, cx);
    });
    press(cx, &win, "/");
    let text = win
        .view
        .read_with(cx, |main, cx| main.prose().read(cx).rows_text());
    assert!(text.contains('/'), "{text}");
    assert!(
        win.view
            .read_with(cx, |main, _| main.tree.filter().is_none())
    );
    // In the tree it opens the field under the header, with the focus.
    focus_tree(cx, &win);
    press(cx, &win, "/");
    let field = rect_of(cx, &win, "tree-filter").expect("a field");
    let header = rect_of(cx, &win, "dock-header").unwrap();
    assert_eq!(field.y, header.y + header.height + 8.0);
    assert_eq!(field.height, 28.0);
    assert!(!tree_focused(cx, &win));
    // A slash typed in the field is a slash.
    with(cx, &win, |window, cx| window.input("a/", cx));
    let value = win.view.read_with(cx, |main, cx| {
        main.tree.filter().unwrap().read(cx).value().to_string()
    });
    assert_eq!(value, "a/");
}

#[gpui_kit::test]
async fn the_filter_keeps_matches_says_no_matches_and_esc_brings_the_folds_back(
    cx: &mut TestAppContext,
) {
    let win = open(cx).await;
    click(cx, &win, caret_id("ch_2"));
    let folded = rows(cx, &win);
    focus_tree(cx, &win);
    press(cx, &win, "/");
    with(cx, &win, |window, cx| window.input("inside", cx));
    assert_eq!(
        rows(cx, &win),
        [
            "Full Manuscript",
            "Arc II: Deep Vaults",
            "  Chapter 2: The Deep Vault",
            "    02. Inside the Vault",
        ]
    );
    // Down goes to the first match; opening while filtering leaves the
    // filter.
    press(cx, &win, "down");
    assert!(tree_focused(cx, &win));
    assert_eq!(focus_row(cx, &win), Some(Scope::Container("arc_2".into())));
    click(cx, &win, row(&scene("s3")));
    assert_eq!(active_scope(cx, &win), Some(scene("s3")));
    assert!(
        win.view
            .read_with(cx, |main, _| main.tree.filter().is_some())
    );
    // A nonsense word.
    focus_tree(cx, &win);
    press(cx, &win, "/");
    with(cx, &win, |window, cx| window.input("zzqx", cx));
    assert_eq!(rows(cx, &win), ["Full Manuscript"]);
    let note = rect_of(cx, &win, "tree-no-matches").expect("No matches");
    // One row's line, its gap and the list's end below it.
    assert_eq!(note.height, 26.0 + 1.0 + 3.0);
    // Esc clears it, puts the folds back and gives the tree the focus.
    press(cx, &win, "escape");
    assert!(
        win.view
            .read_with(cx, |main, _| main.tree.filter().is_none())
    );
    assert!(tree_focused(cx, &win));
    assert_eq!(rows(cx, &win), folded);
    assert!(rect_of(cx, &win, "tree-no-matches").is_none());
    // Esc with the focus on a filtered row clears it too.
    press(cx, &win, "/");
    with(cx, &win, |window, cx| window.input("ash", cx));
    press(cx, &win, "down escape");
    assert!(
        win.view
            .read_with(cx, |main, _| main.tree.filter().is_none())
    );
    assert!(tree_focused(cx, &win));
    assert_eq!(rows(cx, &win), folded);
}

#[gpui_kit::test]
async fn the_folds_are_kept_with_the_project_and_come_back(cx: &mut TestAppContext) {
    let win = open(cx).await;
    let before = files(&win);
    click(cx, &win, caret_id("arc_1"));
    click(cx, &win, caret_id("ch_3"));
    let folded = rows(cx, &win);
    assert!(VisualTestContext::from_window(win.handle, cx).simulate_close());
    let text = std::fs::read_to_string(win.folder.path().join(".story/workspace.json")).unwrap();
    assert!(text.contains("\"collapsed\""), "{text}");
    // Folding wrote nothing else.
    assert_eq!(files(&win), before);
    let again = open_folder(cx, win.folder).await;
    assert_eq!(rows(cx, &again), folded);
}

#[gpui_kit::test]
async fn the_tree_lists_no_story_folder_no_other_file_and_an_untracked_scene_last(
    cx: &mut TestAppContext,
) {
    let folder = project();
    write(
        folder.path(),
        "manuscript/Vaults/Deep/zz found.md",
        "Found.\n",
    );
    write(
        folder.path(),
        "manuscript/Vaults/Deep/notes.txt",
        "Not a scene.\n",
    );
    write(
        folder.path(),
        "manuscript/Vaults/Deep/map.png",
        "Not a scene.\n",
    );
    let win = open_folder(cx, folder).await;
    let rows = rows(cx, &win);
    let at = rows
        .iter()
        .position(|row| row == "    03. zz found")
        .expect("last in its chapter");
    assert_eq!(rows[at + 1], "  Chapter 3: Ashfall");
    assert!(!rows.iter().any(|row| {
        row.contains(".story")
            || row.contains("notes")
            || row.contains("map")
            || row.contains(".md")
    }));
}

#[gpui_kit::test]
async fn the_active_row_is_the_scene_with_the_caret_and_the_pinned_row_for_the_manuscript(
    cx: &mut TestAppContext,
) {
    let win = open(cx).await;
    let pinned = rect_of(cx, &win, row(&Scope::Manuscript)).unwrap();
    let shape =
        |rect: Rect, top: f32| Rect::new(rect.x + 6.0, rect.y + top, rect.width - 12.0, 26.0);
    for theme in ThemeName::ALL {
        cx.dispatch_action(win.handle, SetTheme(theme));
        // The manuscript's tab: the pinned row is active.
        assert!(
            painted_at(cx, &win, shape(pinned, 4.0), colour(theme, Token::BgActive)),
            "{theme:?}"
        );
    }
    cx.dispatch_action(win.handle, SetTheme(ThemeName::SlateDark));
    // A chapter's tab with the caret in its first scene: that scene's row.
    click(cx, &win, row(&Scope::Container("ch_2".into())));
    let first = rect_of(cx, &win, row(&scene("s2"))).unwrap();
    let chapter = rect_of(cx, &win, row(&Scope::Container("ch_2".into()))).unwrap();
    let active = colour(ThemeName::SlateDark, Token::BgActive);
    assert!(painted_at(cx, &win, shape(first, 0.0), active));
    assert!(!painted_at(cx, &win, shape(chapter, 0.0), active));
    assert!(!painted_at(cx, &win, shape(pinned, 4.0), active));
    // A scene's tab: its row.
    click(cx, &win, row(&scene("t8")));
    let last = rect_of(cx, &win, row(&scene("t8"))).unwrap();
    assert!(painted_at(cx, &win, shape(last, 0.0), active));
    assert!(!painted_at(cx, &win, shape(first, 0.0), active));
}

#[gpui_kit::test]
async fn a_long_story_builds_only_the_rows_on_screen(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut manifest = String::from("title: Long\nmanuscript:\n");
    for c in 0..300 {
        manifest.push_str(&format!(
            "  - id: c{c}\n    label: Chapter\n    title: C{c}\n    folder: manuscript/C{c}\n    children:\n"
        ));
        for s in 0..3 {
            let path = format!("manuscript/C{c}/s{s}.md");
            manifest.push_str(&format!("      - {{ id: s{c}_{s}, path: {path} }}\n"));
            write(
                root,
                &path,
                &format!("---\nid: s{c}_{s}\ntitle: S{s}\n---\n\nText.\n"),
            );
        }
    }
    write(root, ".story/manifest.yaml", &manifest);
    let win = open_folder(cx, dir).await;
    assert_eq!(rows(cx, &win).len(), 1 + 300 * 4);
    let built = with(cx, &win, |window, _| {
        window
            .elements()
            .iter()
            .filter(|element| {
                element
                    .path()
                    .last()
                    .is_some_and(|id| id.to_string().contains("tree-row:"))
            })
            .count()
    });
    assert!(built < 60, "{built} rows built");
}
