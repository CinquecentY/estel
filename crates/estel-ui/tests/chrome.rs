//! The window's own chrome: the title bar's parts and where they sit, the
//! buttons with and without a frame of the compositor, and the size and
//! place the window keeps between starts.

use estel_io::config::{GlobalConfig, Read, WindowPlace};
use estel_ui::theme::ThemeName;
use estel_ui::title_bar::{CLOSE, HEIGHT, MAXIMISE, MINIMISE};
use estel_ui::{
    ConfigFile, MainWindow, Notice, SetTheme, open_main_window, open_main_window_keeping_place,
    open_notice_window,
};
use estel_workspace::WorkspaceSession;
use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, AppContext, Decorations, Entity, Role, TestAppContext, Tiling,
    VisualTestContext, px, size,
};

fn project(title: &str) -> (tempfile::TempDir, WorkspaceSession) {
    let folder = tempfile::tempdir().expect("a temporary folder");
    estel_io::project::write_plain_project(folder.path(), title, &[("a.md", "One.\n")])
        .expect("a project");
    let (session, _) = WorkspaceSession::open_project(folder.path()).expect("a project");
    (folder, session)
}

async fn open(cx: &mut TestAppContext, title: &str) -> (tempfile::TempDir, AnyWindowHandle) {
    let (folder, handle, _) = open_with_view(cx, title).await;
    (folder, handle)
}

async fn open_with_view(
    cx: &mut TestAppContext,
    title: &str,
) -> (tempfile::TempDir, AnyWindowHandle, Entity<MainWindow>) {
    cx.update(gpui_kit::init);
    let (folder, session) = project(title);
    let (handle, view) = cx
        .update(|cx| open_main_window(cx, ThemeName::SlateDark, session))
        .await
        .expect("the main window opens");
    // The window asks for a frame of its own. The test platform does not
    // answer that request, so on Linux the tests give the window what a
    // desktop that grants it would.
    if cfg!(target_os = "linux") {
        cx.simulate_window_decorations_change(
            handle,
            Decorations::Client {
                tiling: Tiling::default(),
            },
        );
        draw(cx, handle);
    }
    (folder, handle, view)
}

fn draw(cx: &mut TestAppContext, handle: AnyWindowHandle) {
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .expect("the window is open");
}

fn bounds_of(cx: &mut TestAppContext, handle: AnyWindowHandle, id: &str) -> (f32, f32, f32, f32) {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let b = window.find(id.to_owned()).bounds();
        (
            f32::from(b.origin.x),
            f32::from(b.origin.y),
            f32::from(b.size.width),
            f32::from(b.size.height),
        )
    })
    .expect("the window is open")
}

fn viewport(cx: &mut TestAppContext, handle: AnyWindowHandle) -> (f32, f32) {
    cx.update_window(handle, |_, window, _| {
        let v = window.viewport_size();
        (f32::from(v.width), f32::from(v.height))
    })
    .expect("the window is open")
}

fn resize(cx: &mut TestAppContext, handle: AnyWindowHandle, width: f32, height: f32) {
    VisualTestContext::from_window(handle, cx).simulate_resize(size(px(width), px(height)));
    draw(cx, handle);
}

fn has(cx: &mut TestAppContext, handle: AnyWindowHandle, id: &str) -> bool {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.try_find(id.to_owned()).is_some()
    })
    .expect("the window is open")
}

const BUTTONS: [&str; 3] = ["window-minimise", "window-maximise", "window-close"];

#[gpui_kit::test]
async fn the_bar_is_36_px_high_at_every_size_in_every_theme_and_when_inactive(
    cx: &mut TestAppContext,
) {
    let (_folder, handle) = open(cx, "Iron & Rust").await;
    for (width, height) in [(1024.0, 680.0), (1920.0, 1080.0), (2560.0, 1400.0)] {
        resize(cx, handle, width, height);
        for theme in ThemeName::ALL {
            cx.dispatch_action(handle, SetTheme(theme));
            let (x, y, w, h) = bounds_of(cx, handle, "title-bar");
            assert_eq!(
                (x, y, w, h),
                (0.0, 0.0, width, HEIGHT),
                "{width}×{height} {theme:?}"
            );
        }
    }
    VisualTestContext::from_window(handle, cx).deactivate_window();
    let (_, _, _, h) = bounds_of(cx, handle, "title-bar");
    assert_eq!(h, HEIGHT, "inactive");
    let (_, page_top, _, _) = bounds_of(cx, handle, "prose-editor");
    // Under the bar stand the tab strip, the breadcrumb and the
    // formatting bar, then the page.
    assert_eq!(
        page_top,
        HEIGHT + 34.0 + 26.0 + 30.0,
        "the page starts under the bar, the tabs and the page's bars"
    );
}

#[gpui_kit::test]
async fn the_parts_stand_in_order_with_the_buttons_at_the_right_edge(cx: &mut TestAppContext) {
    let (_folder, handle) = open(cx, "Iron & Rust").await;
    resize(cx, handle, 1440.0, 900.0);
    let (width, _) = viewport(cx, handle);
    let wordmark = bounds_of(cx, handle, "title-bar-wordmark");
    let divider = bounds_of(cx, handle, "title-bar-divider");
    let story = bounds_of(cx, handle, "title-bar-story");
    let caption = bounds_of(cx, handle, "title-bar-caption");
    let slot = bounds_of(cx, handle, "title-bar-slot");
    assert_eq!(wordmark.0, 12.0, "12 px before the mark");
    assert!(wordmark.0 < divider.0 && divider.0 < story.0 && story.0 <= caption.0);
    assert_eq!((divider.2, divider.3), (1.0, 16.0), "a hairline 16 px high");
    // The slot holds the Quick Open icon, the left-dock toggle 6 px after
    // it, then a hairline 8 px from either side, against the buttons.
    let icon = bounds_of(cx, handle, "title-bar-quick-open");
    let dock = bounds_of(cx, handle, "title-bar-left-dock");
    let hairline = bounds_of(cx, handle, "title-bar-slot-divider");
    assert_eq!((icon.2, icon.3), (28.0, 28.0), "a 28 px icon button");
    assert_eq!((dock.2, dock.3), (28.0, 28.0), "a 28 px icon button");
    assert_eq!(icon.0, slot.0);
    assert_eq!(dock.0, icon.0 + 28.0 + 6.0);
    assert_eq!(hairline.0, dock.0 + 28.0 + 8.0);
    assert_eq!((hairline.2, hairline.3), (1.0, 16.0));
    assert_eq!(slot.2, 28.0 + 6.0 + 28.0 + 8.0 + 1.0 + 8.0);
    assert_eq!(slot.0 + slot.2, width - 3.0 * 36.0);
    let mut right = width;
    for id in BUTTONS.iter().rev() {
        let (x, y, w, h) = bounds_of(cx, handle, id);
        assert_eq!(
            (w, h, y),
            (36.0, HEIGHT - 1.0, 0.0),
            "{id} fills the bar above its hairline"
        );
        assert_eq!(x + w, right, "{id} sits against the next one");
        right = x;
    }
    assert!(caption.2 > 400.0, "the middle takes the free width");
    assert!(
        caption.0 + caption.2 <= right,
        "the middle ends before the buttons"
    );
}

#[gpui_kit::test]
async fn the_buttons_are_named_and_never_take_the_keyboard_focus(cx: &mut TestAppContext) {
    let (_folder, handle) = open(cx, "Iron & Rust").await;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        for (id, label) in BUTTONS.iter().zip([MINIMISE, MAXIMISE, CLOSE]) {
            let button = window.find(*id);
            assert_eq!(button.role(), Some(Role::Button), "{id}");
            assert_eq!(button.label(), Some(label), "{id}");
            assert_eq!(button.focused(), None, "{id} is not a stop of the keyboard");
        }
    })
    .expect("the window is open");
    for icon in ["minus", "square", "x"] {
        assert!(estel_assets::icons::svg(icon, estel_assets::icons::Weight::Regular).is_some());
    }
}

#[gpui_kit::test]
async fn the_bar_shows_the_story_title_and_nothing_that_does_not_work_yet(cx: &mut TestAppContext) {
    let (_folder, handle, view) = open_with_view(cx, "Iron & Rust").await;
    let title = view.read_with(cx, |main, cx| {
        main.session().read(cx).title().map(str::to_owned)
    });
    assert_eq!(title.as_deref(), Some("Iron & Rust"));
    assert!(
        has(cx, handle, "title-bar-story"),
        "the bar shows the story's title"
    );
    let known = [
        "title-bar",
        "title-estel-menu",
        "title-bar-wordmark",
        "title-bar-divider",
        "title-story-menu",
        "title-bar-story",
        "title-bar-caption",
        "title-bar-buttons",
        "title-bar-slot",
        "title-bar-quick-open",
        "title-bar-left-dock",
        "window-minimise",
        "window-maximise",
        "window-close",
    ];
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        for element in window.elements() {
            let path = element.path();
            if path.contains(&"title-bar".into()) {
                let last = path.last().expect("an id").to_string();
                assert!(
                    known.iter().any(|id| last.contains(id)),
                    "unexpected part {path:?}"
                );
            }
        }
        let slot = window.find("title-bar-slot");
        assert_eq!(f32::from(slot.bounds().size.width), 79.0);
    })
    .expect("the window is open");
}

#[gpui_kit::test]
async fn a_window_without_a_project_has_the_mark_and_name_only(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let notice = Notice::of(&estel_io::project::OpenError::NotFound {
        path: std::path::PathBuf::from("nowhere"),
    });
    let (handle, _) = cx
        .update(|cx| open_notice_window(cx, ThemeName::SlateDark, notice))
        .await
        .expect("the window opens");
    assert!(has(cx, handle, "title-bar-wordmark"));
    assert!(!has(cx, handle, "title-bar-divider"));
    assert!(!has(cx, handle, "title-bar-story"));
}

/// A window draws its own buttons where the system runs them (Windows) or
/// where it draws its own frame (Linux, client-side); under a frame of the
/// compositor it keeps the bar without buttons or resize bands, so nothing
/// is drawn twice.
#[gpui_kit::test]
async fn the_bar_and_its_buttons_start_with_and_without_a_frame_of_the_compositor(
    cx: &mut TestAppContext,
) {
    let (_folder, handle) = open(cx, "Iron & Rust").await;
    let linux = cfg!(target_os = "linux");
    let client = Decorations::Client {
        tiling: Tiling::default(),
    };
    for (decorations, buttons, bands) in
        [(client, true, linux), (Decorations::Server, !linux, false)]
    {
        cx.simulate_window_decorations_change(handle, decorations);
        cx.update_window(handle, |_, window, _| window.refresh())
            .expect("the window is open");
        assert!(has(cx, handle, "title-bar"), "{decorations:?}");
        assert_eq!(
            bounds_of(cx, handle, "title-bar").3,
            HEIGHT,
            "{decorations:?}"
        );
        assert!(has(cx, handle, "title-bar-wordmark"), "{decorations:?}");
        assert!(has(cx, handle, "title-bar-story"), "{decorations:?}");
        for id in BUTTONS {
            assert_eq!(has(cx, handle, id), buttons, "{id} with {decorations:?}");
        }
        assert_eq!(has(cx, handle, "resize-top"), bands, "{decorations:?}");
        assert_eq!(
            has(cx, handle, "resize-bottom-right"),
            bands,
            "{decorations:?}"
        );
    }
}

/// Before a Linux desktop has answered the window's request for a frame of
/// its own, the window counts as framed by the compositor: the bar shows no
/// buttons and no resize bands. On Windows the system runs the buttons
/// whatever the decorations say.
#[gpui_kit::test]
async fn a_window_shows_buttons_on_linux_only_once_it_draws_its_own_frame(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (_folder, session) = project("Iron & Rust");
    let (handle, _) = cx
        .update(|cx| open_main_window(cx, ThemeName::SlateDark, session))
        .await
        .expect("the main window opens");
    let decorations = cx
        .update_window(handle, |_, window, _| window.window_decorations())
        .expect("the window is open");
    assert_eq!(
        decorations,
        Decorations::Server,
        "the test platform's default"
    );
    let linux = cfg!(target_os = "linux");
    for id in BUTTONS {
        assert_eq!(has(cx, handle, id), !linux, "{id}");
    }
    assert!(!has(cx, handle, "resize-top"));
    assert!(has(cx, handle, "title-bar-wordmark"));
}

fn config_with(folder: &std::path::Path, text: &str) -> std::path::PathBuf {
    let path = folder.join("config.yaml");
    std::fs::write(&path, text).expect("a config file");
    path
}

#[gpui_kit::test]
async fn the_window_opens_where_it_was_and_keeps_its_place_and_the_other_keys_on_close(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let settings = tempfile::tempdir().expect("a temporary folder");
    let path = config_with(
        settings.path(),
        "theme: sepia-dark\nwindow:\n  x: 100\n  y: 50\n  width: 1200\n  height: 800\n  maximized: false\n",
    );
    let (_folder, session) = project("Iron & Rust");
    let config = ConfigFile::read(path.clone());
    let (handle, _) = cx
        .update(|cx| open_main_window_keeping_place(cx, ThemeName::SlateDark, session, config))
        .await
        .expect("the window opens");
    let bounds = cx
        .update_window(handle, |_, window, _| window.bounds())
        .expect("the window is open");
    assert_eq!(
        (
            f32::from(bounds.origin.x),
            f32::from(bounds.origin.y),
            f32::from(bounds.size.width),
            f32::from(bounds.size.height)
        ),
        (100.0, 50.0, 1200.0, 800.0)
    );
    resize(cx, handle, 1300.0, 820.0);
    assert!(VisualTestContext::from_window(handle, cx).simulate_close());
    let Read::Readable(saved) = GlobalConfig::read(&path) else {
        panic!("the file reads");
    };
    let window = saved.window.expect("a window");
    assert_eq!((window.width, window.height), (1300.0, 820.0));
    assert!(!window.maximized);
    assert_eq!(saved.extra["theme"].as_str(), Some("sepia-dark"));
}

#[gpui_kit::test]
async fn a_config_file_that_cannot_be_read_is_kept_as_a_copy_before_a_new_one_is_written(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let settings = tempfile::tempdir().expect("a temporary folder");
    let garbage = "window: [this is not, a window\n";
    let path = config_with(settings.path(), garbage);
    let (_folder, session) = project("Iron & Rust");
    let config = ConfigFile::read(path.clone());
    let (handle, _) = cx
        .update(|cx| open_main_window_keeping_place(cx, ThemeName::SlateDark, session, config))
        .await
        .expect("the window opens");
    resize(cx, handle, 1300.0, 820.0);
    assert!(VisualTestContext::from_window(handle, cx).simulate_close());
    let copy = path.with_file_name(estel_io::config::DAMAGED_COPY);
    assert_eq!(std::fs::read_to_string(&copy).expect("the copy"), garbage);
    let Read::Readable(saved) = GlobalConfig::read(&path) else {
        panic!("the new file reads");
    };
    assert_eq!(
        saved.window.map(|w| (w.width, w.height)),
        Some((1300.0, 820.0))
    );
}

#[gpui_kit::test]
async fn a_missing_config_file_is_made_when_the_window_closes(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let settings = tempfile::tempdir().expect("a temporary folder");
    let path = settings
        .path()
        .join("Estel")
        .join("config")
        .join("config.yaml");
    let (_folder, session) = project("Iron & Rust");
    let config = ConfigFile::read(path.clone());
    assert!(config.window().is_none());
    let (handle, _) = cx
        .update(|cx| open_main_window_keeping_place(cx, ThemeName::SlateDark, session, config))
        .await
        .expect("the window opens");
    let (width, height) = viewport(cx, handle);
    assert!(
        width >= 1024.0 && height >= 680.0,
        "the first size is at least the minimum"
    );
    assert!(VisualTestContext::from_window(handle, cx).simulate_close());
    let Read::Readable(saved) = GlobalConfig::read(&path) else {
        panic!("the file was made");
    };
    let WindowPlace {
        width: w,
        height: h,
        ..
    } = saved.window.expect("a window");
    assert_eq!((w, h), (width, height));
}

/// Where the window draws its own frame, its close button closes it the
/// same way a close from the system does: the changed scene and where the
/// page was are written, and the project is let go of.
#[cfg(target_os = "linux")]
#[gpui_kit::test]
async fn the_bars_own_close_button_closes_the_window_through_the_save_steps(
    cx: &mut TestAppContext,
) {
    close_with_the_bars_own_button(cx).await;
}

/// Kept outside the test so it is built on every system, also where the
/// bar's own buttons never show.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
async fn close_with_the_bars_own_button(cx: &mut TestAppContext) {
    use estel_core::edit::{Point, Selection, splice};
    use estel_workspace::{DocSelection, Intent, Stamp};

    let (folder, handle, view) = open_with_view(cx, "Iron & Rust").await;
    let (doc, edit) = view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let doc = session.store().ids()[0];
        let blocks = &session.store().get(doc).expect("a scene").doc.blocks;
        let end = Point {
            index: 0,
            byte: blocks[0].text().len(),
        };
        (
            doc,
            splice(blocks, Selection::caret(end), "!", None).expect("an edit"),
        )
    });
    view.update(cx, |main, cx| {
        main.session().update(cx, |session, cx| {
            let before = DocSelection {
                doc,
                anchor: edit.head,
                head: edit.head,
            };
            let stamp = Stamp {
                origin: None,
                now: std::time::Instant::now(),
            };
            session
                .apply_edit(doc, edit, Intent::Atomic, before, stamp, cx)
                .expect("the edit applies");
        });
    });
    cx.simulate_window_decorations_change(
        handle,
        Decorations::Client {
            tiling: Tiling::default(),
        },
    );
    cx.update_window(handle, |_, window, cx| {
        window.refresh();
        window.render_frame(cx);
        window.click("window-close", cx);
    })
    .expect("the window is open");
    cx.run_until_parked();
    assert!(
        cx.update_window(handle, |_, _, _| ()).is_err(),
        "the window is closed"
    );
    let scene = folder
        .path()
        .join("manuscript")
        .join("Chapter")
        .join("a.md");
    let saved = std::fs::read_to_string(scene).expect("the scene file");
    assert!(saved.ends_with("One.!\n"), "the change was saved: {saved}");
    let story = folder.path().join(".story");
    assert!(
        story.join("workspace.json").exists(),
        "where the page was is written"
    );
    assert!(!story.join(".lock").exists(), "the project was let go of");
}
