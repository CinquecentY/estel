//! What belongs to one window stays in it: a key, a press, `Tab`, `Esc` or
//! a Global Default changed in one window leaves the other's focus, ring
//! and open surfaces as they were, and draws nothing there but the change.
//!
//! An open menu closes when its window goes to the background, as menus do
//! on the desktop, so a menu can only be open in the window in front; the
//! only way into it from another window is a change that holds for every
//! window.

use estel_io::settings::{Key, ThemeKey, Value};
use estel_ui::settings_state::Scope;
use estel_ui::theme::ThemeName;
use estel_workspace::WorkspaceSession;
use gpui_kit::{AppContext, FocusHandle, TestAppContext};

use crate::support::{click, shows};
use crate::{Settings, Win, close, open, press, project_titled, session, type_text, wait, with};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Shows {
    /// The Settings window is open.
    Settings,
    /// `Tab` lit the ring on the Launcher's list.
    Ring,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Event {
    Key,
    Press,
    Tab,
    Esc,
    /// The theme's Global Default, changed in the other window.
    Default,
}

/// What a test can see of a window from outside: where its focus is,
/// whether a menu or the Settings window is open, and whether a focus ring
/// is drawn.
#[derive(Debug, PartialEq)]
struct State {
    focus: Option<FocusHandle>,
    menu: bool,
    settings: bool,
    ring: bool,
}

fn state(cx: &mut TestAppContext, win: &Win) -> State {
    let focus = cx
        .update_window(win.handle, |_, window, cx| window.focused(cx))
        .unwrap();
    let (menu, settings) = win.view.read_with(cx, |main, cx| {
        (
            main.overlays
                .menu
                .as_ref()
                .is_some_and(|menu| !menu.view.read(cx).is_closing()),
            main.settings_panel()
                .is_some_and(|panel| !panel.is_closing()),
        )
    });
    let ring = shows(cx, win, "focus-ring");
    State {
        focus,
        menu,
        settings,
        ring,
    }
}

fn bring_forward(cx: &mut TestAppContext, win: &Win) {
    cx.update_window(win.handle, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
}

fn change_default(cx: &mut TestAppContext, win: &Win) {
    with(cx, win, |window, cx| {
        win.view.update(cx, |main, cx| {
            main.change_setting(
                Scope::Global,
                Key::Theme,
                Value::Theme(ThemeKey::WarmLight),
                window,
                cx,
            )
        });
    });
}

#[gpui_kit::test]
async fn what_one_window_takes_leaves_the_other_as_it_was(cx: &mut TestAppContext) {
    for b_shows in [Shows::Settings, Shows::Ring] {
        for event in [
            Event::Key,
            Event::Press,
            Event::Tab,
            Event::Esc,
            Event::Default,
        ] {
            let case = format!("B shows {b_shows:?}, A takes {event:?}");
            let settings = Settings::new();
            let first = project_titled("First", "Alpha.");
            let second = project_titled("Second", "Beta.");
            let b_session = match b_shows {
                Shows::Ring => WorkspaceSession::empty(),
                Shows::Settings => session(second.path()),
            };
            let b = open(cx, b_session, &settings, ThemeName::SlateDark).await;
            match b_shows {
                Shows::Settings => {
                    press(cx, &b, "ctrl-,");
                    wait(cx, 300);
                }
                Shows::Ring => press(cx, &b, "tab"),
            }
            let a = open(cx, session(first.path()), &settings, ThemeName::SlateDark).await;
            let before = state(cx, &b);
            assert_eq!(
                (before.settings, before.ring),
                (b_shows == Shows::Settings, b_shows == Shows::Ring),
                "{case}: B shows what the case says"
            );
            #[cfg(feature = "driver")]
            let frames = b.view.read_with(cx, |main, _| main.frames());
            match event {
                Event::Key => type_text(cx, &a, "x"),
                Event::Press => click(cx, &a, "title-story-menu"),
                Event::Tab => press(cx, &a, "tab"),
                Event::Esc => press(cx, &a, "escape"),
                Event::Default => change_default(cx, &a),
            }
            wait(cx, 10);
            #[cfg(feature = "driver")]
            if event != Event::Default {
                assert_eq!(
                    b.view.read_with(cx, |main, _| main.frames()),
                    frames,
                    "{case}: B draws nothing"
                );
            }
            assert_eq!(state(cx, &b), before, "{case}: B's focus and surfaces");
            for win in [&a, &b] {
                close(cx, win);
            }
        }
    }
}

/// A Global Default changed in a window behind leaves the open menu of the
/// window in front open, with the focus in it.
#[gpui_kit::test]
async fn a_default_from_behind_leaves_the_open_menu_open(cx: &mut TestAppContext) {
    let settings = Settings::new();
    let first = project_titled("First", "Alpha.");
    let second = project_titled("Second", "Beta.");
    let a = open(cx, session(first.path()), &settings, ThemeName::SlateDark).await;
    let b = open(cx, session(second.path()), &settings, ThemeName::SlateDark).await;
    bring_forward(cx, &b);
    click(cx, &b, "title-story-menu");
    let before = state(cx, &b);
    assert!(before.menu, "B's menu is open");
    change_default(cx, &a);
    wait(cx, 10);
    assert_eq!(state(cx, &b), before);
}

/// A window that closes with its menu open takes the menu with it; the
/// other window keeps its Settings window and its focus.
#[gpui_kit::test]
async fn a_window_closing_with_its_menu_open_leaves_the_other_as_it_was(cx: &mut TestAppContext) {
    let settings = Settings::new();
    let first = project_titled("First", "Alpha.");
    let second = project_titled("Second", "Beta.");
    let b = open(cx, session(second.path()), &settings, ThemeName::SlateDark).await;
    press(cx, &b, "ctrl-,");
    wait(cx, 300);
    let a = open(cx, session(first.path()), &settings, ThemeName::SlateDark).await;
    click(cx, &a, "title-story-menu");
    assert!(state(cx, &a).menu, "A's menu is open");
    let before = state(cx, &b);
    assert!(before.settings, "B's Settings window is open");
    assert!(close(cx, &a), "the window closes with its menu open");
    assert_eq!(state(cx, &b), before);
}
