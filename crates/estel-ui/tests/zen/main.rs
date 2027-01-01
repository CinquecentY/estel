//! Zen Mode: what fades, what stays where it was, what still acts, and
//! typewriter centring.

use std::time::Duration;

use estel_ui::prose::view::ProseView;
use estel_ui::{ConfigFile, MainWindow, open_main_window_with_settings};
use estel_workspace::WorkspaceSession;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext, Entity, Point, TestAppContext, VisualTestContext, point, px, size,
};

mod acts;
mod centring;
mod chrome;
mod commands;
mod drawn;
mod hint;
mod ink;
mod place;
mod save_cue;
mod tools;

const MANIFEST: &str = "title: Quiet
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

/// The Full Manuscript in the first pane, the second scene in the second.
pub const TWO_PANES: &str = r#"{ "panes": [ { "tabs": [ {"kind":"manuscript"} ], "active": 0 },
    { "tabs": [ {"kind":"scene","id":"s2"} ], "active": 0 } ], "active_pane": 0 }"#;

/// A scene of `paragraphs` paragraphs, long enough to scroll.
fn scene(id: &str, paragraphs: usize) -> String {
    let mut text = format!("---\nid: {id}\n---\n\n");
    // Every word carries its paragraph's number, so that no two rows read
    // alike and a row can be found again by its text.
    const WORDS: &str = "the tide came in over the quay and the gulls stood their \
                         ground while the lamps were lit one by one";
    for n in 0..paragraphs {
        let words: Vec<String> = WORDS.split(' ').map(|word| format!("{word}{n}")).collect();
        text.push_str(&format!("Paragraph {n} of {id}: {}.\n\n", words.join(" ")));
    }
    text
}

pub struct Win {
    _folder: tempfile::TempDir,
    _settings: tempfile::TempDir,
    pub handle: AnyWindowHandle,
    pub view: Entity<MainWindow>,
    pub folder: std::path::PathBuf,
}

fn write(root: &std::path::Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// What a window opens with.
pub struct Setup<'a> {
    pub tabs: &'a str,
    pub toolbar: &'a str,
    pub typewriter: bool,
    pub width: f32,
}

impl Default for Setup<'_> {
    fn default() -> Self {
        Self {
            tabs: MANUSCRIPT_THEN_SCENE,
            toolbar: "bar",
            typewriter: false,
            width: 1440.0,
        }
    }
}

pub async fn open(cx: &mut TestAppContext, setup: Setup<'_>) -> Win {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    write(root, ".story/manifest.yaml", MANIFEST);
    write(root, ".story/workspace.json", setup.tabs);
    for (name, id) in [("a.md", "s1"), ("b.md", "s2"), ("c.md", "s3")] {
        write(root, &format!("manuscript/One/{name}"), &scene(id, 30));
    }
    cx.update(gpui_kit::init);
    cx.update(estel_ui::prepare_app);
    let settings = tempfile::tempdir().unwrap();
    let path = settings.path().join("config.yaml");
    std::fs::write(
        &path,
        format!(
            "settings:\n  formatting_toolbar: {}\n  typewriter_centering: {}\n",
            setup.toolbar, setup.typewriter
        ),
    )
    .unwrap();
    let (session, _) = WorkspaceSession::open_project(root).expect("a project");
    let (handle, view) = cx
        .update(|cx| open_main_window_with_settings(cx, session, ConfigFile::read(path)))
        .await
        .expect("the window opens");
    VisualTestContext::from_window(handle, cx).simulate_resize(size(px(setup.width), px(900.0)));
    cx.update_window(handle, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    let win = Win {
        folder: root.to_path_buf(),
        _folder: folder,
        _settings: settings,
        handle,
        view,
    };
    draw(cx, &win);
    win
}

/// Closes the window, which writes its session file, and opens the story
/// again in a new one.
pub async fn reopen(cx: &mut TestAppContext, win: Win) -> Win {
    assert!(VisualTestContext::from_window(win.handle, cx).simulate_close());
    cx.run_until_parked();
    let path = win._settings.path().join("config.yaml");
    let (session, _) = WorkspaceSession::open_project(&win.folder).expect("a project");
    let (handle, view) = cx
        .update(|cx| open_main_window_with_settings(cx, session, ConfigFile::read(path)))
        .await
        .expect("the window opens");
    VisualTestContext::from_window(handle, cx).simulate_resize(size(px(1440.0), px(900.0)));
    cx.update_window(handle, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    let win = Win {
        handle,
        view,
        ..win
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

/// Saves, so that no autosave is left to run after the test's folder is
/// gone.
pub fn save(cx: &mut TestAppContext, win: &Win) {
    press(cx, win, "ctrl-s");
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

/// Lets `ms` milliseconds pass and draws.
pub fn wait(cx: &mut TestAppContext, win: &Win, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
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

pub fn page_focused(cx: &mut TestAppContext, win: &Win) -> bool {
    let page = page(cx, win);
    let handle = page.read_with(cx, |page, _| page.focus_handle().clone());
    with(cx, win, |window, _| handle.is_focused(window))
}

/// Zen Mode as the writer sees it once a fade is over: the tab strip is
/// gone and the page reaches the window's top.
pub fn in_zen(cx: &mut TestAppContext, win: &Win) -> bool {
    wait(cx, win, 400);
    let top = area(cx, win).1;
    !shows(cx, win, "tab-strip") && top == 0.0
}

/// Where the active page stands in the window.
pub fn area(cx: &mut TestAppContext, win: &Win) -> (f32, f32, f32, f32) {
    page(cx, win).read_with(cx, |page, _| page.area().unwrap())
}

/// The page's scroll position.
pub fn scroll_top(cx: &mut TestAppContext, win: &Win) -> f64 {
    page(cx, win).read_with(cx, |page, _| page.page().scroll_top())
}

/// Each row's text and where it is drawn in the window, in device pixels:
/// the drawn page's corner plus the row's place on the page, at the
/// window's scale.
pub fn rows_on_screen(cx: &mut TestAppContext, win: &Win) -> Vec<(String, f32, f32)> {
    let (left, _, _, _) = area(cx, win);
    let (scale, origin) = with(cx, win, |window, _| {
        let pages = window.find_all("prose-editor");
        let page = pages
            .iter()
            .map(|page| page.bounds())
            .min_by(|a, b| {
                let off = |bounds: &gpui_kit::Bounds<gpui_kit::Pixels>| {
                    (f32::from(bounds.origin.x) - left).abs()
                };
                off(a).total_cmp(&off(b))
            })
            .expect("a page is drawn");
        (window.scale_factor(), page.origin)
    });
    let (x, y) = (f32::from(origin.x), f32::from(origin.y));
    page(cx, win).read_with(cx, |page, _| {
        let text = page.rows_text();
        page.rows()
            .iter()
            .zip(text.lines())
            .map(|(row, line)| (line.to_owned(), (x + row.x) * scale, (y + row.y) * scale))
            .collect()
    })
}

/// The middle of the row holding `word`, in the window, and the row's height.
pub fn row_middle(cx: &mut TestAppContext, win: &Win, word: &str) -> Option<(f32, f32)> {
    let (_, top, _, _) = area(cx, win);
    page(cx, win).read_with(cx, |page, _| {
        let text = page.rows_text();
        page.rows()
            .iter()
            .zip(text.lines())
            .find(|(_, line)| line.contains(word))
            .map(|(row, _)| (top + row.y + row.height / 2.0, row.height))
    })
}

/// A point of the window, as an offset from the drawn page's corner.
pub fn from_page(cx: &mut TestAppContext, win: &Win, at: (f32, f32)) -> Point<gpui_kit::Pixels> {
    let (left, top, _, _) = area(cx, win);
    point(px(at.0 - left), px(at.1 - top))
}

/// The element the page is drawn in, in Zen Mode or not: one pane only.
pub fn page_element() -> gpui_kit::ElementId {
    "prose-editor".into()
}
