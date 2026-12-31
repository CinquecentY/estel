//! Every command of the command table run over Zen Mode: a command that
//! needs a part Zen Mode hides is not offered, and every other one leaves
//! the chrome as it was and the column where it stood.

use estel_ui::commands::{COMMANDS, When};
use estel_ui::palette::Row;

use super::*;

/// The first scene, the second as the active preview tab, then the Full
/// Manuscript, in one pane: every tab command can act.
const WITH_PREVIEW: &str = r#"{ "panes": [ { "tabs": [ {"kind":"scene","id":"s1"},
    {"kind":"scene","id":"s2","preview":true}, {"kind":"manuscript"} ], "active": 1 } ],
    "active_pane": 0 }"#;

/// What a command may change of what the walk checks, beyond the page's
/// own text and caret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum May {
    /// It ends Zen Mode: the Zen command itself.
    EndZen,
    /// It changes the active pane's tabs, which Zen Mode carries.
    ChangeTabs,
}

/// The commands that may change something the walk checks, each with what
/// and why.
const MAY: [(&str, May, &str); 5] = [
    ("zen-mode", May::EndZen, "it leaves Zen Mode"),
    ("close-tab", May::ChangeTabs, "it closes the active tab"),
    ("next-tab", May::ChangeTabs, "it goes to the next tab"),
    ("previous-tab", May::ChangeTabs, "it goes to the tab before"),
    (
        "open-full-manuscript",
        May::ChangeTabs,
        "it goes to the Full Manuscript's tab",
    ),
];

/// The commands the walk does not run, each with why.
const NOT_RUN: [(&str, &str); 2] = [
    (
        "quit-estel",
        "it closes the window; the close-ways tests follow it",
    ),
    (
        "close-project",
        "it closes the project for the Launcher; the close-ways tests follow it",
    ),
];

/// What the walk checks after each command.
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    zen: bool,
    first_row: Option<(String, f32, f32)>,
    dock_open: bool,
    panes: usize,
    tabs: String,
    page_focused: bool,
}

fn seen(cx: &mut TestAppContext, win: &Win) -> Seen {
    let zen = in_zen(cx, win);
    // To a hundredth of a device pixel: a new layout adds float noise.
    let first_row = rows_on_screen(cx, win)
        .into_iter()
        .next()
        .map(|(text, x, y)| (text, (x * 100.0).round(), (y * 100.0).round()));
    let (dock_open, panes, tabs) = win.view.read_with(cx, |main, _| {
        let workspace = &main.panes.workspace;
        let tabs = workspace.panes()[workspace.active_pane()].tabs();
        let tabs: Vec<String> = tabs.iter().map(|tab| format!("{:?}", tab.scope)).collect();
        let active = workspace.panes()[workspace.active_pane()].active();
        let tabs = format!("{}, the {active:?} active", tabs.join(", "));
        (main.shell().left.open, workspace.panes().len(), tabs)
    });
    Seen {
        zen,
        first_row,
        dock_open,
        panes,
        tabs,
        page_focused: page_focused(cx, win),
    }
}

/// The ids of the commands the open palette lists.
fn offered(cx: &mut TestAppContext, win: &Win) -> Vec<&'static str> {
    win.view.read_with(cx, |main, _| {
        let rows = &main.palette().unwrap().rows;
        rows.iter()
            .filter_map(|row| match row {
                Row::Command { index, .. } => Some(COMMANDS[*index].id),
                _ => None,
            })
            .collect()
    })
}

/// Runs the open palette's row for command `id`.
fn run(cx: &mut TestAppContext, win: &Win, id: &str) {
    let row = win.view.read_with(cx, |main, _| {
        let palette = main.palette().unwrap();
        let row = palette
            .rows
            .iter()
            .position(|row| matches!(row, Row::Command { index, .. } if COMMANDS[*index].id == id));
        let row = row.unwrap_or_else(|| panic!("{id} is offered"));
        palette
            .scroll
            .scroll_to_item(row, gpui_kit::ScrollStrategy::Top);
        row
    });
    draw(cx, win);
    click(cx, win, ("palette-row", row));
    wait(cx, win, 50);
}

/// Every command of the table, run from the palette over Zen Mode with a
/// selection, an undo step, two tabs and the dock open behind it. One that
/// carries the mark of a hidden part is not offered. Every other one that
/// is offered, once whatever it floated is closed, leaves Zen Mode on, the
/// first row on the same device pixel, the dock, the panes and the tabs
/// as they were, and the focus in the page, but for what its line in
/// `MAY` allows.
#[gpui_kit::test]
async fn every_command_over_zen_mode_leaves_the_chrome_and_the_column_as_they_were(
    cx: &mut TestAppContext,
) {
    let mut wrong = Vec::new();
    let mut ran = Vec::new();
    for command in COMMANDS {
        let setup = Setup {
            tabs: WITH_PREVIEW,
            ..Setup::default()
        };
        let win = open(cx, setup).await;
        VisualTestContext::from_window(win.handle, cx).simulate_scale_factor_change(1.25);
        focus_page(cx, &win);
        press(cx, &win, "pagedown pagedown");
        type_in(cx, &win, "Walkmark ");
        press(cx, &win, "shift-ctrl-left");
        press(cx, &win, "ctrl-k z");
        assert!(in_zen(cx, &win), "{}: Zen Mode starts", command.id);
        let before = seen(cx, &win);
        press(cx, &win, "ctrl-shift-p");
        let listed = offered(cx, &win).contains(&command.id);
        let hidden = matches!(command.when, When::NotZen(_));
        if hidden || !listed {
            if hidden && listed {
                wrong.push(format!(
                    "{}: offered, though it needs a hidden part",
                    command.id
                ));
            }
            press(cx, &win, "escape");
            save(cx, &win);
            continue;
        }
        if NOT_RUN.iter().any(|(id, _)| *id == command.id) {
            press(cx, &win, "escape");
            save(cx, &win);
            continue;
        }
        ran.push(command.id);
        run(cx, &win, command.id);
        for _ in 0..3 {
            if page_focused(cx, &win) {
                break;
            }
            press(cx, &win, "escape");
        }
        let after = seen(cx, &win);
        let may: Vec<May> = MAY
            .iter()
            .filter(|(id, _, _)| *id == command.id)
            .map(|(_, may, _)| *may)
            .collect();
        let mut expected = before.clone();
        if may.contains(&May::EndZen) {
            expected.zen = after.zen;
        }
        if may.contains(&May::ChangeTabs) {
            expected.tabs = after.tabs.clone();
        }
        if may.contains(&May::EndZen) || may.contains(&May::ChangeTabs) {
            expected.first_row = after.first_row.clone();
        }
        if after != expected {
            wrong.push(format!("{}: {after:?}\n  not {expected:?}", command.id));
        }
        save(cx, &win);
    }
    assert!(
        wrong.is_empty(),
        "{}\nran: {}",
        wrong.join("\n"),
        ran.join(" ")
    );
}
