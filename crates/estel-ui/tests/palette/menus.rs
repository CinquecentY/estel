//! What lies under an open menu. For every menu of the window, a press
//! outside it closes it and presses nothing, the pointer hovers nothing
//! under it, the wheel scrolls nothing under it, and closing it gives the
//! focus back to where it was.

use super::underneath::{
    Under, away, bounds, floats, long_story_from, pointer, press_down_up, tooltip_after_rest,
    under, wheel,
};
use super::*;
use gpui_kit::{
    Bounds, FocusHandle, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, point,
};
use std::time::Duration;

/// Every menu the window opens.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Menu {
    /// The menu of a marker's pin.
    Pin,
    /// The paragraph style dropdown of the format bar.
    Style,
    /// The block menu of the `+` of an empty line.
    Block,
    /// The menu of the story timeline.
    Edge,
    /// The menu of a tab.
    Tab,
    /// The menu of the tree's `+`.
    New,
    /// The Editor menu of the tab strip's `···`.
    Editor,
}

const MENUS: [Menu; 7] = [
    Menu::Pin,
    Menu::Style,
    Menu::Block,
    Menu::Edge,
    Menu::Tab,
    Menu::New,
    Menu::Editor,
];

/// Where a press can land outside a menu.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Place {
    TreeRow,
    RailButton,
    Tab,
    TitleBarIcon,
    SplitPane,
    FormatButton,
    Page,
    EditorMenu,
    LeftDockToggle,
    FindField,
    FindStep,
    FindToggle,
    FindClose,
    ClosePeek,
}

const PLACES: [Place; 14] = [
    Place::TreeRow,
    Place::RailButton,
    Place::Tab,
    Place::TitleBarIcon,
    Place::SplitPane,
    Place::FormatButton,
    Place::Page,
    Place::EditorMenu,
    Place::LeftDockToggle,
    Place::FindField,
    Place::FindStep,
    Place::FindToggle,
    Place::FindClose,
    Place::ClosePeek,
];

impl Place {
    fn id(self) -> Option<gpui_kit::ElementId> {
        Some(match self {
            Place::TreeRow => {
                estel_ui::tree::row_id(&estel_workspace::outline::Scope::Scene("s2".into())).into()
            }
            Place::RailButton => "rail-settings".into(),
            Place::Tab => ("tab", 0usize).into(),
            Place::TitleBarIcon => "title-bar-quick-open".into(),
            Place::SplitPane => "split-pane".into(),
            Place::FormatButton => "format-text-b".into(),
            Place::Page => return None,
            Place::EditorMenu => "editor-menu".into(),
            Place::LeftDockToggle => "title-bar-left-dock".into(),
            Place::FindField => "find-field".into(),
            Place::FindStep => "find-next".into(),
            Place::FindToggle => "find-matchcase".into(),
            Place::FindClose => "find-close".into(),
            Place::ClosePeek => "close-peek".into(),
        })
    }

    /// Whether the control shows a tooltip when the pointer rests on it.
    fn has_tooltip(self) -> bool {
        matches!(
            self,
            Place::RailButton
                | Place::TitleBarIcon
                | Place::SplitPane
                | Place::FormatButton
                | Place::EditorMenu
                | Place::LeftDockToggle
                | Place::FindStep
                | Place::FindToggle
                | Place::FindClose
        )
    }

    /// Whether the place is on the Find strip, which is open for it.
    fn on_find_strip(self) -> bool {
        matches!(
            self,
            Place::FindField | Place::FindStep | Place::FindToggle | Place::FindClose
        )
    }

    /// Whether `menu` opens while the place shows: in Raw Markdown Peek
    /// there is no page, no bar and no timeline.
    fn offers(self, menu: Menu) -> bool {
        self != Place::ClosePeek || matches!(menu, Menu::Tab | Menu::New | Menu::Editor)
    }
}

/// The story the menu needs, and what `place` needs: the block menu needs
/// the Bubble choice, the pin menu a marker on the first line, a place of
/// the Find strip the strip with matches, Close Peek Raw Markdown Peek.
async fn story_for(cx: &mut TestAppContext, menu: Menu, place: Place) -> Win {
    let first = if menu == Menu::Pin { "[TODO] " } else { "" };
    let win = long_story_from(cx, menu == Menu::Block, first).await;
    away(cx, &win);
    let page = win
        .view
        .read_with(cx, |main, cx| main.prose().read(cx).focus_handle().clone());
    with(cx, &win, |window, cx| window.focus(&page, cx));
    press(cx, &win, "ctrl-home");
    if menu == Menu::Block {
        press(cx, &win, "end enter");
    }
    if place.on_find_strip() {
        press(cx, &win, "ctrl-f");
        type_in(cx, &win, "the");
        settle(cx, &win);
        with(cx, &win, |window, cx| window.focus(&page, cx));
    }
    if place == Place::ClosePeek {
        press(cx, &win, "ctrl-shift-p");
        type_in(cx, &win, "Raw Markdown Peek");
        press(cx, &win, "enter");
        settle(cx, &win);
    }
    win
}

fn open_menu(cx: &mut TestAppContext, win: &Win, menu: Menu) {
    match menu {
        Menu::Pin => press(cx, win, "shift-f10"),
        Menu::Style => click(cx, win, "format-style"),
        Menu::Block => click(cx, win, "format-plus"),
        Menu::Edge => with(cx, win, |window, cx| {
            window.right_click("story-timeline", cx)
        }),
        Menu::Tab => with(cx, win, |window, cx| {
            window.right_click(("tab", 0usize), cx)
        }),
        Menu::New => click(cx, win, "dock-plus"),
        Menu::Editor => click(cx, win, "editor-menu"),
    }
    assert!(menu_open(cx, win), "{menu:?} opens");
}

fn menu_open(cx: &mut TestAppContext, win: &Win) -> bool {
    win.view
        .read_with(cx, |main, _| main.overlays.menu.is_some())
}

fn settle(cx: &mut TestAppContext, win: &Win) {
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    draw(cx, win);
}

fn focused(cx: &mut TestAppContext, win: &Win) -> Option<FocusHandle> {
    with(cx, win, |window, cx| window.focused(cx))
}

fn right_press(cx: &mut TestAppContext, win: &Win, at: Point<Pixels>) {
    pointer(cx, win, at);
    let mut visual = VisualTestContext::from_window(win.handle, cx);
    visual.simulate_event(MouseDownEvent {
        button: MouseButton::Right,
        position: at,
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    visual.simulate_event(MouseUpEvent {
        button: MouseButton::Right,
        position: at,
        modifiers: Modifiers::default(),
        click_count: 1,
    });
    visual.run_until_parked();
    draw(cx, win);
}

/// Where `place` is, taken with nothing open; `None` where the window does
/// not show it (the block menu's story has no format bar).
fn spot(cx: &mut TestAppContext, win: &Win, place: Place) -> Option<Point<Pixels>> {
    match place.id() {
        Some(id) => with(cx, win, |window, _| {
            window.try_find(id).map(|found| found.bounds().center())
        }),
        None => {
            let page = bounds(cx, win, "prose-editor");
            Some(point(page.center().x, page.bottom() - px(60.0)))
        }
    }
}

/// What a press may change: nothing under the menu and nothing that floats.
fn nothing_but_the_menu_went(cx: &mut TestAppContext, win: &Win, before: &Under, what: &str) {
    assert!(!menu_open(cx, win), "{what}: the menu closes");
    assert_eq!(&under(cx, win), before, "{what}: nothing under it changed");
    let shown = floats(cx, win);
    assert!(
        !shown.palette && !shown.settings && !shown.menu,
        "{what}: nothing else opened"
    );
}

/// For every menu and every place outside it: a left press closes the menu
/// and presses nothing, a right press does the same, the pointer resting on
/// a control shows no tooltip, the wheel over the page scrolls nothing, and
/// `Esc` or a press outside gives the focus back to where it was.
#[gpui_kit::test]
async fn nothing_under_an_open_menu_takes_the_pointer(cx: &mut TestAppContext) {
    for menu in MENUS {
        for place in PLACES.into_iter().filter(|place| place.offers(menu)) {
            let what = format!("{menu:?} over {place:?}");
            let win = story_for(cx, menu, place).await;
            let Some(at) = spot(cx, &win, place) else {
                continue;
            };
            let before_focus = focused(cx, &win);
            open_menu(cx, &win, menu);
            let menu_box: Bounds<Pixels> = bounds(cx, &win, "menu");
            if menu_box.contains(&at) {
                continue;
            }
            let before = under(cx, &win);
            // The pointer and the wheel.
            if place.has_tooltip() {
                assert!(
                    !tooltip_after_rest(cx, &win, at),
                    "{what}: no tooltip under the menu"
                );
            }
            if place == Place::Page {
                wheel(cx, &win, at);
                assert_eq!(under(cx, &win), before, "{what}: the wheel");
            }
            assert!(menu_open(cx, &win), "{what}: the menu is still open");
            // A left press.
            press_down_up(cx, &win, at);
            settle(cx, &win);
            nothing_but_the_menu_went(cx, &win, &before, &format!("{what}, left press"));
            assert_eq!(
                focused(cx, &win),
                before_focus,
                "{what}: the focus is back after a press outside"
            );
            // A right press.
            open_menu(cx, &win, menu);
            right_press(cx, &win, at);
            settle(cx, &win);
            nothing_but_the_menu_went(cx, &win, &before, &format!("{what}, right press"));
            // `Esc`.
            open_menu(cx, &win, menu);
            press(cx, &win, "escape");
            settle(cx, &win);
            assert!(!menu_open(cx, &win), "{what}: Esc closes it");
            assert_eq!(
                focused(cx, &win),
                before_focus,
                "{what}: the focus is back after Esc"
            );
            // With nothing open, the same pointer does reach the control.
            if place.has_tooltip() {
                away(cx, &win);
                assert!(
                    tooltip_after_rest(cx, &win, at),
                    "{what}: a control with a tooltip is there"
                );
            }
        }
    }
}
