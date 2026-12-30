//! The writer's settings in the window: what is in effect, where a change is
//! written, and every surface it reaches.

use std::time::Duration;

use estel_io::journal::{Entry, PENDING, recovery_dir};
use estel_io::settings::{Key, ParagraphKey, ThemeKey, Toolbar, Value};
use estel_ui::prose::look::ProseLook;
use estel_ui::prose::typography::ParagraphStyle;
use estel_ui::settings_state::Scope;
use estel_ui::shown_text as shown;
use estel_ui::theme::{ActiveTheme, ThemeName};
use estel_ui::{ConfigFile, MainWindow, open_main_window_with_settings};
use estel_workspace::WorkspaceSession;
use estel_workspace::outline::Scope as Place;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext, Entity, SharedString, TestAppContext, VisualTestContext, px, size,
};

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
    open_titled(cx, config, story, "Settings", None).await
}

async fn open_titled(
    cx: &mut TestAppContext,
    config: &str,
    story: Option<&str>,
    title: &str,
    copy: Option<&str>,
) -> Win {
    cx.update(gpui_kit::init);
    cx.update(estel_ui::prepare_app);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let manifest = MANIFEST.replacen("title: Settings", &format!("title: {title}"), 1);
    write(root, ".story/manifest.yaml", &manifest);
    write(root, "manuscript/One/a.md", "---\nid: s1\n---\n\nAlpha.\n");
    write(root, "manuscript/One/b.md", "---\nid: s2\n---\n\nBeta.\n");
    write(root, "manuscript/One/c.md", "---\nid: s3\n---\n\nGamma.\n");
    write(root, ".story/workspace.json", TABS);
    if let Some(story) = story {
        write(root, ".story/project.yaml", story);
    }
    // Text a stopped program left for the first scene.
    if let Some(copy) = copy {
        let text = format!("---\nid: s1\n---\n\n{copy}\n");
        let entry = Entry::new("s1", "manuscript/One/a.md", text, String::new());
        let folder = recovery_dir(root).join(PENDING);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(entry.pending_name(1)), entry.to_json()).unwrap();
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
            .chain([main.prose().read(cx).look().clone()])
            .collect()
    })
}

fn theme(cx: &mut TestAppContext) -> ThemeName {
    cx.update(|cx| cx.global::<ActiveTheme>().0.name())
}

/// Whether a scene holds text that is not saved yet, once every write the
/// window asked for is answered.
fn unsaved(cx: &mut TestAppContext, win: &Win) -> bool {
    win.view
        .read_with(cx, |main, cx| main.session().read(cx).wait_for_writes());
    cx.executor()
        .advance_clock(estel_workspace::SAVE_LOOK_EVERY);
    cx.run_until_parked();
    win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let store = session.store();
        store
            .ids()
            .iter()
            .any(|doc| store.get(*doc).is_some_and(|open| open.is_dirty()))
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
    let win = open_titled(cx, "", None, "Settings", Some("Alpha, and more.")).await;
    // The recovery window, open on the text a stopped program left.
    assert!(win.view.read_with(cx, |main, _| main.recovery.is_some()));
    press(cx, &win, "escape");
    // Two panes before the changes.
    cx.update_window(win.handle, |_, window, cx| window.click("split-pane", cx))
        .unwrap();
    draw(cx, &win);
    let rows: [(Scope, Key, Value); 9] = [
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
        (
            Scope::Story,
            Key::FormattingToolbar,
            Value::Toolbar(Toolbar::Bubble),
        ),
    ];
    for (scope, key, value) in rows {
        change(cx, &win, scope, key, value.clone());
        let effective = win
            .view
            .read_with(cx, |main, cx| main.effective_settings(cx));
        assert_eq!(effective.get(key), value, "{key:?} is in effect");
        let all = looks(cx, &win);
        assert!(all.len() >= 3, "two panes and the page");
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
    assert!(!shows(cx, &win, "format-bar"), "no page shows the bar");
    assert_eq!(look.typography.body_size, 20.0);
    assert_eq!(look.typography.body_line, 2.0);
    // The pause the story chose: nothing is saved before 12 s, all after.
    let page = win
        .view
        .read_with(cx, |main, cx| main.prose().read(cx).focus_handle().clone());
    cx.update_window(win.handle, |_, window, cx| {
        window.focus(&page, cx);
        window.press("x", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(11_500));
    cx.run_until_parked();
    assert!(unsaved(cx, &win), "not before the pause ends");
    cx.executor().advance_clock(Duration::from_millis(600));
    cx.run_until_parked();
    assert!(!unsaved(cx, &win), "saved once it ends");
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
    assert!(
        !shows(cx, &win, "format-bar"),
        "the scene from the tree shows no bar"
    );
    // Where each change was written.
    let story = story_file(&win).expect("the story's file");
    for key in [
        "prose_font",
        "line_height",
        "paragraph_style",
        "autosave_delay",
        "formatting_toolbar",
    ] {
        assert!(story.contains(key), "{key} in project.yaml:\n{story}");
    }
    let config = config_file(&win).expect("config.yaml");
    for key in ["theme", "font_size", "column_width", "smart_typography"] {
        assert!(config.contains(key), "{key} in config.yaml:\n{config}");
    }
    assert!(!config.contains("prose_font"));
    // The recovery window sets its text in the pages' family, at its own
    // size and line height.
    click(cx, &win, "status-review");
    let family = win.view.read_with(cx, |main, _| main.recovered_family());
    assert_eq!(family, look.family);
    assert_eq!(
        (
            estel_ui::recovery_window::DIFF_SIZE,
            estel_ui::recovery_window::DIFF_LINE
        ),
        (14.0, 1.7)
    );
}

#[path = "../support/mod.rs"]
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

fn press(cx: &mut TestAppContext, win: &Win, keys: &str) {
    cx.update_window(win.handle, |_, window, cx| {
        window.render_frame(cx);
        for key in keys.split(' ') {
            window.press(key, cx);
        }
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    draw(cx, win);
}

fn shows(cx: &mut TestAppContext, win: &Win, id: &str) -> bool {
    let id = id.to_owned();
    cx.update_window(win.handle, |_, window, cx| {
        window.render_frame(cx);
        window.try_find(SharedString::from(id)).is_some()
    })
    .unwrap()
}

fn click(cx: &mut TestAppContext, win: &Win, id: &str) {
    let id = SharedString::from(id.to_owned());
    cx.update_window(win.handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    draw(cx, win);
}

fn label_of(cx: &mut TestAppContext, win: &Win, id: &str) -> Option<String> {
    let id = SharedString::from(id.to_owned());
    cx.update_window(win.handle, |_, window, cx| {
        window.render_frame(cx);
        window
            .try_find(id)
            .and_then(|found| found.label().map(|label| label.to_string()))
    })
    .unwrap()
}

fn is_open(cx: &mut TestAppContext, win: &Win) -> bool {
    win.view.read_with(cx, |main, _| {
        main.settings_panel()
            .is_some_and(|panel| !panel.is_closing())
    })
}

/// `Ctrl+,` opens Settings on Appearance & Typography and Global Defaults;
/// `Esc` closes it and the focus goes back to the page.
#[gpui_kit::test]
async fn the_key_opens_settings_where_it_starts_and_escape_closes_it(cx: &mut TestAppContext) {
    let win = open(cx, "", None).await;
    press(cx, &win, "ctrl-,");
    assert!(is_open(cx, &win));
    assert!(shows(cx, &win, "settings"));
    let (scope, category) = win.view.read_with(cx, |main, cx| {
        (main.settings_scope(cx), main.settings_category())
    });
    assert_eq!(scope, Scope::Global);
    assert_eq!(category, estel_ui::settings_window::Category::Appearance);
    assert_eq!(
        label_of(cx, &win, "settings-heading").as_deref(),
        Some(shown::APPEARANCE)
    );
    for id in [
        "settings-theme-slate-dark",
        "settings-theme-warm-light",
        "settings-theme-sepia-dark",
        "settings-font",
        "settings-number-font_size",
        "settings-number-line_height",
        "settings-number-column_width",
        "settings-paragraph-web-serial-block",
        "settings-paragraph-book-indent",
        "settings-preview",
        "settings-scope-story",
    ] {
        assert!(shows(cx, &win, id), "{id}");
    }
    press(cx, &win, "escape");
    assert!(!is_open(cx, &win));
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    draw(cx, &win);
    assert!(!shows(cx, &win, "settings"));
    let page_has_focus = cx
        .update_window(win.handle, |_, window, cx| {
            win.view
                .read(cx)
                .prose()
                .read(cx)
                .focus_handle()
                .is_focused(window)
        })
        .unwrap();
    assert!(page_has_focus, "the focus goes back to the page");
}

/// Opened from the Launcher, Settings shows Global Defaults only.
#[gpui_kit::test]
async fn on_the_launcher_settings_has_no_story_tab(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(estel_ui::prepare_app);
    let settings = tempfile::tempdir().unwrap();
    let config = ConfigFile::read(settings.path().join("config.yaml"));
    let (handle, view) = cx
        .update(|cx| open_main_window_with_settings(cx, WorkspaceSession::empty(), config))
        .await
        .expect("the window opens");
    let dir = tempfile::tempdir().unwrap();
    let win = Win {
        folder: dir.path().to_path_buf(),
        _folder: dir,
        settings,
        handle,
        view,
    };
    VisualTestContext::from_window(win.handle, cx).simulate_resize(size(px(1440.0), px(900.0)));
    draw(cx, &win);
    press(cx, &win, "ctrl-,");
    assert!(is_open(cx, &win));
    assert!(shows(cx, &win, "settings-scope-global"));
    assert!(!shows(cx, &win, "settings-scope-story"));
}

fn bounds_of(cx: &mut TestAppContext, win: &Win, id: &str) -> (f32, f32, f32, f32) {
    let id = SharedString::from(id.to_owned());
    cx.update_window(win.handle, |_, window, cx| {
        window.render_frame(cx);
        let b = window.find(id).bounds();
        (
            f32::from(b.origin.x),
            f32::from(b.origin.y),
            f32::from(b.size.width),
            f32::from(b.size.height),
        )
    })
    .unwrap()
}

fn hover(cx: &mut TestAppContext, win: &Win, id: &str) {
    let id = SharedString::from(id.to_owned());
    cx.update_window(win.handle, |_, window, cx| {
        window.render_frame(cx);
        window.hover(id, cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    draw(cx, win);
}

/// In the story's tab a changed field gets its dot in the gutter, the label
/// staying where it was; the tab counts the changes; hovering the dot shows
/// its card, and the dot or the card's Reset brings back the global value.
#[gpui_kit::test]
async fn a_changed_field_shows_its_dot_and_the_tab_counts_it(cx: &mut TestAppContext) {
    let win = open(cx, "settings:\n  font_size: 18\n", Some("title: Kept\n")).await;
    press(cx, &win, "ctrl-,");
    click(cx, &win, "settings-scope-story");
    let before = bounds_of(cx, &win, "settings-label-font_size");
    assert!(!shows(cx, &win, "settings-dot-font_size"));
    assert!(!shows(cx, &win, "settings-pill"));
    change(cx, &win, Scope::Story, Key::FontSize, Value::Number(22.0));
    change(
        cx,
        &win,
        Scope::Story,
        Key::Theme,
        Value::Theme(ThemeKey::WarmLight),
    );
    // The toolbar control changes the story's value by a press.
    click(cx, &win, "settings-category-editor");
    click(cx, &win, "settings-toolbar-off");
    assert_eq!(
        label_of(cx, &win, "settings-dot-formatting_toolbar").as_deref(),
        Some(shown::CHANGED_FOR_STORY_RESET)
    );
    click(cx, &win, "settings-category-appearance");
    assert_eq!(bounds_of(cx, &win, "settings-label-font_size"), before);
    assert_eq!(
        label_of(cx, &win, "settings-dot-font_size").as_deref(),
        Some(shown::CHANGED_FOR_STORY_RESET)
    );
    let dot = bounds_of(cx, &win, "settings-dot-font_size");
    let dot_left = dot.0 + dot.2 / 2.0 - 3.0;
    assert_eq!(before.0 - dot_left, 12.0, "12 px left of the label");
    assert_eq!(
        label_of(cx, &win, "settings-pill").as_deref(),
        Some("3 changes")
    );
    hover(cx, &win, "settings-dot-font_size");
    assert!(shows(cx, &win, "settings-card-font_size"));
    click(cx, &win, "settings-reset-font_size");
    let effective = win
        .view
        .read_with(cx, |main, cx| main.effective_settings(cx));
    assert_eq!(effective.font_size, 18.0);
    assert!(!shows(cx, &win, "settings-dot-font_size"));
    assert_eq!(
        label_of(cx, &win, "settings-pill").as_deref(),
        Some("2 changes")
    );
    // The dot itself resets as well.
    click(cx, &win, "settings-dot-theme");
    assert_eq!(theme(cx), ThemeName::SlateDark);
    click(cx, &win, "settings-category-editor");
    click(cx, &win, "settings-dot-formatting_toolbar");
    assert!(!shows(cx, &win, "settings-pill"));
    let effective = win
        .view
        .read_with(cx, |main, cx| main.effective_settings(cx));
    assert_eq!(effective.formatting_toolbar, Toolbar::Bar);
    let story = story_file(&win).unwrap();
    assert!(
        story.starts_with("title: Kept\n") && !story.contains("settings:"),
        "{story}"
    );
}

/// Global Defaults mark a field the open story changes, after its label.
#[gpui_kit::test]
async fn global_defaults_mark_what_the_story_changes(cx: &mut TestAppContext) {
    let win = open(cx, "", Some("settings:\n  line_height: 2\n")).await;
    press(cx, &win, "ctrl-,");
    assert_eq!(
        label_of(cx, &win, "settings-overridden-line_height").as_deref(),
        Some("Overridden in Settings")
    );
    assert!(!shows(cx, &win, "settings-overridden-font_size"));
    assert!(!shows(cx, &win, "settings-dot-line_height"));
    let label = bounds_of(cx, &win, "settings-label-line_height");
    let mark = bounds_of(cx, &win, "settings-overridden-line_height");
    assert_eq!(mark.0 - (label.0 + label.2), 6.0, "6 px after the label");
}

/// A story whose settings cannot be read: its tab shows the note, the
/// global values and fields that cannot be changed; no dot, no pill.
#[gpui_kit::test]
async fn the_tab_of_a_damaged_story_shows_its_note_and_takes_no_change(cx: &mut TestAppContext) {
    let broken = "settings: [font_size: 20\n";
    let win = open(cx, "settings:\n  font_size: 18\n", Some(broken)).await;
    press(cx, &win, "ctrl-,");
    click(cx, &win, "settings-scope-story");
    assert_eq!(
        label_of(cx, &win, "settings-damaged").as_deref(),
        Some(shown::STORY_SETTINGS_UNREADABLE_NOTE)
    );
    assert!(!shows(cx, &win, "settings-pill"));
    click(cx, &win, "settings-theme-sepia-dark");
    assert_eq!(theme(cx), ThemeName::SlateDark);
    assert_eq!(story_file(&win).as_deref(), Some(broken));
    let shown_size = win.view.read_with(cx, |main, cx| {
        main.settings_panel()
            .and_then(|panel| panel.field(Key::FontSize).cloned())
            .map(|field| field.read(cx).value().to_string())
    });
    assert_eq!(shown_size.as_deref(), Some("18"));
}

/// The font list: the three bundled fonts first; a choice changes the page.
#[gpui_kit::test]
async fn the_font_list_offers_the_bundled_fonts_first_and_a_choice_changes_the_page(
    cx: &mut TestAppContext,
) {
    let win = open(cx, "", None).await;
    press(cx, &win, "ctrl-,");
    click(cx, &win, "settings-font");
    assert!(shows(cx, &win, "settings-font-list"));
    let rows: Vec<Option<String>> = (0..3usize)
        .map(|index| {
            cx.update_window(win.handle, |_, window, cx| {
                window.render_frame(cx);
                window
                    .try_find(("settings-font-row", index))
                    .and_then(|row| row.label().map(|label| label.to_string()))
            })
            .unwrap()
        })
        .collect();
    assert_eq!(
        rows,
        [
            Some("Merriweather".into()),
            Some("Inter".into()),
            Some("JetBrains Mono".into())
        ]
    );
    // Escape closes the list first, then the window.
    press(cx, &win, "escape");
    assert!(!shows(cx, &win, "settings-font-list"));
    assert!(is_open(cx, &win));
    let stop = cx
        .update_window(win.handle, |_, window, cx| {
            win.view
                .read(cx)
                .settings_panel()
                .and_then(|p| p.focused_stop(window))
        })
        .unwrap();
    assert_eq!(stop, Some(estel_ui::settings_window::Stop::Font));
    press(cx, &win, "space");
    assert!(
        shows(cx, &win, "settings-font-list"),
        "space opens the list"
    );
    press(cx, &win, "down");
    let highlighted = win.view.read_with(cx, |main, _| {
        main.settings_panel()
            .and_then(|panel| panel.font_list.as_ref().map(|list| list.highlighted))
    });
    assert_eq!(highlighted, Some(1));
    press(cx, &win, "enter");
    let family = looks(cx, &win)[0].family.to_string();
    assert_eq!(family, "Inter");
    assert!(!shows(cx, &win, "settings-font-list"));
}

/// A number field: a number is rounded to its step and set inside its
/// limits on Enter; anything else puts the value in effect back.
#[gpui_kit::test]
async fn a_number_field_takes_a_number_inside_its_limits_and_nothing_else(cx: &mut TestAppContext) {
    let win = open(cx, "", None).await;
    press(cx, &win, "ctrl-,");
    let field = win.view.read_with(cx, |main, _| {
        main.settings_panel()
            .and_then(|panel| panel.field(Key::FontSize).cloned())
            .unwrap()
    });
    let type_in = |cx: &mut TestAppContext, text: &str| {
        let field = field.clone();
        let text = text.to_owned();
        cx.update_window(win.handle, |_, window, cx| {
            field.update(cx, |field, cx| {
                field.focus(window, cx);
                field.set_value(text, window, cx);
            });
        })
        .unwrap();
        press(cx, &win, "enter");
        field.read_with(cx, |field, _| field.value().to_string())
    };
    assert_eq!(type_in(cx, "40"), "28");
    assert_eq!(type_in(cx, "17.04"), "17");
    assert_eq!(type_in(cx, "words"), "17");
    assert_eq!(type_in(cx, ""), "17");
    let effective = win
        .view
        .read_with(cx, |main, cx| main.effective_settings(cx));
    assert_eq!(effective.font_size, 17.0);
    assert!(config_file(&win).unwrap().contains("font_size: 17"));
}

/// The gear at the foot of the rail: `Down` reaches it, `Enter` opens
/// Settings, and it shows active while Settings is open.
#[gpui_kit::test]
async fn the_gear_opens_settings_from_the_keyboard_and_shows_active(cx: &mut TestAppContext) {
    let win = open(cx, "", None).await;
    let rail = win.view.read_with(cx, |main, _| main.rail_focus().clone());
    cx.update_window(win.handle, |_, window, cx| window.focus(&rail, cx))
        .unwrap();
    draw(cx, &win);
    press(cx, &win, "down enter");
    assert!(is_open(cx, &win));
    cx.executor().advance_clock(Duration::from_millis(200));
    draw(cx, &win);
    assert!(shows(cx, &win, "rail-settings-bar"));
    press(cx, &win, "escape");
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    draw(cx, &win);
    assert!(!shows(cx, &win, "rail-settings-bar"));
    // Up goes back to Manuscript: Enter then opens the dock.
    let rail = win.view.read_with(cx, |main, _| main.rail_focus().clone());
    cx.update_window(win.handle, |_, window, cx| window.focus(&rail, cx))
        .unwrap();
    let open_before = win.view.read_with(cx, |main, _| main.shell().left.open);
    press(cx, &win, "up enter");
    let open_after = win.view.read_with(cx, |main, _| main.shell().left.open);
    assert_ne!(open_before, open_after);
}

/// A toast shows above Settings and leaves it open.
#[gpui_kit::test]
async fn a_toast_shows_above_settings_and_leaves_it_open(cx: &mut TestAppContext) {
    let win = open(cx, "settings:\n  font_size: 18\n", None).await;
    let config = win.settings.path().join("config.yaml");
    press(cx, &win, "ctrl-,");
    let Some(_guard) = support::refuse_writes(&config) else {
        return;
    };
    click(cx, &win, "settings-theme-warm-light");
    assert_eq!(
        toast(cx, &win).as_deref(),
        Some(shown::COULDNT_SAVE_SETTINGS)
    );
    assert!(is_open(cx, &win));
    assert_eq!(theme(cx), ThemeName::WarmLight);
}

/// The category and the scope stay as they were while the window is open.
#[gpui_kit::test]
async fn settings_opens_again_where_it_was(cx: &mut TestAppContext) {
    let win = open(cx, "", None).await;
    press(cx, &win, "ctrl-,");
    click(cx, &win, "settings-category-editor");
    click(cx, &win, "settings-scope-story");
    assert!(shows(cx, &win, "settings-smart"));
    assert!(shows(cx, &win, "settings-number-autosave_delay"));
    press(cx, &win, "escape");
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    press(cx, &win, "ctrl-,");
    let (scope, category) = win.view.read_with(cx, |main, cx| {
        (main.settings_scope(cx), main.settings_category())
    });
    assert_eq!(scope, Scope::Story);
    assert_eq!(category, estel_ui::settings_window::Category::EditorSafety);
    click(cx, &win, "settings-smart");
    let effective = win
        .view
        .read_with(cx, |main, cx| main.effective_settings(cx));
    assert!(!effective.smart_typography);
    assert!(
        story_file(&win)
            .unwrap()
            .contains("smart_typography: false")
    );
}

/// While Settings is open the window's own shortcuts do nothing: no other
/// dialog opens over it, and closing the window closes Settings first.
#[gpui_kit::test]
async fn nothing_else_opens_over_settings_and_closing_the_window_closes_it(
    cx: &mut TestAppContext,
) {
    let win = open(cx, "", None).await;
    press(cx, &win, "ctrl-,");
    press(cx, &win, "ctrl-n");
    let dialog = win
        .view
        .read_with(cx, |main, _| main.new_project_dialog().is_some());
    assert!(!dialog, "no New Project dialog over Settings");
    assert!(is_open(cx, &win));
    assert!(VisualTestContext::from_window(win.handle, cx).simulate_close());
}

/// A long story title ends in an ellipsis in the switch.
#[gpui_kit::test]
async fn a_long_story_title_is_cut_short_in_the_switch(cx: &mut TestAppContext) {
    let title = "The Very Long Chronicle of the Iron Vanguard and the Sunblade Beneath";
    let win = open_titled(cx, "", None, title, None).await;
    press(cx, &win, "ctrl-,");
    let (_, _, width, _) = bounds_of(cx, &win, "settings-story-title");
    assert_eq!(width, estel_ui::settings_window::form::TITLE_MAX);
    let short = open_titled(cx, "", None, "Salt", None).await;
    press(cx, &short, "ctrl-,");
    let (_, _, width, _) = bounds_of(cx, &short, "settings-story-title");
    assert!(width < estel_ui::settings_window::form::TITLE_MAX);
}

/// `Tab` stays inside Settings; a press outside the font list closes it.
#[gpui_kit::test]
async fn tab_stays_inside_settings_and_a_press_outside_closes_the_font_list(
    cx: &mut TestAppContext,
) {
    let win = open(cx, "", None).await;
    press(cx, &win, "ctrl-,");
    for _ in 0..30 {
        press(cx, &win, "tab");
        let inside = cx
            .update_window(win.handle, |_, window, cx| {
                let main = win.view.read(cx);
                let panel = main.settings_panel().unwrap();
                panel.focused_stop(window).is_some()
                    || panel.host.contains_focused(window, cx)
                    || panel.fields.iter().any(|(_, field)| {
                        gpui_kit::Focusable::focus_handle(field, cx).is_focused(window)
                    })
            })
            .unwrap();
        assert!(inside, "the focus stays in Settings");
    }
    click(cx, &win, "settings-font");
    assert!(shows(cx, &win, "settings-font-list"));
    click(cx, &win, "settings-heading");
    assert!(!shows(cx, &win, "settings-font-list"));
    assert!(is_open(cx, &win));
}

mod presses;

mod drafts;

mod typewriter;

/// The keyboard ring of a category row stays clear of the row next to it,
/// so a focused row's ring never lies on the chosen row's fill.
#[gpui_kit::test]
async fn a_category_s_ring_keeps_clear_of_the_next_row(cx: &mut TestAppContext) {
    let win = open(cx, "", None).await;
    press(cx, &win, "ctrl-,");
    let first = bounds_of(cx, &win, "settings-category-appearance");
    let second = bounds_of(cx, &win, "settings-category-editor");
    assert_eq!((first.3, second.3), (30.0, 30.0), "rows of 30 px");
    let ring = estel_ui::kit::ring::WIDTH + estel_ui::kit::ring::GAP;
    let ring_bottom = first.1 + first.3 + ring;
    assert!(
        ring_bottom < second.1,
        "the ring ends at {ring_bottom}, the next row starts at {}",
        second.1
    );
    assert_eq!(second.1 - (first.1 + first.3), 4.0, "4 px between the rows");
}
