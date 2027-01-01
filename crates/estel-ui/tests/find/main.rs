//! Find: the strip under a page, its matches on the page, and how each way
//! of closing it leaves the focus and the selection.

use std::ops::Range;
use std::time::Duration;

use estel_core::find::{Query, finder, matches};
use estel_ui::prose::view::ProseView;
use estel_ui::{ConfigFile, MainWindow, open_main_window_with_settings};
use estel_workspace::WorkspaceSession;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, AppContext, Entity, TestAppContext, VisualTestContext, px, size};

mod closing;
mod escape;
mod keys;
mod rows;
mod strip;
mod tooltips;

const MANIFEST: &str = "title: Finding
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

/// The Full Manuscript, then the second scene, in one pane.
pub const MANUSCRIPT_THEN_SCENE: &str = r#"{ "panes": [ { "tabs": [ {"kind":"manuscript"},
    {"kind":"scene","id":"s2"} ], "active": 0 } ], "active_pane": 0 }"#;

/// The first scene and the third in the first pane, the Full Manuscript
/// and the second scene in the second.
pub const TWO_PANES: &str = r#"{ "panes": [ { "tabs": [ {"kind":"scene","id":"s1"},
    {"kind":"scene","id":"s3"} ], "active": 0 }, { "tabs": [ {"kind":"manuscript"},
    {"kind":"scene","id":"s2"} ], "active": 0 } ], "active_pane": 0 }"#;

pub struct Win {
    _folder: tempfile::TempDir,
    _settings: tempfile::TempDir,
    pub handle: AnyWindowHandle,
    pub view: Entity<MainWindow>,
}

fn write(root: &std::path::Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A story of three scenes in one chapter with `tabs` as its saved tabs.
pub async fn open(cx: &mut TestAppContext, tabs: &str) -> Win {
    open_with(cx, tabs, "bar").await
}

/// The three scenes of the story as [`open`] writes them.
pub const SCENES: [&str; 3] = [
    "---\nid: s1\n---\n\nAlpha and the harbour.\n\nShe said “alpha” twice.\n",
    "---\nid: s2\n---\n\nBeta saw alphabet soup. [TODO: alpha here]\n",
    "---\nid: s3\n---\n\nGamma ALPHA.\n",
];

/// [`open`] with the formatting tools as `toolbar` says.
pub async fn open_with(cx: &mut TestAppContext, tabs: &str, toolbar: &str) -> Win {
    open_scenes(cx, tabs, toolbar, SCENES).await
}

/// [`open_with`] with `scenes` as the files of the three scenes.
pub async fn open_scenes(
    cx: &mut TestAppContext,
    tabs: &str,
    toolbar: &str,
    scenes: [&str; 3],
) -> Win {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    write(root, ".story/manifest.yaml", MANIFEST);
    write(root, ".story/workspace.json", tabs);
    for (name, text) in ["a.md", "b.md", "c.md"].into_iter().zip(scenes) {
        write(root, &format!("manuscript/One/{name}"), text);
    }
    cx.update(gpui_kit::init);
    cx.update(estel_ui::prepare_app);
    let settings = tempfile::tempdir().unwrap();
    let path = settings.path().join("config.yaml");
    std::fs::write(
        &path,
        format!("settings:\n  formatting_toolbar: {toolbar}\n"),
    )
    .unwrap();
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

/// The count the field of the strip shows, if any.
pub fn count(cx: &mut TestAppContext, win: &Win) -> Option<String> {
    with(cx, win, |window, _| {
        window
            .try_find("find-field")
            .and_then(|found| found.value().map(str::to_owned))
            .filter(|count| !count.is_empty())
    })
}

pub fn settle(cx: &mut TestAppContext, win: &Win) {
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    draw(cx, win);
}

/// The page the active pane shows.
pub fn page(cx: &mut TestAppContext, win: &Win) -> Entity<ProseView> {
    win.view.read_with(cx, |main, _| {
        let pane = main.panes.workspace.active_pane();
        main.panes.shown(pane).cloned().unwrap()
    })
}

pub fn focus_page(cx: &mut TestAppContext, win: &Win) {
    let page = page(cx, win);
    let handle = page.read_with(cx, |page, _| page.focus_handle().clone());
    with(cx, win, |window, cx| window.focus(&handle, cx));
}

pub fn selection(cx: &mut TestAppContext, win: &Win) -> String {
    let page = page(cx, win);
    page.read_with(cx, |page, _| format!("{:?}", page.selection()))
}

/// A match as the page marks it: scene place, block, bytes.
type Mark = (usize, usize, Range<usize>);

/// The page's marks and its count, as the strip shows it.
fn marks(cx: &mut TestAppContext, win: &Win) -> (Vec<Mark>, Option<String>) {
    let page = page(cx, win);
    let marks = page.read_with(cx, |page, _| {
        let slots: Vec<usize> = (0..page.scene_docs().len()).collect();
        page.found_in(&slots)
            .into_iter()
            .map(|(slot, block, range, _)| (slot, block, range))
            .collect()
    });
    (marks, count(cx, win))
}

/// A search of the page's text as it is now, from nothing: every match of
/// `query` in the scenes searched, with Scene only the one of `only`.
fn fresh(cx: &mut TestAppContext, win: &Win, query: &Query, only: Option<usize>) -> Vec<Mark> {
    let page = page(cx, win);
    let Ok(Some(regex)) = finder(query) else {
        return Vec::new();
    };
    let session = win.view.read_with(cx, |main, _| main.session().clone());
    page.read_with(cx, |page, cx| {
        let session = session.read(cx);
        let mut out = Vec::new();
        for (slot, doc) in page.scene_docs().into_iter().enumerate() {
            if only.is_some_and(|only| only != slot) {
                continue;
            }
            let blocks = &session.store().get(doc).unwrap().doc.blocks;
            for (index, block) in blocks.iter().enumerate() {
                for range in matches(&regex, block) {
                    out.push((slot, index, range));
                }
            }
        }
        out
    })
}

fn query(text: &str, match_case: bool) -> Query {
    Query {
        text: text.into(),
        match_case,
        whole_word: false,
        regex: false,
    }
}

/// After each change the page's marks are a fresh search of its text and
/// the count says how many: an edit inside a match, an edit in another
/// scene, an edit while a search still runs, an undo, a toggle, Scene only
/// on and off, and another tab.
#[gpui_kit::test]
async fn the_marks_and_the_count_always_equal_a_fresh_search(cx: &mut TestAppContext) {
    let win = open(cx, MANUSCRIPT_THEN_SCENE).await;
    focus_page(cx, &win);
    press(cx, &win, "ctrl-f");
    type_in(cx, &win, "alpha");
    settle(cx, &win);
    // (what was done, the query now, Scene only's scene)
    type Step = fn(&mut TestAppContext, &Win);
    let steps: [(&str, Step, Query, Option<usize>); 8] = [
        ("the first search", |_, _| {}, query("alpha", false), None),
        (
            "an edit inside the current match",
            |cx, win| {
                focus_page(cx, win);
                type_in(cx, win, "Alp");
            },
            query("alpha", false),
            None,
        ),
        (
            "an edit in another scene",
            |cx, win| {
                press(cx, win, "ctrl-end");
                type_in(cx, win, " alpha");
            },
            query("alpha", false),
            None,
        ),
        (
            "an edit while a search still runs",
            |cx, win| {
                press(cx, win, "ctrl-f");
                let page = page(cx, win);
                let focus = page.read_with(cx, |page, _| page.focus_handle().clone());
                // Nothing runs between the two: the search started by the
                // field is still out when the page changes.
                cx.update_window(win.handle, |_, window, cx| window.input("alp", cx))
                    .unwrap();
                cx.update_window(win.handle, |_, window, cx| {
                    window.focus(&focus, cx);
                    window.press("ctrl-home", cx);
                    window.input("alp ", cx);
                })
                .unwrap();
            },
            query("alp", false),
            None,
        ),
        (
            "an undo",
            |cx, win| press(cx, win, "ctrl-z"),
            query("alp", false),
            None,
        ),
        (
            "Match Case on",
            |cx, win| click(cx, win, "find-matchcase"),
            query("alp", true),
            None,
        ),
        (
            "Scene only on, the caret in the first scene",
            |cx, win| {
                click(cx, win, "find-matchcase");
                click(cx, win, "find-sceneonly");
            },
            query("alp", false),
            Some(0),
        ),
        (
            "Scene only off",
            |cx, win| click(cx, win, "find-sceneonly"),
            query("alp", false),
            None,
        ),
    ];
    for (name, step, query, only) in steps {
        step(cx, &win);
        settle(cx, &win);
        let (marks, count) = marks(cx, &win);
        let fresh = fresh(cx, &win, &query, only);
        assert!(!fresh.is_empty(), "{name}: the story has matches");
        assert_eq!(marks, fresh, "{name}");
        let total = count.and_then(|count| count.split('/').nth(1).map(str::to_owned));
        assert_eq!(total, Some(fresh.len().to_string()), "{name}");
    }
    // Another tab, a tree row that opens a preview tab, and another row that
    // replaces that tab: the strip stays and the page shown is searched.
    type Change = fn(&mut TestAppContext, &Win);
    let changes: [(&str, Change); 3] = [
        ("another tab", |cx, win| press(cx, win, "ctrl-pagedown")),
        ("a preview tab", |cx, win| click(cx, win, "tree-row:s1")),
        ("the preview tab replaced", |cx, win| {
            click(cx, win, "tree-row:s3")
        }),
    ];
    for (name, change) in changes {
        change(cx, &win);
        settle(cx, &win);
        assert!(shows(cx, &win, "find-strip"), "{name}: the strip stays");
        let (marks, count) = marks(cx, &win);
        let fresh = fresh(cx, &win, &query("alp", false), None);
        assert!(!fresh.is_empty(), "{name}");
        assert_eq!(marks, fresh, "{name}");
        assert_eq!(
            count.and_then(|count| count.split('/').nth(1).map(str::to_owned)),
            Some(fresh.len().to_string()),
            "{name}"
        );
    }
}
