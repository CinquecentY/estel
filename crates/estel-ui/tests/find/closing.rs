//! Where the focus and the selection are after each way of closing the
//! Find strip or Raw Markdown Peek, from either pane.

use gpui_kit::{Focusable, TestAppContext};

use super::*;

/// Where the focus is after a close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Page,
    Field,
}

/// What the selection is after a close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Selected {
    /// Exactly the selection before `Ctrl+F` or Peek.
    Before,
    /// The current match.
    Match,
}

fn focus_now(cx: &mut TestAppContext, win: &Win) -> Option<Focus> {
    let page = page(cx, win);
    with(cx, win, |window, cx| {
        let main = win.view.read(cx);
        let pane = main.panes.workspace.active_pane();
        if page.read(cx).focus_handle().is_focused(window) {
            return Some(Focus::Page);
        }
        let field = main.panes.find[pane].as_ref()?.field.focus_handle(cx);
        field.is_focused(window).then_some(Focus::Field)
    })
}

/// Opens the strip on the active page and searches for `text`.
fn find(cx: &mut TestAppContext, win: &Win, text: &str) {
    press(cx, win, "ctrl-f");
    type_in(cx, win, text);
    settle(cx, win);
}

fn peek(cx: &mut TestAppContext, win: &Win) {
    press(cx, win, "ctrl-shift-p");
    type_in(cx, win, "Raw Markdown Peek");
    press(cx, win, "enter");
    settle(cx, win);
    assert!(shows(cx, win, "peek"), "Peek shows");
}

type Step = fn(&mut TestAppContext, &Win);

fn find_alpha(cx: &mut TestAppContext, win: &Win) {
    find(cx, win, "alpha");
}

fn find_zebra(cx: &mut TestAppContext, win: &Win) {
    find(cx, win, "zebra");
}

/// One way of closing: how the surface opens, how it closes, then where
/// the focus is, what is selected, and whether the strip and Peek show.
struct Way {
    name: &'static str,
    open: Step,
    close: Step,
    focus: Focus,
    selected: Selected,
    shown: (bool, bool),
}

fn ways() -> Vec<Way> {
    let gone = (false, false);
    vec![
        Way {
            name: "Esc in the field with matches",
            open: find_alpha,
            close: |cx, win| press(cx, win, "escape"),
            focus: Focus::Page,
            selected: Selected::Match,
            shown: gone,
        },
        Way {
            name: "× with matches",
            open: find_alpha,
            close: |cx, win| {
                let close = pane_id(cx, win, "find-close");
                click(cx, win, close);
            },
            focus: Focus::Page,
            selected: Selected::Match,
            shown: gone,
        },
        Way {
            name: "Esc in the field without a match",
            open: find_zebra,
            close: |cx, win| press(cx, win, "escape"),
            focus: Focus::Page,
            selected: Selected::Before,
            shown: gone,
        },
        Way {
            name: "Esc in the field after its matches went",
            open: |cx, win| {
                find(cx, win, "alpha");
                type_in(cx, win, "z");
                settle(cx, win);
            },
            close: |cx, win| press(cx, win, "escape"),
            focus: Focus::Page,
            selected: Selected::Before,
            shown: (false, false),
        },
        Way {
            name: "× with an empty field",
            open: |cx, win| press(cx, win, "ctrl-f"),
            close: |cx, win| {
                let close = pane_id(cx, win, "find-close");
                click(cx, win, close);
            },
            focus: Focus::Page,
            selected: Selected::Before,
            shown: gone,
        },
        Way {
            name: "Esc in the page without a selection",
            open: find_zebra,
            close: |cx, win| {
                focus_page(cx, win);
                press(cx, win, "escape");
            },
            focus: Focus::Page,
            selected: Selected::Before,
            shown: gone,
        },
        Way {
            name: "Close Peek",
            open: peek,
            close: |cx, win| click(cx, win, "close-peek"),
            focus: Focus::Page,
            selected: Selected::Before,
            shown: gone,
        },
        Way {
            name: "Esc in Peek",
            open: peek,
            close: |cx, win| press(cx, win, "escape"),
            focus: Focus::Page,
            selected: Selected::Before,
            shown: gone,
        },
        Way {
            name: "Ctrl+F in Peek",
            open: peek,
            close: |cx, win| press(cx, win, "ctrl-f"),
            focus: Focus::Field,
            selected: Selected::Before,
            shown: (true, false),
        },
    ]
}

/// The element `name` of the active pane.
fn pane_id(cx: &mut TestAppContext, win: &Win, name: &str) -> gpui_kit::ElementId {
    let pane = win
        .view
        .read_with(cx, |main, _| main.panes.workspace.active_pane());
    estel_ui::tab_strip::numbered(name, pane)
}

#[gpui_kit::test]
async fn each_way_of_closing_leaves_the_focus_and_the_selection_where_its_rule_says(
    cx: &mut TestAppContext,
) {
    let mut wrong = Vec::new();
    for pane in [0, 1] {
        for way in ways() {
            let win = open(cx, TWO_PANES).await;
            press(cx, &win, if pane == 0 { "ctrl-1" } else { "ctrl-2" });
            focus_page(cx, &win);
            // A caret, not a selection, inside the first word of the page.
            press(cx, &win, "ctrl-home right right");
            let before = selection(cx, &win);
            (way.open)(cx, &win);
            let during = selection(cx, &win);
            (way.close)(cx, &win);
            settle(cx, &win);
            let now = selection(cx, &win);
            let selected = match way.selected {
                Selected::Before => now == before,
                Selected::Match => now == during && during != before,
            };
            let focus = focus_now(cx, &win);
            let strip_id = pane_id(cx, &win, "find-strip");
            let strip = shows(cx, &win, strip_id);
            let shown = (strip, shows(cx, &win, "peek"));
            if focus != Some(way.focus) || !selected || shown != way.shown {
                wrong.push(format!(
                    "pane {pane}, {}: focus {focus:?}, selection {now} (before {before}, \
                     open {during}), strip and Peek {shown:?}",
                    way.name
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
