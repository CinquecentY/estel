//! Tabs and panes in the window: the strip, the split, the keys and the menu
//! of a tab, two views of one document, and what the project keeps of them.

use estel_ui::theme::{Theme, ThemeName, Token};
use estel_ui::{MainWindow, SetTheme, open_main_window};
use estel_workspace::WorkspaceSession;
use estel_workspace::outline::Scope;
use estel_workspace::shell::{Rect, Split};
use estel_workspace::tabs::{Opening, TabId};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Entity, Hsla, Modifiers, Role, ScrollDelta,
    TestAppContext, VisualTestContext, fill, point, px, size,
};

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

fn write(root: &std::path::Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A project of two chapters; `session` is written as its `workspace.json`
/// when given.
fn project(session: Option<&str>) -> tempfile::TempDir {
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
    if let Some(text) = session {
        write(root, ".story/workspace.json", text);
    }
    dir
}

/// A session of one pane with the scene tabs `ids` (each `s1`, `s2`, …),
/// the last active, the left dock closed.
fn scene_tabs(ids: &[&str]) -> String {
    let tabs: Vec<String> = ids
        .iter()
        .map(|id| format!(r#"{{ "kind": "scene", "id": "{id}", "preview": false }}"#))
        .collect();
    format!(
        r#"{{ "panes": [ {{ "tabs": [ {} ], "active": {}, "recent": [] }} ],
             "active_pane": 0, "left_dock": {{ "open": false, "width": 244 }} }}"#,
        tabs.join(", "),
        ids.len() - 1
    )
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
    resize(cx, &win, 1440.0, 900.0);
    win
}

async fn open(cx: &mut TestAppContext, session: Option<&str>) -> Win {
    open_folder(cx, project(session)).await
}

fn resize(cx: &mut TestAppContext, win: &Win, width: f32, height: f32) {
    VisualTestContext::from_window(win.handle, cx).simulate_resize(size(px(width), px(height)));
    draw(cx, win);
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

/// The scopes of each pane and its active tab.
fn panes(cx: &mut TestAppContext, win: &Win) -> Vec<(Vec<Scope>, Option<usize>)> {
    win.view.read_with(cx, |main, _| {
        main.panes
            .workspace
            .panes()
            .iter()
            .map(|pane| {
                (
                    pane.tabs().iter().map(|tab| tab.scope.clone()).collect(),
                    pane.active(),
                )
            })
            .collect()
    })
}

fn scene(id: &str) -> Scope {
    Scope::Scene(id.into())
}

fn tab_id(cx: &mut TestAppContext, win: &Win, pane: usize, index: usize) -> TabId {
    win.view.read_with(cx, |main, _| {
        main.panes.workspace.panes()[pane].tabs()[index].id
    })
}

fn tab_element(id: TabId) -> gpui_kit::ElementId {
    ("tab", id.0 as usize).into()
}

/// The text of the rows of the page shown in `pane`.
fn rows(cx: &mut TestAppContext, win: &Win, pane: usize) -> String {
    win.view.read_with(cx, |main, cx| {
        main.panes
            .shown(pane)
            .map(|page| page.read(cx).rows_text())
            .unwrap_or_default()
    })
}

/// Gives the page shown in `pane` the focus.
fn focus_pane_page(cx: &mut TestAppContext, win: &Win, pane: usize) {
    with(cx, win, |window, cx| {
        let focus = win
            .view
            .read(cx)
            .panes
            .shown(pane)
            .unwrap()
            .read(cx)
            .focus_handle()
            .clone();
        window.focus(&focus, cx);
    });
}

fn type_in(cx: &mut TestAppContext, win: &Win, pane: usize, text: &str) {
    let page = win
        .view
        .read_with(cx, |main, _| main.panes.shown(pane).unwrap().clone());
    page.update(cx, |page, cx| page.type_text(text, cx));
    cx.run_until_parked();
    draw(cx, win);
}

fn colour(theme: ThemeName, token: Token) -> Hsla {
    Hsla::from(Theme::new(theme).color(token).rgba())
}

fn painted_over(cx: &mut TestAppContext, win: &Win, rect: Rect, colour: Hsla) -> bool {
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
async fn a_new_project_shows_one_pane_with_the_full_manuscript_under_a_34_px_strip(
    cx: &mut TestAppContext,
) {
    let win = open(cx, None).await;
    assert_eq!(panes(cx, &win), [(vec![Scope::Manuscript], Some(0))]);
    for theme in ThemeName::ALL {
        cx.dispatch_action(win.handle, SetTheme(theme));
        let strip = rect_of(cx, &win, "tab-strip").expect("a strip");
        assert_eq!(strip.height, 34.0, "{theme:?}");
        assert_eq!(strip.y, 36.0);
        let id = tab_id(cx, &win, 0, 0);
        let tab = rect_of(cx, &win, tab_element(id)).expect("a tab");
        assert_eq!(tab.height, 34.0);
        // The active tab: the canvas behind it and the accent bar on top.
        assert!(
            painted_over(cx, &win, tab, colour(theme, Token::BgCanvas)),
            "{theme:?}"
        );
        assert!(painted_over(
            cx,
            &win,
            // Inside the tab's hairline on its right.
            Rect::new(tab.x, tab.y, tab.width - 1.0, 2.0),
            colour(theme, Token::AccentPrimary)
        ));
        assert!(painted_over(
            cx,
            &win,
            strip,
            colour(theme, Token::BgSidebar)
        ));
    }
    with(cx, &win, |window, _| {
        let id = window.find("tab-strip");
        assert_eq!(id.role(), Some(Role::TabList));
        let split = window.find("split-pane");
        assert_eq!(split.role(), Some(Role::Button));
        assert_eq!(split.label(), Some("Split Pane"));
    });
    let id = tab_id(cx, &win, 0, 0);
    with(cx, &win, |window, _| {
        let tab = window.find(tab_element(id));
        assert_eq!(tab.role(), Some(Role::Tab));
        assert_eq!(tab.label(), Some("Full Manuscript"));
    });
}

#[gpui_kit::test]
async fn tabs_are_called_by_the_reading_orders_labels_and_an_untitled_file_by_its_name(
    cx: &mut TestAppContext,
) {
    let win = open(
        cx,
        Some(
            r#"{ "panes": [ { "tabs": [ {"kind":"container","id":"ch_1"}, {"kind":"container","id":"ch_2"},
                 {"kind":"scene","id":"s1"}, {"kind":"scene","id":"s2"} ], "active": 0, "recent": [0] } ] }"#,
        ),
    )
    .await;
    let labels: Vec<String> = (0..4)
        .map(|index| {
            let id = tab_id(cx, &win, 0, index);
            with(cx, &win, |window, _| {
                window
                    .find(tab_element(id))
                    .label()
                    .unwrap_or_default()
                    .to_owned()
            })
        })
        .collect();
    assert_eq!(
        labels,
        [
            "Chapter 1: The Gate",
            "Chapter 2",
            "01. Inside the Vault",
            // No title in the file yet: its name without the extension.
            "02. b"
        ]
    );
    // A chapter's tab shows that chapter's scenes; a scene's tab one scene.
    assert!(rows(cx, &win, 0).contains("Alpha.") && rows(cx, &win, 0).contains("Beta."));
    assert!(!rows(cx, &win, 0).contains("Gamma."));
}

#[gpui_kit::test]
async fn split_pane_opens_the_scope_permanent_beside_and_never_a_third_pane(
    cx: &mut TestAppContext,
) {
    let win = open(cx, None).await;
    with(cx, &win, |window, cx| window.click("split-pane", cx));
    assert_eq!(
        panes(cx, &win),
        [
            (vec![Scope::Manuscript], Some(0)),
            (vec![Scope::Manuscript], Some(0))
        ]
    );
    let layout = win.view.read_with(cx, |main, _| main.layout().clone());
    assert_eq!(layout.split, Split::SideBySide);
    assert!(rect_of(cx, &win, "tab-strip-2").is_some());
    // The focus is in pane 2's page.
    let in_second = with(cx, &win, |window, cx| {
        let main = win.view.read(cx);
        main.panes
            .shown(1)
            .unwrap()
            .read(cx)
            .focus_handle()
            .is_focused(window)
    });
    assert!(in_second);
    // Again, from either pane: still two panes, the tab there focused.
    with(cx, &win, |window, cx| window.click("split-pane", cx));
    with(cx, &win, |window, cx| window.click("split-pane-2", cx));
    assert_eq!(panes(cx, &win).len(), 2);
    assert_eq!(panes(cx, &win)[1].0.len(), 1);
    // The hairline between them.
    let second = layout.panes[1];
    assert!(painted_over(
        cx,
        &win,
        Rect::new(second.x, second.y, 1.0, second.height),
        colour(ThemeName::SlateDark, Token::BorderSubtle)
    ));
}

#[gpui_kit::test]
async fn the_panes_stack_when_each_would_be_under_480_px_and_stand_side_by_side_again(
    cx: &mut TestAppContext,
) {
    let win = open(cx, None).await;
    with(cx, &win, |window, cx| window.click("split-pane", cx));
    // The smallest window, with the left dock open as a new project has it.
    resize(cx, &win, 1024.0, 680.0);
    let layout = win.view.read_with(cx, |main, _| main.layout().clone());
    assert_eq!(layout.split, Split::Stacked);
    let (top, bottom) = (
        rect_of(cx, &win, "pane").unwrap(),
        rect_of(cx, &win, "pane-2").unwrap(),
    );
    assert_eq!(top.x, bottom.x);
    assert_eq!(top.bottom(), bottom.y);
    assert_eq!(rect_of(cx, &win, "tab-strip-2").unwrap().height, 34.0);
    // Wide again: side by side, each at least 480 px.
    resize(cx, &win, 1440.0, 900.0);
    let layout = win.view.read_with(cx, |main, _| main.layout().clone());
    assert_eq!(layout.split, Split::SideBySide);
    assert!(layout.panes.iter().all(|pane| pane.width >= 480.0));
    // Without the dock: stacked exactly when each pane would be under 480 px.
    press(cx, &win, "ctrl-k b");
    let space = 40.0 + 2.0 * 480.0;
    resize(cx, &win, space - 1.0, 900.0);
    let layout = win.view.read_with(cx, |main, _| main.layout().clone());
    assert_eq!(layout.split, Split::Stacked);
    resize(cx, &win, space, 900.0);
    let layout = win.view.read_with(cx, |main, _| main.layout().clone());
    assert_eq!(layout.split, Split::SideBySide);
}

#[gpui_kit::test]
async fn typing_in_one_pane_shows_in_the_other_and_undo_in_either_takes_it_back_in_both(
    cx: &mut TestAppContext,
) {
    let win = open(cx, Some(&scene_tabs(&["s1"]))).await;
    with(cx, &win, |window, cx| window.click("split-pane", cx));
    focus_pane_page(cx, &win, 0);
    press(cx, &win, "end");
    type_in(cx, &win, 0, " Hello");
    assert!(rows(cx, &win, 0).contains("Alpha. Hello"));
    assert!(
        rows(cx, &win, 1).contains("Alpha. Hello"),
        "the other pane at once"
    );
    // Undo in pane 2 takes back the edit made in pane 1, in both.
    focus_pane_page(cx, &win, 1);
    press(cx, &win, "ctrl-z");
    assert_eq!(text_of(cx, &win, "s1"), "Alpha.");
    assert!(!rows(cx, &win, 0).contains("Hello"));
    assert!(!rows(cx, &win, 1).contains("Hello"));
    // Redo in pane 1 brings it back in both.
    focus_pane_page(cx, &win, 0);
    press(cx, &win, "ctrl-y");
    assert!(rows(cx, &win, 1).contains("Alpha. Hello"));
    // A new edit after an undo empties the redo list.
    press(cx, &win, "ctrl-z");
    type_in(cx, &win, 1, "!");
    press(cx, &win, "ctrl-y");
    assert!(!text_of(cx, &win, "s1").contains("Hello"));
    // Each pane keeps its own caret.
    let (one, two) = win.view.read_with(cx, |main, cx| {
        (
            main.panes.shown(0).unwrap().read(cx).selection(),
            main.panes.shown(1).unwrap().read(cx).selection(),
        )
    });
    assert_ne!(one, two);
}

#[gpui_kit::test]
async fn a_scene_tab_undoes_only_its_scene_beside_a_chapter_tab(cx: &mut TestAppContext) {
    let win = open(
        cx,
        Some(
            r#"{ "panes": [ { "tabs": [ {"kind":"scene","id":"s1"} ] },
                            { "tabs": [ {"kind":"container","id":"ch_1"} ] } ], "active_pane": 0 }"#,
        ),
    )
    .await;
    type_in(cx, &win, 0, "x");
    // The chapter's page edits the other scene, later.
    let page = win
        .view
        .read_with(cx, |main, _| main.panes.shown(1).unwrap().clone());
    page.update(cx, |page, cx| {
        // The second press goes to the page's end, in the second scene.
        page.move_caret(estel_ui::prose::nav::Step::SceneOrPageEnd, false, cx);
        page.move_caret(estel_ui::prose::nav::Step::SceneOrPageEnd, false, cx);
        page.type_text("y", cx);
    });
    draw(cx, &win);
    assert!(text_of(cx, &win, "s2").ends_with('y'));
    focus_pane_page(cx, &win, 0);
    press(cx, &win, "ctrl-z");
    assert!(
        !text_of(cx, &win, "s1").contains('x'),
        "the scene tab took back its own"
    );
    assert!(
        text_of(cx, &win, "s2").ends_with('y'),
        "and left the newer edit"
    );
}

#[gpui_kit::test]
async fn ctrl_w_a_middle_click_and_the_close_mark_each_close_a_tab_and_keep_its_text(
    cx: &mut TestAppContext,
) {
    let win = open(cx, Some(&scene_tabs(&["s1", "s2", "s3"]))).await;
    type_in(cx, &win, 0, " typed");
    press(cx, &win, "ctrl-w");
    assert_eq!(panes(cx, &win)[0].0, [scene("s1"), scene("s2")]);
    // Unsaved text stays in the document for the autosave.
    assert!(text_of(cx, &win, "s3").contains("typed"));
    assert!(
        win.view
            .read_with(cx, |main, cx| main.session().read(cx).any_dirty())
    );
    let first = tab_id(cx, &win, 0, 0);
    with(cx, &win, |window, cx| {
        window.click_with_options(
            tab_element(first),
            gpui_kit::test::ClickOptions::new().with_button(gpui_kit::MouseButton::Middle),
            cx,
        )
    });
    assert_eq!(panes(cx, &win)[0].0, [scene("s2")]);
    let last = tab_id(cx, &win, 0, 0);
    with(cx, &win, |window, cx| {
        window.click(("tab-close", last.0 as usize), cx)
    });
    assert_eq!(panes(cx, &win), [(vec![], None)]);
    const SAYS: &str = "No tab open · Press Ctrl+P to jump to a scene";
    with(cx, &win, |window, _| {
        let empty = window.find("empty-pane");
        assert_eq!(empty.label(), Some(SAYS));
        assert!(window.try_find("split-pane").is_none());
    });
    // The keys do nothing there.
    press(cx, &win, "ctrl-w ctrl-tab ctrl-pagedown ctrl-2");
    assert_eq!(panes(cx, &win), [(vec![], None)]);
    // Closing the window still saves the typed text.
    let closes = VisualTestContext::from_window(win.handle, cx).simulate_close();
    assert!(closes);
    let file = std::fs::read_to_string(win.folder.path().join("manuscript/Two/c.md")).unwrap();
    assert!(file.contains("typed"), "{file}");
}

#[gpui_kit::test]
async fn closing_the_active_tab_activates_its_right_neighbour(cx: &mut TestAppContext) {
    let win = open(cx, Some(&scene_tabs(&["s1", "s2", "s3"]))).await;
    let middle = tab_id(cx, &win, 0, 1);
    with(cx, &win, |window, cx| window.click(tab_element(middle), cx));
    press(cx, &win, "ctrl-w");
    assert_eq!(panes(cx, &win), [(vec![scene("s1"), scene("s3")], Some(1))]);
}

#[gpui_kit::test]
async fn ctrl_tab_walks_the_last_used_order_and_ctrl_page_keys_the_strip_order(
    cx: &mut TestAppContext,
) {
    let win = open(cx, Some(&scene_tabs(&["s1", "s2", "s3"]))).await;
    // Used in the order s1, s3, s2.
    for index in [0, 2, 1] {
        let id = tab_id(cx, &win, 0, index);
        with(cx, &win, |window, cx| window.click(tab_element(id), cx));
    }
    press(cx, &win, "ctrl-tab");
    assert_eq!(panes(cx, &win)[0].1, Some(2), "the last used before");
    press(cx, &win, "ctrl-tab");
    assert_eq!(panes(cx, &win)[0].1, Some(0));
    // Letting go of Ctrl ends the walk; s1 is now the latest.
    VisualTestContext::from_window(win.handle, cx).simulate_modifiers_change(Modifiers::none());
    press(cx, &win, "ctrl-tab");
    assert_eq!(panes(cx, &win)[0].1, Some(1));
    VisualTestContext::from_window(win.handle, cx).simulate_modifiers_change(Modifiers::none());
    press(cx, &win, "ctrl-shift-tab");
    assert_eq!(panes(cx, &win)[0].1, Some(2));
    VisualTestContext::from_window(win.handle, cx).simulate_modifiers_change(Modifiers::none());
    // Strip order, round the end.
    press(cx, &win, "ctrl-pagedown");
    assert_eq!(panes(cx, &win)[0].1, Some(0));
    press(cx, &win, "ctrl-pageup");
    assert_eq!(panes(cx, &win)[0].1, Some(2));
    press(cx, &win, "ctrl-pageup");
    assert_eq!(panes(cx, &win)[0].1, Some(1));
}

#[gpui_kit::test]
async fn ctrl_1_and_ctrl_2_move_the_focus_between_the_panes(cx: &mut TestAppContext) {
    let win = open(cx, None).await;
    press(cx, &win, "ctrl-2");
    assert_eq!(
        win.view
            .read_with(cx, |m, _| m.panes.workspace.active_pane()),
        0
    );
    with(cx, &win, |window, cx| window.click("split-pane", cx));
    let focused = |cx: &mut TestAppContext, pane: usize| {
        with(cx, &win, |window, cx| {
            let main = win.view.read(cx);
            main.panes
                .shown(pane)
                .unwrap()
                .read(cx)
                .focus_handle()
                .is_focused(window)
        })
    };
    press(cx, &win, "ctrl-1");
    assert!(focused(cx, 0));
    press(cx, &win, "ctrl-2");
    assert!(focused(cx, 1));
    assert_eq!(
        win.view
            .read_with(cx, |m, _| m.panes.workspace.active_pane()),
        1
    );
}

/// The labels of the open menu's rows, with whether each is muted.
fn menu_rows(cx: &mut TestAppContext, win: &Win) -> Vec<String> {
    use estel_ui::keymap::{MenuPiece, Platform};
    win.view.read_with(cx, |main, cx| {
        let menu = main.overlays.menu.as_ref().expect("a menu").view.read(cx);
        menu.entries()
            .iter()
            .map(|entry| match entry {
                estel_ui::kit::menu::MenuEntry::Item(item) => {
                    let shortcut = item
                        .shortcut
                        .map(|s| {
                            let shown = estel_ui::keymap::shown(s, Platform::WindowsLinux);
                            let text: String = shown
                                .menu
                                .iter()
                                .filter_map(|piece| match piece {
                                    MenuPiece::Text(text) => Some(text.as_str()),
                                    MenuPiece::Icon(_) => None,
                                })
                                .collect();
                            format!(" [{text}]")
                        })
                        .unwrap_or_default();
                    let muted = if item.muted { " (muted)" } else { "" };
                    format!("{}{shortcut}{muted}", item.label)
                }
                estel_ui::kit::menu::MenuEntry::Separator
                | estel_ui::kit::menu::MenuEntry::Heading(_) => "---".to_owned(),
            })
            .collect()
    })
}

fn choose(cx: &mut TestAppContext, win: &Win, row: usize) {
    with(cx, win, |window, cx| window.click(("menu-row", row), cx));
    cx.run_until_parked();
    draw(cx, win);
}

#[gpui_kit::test]
async fn the_tab_menu_has_its_rows_and_each_does_what_it_says(cx: &mut TestAppContext) {
    let win = open(
        cx,
        Some(
            r#"{ "panes": [ { "tabs": [ {"kind":"scene","id":"s1"}, {"kind":"scene","id":"s2","preview":true},
                 {"kind":"scene","id":"s3"} ], "active": 0 } ] }"#,
        ),
    )
    .await;
    let preview = tab_id(cx, &win, 0, 1);
    with(cx, &win, |window, cx| {
        window.right_click(tab_element(preview), cx)
    });
    assert_eq!(
        menu_rows(cx, &win),
        [
            "Keep Open",
            "Open in Other Pane",
            "Move to Other Pane",
            "---",
            "Close [Ctrl+W]",
            "Close Others",
            "Close to the Right"
        ]
    );
    choose(cx, &win, 0);
    assert!(
        !win.view
            .read_with(cx, |m, _| m.panes.workspace.panes()[0].tabs()[1].preview)
    );
    // A permanent tab has no Keep Open.
    with(cx, &win, |window, cx| {
        window.right_click(tab_element(preview), cx)
    });
    assert_eq!(menu_rows(cx, &win)[0], "Open in Other Pane");
    choose(cx, &win, 0);
    assert_eq!(panes(cx, &win)[1], (vec![scene("s2")], Some(0)));
    assert_eq!(
        win.view
            .read_with(cx, |m, _| m.panes.workspace.active_pane()),
        1
    );
    // Move to Other Pane: pane 2 shows s2 already, so the source closes.
    with(cx, &win, |window, cx| {
        window.right_click(tab_element(preview), cx)
    });
    choose(cx, &win, 1);
    assert_eq!(panes(cx, &win)[0].0, [scene("s1"), scene("s3")]);
    // Close to the Right of the first tab, then Close Others is muted.
    let first = tab_id(cx, &win, 0, 0);
    with(cx, &win, |window, cx| {
        window.right_click(tab_element(first), cx)
    });
    choose(cx, &win, 5);
    assert_eq!(panes(cx, &win)[0].0, [scene("s1")]);
    with(cx, &win, |window, cx| {
        window.right_click(tab_element(first), cx)
    });
    let rows = menu_rows(cx, &win);
    assert_eq!(rows[4], "Close Others (muted)");
    assert_eq!(rows[5], "Close to the Right (muted)");
    choose(cx, &win, 4);
    // A muted row does nothing and leaves the menu open.
    assert!(win.view.read_with(cx, |m, _| m.overlays.menu.is_some()));
    press(cx, &win, "escape");
    assert!(win.view.read_with(cx, |m, _| m.overlays.menu.is_none()));
    // Close.
    with(cx, &win, |window, cx| {
        window.right_click(tab_element(first), cx)
    });
    choose(cx, &win, 3);
    assert_eq!(panes(cx, &win)[0], (vec![], None));
}

#[gpui_kit::test]
async fn the_strip_is_one_f6_stop_whose_keys_reach_every_tab_and_open_its_menu(
    cx: &mut TestAppContext,
) {
    let win = open(cx, Some(&scene_tabs(&["s1", "s2", "s3"]))).await;
    focus_pane_page(cx, &win, 0);
    press(cx, &win, "f6 f6");
    let focused_tab = |cx: &mut TestAppContext| {
        with(cx, &win, |window, cx| {
            let main = win.view.read(cx);
            main.panes.workspace.panes()[0]
                .tabs()
                .iter()
                .position(|tab| main.panes.tab_focus(tab.id).unwrap().is_focused(window))
        })
    };
    // Rail, then the strip on its active tab (the dock is closed).
    assert_eq!(focused_tab(cx), Some(2));
    press(cx, &win, "home");
    assert_eq!(focused_tab(cx), Some(0));
    press(cx, &win, "right");
    assert_eq!(focused_tab(cx), Some(1));
    press(cx, &win, "shift-f10");
    assert_eq!(menu_rows(cx, &win)[0], "Open in Other Pane");
    // Esc gives the focus back to the tab.
    press(cx, &win, "escape");
    assert_eq!(focused_tab(cx), Some(1));
    press(cx, &win, "enter");
    assert_eq!(panes(cx, &win)[0].1, Some(1));
    let page_focused = with(cx, &win, |window, cx| {
        win.view
            .read(cx)
            .prose()
            .read(cx)
            .focus_handle()
            .is_focused(window)
    });
    assert!(page_focused, "Enter gives the page the focus");
}

#[gpui_kit::test]
async fn a_preview_tab_stays_after_an_edit_through_it_but_not_after_one_from_elsewhere(
    cx: &mut TestAppContext,
) {
    let win = open(
        cx,
        Some(
            r#"{ "panes": [ { "tabs": [ {"kind":"scene","id":"s1","preview":true} ] },
                            { "tabs": [ {"kind":"scene","id":"s1"} ] } ], "active_pane": 1 }"#,
        ),
    )
    .await;
    let preview = |cx: &mut TestAppContext| {
        win.view
            .read_with(cx, |m, _| m.panes.workspace.panes()[0].tabs()[0].preview)
    };
    type_in(cx, &win, 1, "x");
    assert!(
        preview(cx),
        "an edit from the other pane leaves the preview"
    );
    // A caret move through it does not keep it either.
    focus_pane_page(cx, &win, 0);
    press(cx, &win, "end");
    assert!(preview(cx));
    type_in(cx, &win, 0, "y");
    assert!(!preview(cx), "typing in it keeps it");
}

#[gpui_kit::test]
async fn a_double_click_on_a_preview_tab_keeps_it_open(cx: &mut TestAppContext) {
    let win = open(
        cx,
        Some(r#"{ "panes": [ { "tabs": [ {"kind":"scene","id":"s1","preview":true} ] } ] }"#),
    )
    .await;
    let id = tab_id(cx, &win, 0, 0);
    with(cx, &win, |window, cx| {
        window.double_click(tab_element(id), cx)
    });
    assert!(
        !win.view
            .read_with(cx, |m, _| m.panes.workspace.panes()[0].tabs()[0].preview)
    );
}

#[gpui_kit::test]
async fn thirty_tabs_keep_the_strip_34_px_and_scroll_sideways(cx: &mut TestAppContext) {
    let ids: Vec<String> = (0..30)
        .map(|n| ["s1", "s2", "s3"][n % 3].to_owned())
        .collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let win = open(cx, Some(&scene_tabs(&refs))).await;
    assert_eq!(panes(cx, &win)[0].0.len(), 30);
    for theme in ThemeName::ALL {
        cx.dispatch_action(win.handle, SetTheme(theme));
        assert_eq!(rect_of(cx, &win, "tab-strip").unwrap().height, 34.0);
    }
    let strip = rect_of(cx, &win, "tabs").unwrap();
    // The active tab, the last, is brought into view.
    let last = tab_id(cx, &win, 0, 29);
    let tab = rect_of(cx, &win, tab_element(last)).unwrap();
    assert!(
        tab.x >= strip.x - 0.5 && tab.right() <= strip.right() + 0.5,
        "{tab:?} in {strip:?}"
    );
    let offset = |cx: &mut TestAppContext| {
        win.view
            .read_with(cx, |main, _| f32::from(main.panes.scroll[0].offset().x))
    };
    let before = offset(cx);
    assert!(before < 0.0, "the first tabs are scrolled out");
    // The wheel moves the tabs sideways.
    with(cx, &win, |window, cx| {
        window.scroll("tabs", ScrollDelta::Pixels(point(px(0.0), px(400.0))), cx)
    });
    let after = offset(cx);
    assert!(after > before, "{before} then {after}");
    // Every tab drawn is one line, at most 240 px wide.
    for index in 0..30 {
        let id = tab_id(cx, &win, 0, index);
        if let Some(tab) = rect_of(cx, &win, tab_element(id)) {
            assert!(tab.width <= 240.0 && tab.height == 34.0);
        }
    }
}

#[gpui_kit::test]
async fn the_whole_active_tab_close_mark_included_is_brought_into_a_narrow_strip(
    cx: &mut TestAppContext,
) {
    let folder = project(None);
    write(
        folder.path(),
        "manuscript/Two/c.md",
        "---\nid: s3\ntitle: A Very Long Title That Runs Well Past The Widest Tab Allowed\n---\n\nGamma.\n",
    );
    let session = r#"{ "panes": [ { "tabs": [ {"kind":"scene","id":"s1"}, {"kind":"scene","id":"s2"},
            {"kind":"manuscript"}, {"kind":"container","id":"ch_2","preview":true} ], "active": 3 },
            { "tabs": [ {"kind":"scene","id":"s1"} ] } ],
         "active_pane": 0, "left_dock": { "open": true, "width": 244 } }"#;
    write(folder.path(), ".story/workspace.json", session);
    let win = open_folder(cx, folder).await;
    let in_view = |cx: &mut TestAppContext, width: f32| {
        let strip = rect_of(cx, &win, "tabs").unwrap();
        let last = tab_id(cx, &win, 0, 3);
        let close = rect_of(cx, &win, ("tab-close", last.0 as usize)).unwrap();
        assert!(
            close.x >= strip.x - 0.5 && close.right() <= strip.right() + 0.5,
            "{width}: {close:?} in {strip:?}"
        );
    };
    for width in [1440.0, 1380.0, 1500.0] {
        resize(cx, &win, width, 900.0);
        in_view(cx, width);
    }
    // The short preview gives way to a long one in its place.
    cx.update_window(win.handle, |_, window, cx| {
        win.view.update(cx, |main, cx| {
            main.open_scope(scene("s3"), Opening::Preview, window, cx);
        });
    })
    .unwrap();
    for _ in 0..4 {
        draw(cx, &win);
    }
    in_view(cx, 1500.0);
}

#[gpui_kit::test]
async fn closing_pane_twos_last_tab_leaves_one_full_width_pane(cx: &mut TestAppContext) {
    let win = open(cx, None).await;
    let full = rect_of(cx, &win, "pane").unwrap();
    with(cx, &win, |window, cx| window.click("split-pane", cx));
    press(cx, &win, "ctrl-w");
    assert_eq!(panes(cx, &win).len(), 1);
    assert_eq!(rect_of(cx, &win, "pane").unwrap(), full);
    assert!(rect_of(cx, &win, "pane-2").is_none());
}

#[gpui_kit::test]
async fn the_tabs_come_back_as_they_were_left_and_gone_ones_are_skipped(cx: &mut TestAppContext) {
    let win = open(cx, None).await;
    let opened = cx.update_window(win.handle, |_, window, cx| {
        win.view.update(cx, |main, cx| {
            main.open_scope(scene("s2"), Opening::Permanent, window, cx);
            main.open_scope(
                Scope::Container("ch_2".into()),
                Opening::Preview,
                window,
                cx,
            );
        });
    });
    opened.unwrap();
    with(cx, &win, |window, cx| window.click("split-pane", cx));
    type_in(cx, &win, 1, "Z");
    let before = panes(cx, &win);
    let closes = VisualTestContext::from_window(win.handle, cx).simulate_close();
    assert!(closes);
    let text = std::fs::read_to_string(win.folder.path().join(".story/workspace.json")).unwrap();
    assert!(
        text.contains("\"kind\": \"container\"") && text.contains("\"preview\": true"),
        "{text}"
    );
    assert!(!text.contains("version"));
    let folder = win.folder;
    drop(win.view);
    // Reopened: the same tabs, panes and active tabs.
    let again = open_folder(cx, folder).await;
    assert_eq!(panes(cx, &again), before);
    // A scene whose file is gone: its tab is skipped, the others open.
    let closes = VisualTestContext::from_window(again.handle, cx).simulate_close();
    assert!(closes);
    std::fs::remove_file(again.folder.path().join("manuscript/One/b.md")).unwrap();
    let folder = again.folder;
    let third = open_folder(cx, folder).await;
    let left = panes(cx, &third);
    assert!(!left.iter().any(|(scopes, _)| scopes.contains(&scene("s2"))));
    assert!(left[0].0.contains(&Scope::Manuscript));
}

#[gpui_kit::test]
async fn a_session_file_that_cannot_be_read_opens_the_default_tabs(cx: &mut TestAppContext) {
    let win = open(cx, Some("{ \"panes\": [ broken")).await;
    assert_eq!(panes(cx, &win), [(vec![Scope::Manuscript], Some(0))]);
    assert!(rows(cx, &win, 0).contains("Alpha."));
}

#[gpui_kit::test]
async fn a_tab_shows_no_status_mark_when_its_scene_is_changed(cx: &mut TestAppContext) {
    let win = open(cx, Some(&scene_tabs(&["s1"]))).await;
    let id = tab_id(cx, &win, 0, 0);
    let tab = rect_of(cx, &win, tab_element(id)).unwrap();
    let count = |cx: &mut TestAppContext| {
        with(cx, &win, |window, _| {
            let scale = window.scale_factor();
            window
                .painted_quads()
                .iter()
                .filter(|q| {
                    let b = q.bounds;
                    b.origin.x.0 / scale >= tab.x
                        && b.origin.x.0 / scale < tab.right()
                        && b.origin.y.0 / scale >= tab.y
                        && b.origin.y.0 / scale < tab.bottom()
                })
                .count()
        })
    };
    let clean = count(cx);
    type_in(cx, &win, 0, "x");
    assert!(
        win.view
            .read_with(cx, |main, cx| main.session().read(cx).any_dirty())
    );
    assert_eq!(
        count(cx),
        clean,
        "nothing more is drawn on a changed scene's tab"
    );
    with(cx, &win, |window, _| {
        assert_eq!(
            window.find(tab_element(id)).label(),
            Some("01. Inside the Vault")
        );
    });
}

#[gpui_kit::test]
async fn a_hidden_tab_holds_no_timer_and_draws_nothing(cx: &mut TestAppContext) {
    let win = open(cx, Some(&scene_tabs(&["s1", "s2"]))).await;
    with(cx, &win, |window, cx| {
        window.activate_window();
        let _ = cx;
    });
    focus_pane_page(cx, &win, 0);
    draw(cx, &win);
    let shown = win
        .view
        .read_with(cx, |main, _| main.panes.shown(0).unwrap().clone());
    let first = tab_id(cx, &win, 0, 0);
    with(cx, &win, |window, cx| window.click(tab_element(first), cx));
    // The page that is hidden now has no blink and is laid out no more.
    let (shown_caret, made) =
        shown.read_with(cx, |page, _| (page.caret_shown(), page.layouts_made()));
    assert!(!shown_caret);
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(5));
    draw(cx, &win);
    assert_eq!(shown.read_with(cx, |page, _| page.layouts_made()), made);
    assert!(!shown.read_with(cx, |page, _| page.caret_shown()));
}

/// A small seeded generator, the same run every time.
struct Lcg(u64);

impl Lcg {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

/// The scene's file as a save would write it.
fn bytes_of(cx: &mut TestAppContext, win: &Win, scene_id: &str) -> String {
    win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let doc = session.docs_of(&scene(scene_id))[0];
        session.store().get(doc).unwrap().doc.to_markdown().unwrap()
    })
}

/// A caret as one offset into the scene's text, its blocks joined by one
/// line break.
fn flat(cx: &mut TestAppContext, win: &Win, pane: usize) -> usize {
    let (block, byte) = caret_of(cx, win, pane);
    texts(cx, win)[..block]
        .iter()
        .map(|text| text.len() + 1)
        .sum::<usize>()
        + byte
}

#[gpui_kit::test]
async fn generated_edits_through_two_views_of_one_scene_keep_both_views_and_the_history_in_step(
    cx: &mut TestAppContext,
) {
    // Repeated words and doubled letters, which a guess from the texts puts
    // in the wrong copy; no character that smart typography changes.
    const WORDS: [&str; 6] = ["no", "no ", "n", "o", " ", "nn"];
    const MOVES: [&str; 4] = ["left", "right", "home", "end"];
    for seed in [3_u64, 5, 8] {
        let win = two_views(cx, "no no").await;
        resize(cx, &win, 1440.0, 2400.0);
        let mut random = Lcg(seed);
        for step in 0..150 {
            let pane = random.below(2) as usize;
            let other = 1 - pane;
            focus_pane_page(cx, &win, pane);
            let (at, there) = (flat(cx, &win, pane), flat(cx, &win, other));
            // Where the other caret must go, from the edit's real place and
            // lengths; `None` for a step whose place the test does not model.
            let roll = random.below(10);
            let (what, expected) = if roll < 4 {
                let word = WORDS[random.below(WORDS.len() as u64) as usize];
                type_in(cx, &win, pane, word);
                // Typed at the other caret's place, the text goes after it.
                let moved = if there > at {
                    there + word.len()
                } else {
                    there
                };
                (format!("type {word:?}"), Some(moved))
            } else if roll < 6 {
                press(cx, &win, "backspace");
                let gone = usize::from(at > 0);
                let moved = if there >= at {
                    there - gone
                } else if there + gone > at {
                    at - gone
                } else {
                    there
                };
                ("backspace".to_owned(), Some(moved))
            } else if roll < 7 {
                press(cx, &win, "enter");
                let moved = if there > at { there + 1 } else { there };
                ("enter".to_owned(), Some(moved))
            } else if roll < 9 {
                let key = MOVES[random.below(MOVES.len() as u64) as usize];
                press(cx, &win, key);
                (key.to_owned(), Some(there))
            } else {
                let key = if random.below(2) == 0 {
                    "ctrl-z"
                } else {
                    "ctrl-y"
                };
                press(cx, &win, key);
                (key.to_owned(), None)
            };
            let context = format!("seed {seed}, step {step} ({what} in pane {})", pane + 1);
            if let Some(expected) = expected {
                assert_eq!(
                    flat(cx, &win, other),
                    expected,
                    "{context}: the other caret"
                );
            }
            // Both views show the same text.
            assert_eq!(rows(cx, &win, 0), rows(cx, &win, 1), "{context}");
            // The document's saved-or-changed state is one, seen from either.
            let dirty: Vec<bool> = win.view.read_with(cx, |main, cx| {
                (0..2)
                    .map(|p| {
                        let page = main.panes.shown(p).unwrap().read(cx);
                        let docs: Vec<_> =
                            page.page().slots().iter().map(|slot| slot.doc).collect();
                        docs.iter()
                            .any(|doc| main.session().read(cx).is_dirty(*doc))
                    })
                    .collect()
            });
            assert_eq!(dirty[0], dirty[1], "{context}");
            // Undo then redo from the other view gives back the exact bytes.
            let before = bytes_of(cx, &win, "s1");
            let can_undo = win.view.read_with(cx, |main, cx| {
                let docs = main.session().read(cx).docs_of(&scene("s1"));
                main.session().read(cx).peek_undo(&docs).is_some()
            });
            if can_undo {
                let carets = (flat(cx, &win, 0), flat(cx, &win, 1));
                keys_in(cx, &win, other, "ctrl-z ctrl-y");
                assert_eq!(
                    bytes_of(cx, &win, "s1"),
                    before,
                    "{context}: undo then redo"
                );
                // Both carets go back to where they were for the next step.
                set_flat(cx, &win, pane, if pane == 0 { carets.0 } else { carets.1 });
                set_flat(
                    cx,
                    &win,
                    other,
                    if other == 0 { carets.0 } else { carets.1 },
                );
            }
        }
        let _ = VisualTestContext::from_window(win.handle, cx).simulate_close();
    }
}

/// Puts the caret of `pane` at a flat offset.
fn set_flat(cx: &mut TestAppContext, win: &Win, pane: usize, offset: usize) {
    let texts = texts(cx, win);
    let mut rest = offset;
    for (block, text) in texts.iter().enumerate() {
        if rest <= text.len() || block + 1 == texts.len() {
            set_caret(cx, win, pane, block, rest.min(text.len()));
            return;
        }
        rest -= text.len() + 1;
    }
}

/// A project whose first scene holds `body` (blocks split by blank lines),
/// shown in two panes.
async fn two_views(cx: &mut TestAppContext, body: &str) -> Win {
    let folder = project(Some(&scene_tabs(&["s1"])));
    write(
        folder.path(),
        "manuscript/One/a.md",
        &format!("---\nid: s1\ntitle: Inside the Vault\n---\n\n{body}\n"),
    );
    let win = open_folder(cx, folder).await;
    with(cx, &win, |window, cx| window.click("split-pane", cx));
    win
}

/// Puts the caret of the page in `pane` at `byte` of block `block`.
fn set_caret(cx: &mut TestAppContext, win: &Win, pane: usize, block: usize, byte: usize) {
    let page = win
        .view
        .read_with(cx, |main, _| main.panes.shown(pane).unwrap().clone());
    page.update(cx, |page, cx| {
        let session = page.page().slots()[0].doc;
        let id = win_block(cx, win, block);
        let place = estel_ui::prose::place::Place {
            doc: session,
            block: id,
            byte,
            affinity: estel_ui::prose::place::Affinity::Downstream,
        };
        page.set_selection(Some(estel_ui::prose::place::Selection {
            anchor: place,
            head: place,
        }));
    });
    draw(cx, win);
}

fn win_block(cx: &gpui_kit::App, win: &Win, block: usize) -> estel_core::BlockId {
    let main = win.view.read(cx);
    let session = main.session().read(cx);
    let doc = session.docs_of(&scene("s1"))[0];
    session.store().get(doc).unwrap().doc.blocks[block].id
}

/// The caret of the page in `pane` as a block index and a byte.
fn caret_of(cx: &mut TestAppContext, win: &Win, pane: usize) -> (usize, usize) {
    win.view.read_with(cx, |main, cx| {
        let page = main.panes.shown(pane).unwrap().read(cx);
        let head = page.selection().unwrap().head;
        let session = main.session().read(cx);
        let blocks = &session.store().get(head.doc).unwrap().doc.blocks;
        let index = blocks
            .iter()
            .position(|block| block.id == head.block)
            .unwrap();
        (index, head.byte)
    })
}

fn texts(cx: &mut TestAppContext, win: &Win) -> Vec<String> {
    win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let doc = session.docs_of(&scene("s1"))[0];
        session
            .store()
            .get(doc)
            .unwrap()
            .doc
            .blocks
            .iter()
            .map(|b| b.text().to_owned())
            .collect()
    })
}

/// Sends `keys` to the page in `pane`.
fn keys_in(cx: &mut TestAppContext, win: &Win, pane: usize, keys: &str) {
    focus_pane_page(cx, win, pane);
    press(cx, win, keys);
}

#[gpui_kit::test]
async fn a_word_typed_before_the_same_word_moves_the_other_views_caret_past_both(
    cx: &mut TestAppContext,
) {
    let win = two_views(cx, "no no").await;
    set_caret(cx, &win, 1, 0, 3);
    set_caret(cx, &win, 0, 0, 0);
    type_in(cx, &win, 0, "no ");
    assert_eq!(texts(cx, &win), ["no no no"]);
    assert_eq!(caret_of(cx, &win, 1), (0, 6), "still before the last word");
    // Undo in the view that typed: the other caret goes back with the text.
    keys_in(cx, &win, 0, "ctrl-z");
    assert_eq!(caret_of(cx, &win, 1), (0, 3));
    keys_in(cx, &win, 0, "ctrl-y");
    assert_eq!(caret_of(cx, &win, 1), (0, 6));
    // Undo in the other view: the typing view's caret follows.
    set_caret(cx, &win, 0, 0, 8);
    keys_in(cx, &win, 1, "ctrl-z");
    assert_eq!(texts(cx, &win), ["no no"]);
    assert_eq!(caret_of(cx, &win, 0), (0, 5));
}

#[gpui_kit::test]
async fn deleting_one_of_two_equal_words_keeps_the_other_caret_in_its_word(
    cx: &mut TestAppContext,
) {
    let win = two_views(cx, "no no").await;
    set_caret(cx, &win, 1, 0, 4);
    set_caret(cx, &win, 0, 0, 3);
    keys_in(cx, &win, 0, "backspace backspace backspace");
    assert_eq!(texts(cx, &win), ["no"]);
    assert_eq!(caret_of(cx, &win, 1), (0, 1), "between the n and the o");
    // Taken back from the other view, the words come in where the typing
    // view's caret stands: it stays before them.
    keys_in(cx, &win, 1, "ctrl-z");
    assert_eq!(texts(cx, &win), ["no no"]);
    assert_eq!(caret_of(cx, &win, 0), (0, 0));
}

#[gpui_kit::test]
async fn a_doubled_letter_beside_the_other_caret_moves_it_only_when_typed_before_it(
    cx: &mut TestAppContext,
) {
    let win = two_views(cx, "ab").await;
    // Typed at the other caret's own place: that caret stays before it.
    set_caret(cx, &win, 1, 0, 1);
    set_caret(cx, &win, 0, 0, 1);
    type_in(cx, &win, 0, "a");
    assert_eq!(texts(cx, &win), ["aab"]);
    assert_eq!(caret_of(cx, &win, 1), (0, 1));
    // Typed before it: it moves on.
    set_caret(cx, &win, 1, 0, 2);
    set_caret(cx, &win, 0, 0, 0);
    type_in(cx, &win, 0, "a");
    assert_eq!(texts(cx, &win), ["aaab"]);
    assert_eq!(caret_of(cx, &win, 1), (0, 3));
    keys_in(cx, &win, 1, "ctrl-z");
    assert_eq!(caret_of(cx, &win, 0), (0, 0));
    keys_in(cx, &win, 0, "ctrl-y");
    assert_eq!(texts(cx, &win), ["aaab"]);
}

#[gpui_kit::test]
async fn a_split_and_a_join_above_the_other_caret_leave_it_on_its_text(cx: &mut TestAppContext) {
    let win = two_views(cx, "no no\n\nno no").await;
    set_caret(cx, &win, 1, 1, 4);
    set_caret(cx, &win, 0, 0, 3);
    keys_in(cx, &win, 0, "enter");
    assert_eq!(texts(cx, &win), ["no ", "no", "no no"]);
    assert_eq!(caret_of(cx, &win, 1), (2, 4));
    // The other caret inside the split block, past the split point.
    keys_in(cx, &win, 1, "ctrl-z");
    assert_eq!(texts(cx, &win), ["no no", "no no"]);
    set_caret(cx, &win, 1, 0, 4);
    set_caret(cx, &win, 0, 0, 3);
    keys_in(cx, &win, 0, "enter");
    assert_eq!(caret_of(cx, &win, 1), (1, 1));
    // Joined again with Backspace: the other caret keeps its letter.
    keys_in(cx, &win, 0, "backspace");
    assert_eq!(texts(cx, &win), ["no no", "no no"]);
    assert_eq!(caret_of(cx, &win, 1), (0, 4));
    // A join above a caret in a later block leaves it where it is.
    set_caret(cx, &win, 1, 1, 2);
    set_caret(cx, &win, 0, 1, 0);
    keys_in(cx, &win, 0, "backspace");
    assert_eq!(texts(cx, &win), ["no nono no"]);
    assert_eq!(caret_of(cx, &win, 1), (0, 7));
    // Split again from the other view: the caret at the join point stays
    // before what comes in, at the end of the first block.
    keys_in(cx, &win, 1, "ctrl-z");
    assert_eq!(texts(cx, &win), ["no no", "no no"]);
    assert_eq!(caret_of(cx, &win, 0), (0, 5));
}

#[gpui_kit::test]
async fn the_paragraph_style_reaches_every_tab_and_every_tab_opened_later(cx: &mut TestAppContext) {
    use estel_ui::SetParagraphStyle;
    use estel_ui::prose::typography::ParagraphStyle;
    let win = open(cx, Some(&scene_tabs(&["s1", "s2"]))).await;
    cx.dispatch_action(win.handle, SetParagraphStyle(ParagraphStyle::BookIndent));
    draw(cx, &win);
    let styles = |cx: &mut TestAppContext| -> Vec<ParagraphStyle> {
        win.view.read_with(cx, |main, cx| {
            main.panes
                .views()
                .map(|(_, page)| page.read(cx).style())
                .collect()
        })
    };
    assert_eq!(styles(cx), [ParagraphStyle::BookIndent; 2]);
    with(cx, &win, |window, cx| window.click("split-pane", cx));
    assert_eq!(styles(cx), [ParagraphStyle::BookIndent; 3]);
}

#[gpui_kit::test]
async fn the_paste_toast_goes_with_the_tab_it_speaks_of_and_its_links_edit_nothing_after(
    cx: &mut TestAppContext,
) {
    use estel_io::clipboard::{ClipboardRead, MemoryClipboard};
    use gpui_kit::base::ToastTransitionStatus;
    let win = open(cx, Some(&scene_tabs(&["s1", "s2"]))).await;
    let clipboard = std::rc::Rc::new(MemoryClipboard::new());
    clipboard.set_read(ClipboardRead {
        text: Some("One.\n***\nTwo.".to_owned()),
        html: None,
    });
    cx.update(|cx| cx.set_global(estel_ui::ClipboardGlobal(clipboard)));
    focus_pane_page(cx, &win, 0);
    press(cx, &win, "end ctrl-v");
    let status = |cx: &mut TestAppContext| {
        win.view
            .read_with(cx, |main, cx| main.overlays.toast.read(cx).state().status())
    };
    assert!(status(cx).is_some_and(|s| s != ToastTransitionStatus::Ending));
    let pasted = text_of(cx, &win, "s2");
    // Closing the tab of the paste: the toast goes.
    press(cx, &win, "ctrl-w");
    cx.run_until_parked();
    assert!(
        status(cx).is_none_or(|s| s == ToastTransitionStatus::Ending),
        "{:?}",
        status(cx)
    );
    // A link still on the screen while it fades does nothing.
    with(cx, &win, |window, cx| {
        if window.try_find(("toast-link", 1usize)).is_some() {
            window.click(("toast-link", 1usize), cx);
        }
    });
    assert_eq!(text_of(cx, &win, "s2"), pasted);
}

const TAB_AND_REGION_KEYS: [&str; 8] = [
    "ctrl-w",
    "ctrl-tab",
    "ctrl-shift-tab",
    "ctrl-pageup",
    "ctrl-pagedown",
    "ctrl-1",
    "ctrl-2",
    "f6",
];

#[gpui_kit::test]
async fn the_tab_keys_and_f6_do_nothing_while_a_menu_is_open(cx: &mut TestAppContext) {
    let folder = project(Some(&scene_tabs(&["s1", "s2", "s3"])));
    write(
        folder.path(),
        "manuscript/One/a.md",
        "---\nid: s1\ntitle: Inside the Vault\n---\n\nAlpha [TODO: check] beta.\n",
    );
    let win = open_folder(cx, folder).await;
    let first = tab_id(cx, &win, 0, 0);
    with(cx, &win, |window, cx| window.click(tab_element(first), cx));
    with(cx, &win, |window, cx| window.click("split-pane", cx));
    let state = |cx: &mut TestAppContext| {
        (
            panes(cx, &win),
            win.view
                .read_with(cx, |m, _| m.panes.workspace.active_pane()),
        )
    };
    for menu in ["pin", "tab"] {
        for key in TAB_AND_REGION_KEYS {
            match menu {
                "pin" => {
                    // The caret right before the pin, then the menu key.
                    focus_pane_page(cx, &win, 0);
                    press(cx, &win, "ctrl-1");
                    set_caret(cx, &win, 0, 0, 6);
                    keys_in(cx, &win, 0, "shift-f10");
                }
                _ => {
                    let id = tab_id(cx, &win, 0, 1);
                    with(cx, &win, |window, cx| {
                        window.right_click(tab_element(id), cx)
                    });
                }
            }
            assert!(
                win.view.read_with(cx, |m, _| m.overlays.menu.is_some()),
                "{menu} menu"
            );
            let before = state(cx);
            let menu_focus = win.view.read_with(cx, |m, cx| {
                m.overlays
                    .menu
                    .as_ref()
                    .unwrap()
                    .view
                    .read(cx)
                    .focus_handle()
                    .clone()
            });
            press(cx, &win, key);
            assert_eq!(state(cx), before, "{key} with the {menu} menu open");
            let still = with(cx, &win, |window, cx| {
                menu_focus.is_focused(window) || win.view.read(cx).overlays.menu.is_none()
            });
            assert!(still, "{key} moved the focus out of the {menu} menu");
            press(cx, &win, "escape");
        }
    }
}

#[gpui_kit::test]
async fn the_tab_keys_and_f6_leave_the_focus_in_a_dialog(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(estel_ui::prepare_app);
    let notice = estel_ui::Notice::of(&estel_io::project::OpenError::NotFound {
        path: std::path::PathBuf::from("nowhere"),
    });
    let (handle, view) = cx
        .update(|cx| estel_ui::open_notice_window(cx, ThemeName::SlateDark, notice))
        .await
        .expect("the window opens");
    let win = Win {
        folder: tempfile::tempdir().unwrap(),
        handle,
        view,
    };
    draw(cx, &win);
    let primary = win
        .view
        .read_with(cx, |m, _| m.overlays.dialog.primary.clone());
    with(cx, &win, |window, cx| window.focus(&primary, cx));
    for key in TAB_AND_REGION_KEYS {
        press(cx, &win, key);
        let kept = with(cx, &win, |window, _| primary.is_focused(window));
        assert!(kept, "{key} moved the focus out of the dialog");
    }
}

#[gpui_kit::test]
async fn muted_menu_rows_are_skipped_by_keys_and_the_pointer_and_told_as_disabled(
    cx: &mut TestAppContext,
) {
    let win = open(cx, Some(&scene_tabs(&["s1"]))).await;
    focus_pane_page(cx, &win, 0);
    // The rail, then the strip on its tab (the dock is closed).
    press(cx, &win, "f6 f6");
    press(cx, &win, "shift-f10");
    let lit = |cx: &mut TestAppContext| {
        win.view.read_with(cx, |m, cx| {
            m.overlays
                .menu
                .as_ref()
                .unwrap()
                .view
                .read(cx)
                .highlighted()
        })
    };
    let rows = menu_rows(cx, &win);
    assert_eq!(rows[4], "Close Others (muted)");
    assert_eq!(rows[5], "Close to the Right (muted)");
    // The rows: Open in Other Pane 0, Move to Other Pane 1, separator 2,
    // Close 3, then the two muted ones.
    press(cx, &win, "end");
    assert_eq!(
        lit(cx),
        Some(3),
        "End stops at the last row that can be chosen"
    );
    press(cx, &win, "down");
    assert_eq!(lit(cx), Some(0), "Down goes round past the muted rows");
    press(cx, &win, "up");
    assert_eq!(lit(cx), Some(3));
    with(cx, &win, |window, cx| {
        window.hover(("menu-row", 4usize), cx)
    });
    assert_eq!(lit(cx), Some(3), "the pointer does not light a muted row");
    with(cx, &win, |window, _| {
        assert_eq!(window.find(("menu-row", 4usize)).disabled(), Some(true));
        assert_eq!(window.find(("menu-row", 5usize)).disabled(), Some(true));
        assert_ne!(window.find(("menu-row", 3usize)).disabled(), Some(true));
    });
}

#[gpui_kit::test]
async fn tabs_that_fit_beside_split_pane_are_not_clipped(cx: &mut TestAppContext) {
    let win = open(cx, Some(&scene_tabs(&["s3", "s2", "s1"]))).await;
    with(cx, &win, |window, cx| window.click("split-pane", cx));
    focus_pane_page(cx, &win, 0);
    let button = rect_of(cx, &win, "split-pane").unwrap();
    let row = rect_of(cx, &win, "tabs").unwrap();
    // The tab area runs right up to the button, with nothing kept beside it.
    assert!(
        (row.right() - button.x).abs() < 0.6,
        "{row:?} then {button:?}"
    );
    let ids: Vec<TabId> = (0..3).map(|i| tab_id(cx, &win, 0, i)).collect();
    let widths: f32 = ids
        .iter()
        .map(|id| rect_of(cx, &win, tab_element(*id)).map_or(0.0, |r| r.width))
        .sum();
    if widths <= row.width {
        for id in ids {
            let tab = rect_of(cx, &win, tab_element(id)).unwrap();
            assert!(
                tab.right() <= row.right() + 0.6,
                "{tab:?} clipped in {row:?}"
            );
            assert!(rect_of(cx, &win, ("tab-close", id.0 as usize)).is_some());
        }
    }
    // `···` stands 4 px after it, and 6 px before the pane's edge.
    let pane = rect_of(cx, &win, "pane").unwrap();
    let more = rect_of(cx, &win, "editor-menu").unwrap();
    assert!(
        (more.x - button.right() - 4.0).abs() < 0.6,
        "4 px between the buttons"
    );
    assert!(
        (pane.right() - more.right() - 6.0).abs() < 0.6,
        "6 px after the last button"
    );
}

#[gpui_kit::test]
async fn a_pin_action_in_one_view_leaves_the_other_views_caret_before_the_marker(
    cx: &mut TestAppContext,
) {
    let folder = project(None);
    write(
        folder.path(),
        "manuscript/One/a.md",
        "---\nid: s1\ntitle: Inside the Vault\n---\n\nab cd [TODO: x] ef\n",
    );
    write(
        folder.path(),
        ".story/workspace.json",
        r#"{ "panes": [ { "tabs": [ {"kind":"scene","id":"s1"} ] },
                        { "tabs": [ {"kind":"scene","id":"s1"} ] } ], "active_pane": 0 }"#,
    );
    let win = open_folder(cx, folder).await;
    focus_pane_page(cx, &win, 1);
    press(cx, &win, "home right right right");
    focus_pane_page(cx, &win, 0);
    press(cx, &win, "home");
    assert_eq!(caret_of(cx, &win, 0), (0, 0));
    assert_eq!(caret_of(cx, &win, 1), (0, 3));
    let page = win
        .view
        .read_with(cx, |main, _| main.panes.shown(0).unwrap().clone());
    let target = win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let doc = session.docs_of(&scene("s1"))[0];
        let block = session.store().get(doc).unwrap().doc.blocks[0].id;
        estel_ui::prose::pin_menu::PinTarget {
            doc,
            block,
            start: 6,
            source: "[TODO: x]".into(),
        }
    });
    let deleted = page.update(cx, |page, cx| page.delete_marker(&target, cx));
    assert!(deleted);
    cx.run_until_parked();
    assert_eq!(caret_of(cx, &win, 0), (0, 0));
    assert_eq!(caret_of(cx, &win, 1), (0, 3), "the other caret stays");
}
