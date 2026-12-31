//! Making scenes, chapters and arcs from the Manuscript tree: the `+` menu,
//! a container row's menu, naming the new row, and the scene bars.

use estel_ui::theme::{Theme, ThemeName, Token};
use estel_ui::tree::{NAME_FIELD, row_id};
use estel_ui::{MainWindow, open_main_window};
use estel_workspace::WorkspaceSession;
use estel_workspace::outline::Scope;
use estel_workspace::shell::Rect;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Entity, Hsla, TestAppContext, VisualTestContext, fill, px,
    size,
};

const PLUS: &str = "dock-plus";

const MANIFEST: &str = "title: Creation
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
          - { id: s4, path: manuscript/Vaults/Deep/c.md }
      - id: ch_3
        label: Chapter
        title: Ashfall
        folder: manuscript/Vaults/Ash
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
        "---\nid: s1\ntitle: Before the Road\n---\n\nAlpha one.\n",
    );
    // Ten words, five, and none.
    write(
        root,
        "manuscript/Vaults/Deep/a.md",
        "---\nid: s2\ntitle: Before the Seal\n---\n\none two three four five six seven eight nine ten\n",
    );
    write(
        root,
        "manuscript/Vaults/Deep/b.md",
        "---\nid: s3\ntitle: Inside the Vault\n---\n\none two three four five [TODO: not counted at all]\n",
    );
    write(
        root,
        "manuscript/Vaults/Deep/c.md",
        "---\nid: s4\ntitle: Author’s Note\n---\n\n",
    );
    std::fs::create_dir_all(root.join("manuscript/Vaults/Ash")).unwrap();
    dir
}

fn empty_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        ".story/manifest.yaml",
        "title: Empty\nmanuscript: []\n",
    );
    std::fs::create_dir_all(dir.path().join("manuscript")).unwrap();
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
    cx.update_window(win.handle, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    draw(cx, &win);
    win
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
    let result = cx
        .update_window(win.handle, |_, window, cx| {
            window.render_frame(cx);
            let result = body(window, cx);
            window.render_frame(cx);
            result
        })
        .expect("the window is open");
    cx.run_until_parked();
    draw(cx, win);
    result
}

fn press(cx: &mut TestAppContext, win: &Win, keys: &str) {
    with(cx, win, |window, cx| {
        for key in keys.split(' ') {
            window.press(key, cx);
        }
    });
}

fn input(cx: &mut TestAppContext, win: &Win, text: &str) {
    with(cx, win, |window, cx| window.input(text, cx));
}

fn click(cx: &mut TestAppContext, win: &Win, id: impl Into<gpui_kit::ElementId>) {
    let id = id.into();
    with(cx, win, |window, cx| window.click(id, cx));
}

fn right_click(cx: &mut TestAppContext, win: &Win, id: impl Into<gpui_kit::ElementId>) {
    let id = id.into();
    with(cx, win, |window, cx| window.right_click(id, cx));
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

fn menu_rows(cx: &mut TestAppContext, win: &Win) -> Vec<String> {
    win.view.read_with(cx, |main, cx| {
        let menu = main.overlays.menu.as_ref().expect("a menu").view.read(cx);
        menu.entries()
            .iter()
            .filter_map(|entry| match entry {
                estel_ui::kit::menu::MenuEntry::Item(item) => Some(format!(
                    "{}{}",
                    item.label,
                    if item.muted { " (muted)" } else { "" }
                )),
                estel_ui::kit::menu::MenuEntry::Separator
                | estel_ui::kit::menu::MenuEntry::Heading(_) => None,
            })
            .collect()
    })
}

fn menu_open(cx: &mut TestAppContext, win: &Win) -> bool {
    win.view
        .read_with(cx, |main, _| main.overlays.menu.is_some())
}

fn choose(cx: &mut TestAppContext, win: &Win, label: &str) {
    let index = menu_rows(cx, win)
        .iter()
        .position(|row| row == label)
        .unwrap_or_else(|| panic!("{label} in the menu"));
    with(cx, win, |window, cx| window.click(("menu-row", index), cx));
}

fn naming(cx: &mut TestAppContext, win: &Win) -> bool {
    win.view.read_with(cx, |main, _| main.naming().is_some())
}

fn manifest(win: &Win) -> estel_io::manifest::Manifest {
    estel_io::manifest::Manifest::parse(
        &std::fs::read_to_string(win.folder.path().join(".story/manifest.yaml")).unwrap(),
    )
    .unwrap()
}

fn focus_row_of(cx: &mut TestAppContext, win: &Win, scope: Scope) {
    with(cx, win, |window, cx| {
        let focus = win.view.read(cx).dock_focus().clone();
        window.focus(&focus, cx);
    });
    win.view
        .update(cx, |main, _| main.tree.model.set_focus(Some(scope)));
    draw(cx, win);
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

fn colour(token: Token) -> Hsla {
    Hsla::from(Theme::new(ThemeName::SlateDark).color(token).rgba())
}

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

/// Every file of the project and its bytes, the session file and the lock
/// left out.
fn files(win: &Win) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![win.folder.path().to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                out.push((path.display().to_string(), Vec::new()));
                stack.push(path);
            } else if !path.ends_with("workspace.json") && !path.ends_with(".lock") {
                out.push((path.display().to_string(), std::fs::read(&path).unwrap()));
            }
        }
    }
    out.sort();
    out
}

#[gpui_kit::test]
async fn plus_opens_the_three_items_and_shows_pressed_while_its_menu_is_open(
    cx: &mut TestAppContext,
) {
    let win = open_folder(cx, project()).await;
    let plus = rect_of(cx, &win, PLUS).expect("the dock header has a plus");
    assert_eq!((plus.width, plus.height), (28.0, 28.0));
    assert!(!painted_at(cx, &win, plus, colour(Token::BgActive)));
    click(cx, &win, PLUS);
    assert_eq!(menu_rows(cx, &win), ["New Scene", "New Chapter", "New Arc"]);
    assert!(painted_at(cx, &win, plus, colour(Token::BgActive)));
    press(cx, &win, "escape");
    assert!(!menu_open(cx, &win));
    assert!(!painted_at(cx, &win, plus, colour(Token::BgActive)));
}

#[gpui_kit::test]
async fn a_new_scene_is_named_in_its_row_before_anything_is_written(cx: &mut TestAppContext) {
    let win = open_folder(cx, project()).await;
    let before = files(&win);
    focus_row_of(cx, &win, Scope::Scene("s2".into()));
    click(cx, &win, PLUS);
    choose(cx, &win, "New Scene");
    assert!(naming(cx, &win));
    // The row is right after the selected scene, the field open there.
    assert_eq!(
        &rows(cx, &win)[6..9],
        [
            "    01. Before the Seal",
            "    ",
            "    03. Inside the Vault"
        ]
    );
    assert!(rect_of(cx, &win, NAME_FIELD).is_some());
    let field = rect_of(cx, &win, NAME_FIELD).unwrap();
    assert_eq!(field.height, 22.0);
    assert_eq!(files(&win), before, "nothing on disk yet");
    // The field has every key: arrows, Home, End and a slash stay in it.
    press(cx, &win, "home end left right up down");
    input(cx, &win, "/");
    assert!(naming(cx, &win));
    assert!(
        win.view
            .read_with(cx, |main, _| main.tree.filter().is_none())
    );
    // The field holds the default name: select it all and type over it.
    press(cx, &win, "ctrl-a");
    input(cx, &win, "Who is Sera?");
    press(cx, &win, "enter");
    // One tab came of it, the new scene's, and no tab of anything else.
    let tab_scopes: Vec<Scope> = win.view.read_with(cx, |main, _| {
        main.panes.workspace.panes()[main.panes.workspace.active_pane()]
            .tabs()
            .iter()
            .map(|tab| tab.scope.clone())
            .collect()
    });
    let listed = win.view.read_with(cx, |main, cx| {
        tab_scopes
            .iter()
            .all(|scope| main.session().read(cx).outline().holds(scope))
    });
    assert!(listed, "{tab_scopes:?}");
    assert!(!naming(cx, &win));
    let made = win
        .folder
        .path()
        .join("manuscript/Vaults/Deep/Who is Sera.md");
    assert!(made.is_file());
    assert!(rows(cx, &win).contains(&"    02. Who is Sera?".to_owned()));
    // It opens as a permanent tab, and typing goes into it.
    let (scope, preview) = win.view.read_with(cx, |main, _| {
        let tab = main.panes.workspace.active_tab().unwrap();
        (tab.scope.clone(), tab.preview)
    });
    let Scope::Scene(id) = scope else {
        panic!("a scene tab")
    };
    assert!(!preview);
    assert!(page_focused(cx, &win));
    input(cx, &win, "First words");
    let text = win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let doc = session.docs_of(&Scope::Scene(id.clone()))[0];
        session.store().get(doc).unwrap().doc.blocks[0]
            .text()
            .to_owned()
    });
    assert_eq!(text, "First words");
    // The scenes that were there keep their bytes.
    for (path, bytes) in &before {
        if path.ends_with(".md") {
            assert_eq!(&std::fs::read(path).unwrap(), bytes, "{path}");
        }
    }
}

#[gpui_kit::test]
async fn esc_and_blank_names_keep_the_default_and_an_unedited_container_is_unnamed(
    cx: &mut TestAppContext,
) {
    let win = open_folder(cx, project()).await;
    // A chapter by the row menu of a chapter, left with Esc.
    right_click(cx, &win, row_id(&Scope::Container("ch_2".into())));
    assert_eq!(menu_rows(cx, &win), ["New Scene", "New Chapter", "New Arc"]);
    choose(cx, &win, "New Chapter");
    // The coming numbers show while it is named.
    assert!(rows(cx, &win).contains(&"  Chapter 4: Ashfall".to_owned()));
    press(cx, &win, "escape");
    assert!(!naming(cx, &win));
    assert!(!menu_open(cx, &win));
    assert!(tree_focused(cx, &win));
    assert!(win.folder.path().join("manuscript/Vaults/Chapter").is_dir());
    let rows_now = rows(cx, &win);
    assert!(rows_now.contains(&"  Chapter 3".to_owned()), "{rows_now:?}");
    assert!(rows_now.contains(&"  Chapter 4: Ashfall".to_owned()));
    // Enter on the unedited field: still unnamed.
    right_click(cx, &win, row_id(&Scope::Container("arc_2".into())));
    choose(cx, &win, "New Chapter");
    press(cx, &win, "enter");
    assert!(rows(cx, &win).contains(&"  Chapter 5".to_owned()));
    // A blank name: the default.
    right_click(cx, &win, row_id(&Scope::Container("ch_3".into())));
    choose(cx, &win, "New Scene");
    input(cx, &win, "   ");
    press(cx, &win, "enter");
    assert!(
        win.folder
            .path()
            .join("manuscript/Vaults/Ash/Untitled Scene.md")
            .is_file()
    );
    // A scene left by Esc keeps "Untitled Scene" and still opens.
    right_click(cx, &win, row_id(&Scope::Container("ch_3".into())));
    choose(cx, &win, "New Scene");
    press(cx, &win, "escape");
    assert!(
        win.folder
            .path()
            .join("manuscript/Vaults/Ash/Untitled Scene (2).md")
            .is_file()
    );
    assert!(page_focused(cx, &win));
}

#[gpui_kit::test]
async fn the_field_losing_the_focus_commits_the_typed_name(cx: &mut TestAppContext) {
    let win = open_folder(cx, project()).await;
    click(cx, &win, PLUS);
    choose(cx, &win, "New Arc");
    input(cx, &win, "  The Long Way  ");
    // A click on another row takes the focus.
    click(cx, &win, row_id(&Scope::Scene("s1".into())));
    assert!(!naming(cx, &win));
    assert!(win.folder.path().join("manuscript/The Long Way").is_dir());
    let m = manifest(&win);
    let estel_io::manifest::Node::Container(arc) = m.manuscript.last().unwrap() else {
        panic!()
    };
    assert_eq!(arc.title.as_deref(), Some("The Long Way"));
    assert_eq!(arc.label.as_deref(), Some("Arc"));
    assert!(rows(cx, &win).contains(&"Arc III: The Long Way".to_owned()));
}

#[gpui_kit::test]
async fn a_container_menu_leaves_out_a_fourth_level(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        ".story/manifest.yaml",
        "title: Deep
manuscript:
  - id: p
    label: Part
    folder: manuscript/P
    children:
      - id: q
        label: Part
        folder: manuscript/P/Q
        children:
          - id: r
            label: Arc
            folder: manuscript/P/Q/R
            children:
              - { id: s1, path: manuscript/P/Q/R/a.md }
",
    );
    write(
        dir.path(),
        "manuscript/P/Q/R/a.md",
        "---\nid: s1\ntitle: One\n---\n\nText.\n",
    );
    let win = open_folder(cx, dir).await;
    for (row, items) in [
        ("p", vec!["New Scene", "New Chapter", "New Arc"]),
        ("q", vec!["New Scene", "New Chapter", "New Arc"]),
        ("r", vec!["New Scene", "New Arc"]),
    ] {
        right_click(cx, &win, row_id(&Scope::Container(row.into())));
        assert_eq!(menu_rows(cx, &win), items, "{row}");
        press(cx, &win, "escape");
    }
    // Scene rows and the pinned row open no menu.
    right_click(cx, &win, row_id(&Scope::Scene("s1".into())));
    assert!(!menu_open(cx, &win));
    right_click(cx, &win, row_id(&Scope::Manuscript));
    assert!(!menu_open(cx, &win));
    // The key opens the focus row's menu.
    focus_row_of(cx, &win, Scope::Container("r".into()));
    press(cx, &win, "shift-f10");
    assert_eq!(menu_rows(cx, &win), ["New Scene", "New Arc"]);
}

#[gpui_kit::test]
async fn an_empty_project_gets_chapter_1_with_its_first_scene(cx: &mut TestAppContext) {
    let win = open_folder(cx, empty_project()).await;
    assert!(rows(cx, &win).is_empty());
    click(cx, &win, PLUS);
    choose(cx, &win, "New Scene");
    assert_eq!(rows(cx, &win), ["Full Manuscript", "Chapter 1", "  "]);
    press(cx, &win, "enter");
    assert_eq!(
        rows(cx, &win),
        ["Full Manuscript", "Chapter 1", "  01. Untitled Scene"]
    );
    assert!(
        win.folder
            .path()
            .join("manuscript/Chapter/Untitled Scene.md")
            .is_file()
    );
    assert!(page_focused(cx, &win));
    input(cx, &win, "Once");
    let typed = win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let doc = session.store().ids()[0];
        session.store().get(doc).unwrap().doc.blocks[0]
            .text()
            .to_owned()
    });
    assert_eq!(typed, "Once");
}

#[gpui_kit::test]
async fn an_open_tab_follows_a_chapter_inserted_before_it_and_the_manuscript_takes_a_new_scene(
    cx: &mut TestAppContext,
) {
    let win = open_folder(cx, project()).await;
    win.view.update_in(
        &mut VisualTestContext::from_window(win.handle, cx),
        |main, window, cx| {
            main.open_scope(
                Scope::Container("ch_3".into()),
                estel_workspace::tabs::Opening::Permanent,
                window,
                cx,
            );
        },
    );
    draw(cx, &win);
    let label = |cx: &mut TestAppContext| {
        win.view.read_with(cx, |main, cx| {
            main.session()
                .read(cx)
                .label_of(&Scope::Container("ch_3".into()))
        })
    };
    assert_eq!(label(cx), "Chapter 3: Ashfall");
    right_click(cx, &win, row_id(&Scope::Container("ch_1".into())));
    choose(cx, &win, "New Chapter");
    press(cx, &win, "enter");
    assert_eq!(label(cx), "Chapter 4: Ashfall");
    // The manuscript's page shows every scene in reading order, the new
    // one among them.
    focus_row_of(cx, &win, Scope::Scene("s1".into()));
    click(cx, &win, PLUS);
    choose(cx, &win, "New Scene");
    press(cx, &win, "enter");
    let (docs, shown) = win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let docs = session.docs_of(&Scope::Manuscript);
        let tab = main
            .panes
            .workspace
            .panes()
            .iter()
            .flat_map(|pane| pane.tabs().to_vec())
            .find(|tab| tab.scope == Scope::Manuscript)
            .expect("the manuscript tab");
        let page = main.panes.view(tab.id).unwrap().read(cx);
        let shown: Vec<_> = page.page().slots().iter().map(|slot| slot.doc).collect();
        (docs, shown)
    });
    assert_eq!(docs.len(), 5);
    assert_eq!(shown, docs);
}

#[gpui_kit::test]
async fn scene_bars_measure_length_against_the_longest_in_the_container(cx: &mut TestAppContext) {
    let win = open_folder(cx, project()).await;
    let bar =
        |cx: &mut TestAppContext, id: &str| win.view.read_with(cx, |main, _| main.tree.bar_of(id));
    draw(cx, &win);
    let scale = with(cx, &win, |window, _| window.scale_factor());
    assert_eq!(
        bar(cx, "s2"),
        estel_workspace::tree::scene_bar(10, 10, scale)
    );
    assert_eq!(
        bar(cx, "s3"),
        estel_workspace::tree::scene_bar(5, 10, scale)
    );
    assert_eq!(bar(cx, "s4"), None, "a scene without words has no bar");
    assert_eq!(bar(cx, "s1"), estel_workspace::tree::scene_bar(2, 2, scale));
    // Typing that does not change a bar's height keeps the rows as built.
    let rows_before = win.view.read_with(cx, |main, _| main.tree.built_rows());
    click(cx, &win, row_id(&Scope::Scene("s2".into())));
    press(cx, &win, "enter");
    press(cx, &win, "end");
    input(cx, &win, "x");
    let rows_after = win.view.read_with(cx, |main, _| main.tree.built_rows());
    assert!(std::rc::Rc::ptr_eq(&rows_before, &rows_after));
    // A scene that gains its first words gains a bar.
    click(cx, &win, row_id(&Scope::Scene("s4".into())));
    press(cx, &win, "enter");
    input(cx, &win, "Some words now");
    assert!(bar(cx, "s4").is_some());
}

fn field_text(cx: &mut TestAppContext, win: &Win) -> Option<String> {
    win.view.read_with(cx, |main, cx| {
        main.naming()
            .map(|naming| naming.field.read(cx).value().to_string())
    })
}

fn all_tabs(cx: &mut TestAppContext, win: &Win) -> (Vec<Scope>, Option<Scope>) {
    win.view.read_with(cx, |main, _| {
        let tabs = main
            .panes
            .workspace
            .panes()
            .iter()
            .flat_map(|pane| pane.tabs().iter().map(|tab| tab.scope.clone()))
            .collect();
        let active = main
            .panes
            .workspace
            .active_tab()
            .map(|tab| tab.scope.clone());
        (tabs, active)
    })
}

#[gpui_kit::test]
async fn a_bar_follows_typing_done_while_its_container_was_folded(cx: &mut TestAppContext) {
    let win = open_folder(cx, project()).await;
    let scale = with(cx, &win, |window, _| window.scale_factor());
    // s2 has ten words, s3 five.
    let bar =
        |cx: &mut TestAppContext, id: &str| win.view.read_with(cx, |main, _| main.tree.bar_of(id));
    assert_eq!(
        bar(cx, "s3"),
        estel_workspace::tree::scene_bar(5, 10, scale)
    );
    with(cx, &win, |window, cx| {
        window.double_click(row_id(&Scope::Scene("s2".into())), cx)
    });
    click(cx, &win, estel_ui::tree::caret_id("ch_2"));
    assert!(
        !rows(cx, &win)
            .iter()
            .any(|row| row.ends_with("Inside the Vault"))
    );
    with(cx, &win, |window, cx| {
        let page = win.view.read(cx).prose().read(cx).focus_handle().clone();
        window.focus(&page, cx);
    });
    press(cx, &win, "ctrl-end");
    input(cx, &win, &" more".repeat(24));
    click(cx, &win, estel_ui::tree::caret_id("ch_2"));
    assert!(
        rows(cx, &win)
            .iter()
            .any(|row| row.ends_with("Inside the Vault"))
    );
    assert_eq!(
        bar(cx, "s3"),
        estel_workspace::tree::scene_bar(5, 34, scale)
    );
}

#[gpui_kit::test]
async fn the_hairline_belongs_to_the_pinned_row(cx: &mut TestAppContext) {
    let win = open_folder(cx, empty_project()).await;
    click(cx, &win, PLUS);
    choose(cx, &win, "New Chapter");
    press(cx, &win, "enter");
    assert_eq!(rows(cx, &win), ["Chapter 1"]);
    assert!(rect_of(cx, &win, "tree-hairline").is_none());
    click(cx, &win, PLUS);
    choose(cx, &win, "New Scene");
    press(cx, &win, "enter");
    assert_eq!(rows(cx, &win)[0], "Full Manuscript");
    assert!(rect_of(cx, &win, "tree-hairline").is_some());
}

#[gpui_kit::test]
async fn the_windows_shortcuts_do_nothing_while_a_name_is_open(cx: &mut TestAppContext) {
    let win = open_folder(cx, project()).await;
    // Two tabs, so that every tab key would have something to do.
    with(cx, &win, |window, cx| {
        window.double_click(row_id(&Scope::Scene("s1".into())), cx)
    });
    let before_files = files(&win);
    let before_tabs = all_tabs(cx, &win);
    let dock_open = win.view.read_with(cx, |main, _| main.shell().left.open);
    right_click(cx, &win, row_id(&Scope::Container("ch_3".into())));
    choose(cx, &win, "New Scene");
    input(cx, &win, "Kept");
    for key in [
        "ctrl-w",
        "ctrl-tab",
        "ctrl-shift-tab",
        "ctrl-pageup",
        "ctrl-pagedown",
        "ctrl-1",
        "ctrl-2",
        "f6",
        "shift-f6",
        "tab",
        "shift-tab",
        "ctrl-k b",
        "ctrl-k m",
        "ctrl-f",
        "ctrl-s",
    ] {
        press(cx, &win, key);
        assert_eq!(field_text(cx, &win).as_deref(), Some("Kept"), "{key}");
        assert!(
            !win.view.read_with(cx, |main, _| main.find_shows(0)),
            "{key}: no Find while a row is named"
        );
        assert_eq!(all_tabs(cx, &win), before_tabs, "{key}");
        assert_eq!(files(&win), before_files, "{key}");
        assert_eq!(
            win.view.read_with(cx, |main, _| main.shell().left.open),
            dock_open,
            "{key}"
        );
    }
    press(cx, &win, "enter");
    assert!(
        win.folder
            .path()
            .join("manuscript/Vaults/Ash/Kept.md")
            .is_file()
    );
}

#[gpui_kit::test]
async fn a_click_elsewhere_settles_the_name_and_the_click_wins(cx: &mut TestAppContext) {
    let win = open_folder(cx, project()).await;
    right_click(cx, &win, row_id(&Scope::Container("ch_3".into())));
    choose(cx, &win, "New Scene");
    input(cx, &win, "Behind");
    click(cx, &win, row_id(&Scope::Scene("s1".into())));
    assert!(!naming(cx, &win));
    let (tabs, active) = all_tabs(cx, &win);
    assert_eq!(active, Some(Scope::Scene("s1".into())));
    let made = win.view.read_with(cx, |main, cx| {
        main.session()
            .read(cx)
            .outline()
            .container("ch_3")
            .unwrap()
            .scenes[0]
            .clone()
    });
    assert!(tabs.contains(&Scope::Scene(made)), "{tabs:?}");
    assert!(tree_focused(cx, &win));
    // The same for a click on a tab.
    right_click(cx, &win, row_id(&Scope::Container("ch_3".into())));
    choose(cx, &win, "New Scene");
    let first_tab = win
        .view
        .read_with(cx, |main, _| main.panes.workspace.panes()[0].tabs()[0].id);
    with(cx, &win, |window, cx| {
        window.click(("tab", first_tab.0 as usize), cx)
    });
    assert!(!naming(cx, &win));
    assert_eq!(all_tabs(cx, &win).1, Some(Scope::Manuscript));
}

#[gpui_kit::test]
async fn an_item_of_plus_that_cannot_be_made_for_the_selection_is_muted_and_does_nothing(
    cx: &mut TestAppContext,
) {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        ".story/manifest.yaml",
        "title: Deep
manuscript:
  - id: p
    label: Part
    folder: manuscript/P
    children:
      - id: q
        label: Part
        folder: manuscript/P/Q
        children:
          - id: r
            label: Arc
            folder: manuscript/P/Q/R
            children:
              - { id: s1, path: manuscript/P/Q/R/a.md }
",
    );
    write(
        dir.path(),
        "manuscript/P/Q/R/a.md",
        "---\nid: s1\ntitle: One\n---\n\nText.\n",
    );
    let win = open_folder(cx, dir).await;
    focus_row_of(cx, &win, Scope::Container("r".into()));
    click(cx, &win, PLUS);
    assert_eq!(
        menu_rows(cx, &win),
        ["New Scene", "New Chapter (muted)", "New Arc"]
    );
    choose(cx, &win, "New Chapter (muted)");
    assert!(!naming(cx, &win));
    // The keys pass over it.
    press(cx, &win, "escape");
    click(cx, &win, PLUS);
    press(cx, &win, "down down enter");
    assert!(naming(cx, &win));
    assert_eq!(field_text(cx, &win).as_deref(), Some("New Arc"));
}

#[gpui_kit::test]
async fn esc_after_typing_keeps_the_default_and_does_one_step_only(cx: &mut TestAppContext) {
    let win = open_folder(cx, project()).await;
    let before_tabs = all_tabs(cx, &win);
    right_click(cx, &win, row_id(&Scope::Container("arc_2".into())));
    choose(cx, &win, "New Chapter");
    input(cx, &win, "Typed Then Dropped");
    press(cx, &win, "escape");
    assert!(!naming(cx, &win));
    assert!(!menu_open(cx, &win));
    assert!(tree_focused(cx, &win));
    assert_eq!(all_tabs(cx, &win), before_tabs, "nothing else moved");
    assert!(
        win.view
            .read_with(cx, |main, _| main.tree.filter().is_none())
    );
    let m = manifest(&win);
    let estel_io::manifest::Node::Container(arc) = &m.manuscript[1] else {
        panic!()
    };
    let estel_io::manifest::Node::Container(new) = arc.children.last().unwrap() else {
        panic!()
    };
    assert_eq!(new.title.as_deref(), Some(""));
    assert!(
        !win.folder
            .path()
            .join("manuscript/Vaults/Typed Then Dropped")
            .exists()
    );
    // A scene: "Untitled Scene", never the typed text.
    right_click(cx, &win, row_id(&Scope::Container("ch_3".into())));
    choose(cx, &win, "New Scene");
    input(cx, &win, "Not This");
    press(cx, &win, "escape");
    assert!(
        win.folder
            .path()
            .join("manuscript/Vaults/Ash/Untitled Scene.md")
            .is_file()
    );
    assert!(
        !win.folder
            .path()
            .join("manuscript/Vaults/Ash/Not This.md")
            .exists()
    );
}

/// A chapter of three scenes (10, 50 and 1 words) and another of one.
fn bar_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        ".story/manifest.yaml",
        "title: Bars
manuscript:
  - id: ch_x
    label: Chapter
    title: Ex
    folder: manuscript/X
    children:
      - { id: a, path: manuscript/X/a.md }
      - { id: b, path: manuscript/X/b.md }
      - { id: c, path: manuscript/X/c.md }
  - id: ch_y
    label: Chapter
    title: Wye
    folder: manuscript/Y
    children:
      - { id: d, path: manuscript/Y/d.md }
",
    );
    let body = |n: usize| "word ".repeat(n).trim_end().to_owned();
    write(
        root,
        "manuscript/X/a.md",
        &format!("---\nid: a\ntitle: Alpha\n---\n\n{}\n", body(10)),
    );
    write(
        root,
        "manuscript/X/b.md",
        &format!("---\nid: b\ntitle: Bravo\n---\n\n{}\n", body(50)),
    );
    write(
        root,
        "manuscript/X/c.md",
        "---\nid: c\ntitle: Charlie\n---\n\nhi\n",
    );
    write(
        root,
        "manuscript/Y/d.md",
        &format!("---\nid: d\ntitle: Delta\n---\n\n{}\n", body(5)),
    );
    dir
}

/// Every bar on screen against the scenes' text as it is now.
fn bars_are_right(cx: &mut TestAppContext, win: &Win, case: &str) {
    draw(cx, win);
    let scale = with(cx, win, |window, _| window.scale_factor());
    win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        for row in main.tree.rows() {
            let Scope::Scene(id) = &row.scope else {
                continue;
            };
            let words = |scene: &str| session.scene_words(scene).unwrap_or(0);
            let longest = session
                .outline()
                .group_of(id)
                .iter()
                .map(|scene| words(scene))
                .max()
                .unwrap_or(0);
            assert_eq!(
                main.tree.bar_of(id),
                estel_workspace::tree::scene_bar(words(id), longest, scale),
                "{case}: the bar of {id}"
            );
        }
    });
}

fn focus_shown_page(cx: &mut TestAppContext, win: &Win) {
    with(cx, win, |window, cx| {
        let page = win.view.read(cx).prose().read(cx).focus_handle().clone();
        window.focus(&page, cx);
    });
}

fn open_container_tab(cx: &mut TestAppContext, win: &Win, id: &str) {
    win.view.update_in(
        &mut VisualTestContext::from_window(win.handle, cx),
        |main, window, cx| {
            main.open_scope(
                Scope::Container(id.into()),
                estel_workspace::tabs::Opening::Permanent,
                window,
                cx,
            );
        },
    );
    draw(cx, win);
}

#[gpui_kit::test]
async fn every_bar_on_screen_follows_any_change_of_any_scene_of_its_container(
    cx: &mut TestAppContext,
) {
    // The scene hidden by a filter that shows a sibling, never opened in a
    // tab of its own, edited through its chapter's tab.
    let win = open_folder(cx, bar_project()).await;
    open_container_tab(cx, &win, "ch_x");
    with(cx, &win, |window, cx| {
        let focus = win.view.read(cx).dock_focus().clone();
        window.focus(&focus, cx);
    });
    press(cx, &win, "/");
    input(cx, &win, "Bravo");
    let shown: Vec<String> = rows(cx, &win);
    assert!(!shown.iter().any(|row| row.contains("Alpha")), "{shown:?}");
    assert!(shown.iter().any(|row| row.contains("Bravo")), "{shown:?}");
    focus_shown_page(cx, &win);
    // The caret is at the start of Alpha.
    input(cx, &win, &"more ".repeat(70));
    bars_are_right(cx, &win, "filtered: a hidden scene becomes the longest");
    press(cx, &win, "ctrl-z");
    bars_are_right(cx, &win, "filtered: undo, it stops being the longest");
    press(cx, &win, "ctrl-y");
    bars_are_right(cx, &win, "filtered: redo");
    let clipboard = std::rc::Rc::new(estel_io::clipboard::MemoryClipboard::new());
    clipboard.set_read(estel_io::clipboard::ClipboardRead {
        text: Some(format!(
            "{}\n***\nend of it.",
            "pasted ".repeat(200).trim_end()
        )),
        html: None,
    });
    cx.update(|cx| cx.set_global(estel_ui::ClipboardGlobal(clipboard)));
    press(cx, &win, "ctrl-v");
    bars_are_right(cx, &win, "filtered: a paste");
    with(cx, &win, |window, cx| {
        window.click(("toast-link", 0usize), cx)
    });
    bars_are_right(cx, &win, "filtered: the toast makes a scene break");

    // The scene edited from the other pane, every scene showing.
    let win = open_folder(cx, bar_project()).await;
    open_container_tab(cx, &win, "ch_x");
    click(cx, &win, estel_ui::tab_strip::numbered("split-pane", 0));
    assert_eq!(
        win.view
            .read_with(cx, |main, _| main.panes.workspace.active_pane()),
        1
    );
    focus_shown_page(cx, &win);
    input(cx, &win, &"more ".repeat(70));
    bars_are_right(cx, &win, "other pane: becomes the longest");
    press(cx, &win, "ctrl-z");
    bars_are_right(cx, &win, "other pane: undo");
    // To the end of the page: the end of Charlie, one word.
    press(cx, &win, "ctrl-end ctrl-end");
    press(cx, &win, "backspace backspace");
    bars_are_right(cx, &win, "other pane: a scene becomes empty");
    assert_eq!(
        win.view.read_with(cx, |main, _| main.tree.bar_of("c")),
        None
    );
    input(cx, &win, "x");
    bars_are_right(cx, &win, "other pane: a scene gets its first word");
    assert!(
        win.view
            .read_with(cx, |main, _| main.tree.bar_of("c"))
            .is_some()
    );
    press(cx, &win, "ctrl-y");
    bars_are_right(cx, &win, "other pane: redo");
}

/// The ink the text of the field carried by `id` was last laid out in.
#[cfg(feature = "driver")]
fn seen_ink(cx: &mut TestAppContext, win: &Win, id: &'static str) -> Option<Hsla> {
    draw(cx, win);
    cx.update(|cx| {
        cx.global::<estel_ui::kit::field::SeenInks>()
            .0
            .borrow()
            .get(id)
            .copied()
    })
}

#[cfg(feature = "driver")]
#[gpui_kit::test]
async fn every_text_field_draws_its_text_in_the_primary_ink_in_every_theme(
    cx: &mut TestAppContext,
) {
    let win = open_folder(cx, project()).await;
    for theme in ThemeName::ALL {
        cx.update(|cx| cx.set_global(estel_ui::kit::field::SeenInks::default()));
        with(cx, &win, |window, cx| {
            window.dispatch_action(Box::new(estel_ui::SetTheme(theme)), cx);
        });
        let primary = Hsla::from(Theme::new(theme).color(Token::TextPrimary).rgba());
        // The filter field.
        focus_row_of(cx, &win, Scope::Scene("s2".into()));
        press(cx, &win, "/");
        assert_eq!(
            seen_ink(cx, &win, "tree-filter-text"),
            Some(primary),
            "the filter in {theme:?}"
        );
        press(cx, &win, "escape");
        // The name field of a new row.
        focus_row_of(cx, &win, Scope::Scene("s2".into()));
        click(cx, &win, PLUS);
        choose(cx, &win, "New Scene");
        assert!(naming(cx, &win));
        assert_eq!(
            seen_ink(cx, &win, "tree-name-text"),
            Some(primary),
            "the name field in {theme:?}"
        );
        press(cx, &win, "escape");
        // The day-label picker's field.
        click(cx, &win, row_id(&Scope::Scene("s2".into())));
        click(cx, &win, "chronology-pill");
        assert!(rect_of(cx, &win, "chronology-picker").is_some());
        assert_eq!(
            seen_ink(cx, &win, "chronology-text"),
            Some(primary),
            "the picker in {theme:?}"
        );
        press(cx, &win, "escape");
    }
}
