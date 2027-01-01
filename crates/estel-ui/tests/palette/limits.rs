//! The palette at its edges: a long list, a full list of recent commands,
//! a `config.yaml` that is only read or cannot be read, and the editing
//! commands giving the same document as their keys.

use super::*;
use estel_ui::commands::COMMANDS;
use estel_ui::palette::view::LIST_MAX;

/// A story of fourteen scenes in one chapter, the first open.
async fn many_scenes(cx: &mut TestAppContext) -> Win {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut manifest = String::from(
        "title: Many\nmanuscript:\n  - id: ch_1\n    label: Chapter\n    title: All\n    folder: manuscript/One\n    children:\n",
    );
    for n in 1..=14 {
        manifest.push_str(&format!(
            "      - {{ id: s{n}, path: manuscript/One/{n:02}.md }}\n"
        ));
        write(
            root,
            &format!("manuscript/One/{n:02}.md"),
            &format!("---\nid: s{n}\ntitle: Scene {n}\n---\n\nText {n}.\n"),
        );
    }
    write(root, ".story/manifest.yaml", &manifest);
    write(root, ".story/workspace.json", ONE_TAB);
    let (session, _) = WorkspaceSession::open_project(root).expect("a project");
    open_session(cx, "", session, Some(dir)).await
}

/// The highlighted row stands whole inside the list.
fn highlighted_in_view(cx: &mut TestAppContext, win: &Win) -> Result<(), String> {
    let index = win
        .view
        .read_with(cx, |main, _| main.palette().unwrap().highlighted)
        .ok_or("a row is highlighted")?;
    with(cx, win, |window, _| {
        let list = window.find("palette-list-box").bounds();
        let row = window
            .try_find(("palette-row", index))
            .ok_or(format!("row {index} is drawn"))?
            .bounds();
        if row.top() >= list.top() && row.bottom() <= list.bottom() {
            Ok(())
        } else {
            Err(format!("row {index} at {row:?} lies outside {list:?}"))
        }
    })
}

/// With more rows than fit, the list stops at its greatest height, and
/// the highlighted row stays in view all the way down and back up, in
/// either mode.
#[gpui_kit::test]
async fn a_long_list_stops_at_its_height_and_keeps_the_highlight_in_view(cx: &mut TestAppContext) {
    let win = many_scenes(cx).await;
    for keys in ["ctrl-p", "ctrl-shift-p"] {
        press(cx, &win, keys);
        let height = with(cx, &win, |window, _| {
            window.find("palette-list-box").bounds().size.height
        });
        assert_eq!(f32::from(height), LIST_MAX, "{keys}");
        let count = rows(cx, &win).len();
        assert!(count > 10, "{keys}: {count} rows");
        for key in ["down", "up"] {
            for step in 0..count {
                highlighted_in_view(cx, &win)
                    .unwrap_or_else(|why| panic!("{keys} {key} {step}: {why}"));
                press(cx, &win, key);
            }
        }
        press(cx, &win, "escape");
    }
}

/// The ids `config.yaml` keeps as recent commands, newest first.
fn recent_in_file(win: &Win) -> Vec<String> {
    config_file(win)
        .lines()
        .skip_while(|line| !line.starts_with("recent_commands:"))
        .skip(1)
        .take_while(|line| line.trim_start().starts_with("- "))
        .map(|line| line.trim_start()[2..].trim().to_owned())
        .collect()
}

/// Runs command `id` from the palette by typing its name.
fn run_by_name(cx: &mut TestAppContext, win: &Win, id: &str) {
    press(cx, win, "ctrl-shift-p");
    super::acting::run_command(cx, win, id);
    assert_eq!(mode(cx, win), None, "{id} closes the palette");
}

/// A command run from the palette over sixteen kept ids comes first and
/// the oldest goes: the file keeps sixteen.
#[gpui_kit::test]
async fn the_file_keeps_sixteen_recent_commands(cx: &mut TestAppContext) {
    let kept: Vec<&str> = COMMANDS
        .iter()
        .map(|command| command.id)
        .filter(|id| *id != "toggle-left-dock")
        .take(estel_io::config::RECENT_KEPT)
        .collect();
    assert_eq!(kept.len(), 16);
    let config: String = std::iter::once("recent_commands:\n".to_owned())
        .chain(kept.iter().map(|id| format!("  - {id}\n")))
        .collect();
    let win = open(cx, &config).await;
    assert_eq!(recent_in_file(&win), kept);
    run_by_name(cx, &win, "toggle-left-dock");
    let now = recent_in_file(&win);
    assert_eq!(now.len(), 16, "{now:?}");
    assert_eq!(now[0], "toggle-left-dock");
    assert_eq!(now[1..], kept[..15]);
}

/// Opening and closing the palette, in either mode, writes nothing:
/// `config.yaml` stays byte for byte.
#[gpui_kit::test]
async fn opening_and_closing_the_palette_leaves_the_file_as_it_was(cx: &mut TestAppContext) {
    let config = "title_bar: true\n# kept as written\nrecent_commands:\n    - close-tab\n    - gone-away\nfuture_key:   3\n";
    let win = open(cx, config).await;
    let path = win.settings.path().join("config.yaml");
    for keys in ["ctrl-p", "ctrl-shift-p"] {
        press(cx, &win, keys);
        type_in(cx, &win, "a");
        press(cx, &win, "down");
        press(cx, &win, "escape");
        assert_eq!(mode(cx, &win), None);
    }
    cx.executor()
        .advance_clock(estel_workspace::SAVE_LOOK_EVERY);
    cx.run_until_parked();
    assert_eq!(std::fs::read(&path).unwrap(), config.as_bytes());
}

/// A command run from the palette over a `config.yaml` that cannot be
/// read keeps a copy of it first, then writes the file anew.
#[gpui_kit::test]
async fn a_damaged_file_is_copied_before_the_palette_writes(cx: &mut TestAppContext) {
    let broken = "settings: [font_size: 20\n";
    let win = open(cx, broken).await;
    let folder = win.settings.path();
    assert!(!folder.join(estel_io::config::DAMAGED_COPY).exists());
    run_by_name(cx, &win, "toggle-left-dock");
    let copy = std::fs::read_to_string(folder.join(estel_io::config::DAMAGED_COPY));
    assert_eq!(
        copy.ok().as_deref(),
        Some(broken),
        "the copy keeps the bytes"
    );
    assert_eq!(recent_in_file(&win), ["toggle-left-dock"]);
}

/// The text of every open scene.
fn texts(cx: &mut TestAppContext, win: &Win) -> Vec<String> {
    win.view.read_with(cx, |main, cx| {
        let session = main.session().read(cx);
        let store = session.store();
        store
            .ids()
            .iter()
            .filter_map(|doc| session.body_now(*doc))
            .collect()
    })
}

/// Bold, a paragraph style, Undo and Redo run from the palette give the
/// same document as their keys, or the format bar where a style has no
/// key.
#[gpui_kit::test]
async fn editing_from_the_palette_gives_what_the_keys_give(cx: &mut TestAppContext) {
    let keys = open(cx, "").await;
    let palette = open(cx, "").await;
    for win in [&keys, &palette] {
        press(cx, win, "ctrl-end");
        type_in(cx, win, " Zed");
        press(cx, win, "shift-ctrl-left");
    }
    assert_eq!(texts(cx, &keys), texts(cx, &palette));
    // Bold.
    press(cx, &keys, "ctrl-b");
    run_by_name(cx, &palette, "bold");
    let bold = texts(cx, &keys);
    assert!(bold.iter().any(|text| text.contains("**Zed**")), "{bold:?}");
    assert_eq!(bold, texts(cx, &palette), "bold");
    // Quote: the format bar's menu, its fifth row.
    with(cx, &keys, |window, cx| window.click("format-style", cx));
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(200));
    click(cx, &keys, ("menu-row", 4usize));
    run_by_name(cx, &palette, "paragraph-style-quote");
    let quote = texts(cx, &keys);
    assert!(
        quote.iter().any(|text| text.contains("> Alpha.")),
        "{quote:?}"
    );
    assert_eq!(quote, texts(cx, &palette), "quote");
    // Undo, then Redo.
    press(cx, &keys, "ctrl-z");
    run_by_name(cx, &palette, "undo");
    assert_eq!(texts(cx, &keys), bold, "undo");
    assert_eq!(texts(cx, &palette), bold, "undo");
    press(cx, &keys, "ctrl-y");
    run_by_name(cx, &palette, "redo");
    assert_eq!(texts(cx, &keys), quote, "redo");
    assert_eq!(texts(cx, &palette), quote, "redo");
}

/// Open Full Manuscript shows over the Full Manuscript as well, and there
/// it focuses that page, as the tree's row does; Save Now shows with
/// nothing unsaved and saves nothing.
#[gpui_kit::test]
async fn open_full_manuscript_and_save_now_always_show(cx: &mut TestAppContext) {
    let win = open(cx, "").await;
    run_by_name(cx, &win, "open-full-manuscript");
    let tabs = panes(cx, &win);
    assert_eq!(tabs[0].0[tabs[0].1.unwrap()], Place::Manuscript);
    with(cx, &win, |window, cx| {
        let tree = win.view.read(cx).dock_focus().clone();
        window.focus(&tree, cx);
    });
    assert!(!page_focused(cx, &win));
    run_by_name(cx, &win, "open-full-manuscript");
    assert_eq!(panes(cx, &win), tabs, "no tab opens");
    assert!(page_focused(cx, &win), "the page takes the focus");
    let text = texts(cx, &win);
    run_by_name(cx, &win, "save-now");
    assert_eq!(texts(cx, &win), text);
}
