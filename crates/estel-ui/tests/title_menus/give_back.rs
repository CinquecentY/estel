//! Closing a bar menu or About gives the focus back to what had it when it
//! opened, however it was opened and however it closed, and the ring is as
//! it was: an open by the pointer leaves none.

use super::*;
use crate::support::{first_text, focused};

/// Which surface opens.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Surface {
    EstelMenu,
    StoryMenu,
    About,
}

/// What has the focus before it opens.
#[derive(Debug, Clone, Copy, PartialEq)]
enum From {
    Editor,
    Tree,
    LauncherList,
    /// The surface's own bar button, reached by `Tab`.
    Button,
}

/// How it opens.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Open {
    Pointer,
    Keys,
}

/// How it closes.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Close {
    Esc,
    /// A press outside it: on the window under a menu, on the dim under
    /// About.
    Outside,
    /// About's close button.
    X,
    /// A row that opens nothing in the window: Show Project Folder, with
    /// the recording opener.
    Row,
}

fn button(surface: Surface) -> &'static str {
    match surface {
        Surface::StoryMenu => "title-story-menu",
        _ => "title-estel-menu",
    }
}

fn surface_open(cx: &mut TestAppContext, win: &Win, surface: Surface) -> bool {
    match surface {
        Surface::About => win.view.read_with(cx, |main, _| main.about().is_some()),
        _ => win
            .view
            .read_with(cx, |main, _| main.title_menu_open().is_some()),
    }
}

async fn window_for(cx: &mut TestAppContext, from: From) -> (Win, Option<tempfile::TempDir>) {
    let settings = Settings::default();
    if from == From::LauncherList {
        let win = open_with(cx, WorkspaceSession::empty(), Some(&settings), record_open).await;
        return (win, None);
    }
    let (win, dir) = open_project(cx, &settings).await;
    (win, Some(dir))
}

fn give_focus(cx: &mut TestAppContext, win: &Win, from: From, surface: Surface) {
    match from {
        From::Editor => with(cx, win, |window, cx| {
            let page = win.view.read(cx).prose().read(cx).focus_handle().clone();
            window.focus(&page, cx);
        }),
        From::Tree => with(cx, win, |window, cx| {
            let tree = win.view.read(cx).dock_focus().clone();
            window.focus(&tree, cx);
        }),
        From::LauncherList => with(cx, win, |window, cx| {
            let list = win.view.read(cx).launcher_focus().list.clone();
            window.focus(&list, cx);
        }),
        From::Button => {
            with(cx, win, |window, cx| window.blur(cx));
            let tabs = match surface {
                Surface::StoryMenu => "tab tab",
                _ => "tab",
            };
            press(cx, win, tabs);
        }
    }
    draw(cx, win);
}

fn has_focus(cx: &mut TestAppContext, win: &Win, from: From, surface: Surface) -> bool {
    match from {
        From::Editor => with(cx, win, |window, cx| {
            win.view
                .read(cx)
                .prose()
                .read(cx)
                .focus_handle()
                .is_focused(window)
        }),
        From::Tree => focused(cx, win, |main| main.dock_focus().clone()),
        From::LauncherList => focused(cx, win, |main| main.launcher_focus().list.clone()),
        From::Button => with(cx, win, |window, _| {
            window
                .try_find(button(surface).to_owned())
                .and_then(|found| found.focused())
                == Some(true)
        }),
    }
}

/// A press by the pointer, down and up, in the middle of the part `id`.
fn press_on(cx: &mut TestAppContext, win: &Win, id: &str) {
    let (x, y, w, h) = place(cx, win, id).unwrap_or_else(|| panic!("{id} is drawn"));
    let at = gpui_kit::point(px(x + w / 2.0), px(y + h / 2.0));
    VisualTestContext::from_window(win.handle, cx).simulate_click(at, gpui_kit::Modifiers::none());
    cx.run_until_parked();
    draw(cx, win);
}

fn open(cx: &mut TestAppContext, win: &Win, surface: Surface, how: Open) {
    match how {
        Open::Pointer => {
            press_on(cx, win, button(surface));
            if surface == Surface::About {
                wait(cx, win, 300);
                let row = with(cx, win, |window, _| {
                    window
                        .try_find(("menu-row", 4usize))
                        .map(|row| row.bounds())
                });
                let row = row.expect("the About row is drawn");
                let at = gpui_kit::point(
                    row.origin.x + row.size.width / 2.0,
                    row.origin.y + row.size.height / 2.0,
                );
                VisualTestContext::from_window(win.handle, cx)
                    .simulate_click(at, gpui_kit::Modifiers::none());
                cx.run_until_parked();
            }
        }
        Open::Keys => {
            press(cx, win, "enter");
            if surface == Surface::About {
                press(cx, win, "down down down enter");
            }
        }
    }
    wait(cx, win, 300);
}

fn close(cx: &mut TestAppContext, win: &Win, surface: Surface, how: Close) {
    match how {
        Close::Esc => press(cx, win, "escape"),
        Close::Outside => {
            let at = match surface {
                Surface::About => {
                    let card = place(cx, win, "about").unwrap();
                    gpui_kit::point(px(card.0 / 2.0), px(card.1 + card.3 / 2.0))
                }
                _ => gpui_kit::point(px(900.0), px(600.0)),
            };
            VisualTestContext::from_window(win.handle, cx)
                .simulate_click(at, gpui_kit::Modifiers::none());
            cx.run_until_parked();
        }
        Close::X => press_on(cx, win, "about-close"),
        Close::Row => click(cx, win, ("menu-row", 1usize)),
    }
    wait(cx, win, 300);
}

/// Every surface, from every place that can open it, by the pointer and
/// by the keys, closed every way it has: the focus is back where it was,
/// the ring is as it was, and typing after a close from the page lands in
/// the page.
#[gpui_kit::test]
async fn closing_gives_the_focus_back_to_what_had_it(cx: &mut TestAppContext) {
    let mut cases = Vec::new();
    for surface in [Surface::EstelMenu, Surface::StoryMenu, Surface::About] {
        let closes: &[Close] = match surface {
            Surface::About => &[Close::Esc, Close::Outside, Close::X],
            Surface::StoryMenu => &[Close::Esc, Close::Outside, Close::Row],
            Surface::EstelMenu => &[Close::Esc, Close::Outside],
        };
        for from in [From::Editor, From::Tree, From::LauncherList, From::Button] {
            if from == From::LauncherList && surface == Surface::StoryMenu {
                continue;
            }
            for how in [Open::Pointer, Open::Keys] {
                // Only the button itself opens by the keys: `Tab` belongs
                // to the page and the tree.
                if how == Open::Keys && from != From::Button {
                    continue;
                }
                for close in closes {
                    cases.push((surface, from, how, *close));
                }
            }
        }
    }
    let mut wrong = Vec::new();
    for (surface, from, how, close_by) in cases {
        let case = format!("{surface:?} from {from:?}, opened by {how:?}, closed by {close_by:?}");
        let (win, _dir) = window_for(cx, from).await;
        give_focus(cx, &win, from, surface);
        assert!(has_focus(cx, &win, from, surface), "{case}: set up");
        open(cx, &win, surface, how);
        assert!(surface_open(cx, &win, surface), "{case}: opens");
        close(cx, &win, surface, close_by);
        assert!(!surface_open(cx, &win, surface), "{case}: closes");
        if !has_focus(cx, &win, from, surface) {
            wrong.push(format!("{case}: the focus is not back"));
        }
        if matches!(close_by, Close::Esc | Close::X) {
            let ring = place(cx, &win, "focus-ring-edge").is_some();
            let expected = how == Open::Keys;
            if ring != expected {
                wrong.push(format!("{case}: ring {ring}, expected {expected}"));
            }
        }
        if from == From::Editor && close_by == Close::Esc {
            with(cx, &win, |window, cx| window.input("Zq", cx));
            if !first_text(cx, &win).contains("Zq") {
                wrong.push(format!("{case}: typing did not reach the page"));
            }
        }
        if from != From::LauncherList {
            press(cx, &win, "ctrl-s");
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
