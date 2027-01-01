//! What acts while Zen Mode is on: every window key and command, every
//! floating surface over it, and every way it ends.

use estel_ui::commands::{COMMANDS, Situation, When, can_act};

use super::*;

/// In Zen Mode the palette offers every command it offers outside it, but
/// those marked as needing a hidden part, and offers Zen Mode itself.
#[test]
fn zen_mode_offers_every_command_but_those_that_need_a_hidden_part() {
    let outside = Situation {
        project: true,
        scenes: true,
        tab: Some((false, 1, 1)),
        panes: 2,
        page: true,
        shown: true,
        peek: true,
        focus_pane: None,
        undo: true,
        redo: true,
        selection: true,
        ..Situation::default()
    };
    let inside = Situation {
        zen: true,
        ..outside.clone()
    };
    let mut wrong = Vec::new();
    for command in COMMANDS {
        let before = can_act(command.when, &outside);
        let after = can_act(command.when, &inside);
        let expected = before && !matches!(command.when, When::NotZen(_));
        if after != expected {
            wrong.push(format!(
                "{}: {after} in Zen Mode, not {expected}",
                command.id
            ));
        }
    }
    let zen = COMMANDS.iter().find(|command| command.id == "zen-mode");
    assert!(
        zen.is_some_and(|zen| can_act(zen.when, &inside)),
        "Zen Mode leaves Zen Mode"
    );
    let no_page = Situation {
        page: false,
        ..outside.clone()
    };
    assert!(
        zen.is_some_and(|zen| !can_act(zen.when, &no_page)),
        "no Zen Mode without a page"
    );
    assert!(!can_act(When::NotZen(&When::Anywhere), &inside));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What one key does in Zen Mode, as the writer sees it.
#[derive(Debug, PartialEq, Clone, Copy)]
struct Seen {
    zen: bool,
    find: bool,
    dock_open: bool,
    panes: usize,
    page_focused: bool,
    floating: bool,
}

fn seen(cx: &mut TestAppContext, win: &Win) -> Seen {
    let zen = in_zen(cx, win);
    let (dock_open, panes) = win.view.read_with(cx, |main, _| {
        (main.shell().left.open, main.panes.workspace.panes().len())
    });
    Seen {
        zen,
        find: shows(cx, win, "find-strip"),
        dock_open,
        panes,
        page_focused: page_focused(cx, win),
        floating: shows(cx, win, "palette") || shows(cx, win, "settings"),
    }
}

/// Each window key in Zen Mode: those that need a hidden part do nothing,
/// a floating surface opens over it and closes with Zen Mode still on, the
/// Zen keys under a surface do nothing, `Esc` never leaves, and the Zen keys
/// leave.
#[gpui_kit::test]
async fn each_window_key_in_zen_mode_does_what_the_rule_says(cx: &mut TestAppContext) {
    let zen = Seen {
        zen: true,
        find: false,
        dock_open: true,
        panes: 1,
        page_focused: true,
        floating: false,
    };
    // (keys, what shows afterwards)
    let table: [(&str, Seen); 12] = [
        ("ctrl-f", zen),
        ("ctrl-k b", zen),
        ("f6", zen),
        ("shift-f6", zen),
        ("ctrl-2", zen),
        ("escape escape escape escape escape", zen),
        (
            "ctrl-shift-p",
            Seen {
                floating: true,
                page_focused: false,
                ..zen
            },
        ),
        (
            "ctrl-shift-p ctrl-k z",
            Seen {
                floating: true,
                page_focused: false,
                ..zen
            },
        ),
        ("ctrl-shift-p escape", zen),
        ("ctrl-, escape", zen),
        ("ctrl-k z", Seen { zen: false, ..zen }),
        ("f11", Seen { zen: false, ..zen }),
    ];
    let mut wrong = Vec::new();
    for (keys, expected) in table {
        let win = open(cx, Setup::default()).await;
        focus_page(cx, &win);
        press(cx, &win, "ctrl-home shift-ctrl-right");
        press(cx, &win, "ctrl-k z");
        assert!(in_zen(cx, &win), "{keys}: Zen Mode starts");
        press(cx, &win, keys);
        let got = seen(cx, &win);
        if got != expected {
            wrong.push(format!("{keys}: {got:?}, not {expected:?}"));
        }
        press(cx, &win, "escape");
        save(cx, &win);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Zen Mode ends without a fade when the active pane's last tab closes; it
/// stays when the window loses the focus and gets it back, and nothing of it
/// is written to the window's session file.
#[gpui_kit::test]
async fn zen_mode_ends_with_its_page_and_keeps_through_the_window_losing_focus(
    cx: &mut TestAppContext,
) {
    let win = open(cx, Setup::default()).await;
    focus_page(cx, &win);
    press(cx, &win, "ctrl-k z");
    assert!(in_zen(cx, &win));
    VisualTestContext::from_window(win.handle, cx).deactivate_window();
    cx.update_window(win.handle, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    assert!(
        in_zen(cx, &win),
        "losing and regaining the focus keeps Zen Mode"
    );
    assert!(page_focused(cx, &win), "the page has the focus back");
    press(cx, &win, "ctrl-pagedown");
    assert!(in_zen(cx, &win), "another tab keeps Zen Mode");
    press(cx, &win, "ctrl-w");
    assert!(in_zen(cx, &win), "one tab left keeps Zen Mode");
    press(cx, &win, "ctrl-w");
    wait(cx, &win, 1);
    assert!(
        shows(cx, &win, "tab-strip"),
        "the last tab closed: the chrome is back at once"
    );
    assert!(!shows(cx, &win, "zen-hint"));
    click(cx, &win, "tree-row:s1");
    wait(cx, &win, 400);
    assert!(
        shows(cx, &win, "tab-strip"),
        "a page opened afterwards is not in Zen Mode"
    );
    press(cx, &win, "ctrl-s");
    let session =
        std::fs::read_to_string(win.folder.join(".story/workspace.json")).unwrap_or_default();
    assert!(!session.to_lowercase().contains("zen"), "{session}");
}

/// Zen Mode is not offered while Peek shows: its keys do nothing there.
#[gpui_kit::test]
async fn zen_mode_does_not_start_over_peek(cx: &mut TestAppContext) {
    let win = open(cx, Setup::default()).await;
    focus_page(cx, &win);
    click(cx, &win, "editor-menu");
    click(cx, &win, ("menu-row", 0usize));
    assert!(shows(cx, &win, "peek-strip"), "Peek shows");
    press(cx, &win, "ctrl-k z");
    wait(cx, &win, 400);
    assert!(shows(cx, &win, "tab-strip"), "Zen Mode did not start");
}

fn label(cx: &mut TestAppContext, win: &Win, id: impl Into<gpui_kit::ElementId>) -> String {
    let id = id.into();
    with(cx, win, |window, _| {
        window
            .try_find(id)
            .and_then(|found| found.label().map(str::to_owned))
            .unwrap_or_default()
    })
}

/// The Editor menu offers Zen Mode after Raw Markdown Peek and starts it
/// once the menu has closed, with the page keeping the focus; while Peek
/// shows, the menu leaves Zen Mode out.
#[gpui_kit::test]
async fn the_editor_menu_offers_zen_mode_unless_peek_shows(cx: &mut TestAppContext) {
    let win = open(cx, Setup::default()).await;
    focus_page(cx, &win);
    click(cx, &win, "editor-menu");
    let rows: Vec<String> = (0..3usize)
        .map(|row| label(cx, &win, ("menu-row", row)))
        .collect();
    assert_eq!(rows, ["Raw Markdown Peek", "Zen Mode", ""]);
    click(cx, &win, ("menu-row", 1usize));
    assert!(in_zen(cx, &win), "Zen Mode starts");
    assert!(!shows(cx, &win, "menu"), "the menu has closed");
    assert!(page_focused(cx, &win), "the page has the focus");
    press(cx, &win, "ctrl-k z");
    wait(cx, &win, 400);
    click(cx, &win, "editor-menu");
    click(cx, &win, ("menu-row", 0usize));
    assert!(shows(cx, &win, "peek-strip"), "Peek shows");
    click(cx, &win, "editor-menu");
    assert_eq!(label(cx, &win, ("menu-row", 1usize)), "");
    press(cx, &win, "escape");
    save(cx, &win);
}

/// A tab change in Zen Mode carries the hidden Find strip to the new page:
/// once Zen Mode ends it shows there with its query and the count a fresh
/// search gives.
#[gpui_kit::test]
async fn a_tab_change_in_zen_mode_carries_the_hidden_find_strip(cx: &mut TestAppContext) {
    let value = |cx: &mut TestAppContext, win: &Win, id: &'static str| {
        with(cx, win, |window, _| {
            window
                .try_find(id)
                .and_then(|found| found.value().map(str::to_owned))
        })
    };
    let fresh = open(cx, Setup::default()).await;
    focus_page(cx, &fresh);
    press(cx, &fresh, "ctrl-pagedown");
    focus_page(cx, &fresh);
    press(cx, &fresh, "ctrl-f");
    type_in(cx, &fresh, "tide1");
    wait(cx, &fresh, 400);
    let expected = value(cx, &fresh, "find-field");
    assert!(
        expected.as_deref().is_some_and(|count| !count.is_empty()),
        "{expected:?}"
    );
    save(cx, &fresh);

    let win = open(cx, Setup::default()).await;
    focus_page(cx, &win);
    press(cx, &win, "ctrl-f");
    type_in(cx, &win, "tide1");
    wait(cx, &win, 400);
    focus_page(cx, &win);
    press(cx, &win, "ctrl-k z");
    assert!(in_zen(cx, &win));
    press(cx, &win, "ctrl-pagedown");
    assert!(in_zen(cx, &win), "the new tab keeps Zen Mode");
    press(cx, &win, "ctrl-k z");
    wait(cx, &win, 400);
    let active = win
        .view
        .read_with(cx, |main, _| main.panes.workspace.panes()[0].active());
    assert_eq!(active, Some(1));
    assert!(shows(cx, &win, "find-strip"), "the strip came with the tab");
    assert_eq!(value(cx, &win, "find-field"), expected);
    save(cx, &win);
}

/// Opening another project from Zen Mode closes this one, and Zen Mode
/// with it: the next project opens with its chrome, and no hint.
#[gpui_kit::test]
async fn zen_mode_ends_with_its_project(cx: &mut TestAppContext) {
    let other = tempfile::tempdir().unwrap();
    write(other.path(), ".story/manifest.yaml", MANIFEST);
    for (name, id) in [("a.md", "s1"), ("b.md", "s2"), ("c.md", "s3")] {
        write(
            other.path(),
            &format!("manuscript/One/{name}"),
            &scene(id, 3),
        );
    }
    let win = open(cx, Setup::default()).await;
    focus_page(cx, &win);
    press(cx, &win, "ctrl-k z");
    assert!(in_zen(cx, &win));
    // Close Project, as its command runs it; the Launcher opens the next.
    let command = estel_ui::commands::COMMANDS
        .iter()
        .find(|command| command.id == "close-project")
        .unwrap();
    let estel_ui::commands::Run::Window(run) = command.run else {
        unreachable!("Close Project is a step of the window")
    };
    cx.update_window(win.handle, |_, window, cx| {
        win.view.update(cx, |main, cx| run(main, window, cx))
    })
    .unwrap();
    cx.run_until_parked();
    assert!(!in_zen(cx, &win), "Zen Mode ends with its project");
    press(cx, &win, "ctrl-o");
    let chosen = other.path().to_path_buf();
    cx.simulate_path_prompt_response(move |_| Some(vec![chosen]));
    cx.run_until_parked();
    wait(cx, &win, 1);
    let opened = win.view.read_with(cx, |main, cx| {
        main.session()
            .read(cx)
            .folder()
            .map(std::path::Path::to_path_buf)
    });
    assert_eq!(opened.as_deref(), Some(other.path()));
    click(cx, &win, "tree-row:s1");
    wait(cx, &win, 400);
    assert!(
        shows(cx, &win, "tab-strip"),
        "the next project opens with its chrome"
    );
    assert!(!shows(cx, &win, "zen-hint"));
    save(cx, &win);
}
