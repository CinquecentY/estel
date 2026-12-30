//! The writer's settings in the window: what is in effect, where a change is
//! written, and every surface it reaches.

use std::time::Duration;

use estel_io::settings::{Key, ParagraphKey, ThemeKey, Value};
use estel_ui::prose::look::ProseLook;
use estel_ui::prose::typography::ParagraphStyle;
use estel_ui::settings_state::Scope;
use estel_ui::theme::{ActiveTheme, ThemeName};
use estel_ui::{ConfigFile, MainWindow, open_main_window_with_settings};
use estel_workspace::WorkspaceSession;
use estel_workspace::outline::Scope as Place;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, AppContext, Entity, TestAppContext, VisualTestContext, px, size};

const MANIFEST: &str = "title: Settings
manuscript:
  - id: ch_1
    label: Chapter
    folder: manuscript/One
    children:
      - { id: s1, path: manuscript/One/a.md }
      - { id: s2, path: manuscript/One/b.md }
      - { id: s3, path: manuscript/One/c.md }
";

const TABS: &str = r#"{ "panes": [ { "tabs": [
    { "kind": "scene", "id": "s1", "preview": false } ], "active": 0, "recent": [] } ],
    "active_pane": 0, "left_dock": { "open": true, "width": 244 } }"#;

fn write(root: &std::path::Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

struct Win {
    _folder: tempfile::TempDir,
    settings: tempfile::TempDir,
    folder: std::path::PathBuf,
    handle: AnyWindowHandle,
    view: Entity<MainWindow>,
}

async fn open(cx: &mut TestAppContext, config: &str, story: Option<&str>) -> Win {
    cx.update(gpui_kit::init);
    cx.update(estel_ui::prepare_app);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, ".story/manifest.yaml", MANIFEST);
    write(root, "manuscript/One/a.md", "---\nid: s1\n---\n\nAlpha.\n");
    write(root, "manuscript/One/b.md", "---\nid: s2\n---\n\nBeta.\n");
    write(root, "manuscript/One/c.md", "---\nid: s3\n---\n\nGamma.\n");
    write(root, ".story/workspace.json", TABS);
    if let Some(story) = story {
        write(root, ".story/project.yaml", story);
    }
    let settings = tempfile::tempdir().unwrap();
    let path = settings.path().join("config.yaml");
    if !config.is_empty() {
        std::fs::write(&path, config).unwrap();
    }
    let (session, _) = WorkspaceSession::open_project(root).expect("a project");
    let config = ConfigFile::read(path);
    let (handle, view) = cx
        .update(|cx| open_main_window_with_settings(cx, session, config))
        .await
        .expect("the window opens");
    VisualTestContext::from_window(handle, cx).simulate_resize(size(px(1440.0), px(900.0)));
    cx.run_until_parked();
    let win = Win {
        folder: root.to_path_buf(),
        _folder: dir,
        settings,
        handle,
        view,
    };
    draw(cx, &win);
    win
}

fn draw(cx: &mut TestAppContext, win: &Win) {
    cx.update_window(win.handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
}

fn change(cx: &mut TestAppContext, win: &Win, scope: Scope, key: Key, value: Value) {
    let view = win.view.clone();
    cx.update_window(win.handle, |_, window, cx| {
        view.update(cx, |main, cx| {
            main.change_setting(scope, key, value, window, cx)
        });
    })
    .unwrap();
    cx.run_until_parked();
    draw(cx, win);
}

/// Every page the window holds, with the window's own look.
fn looks(cx: &mut TestAppContext, win: &Win) -> Vec<ProseLook> {
    win.view.read_with(cx, |main, cx| {
        main.panes
            .views()
            .map(|(_, page)| page.read(cx).look().clone())
            .chain([main.prose().read(cx).look().clone(), main.look().clone()])
            .collect()
    })
}

fn theme(cx: &mut TestAppContext) -> ThemeName {
    cx.update(|cx| cx.global::<ActiveTheme>().0.name())
}

fn delay(cx: &mut TestAppContext, win: &Win) -> Duration {
    win.view.read_with(cx, |main, cx| {
        main.autosave().expect("a project").read(cx).delay()
    })
}

fn story_file(win: &Win) -> Option<String> {
    std::fs::read_to_string(win.folder.join(".story/project.yaml")).ok()
}

fn config_file(win: &Win) -> Option<String> {
    std::fs::read_to_string(win.settings.path().join("config.yaml")).ok()
}

/// A change in either scope reaches the theme, both panes, a page opened
/// after it, a scene opened from the tree, the recovery window's prose and
/// the pause before an autosave.
#[gpui_kit::test]
async fn a_change_reaches_every_surface_of_the_window(cx: &mut TestAppContext) {
    let win = open(cx, "", None).await;
    // Two panes before the changes.
    cx.update_window(win.handle, |_, window, cx| window.click("split-pane", cx))
        .unwrap();
    draw(cx, &win);
    let rows: [(Scope, Key, Value); 8] = [
        (Scope::Global, Key::Theme, Value::Theme(ThemeKey::SepiaDark)),
        (Scope::Story, Key::ProseFont, Value::Font("Inter".into())),
        (Scope::Global, Key::FontSize, Value::Number(20.0)),
        (Scope::Story, Key::LineHeight, Value::Number(2.0)),
        (Scope::Global, Key::ColumnWidth, Value::Number(80.0)),
        (
            Scope::Story,
            Key::ParagraphStyle,
            Value::Paragraph(ParagraphKey::BookIndent),
        ),
        (Scope::Global, Key::SmartTypography, Value::Flag(false)),
        (Scope::Story, Key::AutosaveDelay, Value::Number(12.0)),
    ];
    for (scope, key, value) in rows {
        change(cx, &win, scope, key, value.clone());
        let effective = win
            .view
            .read_with(cx, |main, cx| main.effective_settings(cx));
        assert_eq!(effective.get(key), value, "{key:?} is in effect");
        let all = looks(cx, &win);
        assert!(all.len() >= 4, "two panes, the page and the window");
        assert!(
            all.iter().all(|look| *look == all[0]),
            "{key:?} on every page"
        );
    }
    assert_eq!(theme(cx), ThemeName::SepiaDark);
    let look = looks(cx, &win)[0].clone();
    assert_eq!(look.family.as_ref(), "Inter");
    assert_eq!(look.style, ParagraphStyle::BookIndent);
    assert!(!look.smart_typography);
    assert_eq!(look.typography.body_size, 20.0);
    assert_eq!(look.typography.body_line, 2.0);
    assert_eq!(delay(cx, &win), Duration::from_secs(12));
    // A scene opened from the tree after the changes gets a page of its own.
    let before = looks(cx, &win).len();
    let row = estel_ui::tree::row_id(&Place::Scene("s3".into()));
    cx.update_window(win.handle, |_, window, cx| window.double_click(row, cx))
        .unwrap();
    draw(cx, &win);
    let all = looks(cx, &win);
    assert_eq!(all.len(), before + 1, "the scene opened in a tab");
    assert!(
        all.iter().all(|other| *other == look),
        "the scene from the tree"
    );
    // Where each change was written.
    let story = story_file(&win).expect("the story's file");
    for key in [
        "prose_font",
        "line_height",
        "paragraph_style",
        "autosave_delay",
    ] {
        assert!(story.contains(key), "{key} in project.yaml:\n{story}");
    }
    let config = config_file(&win).expect("config.yaml");
    for key in ["theme", "font_size", "column_width", "smart_typography"] {
        assert!(config.contains(key), "{key} in config.yaml:\n{config}");
    }
    assert!(!config.contains("prose_font"));
}

#[path = "support/mod.rs"]
mod support;

fn toast(cx: &mut TestAppContext, win: &Win) -> Option<String> {
    win.view
        .read_with(cx, |main, cx| main.overlays.toast.read(cx).state().text())
}

/// A story's settings file that cannot be read: told once at open, never
/// written, and Global Defaults hold for every field.
#[gpui_kit::test]
async fn a_story_file_that_cannot_be_read_is_told_once_and_never_written(cx: &mut TestAppContext) {
    let broken = "settings: [font_size: 20\n";
    let win = open(cx, "settings:\n  font_size: 18\n", Some(broken)).await;
    assert_eq!(
        toast(cx, &win).as_deref(),
        Some(estel_ui::shown_text::STORY_SETTINGS_UNREADABLE)
    );
    change(cx, &win, Scope::Story, Key::FontSize, Value::Number(24.0));
    assert_eq!(story_file(&win).as_deref(), Some(broken));
    let effective = win
        .view
        .read_with(cx, |main, cx| main.effective_settings(cx));
    assert_eq!(effective.font_size, 18.0);
}

/// A write that fails keeps the change for the session and says which file
/// could not be saved.
#[gpui_kit::test]
async fn a_settings_write_that_fails_keeps_the_change_and_says_why(cx: &mut TestAppContext) {
    let win = open(cx, "settings:\n  font_size: 18\n", Some("title: Kept\n")).await;
    let config = win.settings.path().join("config.yaml");
    let story = win.folder.join(".story/project.yaml");
    let Some(_config_guard) = support::refuse_writes(&config) else {
        return;
    };
    change(cx, &win, Scope::Global, Key::FontSize, Value::Number(22.0));
    assert_eq!(
        toast(cx, &win).as_deref(),
        Some(estel_ui::shown_text::COULDNT_SAVE_SETTINGS)
    );
    assert_eq!(
        config_file(&win).as_deref(),
        Some("settings:\n  font_size: 18\n")
    );
    let Some(_story_guard) = support::refuse_writes(&story) else {
        return;
    };
    change(
        cx,
        &win,
        Scope::Story,
        Key::ColumnWidth,
        Value::Number(50.0),
    );
    assert_eq!(
        toast(cx, &win).as_deref(),
        Some(estel_ui::shown_text::COULDNT_SAVE_STORY_SETTINGS)
    );
    assert_eq!(story_file(&win).as_deref(), Some("title: Kept\n"));
    let effective = win
        .view
        .read_with(cx, |main, cx| main.effective_settings(cx));
    assert_eq!((effective.font_size, effective.column_width), (22.0, 50.0));
}

/// A theme named on the command line wins for the run and is never written
/// by itself; a change of the theme in the window lets go of it.
#[gpui_kit::test]
async fn a_theme_switch_holds_until_the_writer_changes_the_theme(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(estel_ui::prepare_app);
    let settings = tempfile::tempdir().unwrap();
    let path = settings.path().join("config.yaml");
    std::fs::write(&path, "settings:\n  theme: sepia-dark\n").unwrap();
    let config = ConfigFile::read(path.clone());
    let (handle, view) = cx
        .update(|cx| {
            estel_ui::open_main_window_keeping_place(
                cx,
                ThemeName::WarmLight,
                WorkspaceSession::empty(),
                config,
            )
        })
        .await
        .expect("the window opens");
    let run = |cx: &mut TestAppContext, key: Key, value: Value| {
        let view = view.clone();
        cx.update_window(handle, |_, window, cx| {
            view.update(cx, |main, cx| {
                main.change_setting(Scope::Global, key, value, window, cx);
            });
        })
        .unwrap();
        cx.run_until_parked();
    };
    assert_eq!(theme(cx), ThemeName::WarmLight);
    run(cx, Key::FontSize, Value::Number(20.0));
    assert_eq!(theme(cx), ThemeName::WarmLight);
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(written.contains("sepia-dark") && !written.contains("warm-light"));
    run(cx, Key::Theme, Value::Theme(ThemeKey::SlateDark));
    assert_eq!(theme(cx), ThemeName::SlateDark);
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("slate-dark")
    );
}
