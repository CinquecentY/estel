//! Quick Open and the Command Palette: how they open, what they list, what
//! a chosen row does, and what the window does while one is open.

use estel_ui::palette::{Group, Mode, Row};
use estel_ui::shown_text as shown;
use estel_ui::{ConfigFile, MainWindow, open_main_window_with_settings};
use estel_workspace::WorkspaceSession;
use estel_workspace::outline::Scope as Place;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, AppContext, Entity, TestAppContext, VisualTestContext, px, size};

mod acting;
mod limits;
mod rules;
#[path = "../support/mod.rs"]
mod support;
mod underneath;

const MANIFEST: &str = "title: Palette
manuscript:
  - id: ch_1
    label: Chapter
    title: The Harbour
    folder: manuscript/One
    children:
      - { id: s1, path: manuscript/One/a.md }
      - { id: s2, path: manuscript/One/b.md }
  - id: ch_2
    label: Chapter
    title: The Hills
    folder: manuscript/Two
    children:
      - { id: s3, path: manuscript/Two/c.md }
";

const ONE_TAB: &str = r#"{ "panes": [ { "tabs": [
    { "kind": "scene", "id": "s1", "preview": false } ], "active": 0, "recent": [] } ],
    "active_pane": 0, "left_dock": { "open": true, "width": 244 } }"#;

const NO_SCENES: &str = "title: Empty
manuscript: []
";

pub struct Win {
    pub _folder: Option<tempfile::TempDir>,
    pub settings: tempfile::TempDir,
    pub handle: AnyWindowHandle,
    pub view: Entity<MainWindow>,
}

pub fn write(root: &std::path::Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A story of three scenes in two chapters, the first scene open.
pub async fn open(cx: &mut TestAppContext, config: &str) -> Win {
    open_story(cx, config, MANIFEST, None).await
}

pub async fn open_story(
    cx: &mut TestAppContext,
    config: &str,
    manifest: &str,
    left: Option<&str>,
) -> Win {
    let tabs = (manifest == MANIFEST).then_some(ONE_TAB);
    open_with_tabs(cx, config, manifest, tabs, left).await
}

/// A story with `tabs` as its saved tabs.
pub async fn open_with_tabs(
    cx: &mut TestAppContext,
    config: &str,
    manifest: &str,
    tabs: Option<&str>,
    left: Option<&str>,
) -> Win {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, ".story/manifest.yaml", manifest);
    let scenes = manifest != NO_SCENES;
    if scenes {
        write_scenes(root);
    }
    if let Some(tabs) = tabs {
        write(root, ".story/workspace.json", tabs);
    }
    // Text a stopped program left for the first scene: the recovery
    // dialog waits for an answer.
    if let Some(left) = left {
        use estel_io::journal::{Entry, PENDING, recovery_dir};
        let text = format!("---\nid: s1\ntitle: Arrival\n---\n\n{left}\n");
        let entry = Entry::new("s1", "manuscript/One/a.md", text, String::new());
        let folder = recovery_dir(root).join(PENDING);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(entry.pending_name(1)), entry.to_json()).unwrap();
    }
    let (session, _) = WorkspaceSession::open_project(root).expect("a project");
    open_session(cx, config, session, Some(dir)).await
}

fn write_scenes(root: &std::path::Path) {
    write(
        root,
        "manuscript/One/a.md",
        "---\nid: s1\ntitle: Arrival\n---\n\nAlpha.\n",
    );
    write(
        root,
        "manuscript/One/b.md",
        "---\nid: s2\ntitle: The Market\n---\n\nBeta.\n",
    );
    write(root, "manuscript/Two/c.md", "---\nid: s3\n---\n\nGamma.\n");
}

pub async fn open_launcher(cx: &mut TestAppContext) -> Win {
    open_session(cx, "", WorkspaceSession::empty(), None).await
}

pub async fn open_session(
    cx: &mut TestAppContext,
    config: &str,
    session: WorkspaceSession,
    folder: Option<tempfile::TempDir>,
) -> Win {
    cx.update(gpui_kit::init);
    cx.update(estel_ui::prepare_app);
    let settings = tempfile::tempdir().unwrap();
    let path = settings.path().join("config.yaml");
    if !config.is_empty() {
        std::fs::write(&path, config).unwrap();
    }
    let config = ConfigFile::read(path);
    let (handle, view) = cx
        .update(|cx| open_main_window_with_settings(cx, session, config))
        .await
        .expect("the window opens");
    VisualTestContext::from_window(handle, cx).simulate_resize(size(px(1440.0), px(900.0)));
    cx.update_window(handle, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    let win = Win {
        _folder: folder,
        settings,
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
        window.find(id).label().unwrap_or_default().to_string()
    })
}

/// The mode of the open palette.
pub fn mode(cx: &mut TestAppContext, win: &Win) -> Option<Mode> {
    win.view
        .read_with(cx, |main, _| main.palette().map(|palette| palette.mode))
}

/// The rows of the open palette as they read: a scene's title, a command's
/// name, a group's label.
pub fn rows(cx: &mut TestAppContext, win: &Win) -> Vec<String> {
    win.view.read_with(cx, |main, _| {
        main.palette()
            .map(|palette| {
                palette
                    .rows
                    .iter()
                    .map(|row| match row {
                        Row::Scene { title, .. } => title.clone(),
                        Row::NoMatches => shown::NO_MATCHES.to_owned(),
                        Row::Label(Group::Recent) => shown::RECENTLY_USED.to_owned(),
                        Row::Label(Group::All) => shown::ALL_COMMANDS.to_owned(),
                        Row::Command { index, .. } => {
                            estel_ui::commands::COMMANDS[*index].name.to_owned()
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

pub fn highlighted(cx: &mut TestAppContext, win: &Win) -> Option<usize> {
    win.view
        .read_with(cx, |main, _| main.palette().and_then(|p| p.highlighted))
}

pub fn query(cx: &mut TestAppContext, win: &Win) -> String {
    win.view
        .read_with(cx, |main, cx| main.palette().map(|p| p.query(cx)))
        .unwrap_or_default()
}

/// The tabs of each pane and the active one.
pub fn panes(cx: &mut TestAppContext, win: &Win) -> Vec<(Vec<Place>, Option<usize>)> {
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

pub fn scene(id: &str) -> Place {
    Place::Scene(id.into())
}

pub fn config_file(win: &Win) -> String {
    std::fs::read_to_string(win.settings.path().join("config.yaml")).unwrap_or_default()
}

/// Whether the focus is in the active page.
pub fn page_focused(cx: &mut TestAppContext, win: &Win) -> bool {
    with(cx, win, |window, cx| {
        let main = win.view.read(cx);
        main.prose().read(cx).focus_handle().is_focused(window)
    })
}

/// Opens the palette in `mode` by its key.
fn open_mode(cx: &mut TestAppContext, win: &Win, mode: Mode) {
    press(
        cx,
        win,
        match mode {
            Mode::Scenes => "ctrl-p",
            Mode::Commands => "ctrl-shift-p",
        },
    );
}

/// `Ctrl+P` lists every scene in reading order with the first highlighted,
/// typing ranks them by title, and `Enter` opens the chosen scene in the
/// active pane with the focus in its page.
#[gpui_kit::test]
async fn quick_open_lists_the_scenes_and_opens_the_chosen_one(cx: &mut TestAppContext) {
    let win = open(cx, "").await;
    open_mode(cx, &win, Mode::Scenes);
    assert_eq!(mode(cx, &win), Some(Mode::Scenes));
    assert!(shows(cx, &win, "palette"));
    assert_eq!(rows(cx, &win), ["Arrival", "The Market", "c"]);
    assert_eq!(highlighted(cx, &win), Some(0));
    assert_eq!(label(cx, &win, "palette"), shown::QUICK_OPEN);
    assert!(shows(cx, &win, "palette-footer"));
    type_in(cx, &win, "market");
    assert_eq!(rows(cx, &win), ["The Market"]);
    press(cx, &win, "enter");
    assert_eq!(mode(cx, &win), None);
    assert!(!shows(cx, &win, "palette"));
    let (tabs, active) = panes(cx, &win).remove(0);
    assert_eq!(tabs[active.unwrap()], scene("s2"));
    assert!(page_focused(cx, &win));
}

/// A query that matches nothing shows one muted row that `Enter` cannot
/// run; `Up` and `Down` stop at the ends of the list.
#[gpui_kit::test]
async fn no_match_shows_one_row_and_the_keys_stop_at_the_ends(cx: &mut TestAppContext) {
    let win = open(cx, "").await;
    open_mode(cx, &win, Mode::Scenes);
    press(cx, &win, "up");
    assert_eq!(highlighted(cx, &win), Some(0));
    press(cx, &win, "down down down down");
    assert_eq!(highlighted(cx, &win), Some(2));
    press(cx, &win, "pageup");
    assert_eq!(highlighted(cx, &win), Some(0));
    type_in(cx, &win, "zzzq");
    assert_eq!(rows(cx, &win), [shown::NO_MATCHES]);
    assert_eq!(highlighted(cx, &win), None);
    let before = panes(cx, &win);
    press(cx, &win, "enter");
    assert_eq!(mode(cx, &win), Some(Mode::Scenes));
    assert_eq!(panes(cx, &win), before);
}

/// A scene the active pane shows already gets the focus; it opens no
/// second tab.
#[gpui_kit::test]
async fn a_scene_already_shown_is_focused_not_opened_again(cx: &mut TestAppContext) {
    let win = open(cx, "").await;
    let before = panes(cx, &win);
    open_mode(cx, &win, Mode::Scenes);
    type_in(cx, &win, "arrival");
    press(cx, &win, "enter");
    assert_eq!(panes(cx, &win), before);
    assert!(page_focused(cx, &win));
}

/// A `>` typed first turns Quick Open into the Command Palette; Backspace
/// in its empty field goes back.
#[gpui_kit::test]
async fn a_typed_prompt_turns_to_commands_and_backspace_turns_back(cx: &mut TestAppContext) {
    let win = open(cx, "").await;
    open_mode(cx, &win, Mode::Scenes);
    type_in(cx, &win, ">");
    assert_eq!(mode(cx, &win), Some(Mode::Commands));
    assert_eq!(query(cx, &win), "");
    assert!(shows(cx, &win, "palette-prompt"));
    assert!(!shows(cx, &win, "palette-footer"));
    assert_eq!(label(cx, &win, "palette"), shown::COMMAND_PALETTE);
    press(cx, &win, "backspace");
    assert_eq!(mode(cx, &win), Some(Mode::Scenes));
}

/// The key of the mode shown closes the palette; the other key switches
/// it in place.
#[gpui_kit::test]
async fn the_shown_mode_key_closes_and_the_other_switches(cx: &mut TestAppContext) {
    let win = open(cx, "").await;
    open_mode(cx, &win, Mode::Scenes);
    open_mode(cx, &win, Mode::Commands);
    assert_eq!(mode(cx, &win), Some(Mode::Commands));
    open_mode(cx, &win, Mode::Scenes);
    assert_eq!(mode(cx, &win), Some(Mode::Scenes));
    open_mode(cx, &win, Mode::Scenes);
    assert_eq!(mode(cx, &win), None);
    open_mode(cx, &win, Mode::Commands);
    open_mode(cx, &win, Mode::Commands);
    assert_eq!(mode(cx, &win), None);
    open_mode(cx, &win, Mode::Commands);
    press(cx, &win, "escape");
    assert_eq!(mode(cx, &win), None);
    assert!(page_focused(cx, &win));
}

/// The title bar's icon opens Quick Open and shows pressed while it is
/// open; its tooltip names it with its keys.
#[gpui_kit::test]
async fn the_title_bar_icon_opens_quick_open(cx: &mut TestAppContext) {
    let win = open(cx, "").await;
    assert_eq!(label(cx, &win, "title-bar-quick-open"), shown::QUICK_OPEN);
    click(cx, &win, "title-bar-quick-open");
    assert_eq!(mode(cx, &win), Some(Mode::Scenes));
    let pressed = with(cx, &win, |window, _| {
        window.find("title-bar-quick-open").checked()
    });
    assert_eq!(pressed, Some(true));
    press(cx, &win, "escape");
    let pressed = with(cx, &win, |window, _| {
        window.find("title-bar-quick-open").checked()
    });
    assert_ne!(pressed, Some(true));
}

/// The commands show alphabetically, those that cannot act now hidden,
/// with their keys; one run from the palette is first under "Recently
/// used" the next time, and `config.yaml` keeps its id.
#[gpui_kit::test]
async fn a_command_run_from_the_palette_is_used_recently_and_kept(cx: &mut TestAppContext) {
    let win = open(cx, "title_bar: true\n").await;
    open_mode(cx, &win, Mode::Commands);
    let all = rows(cx, &win);
    assert_eq!(all[0], shown::ALL_COMMANDS);
    let names = &all[1..];
    let mut sorted = names.to_vec();
    sorted.sort_by_key(|name| name.to_lowercase());
    assert_eq!(names, sorted.as_slice());
    assert!(names.iter().any(|name| name == shown::CLOSE_TAB));
    // One pane, so no pane to focus; one tab, so no other tab; nothing
    // to save.
    for hidden in [
        shown::SAVE_NOW,
        shown::FOCUS_SECOND_PANE,
        shown::NEXT_TAB,
        shown::CLOSE_OTHER_TABS,
    ] {
        assert!(!names.iter().any(|name| name == hidden), "{hidden}");
    }
    type_in(cx, &win, "toggle left dock");
    assert_eq!(rows(cx, &win)[1], shown::TOGGLE_LEFT_DOCK);
    press(cx, &win, "enter");
    assert_eq!(mode(cx, &win), None);
    let config = config_file(&win);
    assert!(config.contains("recent_commands:"), "{config}");
    assert!(config.contains("- toggle-left-dock"), "{config}");
    assert!(
        config.contains("title_bar: true"),
        "unknown keys stay: {config}"
    );
    open_mode(cx, &win, Mode::Commands);
    let all = rows(cx, &win);
    assert_eq!(
        all[..3],
        [
            shown::RECENTLY_USED,
            shown::TOGGLE_LEFT_DOCK,
            shown::ALL_COMMANDS
        ]
    );
    assert!(!all[3..].iter().any(|name| name == shown::TOGGLE_LEFT_DOCK));
}

/// The recent ids the file holds show first, newest first; an unknown id
/// and a command that cannot act now are not shown and stay in the file.
#[gpui_kit::test]
async fn recent_commands_from_the_file_show_first(cx: &mut TestAppContext) {
    let config =
        "recent_commands:\n  - toggle-left-dock\n  - gone-away\n  - save-now\n  - close-tab\n";
    let win = open(cx, config).await;
    open_mode(cx, &win, Mode::Commands);
    let all = rows(cx, &win);
    assert_eq!(
        all[..4],
        [
            shown::RECENTLY_USED,
            shown::TOGGLE_LEFT_DOCK,
            shown::CLOSE_TAB,
            shown::ALL_COMMANDS
        ]
    );
    type_in(cx, &win, "dock");
    press(cx, &win, "enter");
    let config = config_file(&win);
    assert!(config.contains("gone-away"), "{config}");
    assert!(config.contains("save-now"), "{config}");
}

/// `Save Now` saves the typed text.
#[gpui_kit::test]
async fn save_now_saves(cx: &mut TestAppContext) {
    let win = open(cx, "").await;
    with(cx, &win, |window, cx| {
        let main = win.view.read(cx);
        let page = main.prose().read(cx).focus_handle().clone();
        window.focus(&page, cx);
        window.input("More. ", cx);
    });
    open_mode(cx, &win, Mode::Commands);
    type_in(cx, &win, "save now");
    press(cx, &win, "enter");
    win.view
        .read_with(cx, |main, cx| main.session().read(cx).wait_for_writes());
    cx.run_until_parked();
    let folder = win._folder.as_ref().unwrap().path();
    let text = std::fs::read_to_string(folder.join("manuscript/One/a.md")).unwrap();
    assert!(text.contains("More. "), "{text}");
}

/// `Open Full Manuscript` opens the reading order's tab.
#[gpui_kit::test]
async fn open_full_manuscript_opens_its_tab(cx: &mut TestAppContext) {
    let win = open(cx, "").await;
    open_mode(cx, &win, Mode::Commands);
    type_in(cx, &win, "full manuscript");
    press(cx, &win, "enter");
    let (tabs, active) = panes(cx, &win).remove(0);
    assert_eq!(tabs[active.unwrap()], Place::Manuscript);
}

/// Select All, Copy, Cut and Paste run from the palette act on the page
/// it was opened over, through the clipboard (the test's own).
#[gpui_kit::test]
async fn the_editing_commands_act_on_the_page(cx: &mut TestAppContext) {
    use estel_io::clipboard::{ClipboardRead, MemoryClipboard};
    let win = open(cx, "").await;
    let clipboard = std::rc::Rc::new(MemoryClipboard::new());
    let shared = clipboard.clone();
    cx.update(|cx| cx.set_global(estel_ui::ClipboardGlobal(shared)));
    with(cx, &win, |window, cx| {
        let main = win.view.read(cx);
        let page = main.prose().read(cx).focus_handle().clone();
        window.focus(&page, cx);
    });
    let run = |cx: &mut TestAppContext, name: &str| {
        open_mode(cx, &win, Mode::Commands);
        type_in(cx, &win, name);
        press(cx, &win, "enter");
    };
    let body = |cx: &mut TestAppContext| {
        win.view.read_with(cx, |main, cx| {
            let session = main.session().read(cx);
            let doc = session.store().ids()[0];
            session.body_now(doc).unwrap()
        })
    };
    run(cx, "select all");
    run(cx, "copy");
    assert_eq!(clipboard.last().map(|c| c.text).as_deref(), Some("Alpha."));
    clipboard.set_read(ClipboardRead {
        text: Some("Omega.".into()),
        html: None,
    });
    run(cx, "select all");
    run(cx, "paste as plain text");
    let now = body(cx);
    assert!(now.contains("Omega.") && !now.contains("Alpha."), "{now}");
    run(cx, "select all");
    run(cx, "cut");
    assert_eq!(clipboard.last().map(|c| c.text).as_deref(), Some("Omega."));
    assert!(!body(cx).contains("Omega."));
    run(cx, "paste");
    assert!(body(cx).contains("Omega."));
}

/// On the Launcher the palette lists the three commands that act there,
/// with no footer, and either key closes it.
#[gpui_kit::test]
async fn on_the_launcher_the_palette_has_three_commands(cx: &mut TestAppContext) {
    for key in ["ctrl-p", "ctrl-shift-p"] {
        let win = open_launcher(cx).await;
        press(cx, &win, key);
        assert_eq!(mode(cx, &win), Some(Mode::Commands), "{key}");
        assert_eq!(
            rows(cx, &win),
            [
                shown::ALL_COMMANDS,
                shown::NEW_PROJECT_MORE,
                shown::OPEN_PROJECT_MORE,
                shown::SETTINGS_MORE
            ]
        );
        assert!(!shows(cx, &win, "palette-footer"));
        press(cx, &win, "backspace");
        assert_eq!(mode(cx, &win), Some(Mode::Commands));
        for other in ["ctrl-p", "ctrl-shift-p"] {
            press(cx, &win, other);
            assert_eq!(mode(cx, &win), None, "{key} then {other}");
            press(cx, &win, key);
        }
    }
}

/// `Tab` and `Shift+Tab` stay in the palette's field.
#[gpui_kit::test]
async fn tab_stays_in_the_palette(cx: &mut TestAppContext) {
    for shown in [Mode::Scenes, Mode::Commands] {
        let win = open(cx, "").await;
        open_mode(cx, &win, shown);
        type_in(cx, &win, "ar");
        for key in ["tab", "shift-tab", "tab", "shift-tab"] {
            press(cx, &win, key);
            let inside = with(cx, &win, |window, cx| {
                let main = win.view.read(cx);
                let input = main.palette().unwrap().input.clone();
                gpui_kit::Focusable::focus_handle(&input, cx).is_focused(window)
            });
            assert!(inside, "{shown:?} {key}");
            assert_eq!(query(cx, &win), "ar", "{shown:?} {key} types nothing");
            assert_eq!(mode(cx, &win), Some(shown));
        }
    }
}

/// The empty pane names the key of Quick Open; the page of a project with
/// no scene offers the Command Palette, which its row opens.
#[gpui_kit::test]
async fn the_empty_places_point_to_the_palette(cx: &mut TestAppContext) {
    let win = open(cx, "").await;
    press(cx, &win, "ctrl-w");
    assert_eq!(
        label(cx, &win, "empty-pane"),
        "No tab open · Press Ctrl+P to jump to a scene"
    );
    let empty = open_story(cx, "", NO_SCENES, None).await;
    assert!(shows(cx, &empty, "empty-project-hairline"));
    // Tab goes from `+ New Scene` to the row, and Enter presses it.
    let (scene_row, palette_row) = empty.view.read_with(cx, |main, _| {
        (
            main.panes.empty_focus.clone(),
            main.panes.palette_row_focus.clone(),
        )
    });
    with(cx, &empty, |window, cx| window.focus(&scene_row, cx));
    press(cx, &empty, "tab");
    assert!(with(cx, &empty, |window, _| palette_row.is_focused(window)));
    press(cx, &empty, "enter");
    assert_eq!(mode(cx, &empty), Some(Mode::Commands));
    press(cx, &empty, "escape");
    assert!(with(cx, &empty, |window, _| palette_row.is_focused(window)));
    click(cx, &empty, "empty-project-command-palette");
    assert_eq!(mode(cx, &empty), Some(Mode::Commands));
    let all = rows(cx, &empty);
    assert!(all.iter().any(|name| name == shown::NEW_SCENE), "{all:?}");
}

/// The palette is 620 px wide and 60 px from the window's top, centred,
/// with a 46 px input row, 40 px scene rows and 32 px command rows; its
/// list stops 16 px above the bottom of a short window.
#[gpui_kit::test]
async fn the_palette_has_the_drawn_sizes(cx: &mut TestAppContext) {
    let win = open(cx, "").await;
    open_mode(cx, &win, Mode::Scenes);
    let size = |cx: &mut TestAppContext, id: gpui_kit::ElementId| {
        with(cx, &win, |window, _| {
            let found = window.find(id).bounds();
            (
                f32::from(found.origin.x),
                f32::from(found.origin.y),
                f32::from(found.size.width),
                f32::from(found.size.height),
            )
        })
    };
    let (x, y, width, _) = size(cx, "palette".into());
    assert_eq!((width, y), (620.0, 60.0));
    assert_eq!(x, (1440.0 - 620.0) / 2.0);
    assert_eq!(size(cx, "palette-input-row".into()).3, 46.0);
    assert_eq!(size(cx, ("palette-row", 0usize).into()).3, 40.0);
    open_mode(cx, &win, Mode::Commands);
    assert_eq!(size(cx, ("palette-row", 1usize).into()).3, 32.0);
    VisualTestContext::from_window(win.handle, cx).simulate_resize(size_of(1000.0, 300.0));
    draw(cx, &win);
    let (_, top, _, height) = size(cx, "palette".into());
    assert!(top + height <= 300.0 - 16.0, "{top} + {height}");
}

fn size_of(width: f32, height: f32) -> gpui_kit::Size<gpui_kit::Pixels> {
    size(px(width), px(height))
}
