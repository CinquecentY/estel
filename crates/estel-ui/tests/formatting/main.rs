//! The three formatting choices: the bar over the page, the bubble over a
//! selection with the `+` of an empty line, or nothing. Each choice reaches
//! every page; every way to format gives the same document.

use std::time::Duration;

use estel_io::settings::Toolbar;
use estel_ui::{ConfigFile, MainWindow, open_main_window_with_settings};
use estel_workspace::WorkspaceSession;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, AppContext, Entity, TestAppContext, VisualTestContext, px, size};

mod blocks;
mod bubble;

const MANIFEST: &str = "title: Formatting
manuscript:
  - id: ch_1
    label: Chapter
    title: The Quay
    folder: manuscript/One
    children:
      - { id: s1, path: manuscript/One/a.md }
      - { id: s2, path: manuscript/One/b.md }
      - { id: s3, path: manuscript/One/c.md }
";

/// The first scene in the first pane, the Full Manuscript in the second.
const TWO_PANES: &str = r#"{ "panes": [ { "tabs": [ {"kind":"scene","id":"s1"} ] },
    { "tabs": [ {"kind":"manuscript"} ] } ], "active_pane": 0 }"#;

const ONE_PANE: &str = r#"{ "panes": [ { "tabs": [ {"kind":"scene","id":"s1"} ] } ],
    "active_pane": 0 }"#;

pub struct Win {
    _folder: tempfile::TempDir,
    _settings: tempfile::TempDir,
    pub handle: AnyWindowHandle,
    pub view: Entity<MainWindow>,
}

pub fn config(mode: Toolbar) -> String {
    format!("settings:\n  formatting_toolbar: {}\n", mode.slug())
}

fn write(root: &std::path::Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A story of three short scenes in one chapter, with `tabs` as its saved
/// tabs and `mode` as the writer's choice.
pub async fn open(cx: &mut TestAppContext, mode: Toolbar, tabs: &str) -> Win {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    write(root, ".story/manifest.yaml", MANIFEST);
    write(root, ".story/workspace.json", tabs);
    write(
        root,
        "manuscript/One/a.md",
        "---\nid: s1\n---\n\nAlpha one two.\n",
    );
    write(root, "manuscript/One/b.md", "---\nid: s2\n---\n\nBeta.\n");
    write(root, "manuscript/One/c.md", "---\nid: s3\n---\n\nGamma.\n");
    cx.update(gpui_kit::init);
    cx.update(estel_ui::prepare_app);
    let settings = tempfile::tempdir().unwrap();
    let path = settings.path().join("config.yaml");
    std::fs::write(&path, config(mode)).unwrap();
    let (session, _) = WorkspaceSession::open_project(root).expect("a project");
    let (handle, view) = cx
        .update(|cx| open_main_window_with_settings(cx, session, ConfigFile::read(path)))
        .await
        .expect("the window opens");
    VisualTestContext::from_window(handle, cx).simulate_resize(size(px(1440.0), px(900.0)));
    cx.update_window(handle, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    let win = Win {
        _folder: folder,
        _settings: settings,
        handle,
        view,
    };
    draw(cx, &win);
    win
}

pub fn draw(cx: &mut TestAppContext, win: &Win) {
    cx.update_window(win.handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
}

pub fn with<R>(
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
        .unwrap();
    cx.run_until_parked();
    draw(cx, win);
    result
}

pub fn press(cx: &mut TestAppContext, win: &Win, keys: &str) {
    with(cx, win, |window, cx| {
        for key in keys.split(' ') {
            window.press(key, cx);
        }
    });
}

pub fn type_in(cx: &mut TestAppContext, win: &Win, text: &str) {
    with(cx, win, |window, cx| window.input(text, cx));
}

pub fn click(cx: &mut TestAppContext, win: &Win, id: impl Into<gpui_kit::ElementId>) {
    let id = id.into();
    with(cx, win, |window, cx| window.click(id, cx));
}

pub fn shows(cx: &mut TestAppContext, win: &Win, id: impl Into<gpui_kit::ElementId>) -> bool {
    let id = id.into();
    with(cx, win, |window, _| window.try_find(id).is_some())
}

pub fn label(cx: &mut TestAppContext, win: &Win, id: impl Into<gpui_kit::ElementId>) -> String {
    let id = id.into();
    with(cx, win, |window, _| {
        window
            .try_find(id)
            .and_then(|found| found.label().map(str::to_owned))
            .unwrap_or_default()
    })
}

/// The pages of the window: one per pane, in pane order.
pub fn pages(cx: &mut TestAppContext, win: &Win) -> Vec<Entity<estel_ui::prose::view::ProseView>> {
    win.view.read_with(cx, |main, _| {
        (0..main.panes.workspace.panes().len())
            .filter_map(|pane| main.panes.shown(pane).cloned())
            .collect()
    })
}

pub fn focus(cx: &mut TestAppContext, win: &Win, page: &Entity<estel_ui::prose::view::ProseView>) {
    let handle = page.read_with(cx, |page, _| page.focus_handle().clone());
    with(cx, win, |window, cx| window.focus(&handle, cx));
}

pub fn page_focused(cx: &mut TestAppContext, win: &Win) -> bool {
    with(cx, win, |window, cx| {
        let main = win.view.read(cx);
        main.prose().read(cx).focus_handle().is_focused(window)
    })
}

/// The Markdown of the scene `id` as the page holds it.
pub fn markdown(cx: &mut TestAppContext, win: &Win, id: &str) -> String {
    win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let doc = session.docs_of(&estel_workspace::outline::Scope::Scene(id.into()))[0];
        session.store().get(doc).unwrap().doc.to_markdown().unwrap()
    })
}

/// Each block of the scene `id`: its text and its kind.
fn blocks_of(cx: &mut TestAppContext, win: &Win, id: &str) -> Vec<(String, String)> {
    win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let doc = session.docs_of(&estel_workspace::outline::Scope::Scene(id.into()))[0];
        let scene = &session.store().get(doc).unwrap().doc;
        scene
            .blocks
            .iter()
            .map(|block| (block.text().to_owned(), format!("{:?}", block.kind())))
            .collect()
    })
}

pub fn selection(cx: &mut TestAppContext, win: &Win) -> String {
    win.view.read_with(cx, |main, cx| {
        format!("{:?}", main.prose().read(cx).selection())
    })
}

/// Lets a fading surface finish.
pub fn settle(cx: &mut TestAppContext, win: &Win) {
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    draw(cx, win);
}

fn rect(cx: &mut TestAppContext, win: &Win, id: &'static str) -> Option<(f32, f32)> {
    with(cx, win, |window, _| {
        window.find_all(id).first().map(|found| {
            let bounds = found.bounds();
            (f32::from(bounds.top()), f32::from(bounds.bottom()))
        })
    })
}

/// Each choice shows its own tools on the page of either pane, on the Full
/// Manuscript, on a scene opened later and after the program starts again;
/// without the bar the page starts under the breadcrumb.
#[gpui_kit::test]
async fn each_choice_shows_its_own_tools_on_every_page(cx: &mut TestAppContext) {
    for start in 0..2 {
        for mode in Toolbar::ALL {
            let win = open(cx, mode, TWO_PANES).await;
            let bar = mode == Toolbar::Bar;
            let tools = mode == Toolbar::Bubble;
            assert_eq!(shows(cx, &win, "format-bar"), bar, "{mode:?} {start}");
            let crumb = rect(cx, &win, "breadcrumb").expect("a breadcrumb");
            let page = rect(cx, &win, "prose-editor").expect("a page");
            if bar {
                assert_eq!(page.0, crumb.1 + 30.0, "{mode:?}: the bar's room");
            } else {
                assert_eq!(page.0, crumb.1, "{mode:?}: the bar's room is given back");
            }
            // A scene opened from the tree gets the choice too.
            let row = estel_ui::tree::row_id(&estel_workspace::outline::Scope::Scene("s3".into()));
            with(cx, &win, |window, cx| window.double_click(row, cx));
            let all = pages(cx, &win);
            assert_eq!(all.len(), 2, "two panes");
            for page in &all {
                assert_eq!(page.read_with(cx, |page, _| page.toolbar()), mode);
                focus(cx, &win, page);
                press(cx, &win, "ctrl-home shift-end");
                assert_eq!(shows(cx, &win, "format-bubble"), tools, "{mode:?}");
                assert!(!shows(cx, &win, "format-plus"), "{mode:?}: a selection");
                press(cx, &win, "end enter");
                assert!(!shows(cx, &win, "format-bubble"), "{mode:?}: no selection");
                assert_eq!(shows(cx, &win, "format-plus"), tools, "{mode:?}");
                press(cx, &win, "a");
                assert!(!shows(cx, &win, "format-plus"), "{mode:?}: a written line");
            }
            win.view.read_with(cx, |main, cx| {
                assert!(
                    main.panes
                        .views()
                        .all(|(_, page)| page.read(cx).toolbar() == mode)
                );
            });
        }
    }
}

/// Off takes away the controls only: the keys and the Markdown forms work
/// the same under every choice.
#[gpui_kit::test]
async fn every_choice_keeps_the_keys_and_the_markdown_forms(cx: &mut TestAppContext) {
    let mut written = Vec::new();
    for mode in Toolbar::ALL {
        let win = open(cx, mode, ONE_PANE).await;
        let page = pages(cx, &win)[0].clone();
        focus(cx, &win, &page);
        press(
            cx,
            &win,
            "ctrl-home shift-end ctrl-b ctrl-i ctrl-shift-x end enter",
        );
        type_in(cx, &win, "# Heading");
        press(cx, &win, "enter");
        type_in(cx, &win, "- item");
        written.push(markdown(cx, &win, "s1"));
    }
    assert!(
        written[0].contains("# Heading\n") && written[0].contains("- item"),
        "{}",
        written[0]
    );
    assert!(written[0].contains("~~"), "{}", written[0]);
    assert_eq!(written[1], written[0], "Bubble");
    assert_eq!(written[2], written[0], "Off");
}

/// Code, maths and tables have no control in any choice: what the writer
/// types for them stays the text it was.
#[gpui_kit::test]
async fn code_maths_and_tables_stay_plain_text_under_every_choice(cx: &mut TestAppContext) {
    for mode in Toolbar::ALL {
        let win = open(cx, mode, ONE_PANE).await;
        let page = pages(cx, &win)[0].clone();
        focus(cx, &win, &page);
        press(cx, &win, "ctrl-end enter");
        let lines = ["``` code", "| a | b |", "$x + y$"];
        for line in lines {
            type_in(cx, &win, line);
            press(cx, &win, "enter");
        }
        let blocks = blocks_of(cx, &win, "s1");
        for line in lines {
            assert!(
                blocks.contains(&(line.to_owned(), "Paragraph".to_owned())),
                "{mode:?}: {line} is a paragraph of its text in {blocks:?}"
            );
        }
    }
}
