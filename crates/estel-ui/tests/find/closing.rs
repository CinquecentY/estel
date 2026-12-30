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
    /// Exactly the selection and the view before `Ctrl+F` or Peek.
    Before,
    /// The current match.
    Match,
    /// The writer's own caret, as it was just before the close.
    Kept,
    /// The tab left in the pane, with its own selection as it was.
    Other,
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

/// `Esc` on the stop `tabs` Tab presses after the field.
fn esc_on_stop(cx: &mut TestAppContext, win: &Win, tabs: usize) {
    for _ in 0..tabs {
        press(cx, win, "tab");
    }
    press(cx, win, "escape");
}

fn click_close(cx: &mut TestAppContext, win: &Win) {
    let close = pane_id(cx, win, "find-close");
    click(cx, win, close);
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
    let mut ways = vec![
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
        Way {
            name: "× after an edit in the page",
            open: |cx, win| {
                find(cx, win, "alpha");
                focus_page(cx, win);
                press(cx, win, "end");
                type_in(cx, win, " typed");
            },
            close: click_close,
            focus: Focus::Page,
            selected: Selected::Kept,
            shown: gone,
        },
        Way {
            name: "× after Ctrl+PgDn with the strip open",
            open: |cx, win| {
                find(cx, win, "alpha");
                press(cx, win, "ctrl-pagedown");
                settle(cx, win);
            },
            close: click_close,
            focus: Focus::Page,
            selected: Selected::Kept,
            shown: gone,
        },
        Way {
            name: "the tab closed while Peek shows",
            open: |cx, win| {
                peek(cx, win);
            },
            close: |cx, win| press(cx, win, "ctrl-w"),
            focus: Focus::Page,
            selected: Selected::Other,
            shown: gone,
        },
    ];
    // Esc on each stop after the field: ↑, ↓, Aa, W, .*, Scene only, ×.
    let stops: [(&'static str, Step); 7] = [
        ("Esc on ↑", |cx, win| esc_on_stop(cx, win, 1)),
        ("Esc on ↓", |cx, win| esc_on_stop(cx, win, 2)),
        ("Esc on Aa", |cx, win| esc_on_stop(cx, win, 3)),
        ("Esc on W", |cx, win| esc_on_stop(cx, win, 4)),
        ("Esc on .*", |cx, win| esc_on_stop(cx, win, 5)),
        ("Esc on Scene only", |cx, win| esc_on_stop(cx, win, 6)),
        ("Esc on ×", |cx, win| esc_on_stop(cx, win, 7)),
    ];
    for (name, close) in stops {
        ways.push(Way {
            name,
            open: find_alpha,
            close,
            focus: Focus::Page,
            selected: Selected::Match,
            shown: gone,
        });
    }
    ways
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
            // Each pane holds two tabs: two steps come back to the first.
            press(cx, &win, "ctrl-pagedown");
            let other = selection(cx, &win);
            press(cx, &win, "ctrl-pagedown");
            // A caret, not a selection, inside the first word of the page.
            press(cx, &win, "ctrl-home right right");
            let before = selection(cx, &win);
            let view_before = page(cx, &win).read_with(cx, |page, cx| page.page_state(cx));
            (way.open)(cx, &win);
            let during = selection(cx, &win);
            (way.close)(cx, &win);
            settle(cx, &win);
            let now = selection(cx, &win);
            let view_now = page(cx, &win).read_with(cx, |page, cx| page.page_state(cx));
            let selected = match way.selected {
                Selected::Before => now == before && view_now == view_before,
                Selected::Match => now == during && during != before,
                Selected::Kept => now == during,
                Selected::Other => now == other,
            };
            // The focus comes back to the page by no Tab: it draws no ring.
            let ring = page(cx, &win).read_with(cx, |page, _| page.ring());
            let focus = focus_now(cx, &win);
            let strip_id = pane_id(cx, &win, "find-strip");
            let strip = shows(cx, &win, strip_id);
            let shown = (strip, shows(cx, &win, "peek"));
            if focus != Some(way.focus) || !selected || shown != way.shown || ring {
                wrong.push(format!(
                    "pane {pane}, {}: focus {focus:?}, selection {now} (before {before}, \
                     open {during}), strip and Peek {shown:?}, page ring {ring}",
                    way.name
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The surfaces built before Find give the focus back to the page by key
/// too, and the page then draws no ring either.
#[gpui_kit::test]
async fn the_page_draws_no_ring_when_the_palette_quick_open_or_a_menu_gives_the_focus_back(
    cx: &mut TestAppContext,
) {
    let returns: [(&str, Step); 3] = [
        ("the palette", |cx, win| {
            press(cx, win, "ctrl-shift-p escape")
        }),
        ("Quick Open", |cx, win| press(cx, win, "ctrl-p escape")),
        ("the editor menu", |cx, win| {
            click(cx, win, "editor-menu");
            press(cx, win, "escape");
        }),
    ];
    let mut wrong = Vec::new();
    for (name, step) in returns {
        let win = open(cx, TWO_PANES).await;
        focus_page(cx, &win);
        step(cx, &win);
        settle(cx, &win);
        let ring = page(cx, &win).read_with(cx, |page, _| page.ring());
        let focus = focus_now(cx, &win);
        if focus != Some(Focus::Page) || ring {
            wrong.push(format!("{name}: focus {focus:?}, page ring {ring}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
