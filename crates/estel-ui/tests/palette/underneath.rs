//! What lies under a floating surface. Over every place of a surface the
//! wheel scrolls nothing under it, the pointer hovers nothing under it, and
//! a press changes nothing under it. Each read is checked twice: with the
//! surface open nothing under it moves, and with the surface closed the
//! same pointer does move it, so the read sees what is really there.

use super::*;
use gpui_kit::{
    Bounds, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    ScrollDelta, ScrollEvent, point,
};
use std::time::Duration;

/// A place of a floating surface, and the code that keeps the pointer from
/// what lies under it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Spot {
    PaletteList,
    PaletteField,
    PaletteOutside,
    Settings,
    SettingsBackdrop,
    FontList,
    FontListOutside,
    DotCard,
    Bubble,
    Plus,
    BlockMenu,
}

impl Spot {
    /// The places of the tools the page draws under the Bubble choice.
    fn bubble_mode(self) -> bool {
        matches!(self, Spot::Bubble | Spot::Plus | Spot::BlockMenu)
    }
}

/// Every place, with the block that holds it.
const SPOTS: [(Spot, &str); 11] = [
    (Spot::PaletteList, "the palette's cover (kit/cover.rs)"),
    (Spot::PaletteField, "the palette's cover (kit/cover.rs)"),
    (Spot::PaletteOutside, "the palette's cover (kit/cover.rs)"),
    (
        Spot::Settings,
        "the Settings window (settings_window/form.rs)",
    ),
    (
        Spot::SettingsBackdrop,
        "the Settings backdrop (kit/cover.rs)",
    ),
    (
        Spot::FontList,
        "the font list (settings_window/form/appearance.rs)",
    ),
    (
        Spot::FontListOutside,
        "the font list's cover (kit/cover.rs)",
    ),
    (
        Spot::DotCard,
        "the dot's box (settings_window/form/dots.rs)",
    ),
    (Spot::Bubble, "the bubble (prose/tools.rs)"),
    (Spot::Plus, "the + (prose/tools.rs)"),
    (Spot::BlockMenu, "the menu (kit/menu.rs)"),
];

/// What lies under the surfaces: the tabs, the page and the settings.
#[derive(Debug, PartialEq)]
pub(super) struct Under {
    pub(super) panes: Vec<(Vec<Place>, Option<usize>)>,
    pub(super) active_pane: usize,
    pub(super) selection: String,
    pub(super) format: String,
    pub(super) scroll: String,
    pub(super) settings: estel_io::settings::Settings,
    /// The Find strip of each pane, the strip's toggles, Peek of each pane
    /// and the left dock.
    pub(super) find: Vec<bool>,
    pub(super) toggles: String,
    pub(super) peek: Vec<bool>,
    pub(super) dock: bool,
}

pub(super) fn under(cx: &mut TestAppContext, win: &Win) -> Under {
    let panes = panes(cx, win);
    let dock = shows(cx, win, "left-dock");
    win.view.read_with(cx, |main, cx| {
        let page = main.prose().read(cx);
        Under {
            panes,
            active_pane: main.panes.workspace.active_pane(),
            selection: format!("{:?}", page.selection()),
            format: format!("{:?}", page.format_state(cx)),
            scroll: format!("{:?}", page.page().scroll_top()),
            settings: main.effective_settings(cx),
            find: (0..2).map(|pane| main.find_shows(pane)).collect(),
            toggles: format!("{:?}", main.panes.find_toggles),
            peek: (0..2).map(|pane| main.peek_shows(pane)).collect(),
            dock,
        }
    })
}

/// What floats: the palette, Settings, its font list and a dot's card.
#[derive(Debug, PartialEq)]
pub(super) struct Floats {
    pub(super) palette: bool,
    pub(super) settings: bool,
    pub(super) font_list: bool,
    pub(super) card: bool,
    pub(super) menu: bool,
}

pub(super) fn floats(cx: &mut TestAppContext, win: &Win) -> Floats {
    let card = shows(cx, win, "settings-card-font_size");
    win.view.read_with(cx, |main, _| {
        let panel = main.settings_panel().filter(|panel| !panel.is_closing());
        Floats {
            palette: main.palette().is_some(),
            settings: panel.is_some(),
            font_list: panel.is_some_and(|panel| panel.font_list.is_some()),
            card,
            menu: main.overlays.menu.is_some(),
        }
    })
}

/// A story whose first scene is long enough to scroll, with one setting of
/// its own, in a window low enough that Settings lies over the format bar.
/// With `bubble` the story takes the Bubble choice instead of the bar.
pub(super) async fn long_story(cx: &mut TestAppContext, bubble: bool) -> Win {
    long_story_from(cx, bubble, "").await
}

/// The same story, its first line starting with `first`.
pub(super) async fn long_story_from(cx: &mut TestAppContext, bubble: bool, first: &str) -> Win {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, ".story/manifest.yaml", MANIFEST);
    let toolbar = if bubble {
        "  formatting_toolbar: bubble\n"
    } else {
        ""
    };
    write(
        root,
        ".story/project.yaml",
        &format!("title: Palette\nsettings:\n  font_size: 22\n{toolbar}"),
    );
    write(root, ".story/workspace.json", ONE_TAB);
    let long: String = (0..200)
        .map(|n| format!("Line {n} of a long scene.\n\n"))
        .collect();
    write(
        root,
        "manuscript/One/a.md",
        &format!("---\nid: s1\n---\n\n{first}{long}"),
    );
    write(root, "manuscript/One/b.md", "---\nid: s2\n---\n\nBeta.\n");
    write(root, "manuscript/Two/c.md", "---\nid: s3\n---\n\nGamma.\n");
    let (session, _) = WorkspaceSession::open_project(root).expect("a project");
    let win = open_session(cx, "", session, Some(dir)).await;
    VisualTestContext::from_window(win.handle, cx).simulate_resize(size(px(1440.0), px(700.0)));
    draw(cx, &win);
    win
}

pub(super) fn bounds(cx: &mut TestAppContext, win: &Win, id: &'static str) -> Bounds<Pixels> {
    with(cx, win, |window, _| window.find(id).bounds())
}

/// Opens the surface that holds `spot`.
fn float(cx: &mut TestAppContext, win: &Win, spot: Spot) {
    match spot {
        Spot::PaletteList | Spot::PaletteField | Spot::PaletteOutside => press(cx, win, "ctrl-p"),
        Spot::Settings | Spot::SettingsBackdrop => press(cx, win, "ctrl-,"),
        Spot::FontList | Spot::FontListOutside => {
            press(cx, win, "ctrl-,");
            click(cx, win, "settings-font");
        }
        Spot::DotCard => {
            press(cx, win, "ctrl-,");
            click(cx, win, "settings-scope-story");
            with(cx, win, |window, cx| {
                window.hover("settings-dot-font_size", cx)
            });
            let card = bounds(cx, win, "settings-card-font_size");
            pointer(cx, win, card.center());
        }
        Spot::Bubble => press(cx, win, "ctrl-home shift-end"),
        Spot::Plus => press(cx, win, "ctrl-home end enter"),
        Spot::BlockMenu => {
            press(cx, win, "ctrl-home end enter");
            click(cx, win, "format-plus");
        }
    }
    let shown = floats(cx, win);
    match spot {
        Spot::Bubble => assert!(shows(cx, win, "format-bubble"), "the bubble shows"),
        Spot::Plus => assert!(shows(cx, win, "format-plus"), "the + shows"),
        _ => assert!(
            shown.palette || shown.settings || shown.menu,
            "{spot:?} floats"
        ),
    }
}

/// Closes whatever floats and puts the pointer on the status bar.
fn close_all(cx: &mut TestAppContext, win: &Win) {
    for _ in 0..3 {
        let shown = floats(cx, win);
        if !shown.palette && !shown.settings && !shown.menu {
            break;
        }
        press(cx, win, "escape");
        cx.executor().advance_clock(Duration::from_millis(400));
        cx.run_until_parked();
        draw(cx, win);
    }
    away(cx, win);
}

/// Puts the pointer where nothing reacts to it.
pub(super) fn away(cx: &mut TestAppContext, win: &Win) {
    let bar = bounds(cx, win, "status-bar");
    pointer(cx, win, point(bar.right() - px(4.0), bar.center().y));
    cx.executor().advance_clock(Duration::from_millis(600));
    cx.run_until_parked();
    draw(cx, win);
}

pub(super) fn pointer(cx: &mut TestAppContext, win: &Win, at: Point<Pixels>) {
    let mut visual = VisualTestContext::from_window(win.handle, cx);
    visual.simulate_event(MouseMoveEvent {
        position: at,
        pressed_button: None,
        modifiers: Modifiers::default(),
    });
    visual.run_until_parked();
    draw(cx, win);
}

pub(super) fn wheel(cx: &mut TestAppContext, win: &Win, at: Point<Pixels>) {
    pointer(cx, win, at);
    let mut visual = VisualTestContext::from_window(win.handle, cx);
    visual.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.0), px(-240.0))),
        modifiers: Modifiers::default(),
        ..Default::default()
    });
    visual.run_until_parked();
    draw(cx, win);
}

pub(super) fn press_down_up(cx: &mut TestAppContext, win: &Win, at: Point<Pixels>) {
    pointer(cx, win, at);
    let mut visual = VisualTestContext::from_window(win.handle, cx);
    visual.simulate_event(MouseDownEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    visual.simulate_event(MouseUpEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::default(),
        click_count: 1,
    });
    visual.run_until_parked();
    draw(cx, win);
}

/// Whether a tooltip shows after the pointer rests at `at`.
pub(super) fn tooltip_after_rest(cx: &mut TestAppContext, win: &Win, at: Point<Pixels>) -> bool {
    pointer(cx, win, at);
    cx.executor().advance_clock(Duration::from_millis(600));
    cx.run_until_parked();
    shows(cx, win, "tooltip-text")
}

/// The points of `spot`: one over the page for the wheel, one over a
/// control with a tooltip for the pointer, one for the press. Taken with
/// the surface open; each lies inside the place it stands for.
struct Points {
    wheel: Option<Point<Pixels>>,
    hover: Option<Point<Pixels>>,
    press: Point<Pixels>,
}

fn points(cx: &mut TestAppContext, win: &Win, spot: Spot, controls: &Controls) -> Points {
    let page = controls.page;
    let inside = |area: Bounds<Pixels>, at: Point<Pixels>| {
        assert!(area.contains(&at), "{spot:?}: {at:?} lies in {area:?}");
        at
    };
    let points = match spot {
        Spot::PaletteList => {
            let list = bounds(cx, win, "palette-list-box");
            let bold = controls.bold();
            Points {
                wheel: Some(inside(page, list.center())),
                hover: Some(inside(list, point(bold.center().x, list.top() + px(6.0)))),
                // Below the last row, over the page's text.
                press: inside(page, point(list.center().x, list.bottom() - px(2.0))),
            }
        }
        Spot::PaletteField => {
            let field = bounds(cx, win, "palette-input-row");
            let at = point(controls.bold().center().x, field.bottom() - px(3.0));
            Points {
                wheel: None,
                hover: Some(inside(field, at)),
                press: at,
            }
        }
        Spot::PaletteOutside => Points {
            wheel: Some(point(page.center().x, page.bottom() - px(60.0))),
            hover: Some(controls.quick_open.center()),
            press: controls.quick_open.center(),
        },
        Spot::Settings => {
            let settings = bounds(cx, win, "settings");
            Points {
                wheel: Some(inside(page, settings.center())),
                hover: Some(inside(settings, controls.bold().center())),
                press: controls.bold().center(),
            }
        }
        Spot::SettingsBackdrop | Spot::FontListOutside => {
            let settings = bounds(cx, win, "settings");
            let wheel = point(page.right() - px(60.0), page.center().y);
            assert!(!settings.contains(&wheel));
            assert!(!settings.contains(&controls.split.center()));
            Points {
                wheel: Some(inside(page, wheel)),
                hover: Some(controls.split.center()),
                press: controls.split.center(),
            }
        }
        Spot::FontList => {
            let list = bounds(cx, win, "settings-font-list");
            Points {
                wheel: Some(inside(page, list.center())),
                hover: None,
                press: list.center(),
            }
        }
        Spot::DotCard => {
            let card = bounds(cx, win, "settings-card-font_size");
            Points {
                wheel: Some(inside(page, card.center())),
                hover: None,
                press: card.center(),
            }
        }
        // The bubble and the + are the page's own: the wheel over them
        // scrolls the page they belong to. A press on the bubble's frame,
        // between its buttons, reaches neither the text under it nor a
        // button.
        Spot::Bubble => {
            let bubble = bounds(cx, win, "format-bubble");
            Points {
                wheel: None,
                hover: None,
                press: inside(page, point(bubble.left() + px(2.0), bubble.center().y)),
            }
        }
        Spot::Plus => {
            let plus = bounds(cx, win, "format-plus");
            Points {
                wheel: None,
                hover: None,
                press: inside(page, plus.center()),
            }
        }
        Spot::BlockMenu => {
            let menu = bounds(cx, win, "menu");
            Points {
                wheel: Some(inside(page, menu.center())),
                hover: None,
                press: inside(page, point(menu.center().x, menu.top() + px(2.0))),
            }
        }
    };
    if let Some(at) = points.hover {
        assert!(
            [
                controls.bold,
                Some(controls.quick_open),
                Some(controls.split)
            ]
            .iter()
            .flatten()
            .any(|control| control.contains(&at)),
            "{spot:?}: the hover point lies over a control with a tooltip"
        );
    }
    points
}

/// Where the page and three controls with tooltips stand, nothing open.
struct Controls {
    page: Bounds<Pixels>,
    /// Bold in the bar; the Bubble choice has no bar.
    bold: Option<Bounds<Pixels>>,
    quick_open: Bounds<Pixels>,
    split: Bounds<Pixels>,
}

impl Controls {
    fn bold(&self) -> Bounds<Pixels> {
        self.bold.expect("the bar shows")
    }
}

/// What a press at `spot` closes: a press outside a surface closes it,
/// a press inside leaves everything open.
fn after_press(spot: Spot) -> Floats {
    let (palette, settings, font_list, card) = match spot {
        Spot::PaletteList | Spot::PaletteField => (true, false, false, false),
        Spot::PaletteOutside => (false, false, false, false),
        Spot::Settings => (false, true, false, false),
        Spot::SettingsBackdrop => (false, false, false, false),
        // A press on a row of the list chooses that font and closes it.
        Spot::FontList => (false, true, false, false),
        Spot::FontListOutside => (false, true, false, false),
        Spot::DotCard => (false, true, false, true),
        Spot::Bubble | Spot::Plus | Spot::BlockMenu => (false, false, false, false),
    };
    Floats {
        palette,
        settings,
        font_list,
        card,
        // A press on the + opens its menu; a press inside the menu keeps it.
        menu: matches!(spot, Spot::Plus | Spot::BlockMenu),
    }
}

/// Over every place of every floating surface the wheel, the pointer and a
/// press reach nothing under it; a press outside only closes the surface.
#[gpui_kit::test]
async fn nothing_under_a_floating_surface_takes_the_pointer(cx: &mut TestAppContext) {
    for (spot, block) in SPOTS {
        let win = long_story(cx, spot.bubble_mode()).await;
        away(cx, &win);
        let controls = Controls {
            page: bounds(cx, &win, "prose-editor"),
            bold: (!spot.bubble_mode()).then(|| bounds(cx, &win, "format-text-b")),
            quick_open: bounds(cx, &win, "title-bar-quick-open"),
            split: bounds(cx, &win, "split-pane"),
        };
        float(cx, &win, spot);
        let at = points(cx, &win, spot, &controls);
        let before = under(cx, &win);
        // The wheel.
        if let Some(over) = at.wheel {
            wheel(cx, &win, over);
            assert_eq!(under(cx, &win), before, "{spot:?} ({block}): the wheel");
        }
        // The pointer.
        if let Some(over) = at.hover {
            assert!(
                !tooltip_after_rest(cx, &win, over),
                "{spot:?} ({block}): the pointer"
            );
        }
        // The press.
        press_down_up(cx, &win, at.press);
        let now = under(cx, &win);
        let mut kept = before;
        if spot == Spot::FontList {
            kept.settings.prose_font = now.settings.prose_font.clone();
        }
        assert_eq!(now, kept, "{spot:?} ({block}): the press");
        let before = kept;
        assert_eq!(floats(cx, &win), after_press(spot), "{spot:?}: what stays");
        // With nothing open, the same pointer does reach what is under it.
        close_all(cx, &win);
        if let Some(over) = at.wheel {
            wheel(cx, &win, over);
            assert_ne!(
                under(cx, &win).scroll,
                before.scroll,
                "{spot:?}: the page scrolls"
            );
        }
        if let Some(over) = at.hover {
            assert!(
                tooltip_after_rest(cx, &win, over),
                "{spot:?}: a control is there"
            );
        }
    }
}
