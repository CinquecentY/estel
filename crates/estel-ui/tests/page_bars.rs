//! The bars round a page: the breadcrumb with the day-label picker, the
//! formatting bar, the story timeline or its thin scrollbar, and the status
//! bar's word counts.

use std::time::Duration;

use estel_core::edit::Style;
use estel_ui::theme::ThemeName;
use estel_ui::{MainWindow, SetBlockStyle, SetTheme, open_main_window};
use estel_workspace::shell::Rect;
use estel_workspace::{DocId, WorkspaceSession};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, AppContext, Entity, TestAppContext, VisualTestContext, px, size};

const MANIFEST: &str = "title: Bars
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

const MANUSCRIPT_TAB: &str = r#"{ "panes": [ { "tabs": [ { "kind": "manuscript", "preview": false } ], "active": 0, "recent": [] } ],
  "active_pane": 0, "left_dock": { "open": false, "width": 244 } }"#;

const SCENE_TAB: &str = r#"{ "panes": [ { "tabs": [ { "kind": "scene", "id": "s1", "preview": false } ], "active": 0, "recent": [] } ],
  "active_pane": 0, "left_dock": { "open": false, "width": 244 } }"#;

fn write(root: &std::path::Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn project(session: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, ".story/manifest.yaml", MANIFEST);
    write(
        root,
        "manuscript/One/a.md",
        "---\nid: s1\ntitle: Inside the Vault\nchronology: Day 14\n---\n\nOne two three.\n",
    );
    write(
        root,
        "manuscript/One/b.md",
        "---\nid: s2\n---\n\nFour five.\n",
    );
    write(
        root,
        "manuscript/Two/c.md",
        "---\nid: s3\ntitle: Gamma\n---\n\nSix [TODO: not counted at all] seven.\n",
    );
    write(root, ".story/workspace.json", session);
    dir
}

struct Win {
    folder: tempfile::TempDir,
    handle: AnyWindowHandle,
    view: Entity<MainWindow>,
}

async fn open(cx: &mut TestAppContext, session: &str) -> Win {
    cx.update(gpui_kit::init);
    cx.update(estel_ui::prepare_app);
    let folder = project(session);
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

fn resize(cx: &mut TestAppContext, win: &Win, width: f32, height: f32) {
    VisualTestContext::from_window(win.handle, cx).simulate_resize(size(px(width), px(height)));
    with(cx, win, |_, _| {});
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

fn type_text(cx: &mut TestAppContext, win: &Win, text: &str) {
    with(cx, win, |window, cx| window.input(text, cx));
}

fn rect_of(cx: &mut TestAppContext, win: &Win, id: &str) -> Option<Rect> {
    with(cx, win, |window, _| {
        window.try_find(id.to_owned()).map(|found| {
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

fn value_of(cx: &mut TestAppContext, win: &Win, id: &str) -> Option<String> {
    with(cx, win, |window, _| {
        window
            .try_find(id.to_owned())
            .and_then(|found| found.value().map(str::to_owned))
    })
}

fn label_of(
    cx: &mut TestAppContext,
    win: &Win,
    id: impl Into<gpui_kit::ElementId>,
) -> Option<String> {
    let id = id.into();
    with(cx, win, |window, _| {
        window
            .try_find(id)
            .and_then(|found| found.label().map(str::to_owned))
    })
}

fn focus_page(cx: &mut TestAppContext, win: &Win) {
    with(cx, win, |window, cx| {
        let focus = win.view.read(cx).prose().read(cx).focus_handle().clone();
        window.focus(&focus, cx);
    });
}

fn page_docs(cx: &mut TestAppContext, win: &Win) -> Vec<DocId> {
    win.view.read_with(cx, |main, cx| {
        main.prose()
            .read(cx)
            .page()
            .slots()
            .iter()
            .map(|slot| slot.doc)
            .collect()
    })
}

/// Puts the caret at the start of the page's scene `index`.
fn caret_in(cx: &mut TestAppContext, win: &Win, index: usize) {
    let doc = page_docs(cx, win)[index];
    with(cx, win, |_, cx| {
        let prose = win.view.read(cx).prose().clone();
        let block = win
            .view
            .read(cx)
            .session()
            .read(cx)
            .store()
            .get(doc)
            .unwrap()
            .doc
            .blocks[0]
            .id;
        prose.update(cx, |page, cx| {
            let place = estel_ui::prose::place::Place {
                doc,
                block,
                byte: 0,
                affinity: Default::default(),
            };
            page.set_selection(Some(estel_ui::prose::place::Selection {
                anchor: place,
                head: place,
            }));
            cx.notify();
        });
    });
}

fn scene_markdown(cx: &mut TestAppContext, win: &Win, index: usize) -> String {
    let doc = page_docs(cx, win)[index];
    win.view.read_with(cx, |main, cx| {
        main.session()
            .read(cx)
            .store()
            .get(doc)
            .unwrap()
            .doc
            .to_markdown()
            .unwrap()
    })
}

#[gpui_kit::test]
async fn the_bars_keep_their_heights_at_every_size_and_in_every_theme(cx: &mut TestAppContext) {
    let win = open(cx, SCENE_TAB).await;
    for (width, height) in [(1024.0, 680.0), (1440.0, 900.0), (2560.0, 1400.0)] {
        resize(cx, &win, width, height);
        for theme in ThemeName::ALL {
            with(cx, &win, |window, cx| {
                window.dispatch_action(Box::new(SetTheme(theme)), cx);
            });
            let crumb = rect_of(cx, &win, "breadcrumb").expect("a breadcrumb");
            let bar = rect_of(cx, &win, "format-bar").expect("a formatting bar");
            let status = rect_of(cx, &win, "status-bar").expect("a status bar");
            let page = rect_of(cx, &win, "prose-editor").expect("a page");
            assert_eq!(
                (crumb.y, crumb.height),
                (36.0 + 34.0, 26.0),
                "{width} {theme:?}"
            );
            assert_eq!(
                (bar.y, bar.height),
                (crumb.bottom(), 30.0),
                "{width} {theme:?}"
            );
            assert_eq!(page.y, bar.bottom(), "{width} {theme:?}");
            assert_eq!(
                (status.y, status.width, status.height),
                (height - 24.0, width, 24.0),
                "{width} {theme:?}"
            );
            let rail = rect_of(cx, &win, "story-timeline").expect("a timeline");
            assert_eq!(rail.width, 16.0);
            assert_eq!(rail.x, page.right(), "the rail stands right of the page");
            assert_eq!(rail.bottom(), status.y);
        }
    }
}

#[gpui_kit::test]
async fn the_breadcrumb_names_the_caret_s_scene_and_follows_it(cx: &mut TestAppContext) {
    let win = open(cx, MANUSCRIPT_TAB).await;
    focus_page(cx, &win);
    caret_in(cx, &win, 0);
    assert_eq!(
        value_of(cx, &win, "breadcrumb").as_deref(),
        Some("Chapter 1 › 01. Inside the Vault")
    );
    assert_eq!(
        value_of(cx, &win, "chronology-pill").as_deref(),
        Some("Day 14")
    );
    caret_in(cx, &win, 2);
    assert_eq!(
        value_of(cx, &win, "breadcrumb").as_deref(),
        Some("Chapter 2 › 01. Gamma")
    );
    // No label yet: the pill reads its name.
    assert_eq!(
        value_of(cx, &win, "chronology-pill").as_deref(),
        Some("Chronology")
    );
}

#[gpui_kit::test]
async fn bold_shows_pressed_where_the_caret_writes_bold(cx: &mut TestAppContext) {
    let win = open(cx, SCENE_TAB).await;
    focus_page(cx, &win);
    press(cx, &win, "end");
    assert_eq!(value_of(cx, &win, "format-text-b").as_deref(), Some(""));
    press(cx, &win, "ctrl-b");
    assert_eq!(
        value_of(cx, &win, "format-text-b").as_deref(),
        Some("pressed")
    );
    type_text(cx, &win, " Bold");
    assert_eq!(
        value_of(cx, &win, "format-text-b").as_deref(),
        Some("pressed")
    );
    press(cx, &win, "home");
    assert_eq!(value_of(cx, &win, "format-text-b").as_deref(), Some(""));
}

#[gpui_kit::test]
async fn a_button_does_what_its_key_does_and_keeps_the_selection(cx: &mut TestAppContext) {
    let by_key = open(cx, SCENE_TAB).await;
    focus_page(cx, &by_key);
    press(cx, &by_key, "home shift-end ctrl-b");
    let keyed = scene_markdown(cx, &by_key, 0);
    assert!(keyed.contains("**One two three.**"), "{keyed}");

    let by_click = open(cx, SCENE_TAB).await;
    focus_page(cx, &by_click);
    press(cx, &by_click, "home shift-end");
    let before = by_click
        .view
        .read_with(cx, |main, cx| main.prose().read(cx).selection());
    with(cx, &by_click, |window, cx| {
        window.click("format-text-b", cx)
    });
    assert_eq!(scene_markdown(cx, &by_click, 0), keyed);
    let after = by_click
        .view
        .read_with(cx, |main, cx| main.prose().read(cx).selection());
    assert_eq!(after, before, "the selection stays");
    let focused = with(cx, &by_click, |window, cx| {
        let main = by_click.view.read(cx);
        main.prose().read(cx).focus_handle().is_focused(window)
    });
    assert!(focused, "the page keeps the focus");
    // One step back undoes it.
    press(cx, &by_click, "ctrl-z");
    assert!(!scene_markdown(cx, &by_click, 0).contains("**"));
}

#[gpui_kit::test]
async fn the_style_control_shows_and_sets_the_caret_s_block_style(cx: &mut TestAppContext) {
    let win = open(cx, SCENE_TAB).await;
    focus_page(cx, &win);
    assert_eq!(value_of(cx, &win, "format-style").as_deref(), Some("Body"));
    with(cx, &win, |window, cx| {
        window.dispatch_action(Box::new(SetBlockStyle(Style::Heading(2))), cx);
    });
    assert_eq!(
        value_of(cx, &win, "format-style").as_deref(),
        Some("Heading 2")
    );
    assert!(scene_markdown(cx, &win, 0).contains("\n## One two three."));
    with(cx, &win, |window, cx| window.click("format-style", cx));
    let open = win
        .view
        .read_with(cx, |main, _| main.overlays.menu.is_some());
    assert!(open, "the styles' menu opens");
}

#[gpui_kit::test]
async fn the_buttons_measure_28_by_24_and_stand_in_their_groups(cx: &mut TestAppContext) {
    let win = open(cx, SCENE_TAB).await;
    let style = rect_of(cx, &win, "format-style").expect("the style control");
    let at = |cx: &mut TestAppContext, id: &str| rect_of(cx, &win, id).expect(id);
    let order = [
        "format-divider-0",
        "format-text-b",
        "format-text-italic",
        "format-text-strikethrough",
        "format-divider-1",
        "format-list-bullets",
        "format-list-numbers",
        "format-divider-2",
        "format-asterisk",
    ];
    let mut left = style.right();
    for id in order {
        let rect = at(cx, id);
        assert!(rect.x >= left, "{id} at {} stands after {left}", rect.x);
        if id.starts_with("format-divider") {
            assert_eq!((rect.width, rect.height), (1.0, 16.0), "{id}");
        } else {
            assert_eq!((rect.width, rect.height), (28.0, 24.0), "{id}");
        }
        left = rect.right();
    }
}

#[gpui_kit::test]
async fn the_status_row_stands_still_while_a_count_keeps_its_digits(cx: &mut TestAppContext) {
    let win = open(cx, SCENE_TAB).await;
    focus_page(cx, &win);
    press(cx, &win, "end");
    let parts = |cx: &mut TestAppContext| {
        ["status-first", "status-dot", "status-second"]
            .map(|id| rect_of(cx, &win, id).expect(id))
            .map(|rect| (rect.x, rect.right()))
    };
    let counts = |cx: &mut TestAppContext| value_of(cx, &win, "status-counts").unwrap();
    assert_eq!(counts(cx), "Manuscript: 7 w · Scene: 3 w");
    let before = parts(cx);
    type_text(cx, &win, " four");
    assert_eq!(counts(cx), "Manuscript: 8 w · Scene: 4 w");
    assert_eq!(parts(cx), before, "no part moved");
    type_text(cx, &win, " five");
    assert_eq!(counts(cx), "Manuscript: 9 w · Scene: 5 w");
    assert_eq!(parts(cx), before, "no part moved");
}

#[gpui_kit::test]
async fn choosing_the_style_the_control_shows_changes_nothing(cx: &mut TestAppContext) {
    let win = open(cx, SCENE_TAB).await;
    focus_page(cx, &win);
    with(cx, &win, |window, cx| {
        window.click("format-list-bullets", cx)
    });
    let before = scene_markdown(cx, &win, 0);
    assert!(before.contains("\n- One two three."), "{before}");
    assert_eq!(value_of(cx, &win, "format-style").as_deref(), Some("Body"));
    with(cx, &win, |window, cx| window.click("format-style", cx));
    cx.executor().advance_clock(Duration::from_millis(200));
    // The first row is the style shown.
    assert_eq!(
        label_of(cx, &win, ("menu-row", 0usize)).as_deref(),
        Some("Body")
    );
    with(cx, &win, |window, cx| {
        window.click(("menu-row", 0usize), cx)
    });
    cx.run_until_parked();
    assert_eq!(scene_markdown(cx, &win, 0), before, "the list stays");
    // Another style does change the block.
    with(cx, &win, |window, cx| window.click("format-style", cx));
    cx.executor().advance_clock(Duration::from_millis(200));
    with(cx, &win, |window, cx| {
        window.click(("menu-row", 4usize), cx)
    });
    cx.run_until_parked();
    assert!(scene_markdown(cx, &win, 0).contains("\n> One two three."));
}

#[gpui_kit::test]
async fn the_list_and_scene_break_buttons_change_the_block_in_one_step(cx: &mut TestAppContext) {
    let win = open(cx, SCENE_TAB).await;
    focus_page(cx, &win);
    with(cx, &win, |window, cx| {
        window.click("format-list-bullets", cx)
    });
    assert!(scene_markdown(cx, &win, 0).contains("\n- One two three."));
    assert_eq!(
        value_of(cx, &win, "format-list-bullets").as_deref(),
        Some("pressed")
    );
    with(cx, &win, |window, cx| {
        window.click("format-list-numbers", cx)
    });
    assert!(scene_markdown(cx, &win, 0).contains("\n1. One two three."));
    with(cx, &win, |window, cx| {
        window.click("format-list-numbers", cx)
    });
    assert!(scene_markdown(cx, &win, 0).contains("\nOne two three."));
    press(cx, &win, "end");
    with(cx, &win, |window, cx| window.click("format-asterisk", cx));
    // The file writes a scene break as a rule; the page draws it `* * *`.
    let text = scene_markdown(cx, &win, 0);
    assert!(text.trim_end().ends_with("One two three.\n\n---"), "{text}");
    press(cx, &win, "ctrl-z");
    let text = scene_markdown(cx, &win, 0);
    assert!(text.trim_end().ends_with("One two three."), "{text}");
}

#[gpui_kit::test]
async fn the_counts_follow_typing_and_selecting_and_leave_markers_out(cx: &mut TestAppContext) {
    let win = open(cx, SCENE_TAB).await;
    focus_page(cx, &win);
    assert_eq!(
        value_of(cx, &win, "status-counts").as_deref(),
        Some("Manuscript: 7 w · Scene: 3 w")
    );
    press(cx, &win, "end");
    type_text(cx, &win, " Four");
    assert_eq!(
        value_of(cx, &win, "status-counts").as_deref(),
        Some("Manuscript: 8 w · Scene: 4 w")
    );
    type_text(cx, &win, " [TODO: five words of note here]");
    assert_eq!(
        value_of(cx, &win, "status-counts").as_deref(),
        Some("Manuscript: 8 w · Scene: 4 w")
    );
    press(cx, &win, "home shift-ctrl-right shift-ctrl-right");
    assert_eq!(
        value_of(cx, &win, "status-counts").as_deref(),
        Some("Selection: 2 w · Scene: 4 w")
    );
    press(cx, &win, "end");
    assert_eq!(
        value_of(cx, &win, "status-counts").as_deref(),
        Some("Manuscript: 8 w · Scene: 4 w")
    );
}

#[gpui_kit::test]
async fn hovering_the_counts_shows_the_chapter_s(cx: &mut TestAppContext) {
    let win = open(cx, SCENE_TAB).await;
    focus_page(cx, &win);
    with(cx, &win, |window, cx| window.hover("status-counts", cx));
    cx.executor().advance_clock(Duration::from_millis(550));
    assert_eq!(
        label_of(cx, &win, "tooltip-text").as_deref(),
        Some("Chapter 1: 5 w")
    );
}

#[gpui_kit::test]
async fn the_toast_stands_12_px_above_the_status_bar(cx: &mut TestAppContext) {
    let win = open(cx, SCENE_TAB).await;
    let (status, corner) = win.view.read_with(cx, |main, cx| {
        (
            main.layout().status_bar,
            main.overlays.toast.read(cx).corner(),
        )
    });
    assert_eq!(status.height, 24.0);
    assert_eq!(corner.1, status.y - 12.0);
}

#[gpui_kit::test]
async fn the_day_label_is_written_by_enter_and_esc_puts_it_back(cx: &mut TestAppContext) {
    let win = open(cx, SCENE_TAB).await;
    focus_page(cx, &win);
    let file = win.folder.path().join("manuscript/One/a.md");
    with(cx, &win, |window, cx| window.click("chronology-pill", cx));
    assert!(rect_of(cx, &win, "chronology-picker").is_some());
    press(cx, &win, "backspace");
    type_text(cx, &win, "Day 15 — Dawn");
    press(cx, &win, "escape");
    assert!(rect_of(cx, &win, "chronology-picker").is_none());
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("chronology: Day 14\n")
    );
    with(cx, &win, |window, cx| window.click("chronology-pill", cx));
    press(cx, &win, "backspace");
    type_text(cx, &win, "Day 15 — Dawn");
    press(cx, &win, "enter");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "---\nid: s1\ntitle: Inside the Vault\nchronology: Day 15 — Dawn\n---\n\nOne two three.\n"
    );
    assert_eq!(
        value_of(cx, &win, "chronology-pill").as_deref(),
        Some("Day 15 — Dawn")
    );
    let focused = with(cx, &win, |window, cx| {
        let main = win.view.read(cx);
        main.prose().read(cx).focus_handle().is_focused(window)
    });
    assert!(focused, "the page has the focus back");
    // An empty label takes the line away.
    with(cx, &win, |window, cx| window.click("chronology-pill", cx));
    press(cx, &win, "backspace enter");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "---\nid: s1\ntitle: Inside the Vault\n---\n\nOne two three.\n"
    );
}

const DAWN: &str =
    "---\nid: s1\ntitle: Inside the Vault\nchronology: Day 15 — Dawn\n---\n\nOne two three.\n";

/// Opens the picker on the first scene and types a new label into it.
async fn typed_label(cx: &mut TestAppContext) -> (Win, std::path::PathBuf) {
    let win = open(cx, SCENE_TAB).await;
    focus_page(cx, &win);
    let file = win.folder.path().join("manuscript/One/a.md");
    with(cx, &win, |window, cx| window.click("chronology-pill", cx));
    press(cx, &win, "backspace");
    type_text(cx, &win, "Day 15 — Dawn");
    assert!(rect_of(cx, &win, "chronology-picker").is_some());
    (win, file)
}

#[gpui_kit::test]
async fn the_picker_s_caret_is_the_primary_ink_in_every_theme(cx: &mut TestAppContext) {
    let (win, _) = typed_label(cx).await;
    cx.update_window(win.handle, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    for theme in ThemeName::ALL {
        with(cx, &win, |window, cx| {
            window.dispatch_action(Box::new(SetTheme(theme)), cx);
        });
        // A key shows the caret at once.
        press(cx, &win, "end");
        let field = rect_of(cx, &win, "chronology-text").expect("the field");
        let primary = gpui_kit::Hsla::from(
            estel_ui::theme::Theme::new(theme)
                .color(estel_ui::theme::Token::TextPrimary)
                .rgba(),
        );
        let want = gpui_kit::fill(gpui_kit::Bounds::default(), primary).background;
        let caret = with(cx, &win, |window, _| {
            let scale = window.scale_factor();
            window.painted_quads().into_iter().find(|quad| {
                let b = quad.bounds;
                let (x, y) = (b.origin.x.0 / scale, b.origin.y.0 / scale);
                b.size.width.0 / scale <= 2.0
                    && x >= field.x
                    && x <= field.right()
                    && y >= field.y - 4.0
                    && y <= field.bottom()
            })
        });
        let caret = caret.unwrap_or_else(|| panic!("a caret in {theme:?}"));
        assert_eq!(caret.background, want, "{theme:?}");
    }
}

#[gpui_kit::test]
async fn closing_the_tab_writes_the_label_typed_into_the_picker(cx: &mut TestAppContext) {
    let (win, file) = typed_label(cx).await;
    press(cx, &win, "ctrl-w");
    assert!(rect_of(cx, &win, "chronology-picker").is_none());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), DAWN);
}

#[gpui_kit::test]
async fn closing_the_window_writes_the_label_typed_into_the_picker(cx: &mut TestAppContext) {
    let (win, file) = typed_label(cx).await;
    assert!(VisualTestContext::from_window(win.handle, cx).simulate_close());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), DAWN);
}

#[gpui_kit::test]
async fn a_click_on_the_page_writes_the_label_typed_into_the_picker(cx: &mut TestAppContext) {
    let (win, file) = typed_label(cx).await;
    cx.update_window(win.handle, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    with(cx, &win, |window, cx| window.click("prose-editor", cx));
    assert!(rect_of(cx, &win, "chronology-picker").is_none());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), DAWN);
}

#[gpui_kit::test]
async fn the_picker_lists_nearby_labels_and_arrows_pick_one(cx: &mut TestAppContext) {
    let win = open(cx, MANUSCRIPT_TAB).await;
    focus_page(cx, &win);
    caret_in(cx, &win, 1);
    with(cx, &win, |window, cx| window.click("chronology-pill", cx));
    assert_eq!(
        label_of(cx, &win, ("chronology-row", 0usize)).as_deref(),
        Some("Day 14")
    );
    press(cx, &win, "down enter");
    let file = win.folder.path().join("manuscript/One/b.md");
    assert_eq!(
        std::fs::read_to_string(file).unwrap(),
        "---\nid: s2\nchronology: Day 14\n---\n\nFour five.\n"
    );
}

#[gpui_kit::test]
async fn the_picker_s_arrows_go_round_the_ends_as_a_menu_s_do(cx: &mut TestAppContext) {
    let win = open(cx, MANUSCRIPT_TAB).await;
    let docs = page_docs(cx, &win);
    win.view.update(cx, |main, cx| {
        main.session()
            .update(cx, |s, _| s.set_chronology(docs[2], Some("Day 16")))
            .unwrap();
    });
    focus_page(cx, &win);
    caret_in(cx, &win, 1);
    with(cx, &win, |window, cx| window.click("chronology-pill", cx));
    let lit = |cx: &mut TestAppContext| {
        win.view
            .read_with(cx, |main, _| main.picker.as_ref().unwrap().highlighted)
    };
    assert_eq!(lit(cx), None);
    let mut expected = None;
    for (key, back) in [("up", true), ("down", false), ("up", true), ("down", false)] {
        press(cx, &win, key);
        expected = estel_ui::kit::menu::step_in(2, expected, back);
        assert_eq!(lit(cx), expected, "after {key}");
    }
    // Up from nothing is the last row; down from the last is the first.
    assert_eq!(
        estel_ui::kit::menu::step_in(2, None, true),
        Some(1),
        "the shared rule"
    );
    assert_eq!(estel_ui::kit::menu::step_in(2, Some(1), false), Some(0));
    assert_eq!(estel_ui::kit::menu::step_in(2, Some(0), true), Some(1));
}

#[gpui_kit::test]
async fn hiding_the_timeline_gives_the_page_its_width_and_is_kept(cx: &mut TestAppContext) {
    let win = open(cx, SCENE_TAB).await;
    let wide = rect_of(cx, &win, "prose-editor").unwrap().width;
    with(cx, &win, |window, cx| {
        window.right_click("story-timeline", cx)
    });
    let open = win
        .view
        .read_with(cx, |main, _| main.overlays.menu.is_some());
    assert!(open, "the rail's menu opens");
    cx.executor().advance_clock(Duration::from_millis(200));
    with(cx, &win, |window, cx| {
        window.click(("menu-row", 0usize), cx)
    });
    assert!(rect_of(cx, &win, "story-timeline").is_none());
    assert_eq!(
        rect_of(cx, &win, "prose-editor").unwrap().width,
        wide + 16.0
    );
    assert!(rect_of(cx, &win, "page-scrollbar-band").is_some());
    let kept = std::fs::read_to_string(win.folder.path().join(".story/workspace.json")).unwrap();
    assert!(kept.contains("\"timeline_collapsed\": true"), "{kept}");
    // The thin scrollbar's menu brings the rail back.
    with(cx, &win, |window, cx| {
        window.right_click("page-scrollbar-band", cx)
    });
    cx.executor().advance_clock(Duration::from_millis(200));
    with(cx, &win, |window, cx| {
        window.click(("menu-row", 0usize), cx)
    });
    assert!(rect_of(cx, &win, "story-timeline").is_some());
    assert_eq!(rect_of(cx, &win, "prose-editor").unwrap().width, wide);
}

#[gpui_kit::test]
async fn a_selection_across_scenes_counts_every_part_and_no_marker(cx: &mut TestAppContext) {
    let win = open(cx, MANUSCRIPT_TAB).await;
    focus_page(cx, &win);
    let docs = page_docs(cx, &win);
    with(cx, &win, |_, cx| {
        let main = win.view.read(cx);
        let store = main.session().read(cx).store();
        let place = |doc: DocId, end: bool| {
            let block = store.get(doc).unwrap().doc.blocks.last().unwrap();
            estel_ui::prose::place::Place {
                doc,
                block: block.id,
                byte: if end { block.text().len() } else { 0 },
                affinity: Default::default(),
            }
        };
        let selection = estel_ui::prose::place::Selection {
            anchor: place(docs[0], false),
            head: place(docs[2], true),
        };
        let prose = main.prose().clone();
        prose.update(cx, |page, cx| {
            page.set_selection(Some(selection));
            cx.notify();
        });
    });
    let counts = value_of(cx, &win, "status-counts").expect("the counts");
    // The caret is at the end, in the third scene.
    assert_eq!(counts, "Selection: 7 w · Scene: 2 w");
}

fn long_scene_window_session() -> tempfile::TempDir {
    let folder = project(SCENE_TAB);
    let body: Vec<String> = (0..300)
        .map(|n| format!("Paragraph {n} of a long scene that fills many pages."))
        .collect();
    write(
        folder.path(),
        "manuscript/One/a.md",
        &format!("---\nid: s1\n---\n\n{}\n", body.join("\n\n")),
    );
    folder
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

fn scroll_top(cx: &mut TestAppContext, win: &Win) -> f64 {
    win.view
        .read_with(cx, |main, cx| main.prose().read(cx).page().scroll_top())
}

/// The quads drawn inside the rail, in window pixels.
fn rail_quads(cx: &mut TestAppContext, win: &Win) -> Vec<(Rect, gpui_kit::Quad)> {
    let rail = rect_of(cx, win, "story-timeline").expect("a timeline");
    with(cx, win, |window, _| {
        let scale = window.scale_factor();
        window
            .painted_quads()
            .into_iter()
            .filter_map(|quad| {
                let b = quad.bounds;
                let r = Rect::new(
                    b.origin.x.0 / scale,
                    b.origin.y.0 / scale,
                    b.size.width.0 / scale,
                    b.size.height.0 / scale,
                );
                let inside = r.x >= rail.x
                    && r.right() <= rail.right() + 0.01
                    && r.y >= rail.y
                    && r.bottom() <= rail.bottom() + 0.01
                    && r.width < rail.width - 1.0;
                inside.then_some((r, quad))
            })
            .collect()
    })
}

fn solid(theme: ThemeName, token: estel_ui::theme::Token) -> gpui_kit::Background {
    let ink = gpui_kit::Hsla::from(estel_ui::theme::Theme::new(theme).color(token).rgba());
    gpui_kit::fill(gpui_kit::Bounds::default(), ink).background
}

#[gpui_kit::test]
async fn the_rail_s_ticks_and_pips_have_their_sizes_and_exact_inks_on_whole_pixels(
    cx: &mut TestAppContext,
) {
    use estel_ui::theme::Token;
    let win = open(cx, MANUSCRIPT_TAB).await;
    for scale in [1.0, 1.25, 1.5, 2.0] {
        cx.simulate_window_scale_factor_change(win.handle, scale);
        for theme in ThemeName::ALL {
            with(cx, &win, |window, cx| {
                window.dispatch_action(Box::new(SetTheme(theme)), cx);
            });
            let quads = rail_quads(cx, &win);
            let ticks: Vec<_> = quads
                .iter()
                .filter(|(_, q)| q.background == solid(theme, Token::BorderStrong))
                .map(|(r, _)| (r.width, r.height))
                .collect();
            // Two chapters, three scenes: two long ticks and one short.
            let mut lengths: Vec<f32> = ticks.iter().map(|t| t.0).collect();
            lengths.sort_by(f32::total_cmp);
            let near = |a: f32, b: f32| (a - b).abs() <= 1.0 / scale;
            assert_eq!(lengths.len(), 3, "{scale} {theme:?}");
            assert!(near(lengths[0], 6.0), "{lengths:?} {scale}");
            assert!(
                near(lengths[1], 10.0) && near(lengths[2], 10.0),
                "{lengths:?}"
            );
            assert!(ticks.iter().all(|t| near(t.1, 1.0)), "{ticks:?}");
            let pips: Vec<usize> = (0..quads.len())
                .filter(|&at| quads[at].1.background == solid(theme, Token::MarkerTodo))
                .collect();
            assert_eq!(pips.len(), 1, "one pip in {theme:?} at {scale}");
            let (pip, quad) = &quads[pips[0]];
            assert!(near(pip.width, 8.0) && near(pip.height, 3.0), "{pip:?}");
            // On whole device pixels, at full strength.
            let b = quad.bounds;
            for v in [b.origin.x.0, b.origin.y.0, b.size.width.0, b.size.height.0] {
                assert_eq!(v, v.round(), "{scale} {theme:?} {b:?}");
            }
            // Nothing drawn after it covers it: the page is short, so the
            // thumb spans the whole rail.
            let covers = |r: &Rect| {
                r.x < pip.right() && pip.x < r.right() && r.y < pip.bottom() && pip.y < r.bottom()
            };
            assert!(
                quads[pips[0] + 1..].iter().all(|(r, _)| !covers(r)),
                "the pip is drawn over in {theme:?} at {scale}"
            );
        }
    }
}

#[gpui_kit::test]
async fn a_short_page_has_a_full_thumb_and_no_thin_scrollbar(cx: &mut TestAppContext) {
    let win = open(cx, SCENE_TAB).await;
    let rail = rect_of(cx, &win, "story-timeline").expect("a timeline");
    let thumb = value_of(cx, &win, "story-timeline").expect("the thumb");
    // The canvas stands inside the rail's left border.
    assert_eq!(thumb, format!("0 {}", rail.height));
    hide_timeline(cx, &win);
    assert!(rect_of(cx, &win, "page-scrollbar-band").is_some());
    assert_eq!(bar_thumbs(cx, &win), 0, "no bar");
    // A long page has one.
    let long = open_folder(cx, long_scene_window_session()).await;
    hide_timeline(cx, &long);
    assert_eq!(bar_thumbs(cx, &long), 1, "a bar");
}

/// The thumbs of thin scrollbars drawn along the page's right edge: 4 px
/// wide and taller than a mark.
fn bar_thumbs(cx: &mut TestAppContext, win: &Win) -> usize {
    let page = rect_of(cx, win, "prose-editor").expect("a page");
    with(cx, win, |window, _| {
        let scale = window.scale_factor();
        window
            .painted_quads()
            .into_iter()
            .filter(|quad| {
                let b = quad.bounds;
                let x = b.origin.x.0 / scale;
                (b.size.width.0 / scale - 4.0).abs() < 0.01
                    && b.size.height.0 / scale > 10.0
                    && x > page.right() - 12.0
                    && x < page.right()
            })
            .count()
    })
}

fn hide_timeline(cx: &mut TestAppContext, win: &Win) {
    with(cx, win, |window, cx| {
        window.right_click("story-timeline", cx)
    });
    cx.executor().advance_clock(Duration::from_millis(200));
    with(cx, win, |window, cx| window.click(("menu-row", 0usize), cx));
    assert!(rect_of(cx, win, "story-timeline").is_none());
}

#[gpui_kit::test]
async fn the_thumb_drags_with_the_pointer_even_off_the_rail(cx: &mut TestAppContext) {
    let win = open_folder(cx, long_scene_window_session()).await;
    let rail = rect_of(cx, &win, "story-timeline").expect("a timeline");
    let (total, seen) = win.view.read_with(cx, |main, cx| {
        let page = main.prose().read(cx).page();
        (page.total_height(), page.viewport_height())
    });
    let (_, height) = estel_ui::prose::timeline::thumb(total, seen, 0.0, rail.height);
    let mut visual = VisualTestContext::from_window(win.handle, cx);
    let x = rail.x + rail.width / 2.0;
    let held = rail.y + height / 2.0;
    let none = gpui_kit::Modifiers::default();
    visual.simulate_mouse_down(
        gpui_kit::point(px(x), px(held)),
        gpui_kit::MouseButton::Left,
        none,
    );
    // A press on the thumb does not move the page.
    assert_eq!(scroll_top(cx, &win), 0.0);
    let mut visual = VisualTestContext::from_window(win.handle, cx);
    visual.simulate_mouse_move(
        gpui_kit::point(px(x), px(held + 100.0)),
        Some(gpui_kit::MouseButton::Left),
        none,
    );
    let wanted = estel_ui::prose::timeline::top_for(100.0, total, seen, rail.height);
    assert!((scroll_top(cx, &win) - wanted).abs() < 1.0);
    // Off the rail, over the page, the thumb still follows.
    let mut visual = VisualTestContext::from_window(win.handle, cx);
    visual.simulate_mouse_move(
        gpui_kit::point(px(x - 400.0), px(held + 200.0)),
        Some(gpui_kit::MouseButton::Left),
        none,
    );
    let wanted = estel_ui::prose::timeline::top_for(200.0, total, seen, rail.height);
    assert!((scroll_top(cx, &win) - wanted).abs() < 1.0);
    let mut visual = VisualTestContext::from_window(win.handle, cx);
    visual.simulate_mouse_up(
        gpui_kit::point(px(x - 400.0), px(held + 200.0)),
        gpui_kit::MouseButton::Left,
        none,
    );
    // Let go, the pointer moves the page no more.
    let before = scroll_top(cx, &win);
    let mut visual = VisualTestContext::from_window(win.handle, cx);
    visual.simulate_mouse_move(gpui_kit::point(px(x), px(held + 300.0)), None, none);
    assert_eq!(scroll_top(cx, &win), before);
}

#[gpui_kit::test]
async fn a_press_on_a_menu_or_the_picker_over_the_rail_never_reaches_it(cx: &mut TestAppContext) {
    let win = open_folder(cx, long_scene_window_session()).await;
    let rail = rect_of(cx, &win, "story-timeline").expect("a timeline");
    // The rail's own menu opens at the press and covers part of the rail.
    let near_bottom = gpui_kit::point(px(rail.x + rail.width - 2.0), px(rail.bottom() - 60.0));
    let offset = near_bottom - gpui_kit::point(px(rail.x), px(rail.y));
    with(cx, &win, |window, cx| {
        window.click_with_options(
            "story-timeline",
            gpui_kit::test::ClickOptions::new()
                .with_offset(offset)
                .with_button(gpui_kit::MouseButton::Right),
            cx,
        )
    });
    cx.executor().advance_clock(Duration::from_millis(200));
    let menu = rect_of(cx, &win, "menu").expect("a menu");
    let over = gpui_kit::point(px(rail.x + 2.0), px(menu.y + menu.height / 2.0));
    assert!(
        menu.x < rail.x + 2.0 && menu.right() > rail.x + 2.0,
        "{menu:?} {rail:?}"
    );
    let mut visual = VisualTestContext::from_window(win.handle, cx);
    let none = gpui_kit::Modifiers::default();
    visual.simulate_mouse_move(over, None, none);
    let mut visual = VisualTestContext::from_window(win.handle, cx);
    visual.simulate_event(gpui_kit::ScrollEvent {
        position: over,
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.0), px(-300.0))),
        ..Default::default()
    });
    assert_eq!(
        scroll_top(cx, &win),
        0.0,
        "the wheel over the menu left the page"
    );
    let mut visual = VisualTestContext::from_window(win.handle, cx);
    visual.simulate_mouse_down(over, gpui_kit::MouseButton::Left, none);
    assert_eq!(scroll_top(cx, &win), 0.0, "the rail did not jump");
    let mut visual = VisualTestContext::from_window(win.handle, cx);
    visual.simulate_mouse_up(over, gpui_kit::MouseButton::Left, none);
    let mut visual = VisualTestContext::from_window(win.handle, cx);
    visual.simulate_mouse_move(
        gpui_kit::point(px(rail.x + 2.0), px(rail.bottom() - 2.0)),
        Some(gpui_kit::MouseButton::Left),
        none,
    );
    assert_eq!(scroll_top(cx, &win), 0.0, "and holds no thumb");
    // The picker's panel ends on the rail's left edge, over its top rows:
    // a press on its last column stays with the panel.
    with(cx, &win, |window, cx| window.press("escape", cx));
    cx.executor().advance_clock(Duration::from_millis(200));
    focus_page(cx, &win);
    with(cx, &win, |window, cx| window.click("chronology-pill", cx));
    let panel = rect_of(cx, &win, "chronology-picker").expect("the picker");
    assert_eq!(panel.right(), rail.x, "{panel:?} {rail:?}");
    assert!(panel.bottom() > rail.y, "{panel:?} {rail:?}");
    let over = gpui_kit::point(px(panel.right() - 0.5), px(panel.bottom() - 2.0));
    let mut visual = VisualTestContext::from_window(win.handle, cx);
    visual.simulate_mouse_down(over, gpui_kit::MouseButton::Left, none);
    let mut visual = VisualTestContext::from_window(win.handle, cx);
    visual.simulate_mouse_move(
        gpui_kit::point(px(rail.x + 2.0), px(rail.bottom() - 2.0)),
        Some(gpui_kit::MouseButton::Left),
        none,
    );
    assert_eq!(scroll_top(cx, &win), 0.0, "the rail did not jump or grab");
    assert!(rect_of(cx, &win, "chronology-picker").is_some());
}

#[gpui_kit::test]
async fn a_click_on_the_timeline_jumps_and_the_wheel_over_it_scrolls(cx: &mut TestAppContext) {
    let win = open_folder(cx, long_scene_window_session()).await;
    let top = |cx: &mut TestAppContext| scroll_top(cx, &win);
    assert_eq!(top(cx), 0.0);
    let rail = rect_of(cx, &win, "story-timeline").expect("a timeline");
    with(cx, &win, |window, cx| {
        window.click_at(
            "story-timeline",
            gpui_kit::point(px(rail.width / 2.0), px(rail.height - 2.0)),
            cx,
        );
    });
    let (bottom, most) = win.view.read_with(cx, |main, cx| {
        let page = main.prose().read(cx).page();
        (
            page.scroll_top(),
            page.total_height() - page.viewport_height(),
        )
    });
    assert!((bottom - most).abs() < 1.0, "{bottom} against {most}");
    with(cx, &win, |window, cx| {
        window.scroll(
            "story-timeline",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.0), px(300.0))),
            cx,
        );
    });
    assert!(top(cx) < bottom, "the wheel over the rail scrolls the page");
}
