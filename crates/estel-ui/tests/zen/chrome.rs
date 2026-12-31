//! What has faded takes nothing: no part of the chrome is pressed, hovered
//! into a tooltip, scrolled or given the focus, inside the fade or after
//! it, wherever it stood before Zen Mode. The page itself still takes the
//! keys.

use gpui_kit::{Bounds, Pixels};

use super::*;

/// Every part of the chrome, by the element that draws it. The three
/// window buttons are drawn only where the program draws its own frame.
const PARTS: [&str; 14] = [
    "title-bar-caption",
    "window-minimise",
    "window-maximise",
    "window-close",
    "rail-settings",
    "left-dock",
    "dock-edge",
    "tab-strip",
    "breadcrumb",
    "format-bar",
    "find-strip",
    "story-timeline",
    "status-bar",
    "pane-2",
];

/// What the window is like, for telling that nothing acted.
#[derive(Debug, PartialEq)]
struct State {
    active_pane: usize,
    tabs: Vec<Option<usize>>,
    dock_open: bool,
    floating: bool,
    tooltip: bool,
    zen: bool,
    /// Where the pages of the other panes are scrolled to.
    scrolls: Vec<i64>,
}

fn state(cx: &mut TestAppContext, win: &Win) -> State {
    let (active_pane, tabs, dock_open, scrolls) = win.view.read_with(cx, |main, cx| {
        let workspace = &main.panes.workspace;
        let others = (0..workspace.panes().len()).filter(|pane| *pane != workspace.active_pane());
        let scrolls = others
            .filter_map(|pane| main.panes.shown(pane))
            .map(|page| page.read(cx).page().scroll_top().round() as i64)
            .collect();
        (
            workspace.active_pane(),
            workspace.panes().iter().map(|pane| pane.active()).collect(),
            main.shell().left.open,
            scrolls,
        )
    });
    State {
        active_pane,
        tabs,
        dock_open,
        floating: shows(cx, win, "palette") || shows(cx, win, "settings") || shows(cx, win, "menu"),
        tooltip: shows(cx, win, "tooltip"),
        zen: shows(cx, win, "zen-page"),
        scrolls,
    }
}

fn bounds_of(cx: &mut TestAppContext, win: &Win, id: &str) -> Bounds<Pixels> {
    let id = gpui_kit::ElementId::from(id.to_owned());
    with(cx, win, |window, _| window.find(id).bounds())
}

/// A window with every part showing: two panes, the dock, the Find strip
/// open with a match, the bar.
async fn every_part(cx: &mut TestAppContext) -> (Win, Vec<(&'static str, Bounds<Pixels>)>) {
    let win = open(
        cx,
        Setup {
            tabs: TWO_PANES,
            ..Setup::default()
        },
    )
    .await;
    focus_page(cx, &win);
    press(cx, &win, "ctrl-f");
    type_in(cx, &win, "tide");
    wait(cx, &win, 400);
    focus_page(cx, &win);
    let parts = PARTS
        .iter()
        .filter(|part| !(cfg!(target_os = "linux") && part.starts_with("window-")))
        .map(|part| (*part, bounds_of(cx, &win, part)))
        .collect();
    (win, parts)
}

#[gpui_kit::test]
async fn no_part_of_the_chrome_takes_a_press_a_hover_a_wheel_or_the_focus(cx: &mut TestAppContext) {
    let mut wrong = Vec::new();
    // (moment, ms after entering)
    for (moment, ms) in [("inside the fade", 100u64), ("after the fade", 400)] {
        for input in ["press", "hover", "wheel", "tab", "f6"] {
            // Each part in a window of its own, so that each is met at the
            // same moment of the fade.
            let drawn = if cfg!(target_os = "linux") {
                PARTS.len() - 3
            } else {
                PARTS.len()
            };
            for index in 0..drawn {
                let (win, parts) = every_part(cx).await;
                press(cx, &win, "ctrl-k z");
                wait(cx, &win, ms);
                let before = state(cx, &win);
                assert!(before.zen, "{moment} {input}: Zen Mode is on");
                for (part, bounds) in &parts[index..=index] {
                    let centre = bounds.center();
                    // After the fade the grown page lies where the bars stood
                    // over it; a press there is the page's.
                    let (left, top, width, height) = area(cx, &win);
                    let on_page = f32::from(centre.x) >= left
                        && f32::from(centre.x) < left + width
                        && f32::from(centre.y) >= top
                        && f32::from(centre.y) < top + height;
                    match input {
                        "press" => {
                            VisualTestContext::from_window(win.handle, cx)
                                .simulate_click(centre, gpui_kit::Modifiers::default());
                        }
                        "hover" => {
                            VisualTestContext::from_window(win.handle, cx).simulate_mouse_move(
                                centre,
                                None,
                                gpui_kit::Modifiers::default(),
                            );
                            wait(cx, &win, 800);
                        }
                        "wheel" => {
                            use gpui_kit::InputEvent;
                            let scroll = scroll_top(cx, &win);
                            with(cx, &win, |window, cx| {
                                let wheel = gpui_kit::ScrollEvent {
                                    position: centre,
                                    delta: gpui_kit::ScrollDelta::Pixels(point(px(0.0), px(-80.0))),
                                    modifiers: window.modifiers(),
                                    ..Default::default()
                                };
                                window.dispatch_event(wheel.to_platform_input(), cx);
                            });
                            if !on_page && scroll_top(cx, &win) != scroll {
                                wrong
                                    .push(format!("{moment}: a wheel on {part} scrolled the page"));
                            }
                        }
                        _ => {}
                    }
                    wait(cx, &win, 20);
                    let after = state(cx, &win);
                    if after != before {
                        wrong.push(format!(
                            "{moment}: {input} on {part}: {after:?}, not {before:?}"
                        ));
                    }
                    if !page_focused(cx, &win) {
                        wrong.push(format!("{moment}: {input} on {part} took the focus"));
                        focus_page(cx, &win);
                    }
                }
                if input == "tab" || input == "f6" {
                    for _ in 0..6 {
                        press(cx, &win, input);
                        if !page_focused(cx, &win) {
                            wrong.push(format!("{moment}: {input} took the focus out of the page"));
                            focus_page(cx, &win);
                        }
                    }
                }
                save(cx, &win);
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
