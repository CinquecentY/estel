//! The rules that hold for every surface floating over the window, each
//! checked over its whole table: every action has its place, the window's
//! keys under each surface, the keys shown and bound, what a press reaches,
//! what closes a surface first, and where the focus goes back.

use super::*;

use estel_io::settings::Key;
use estel_ui::commands::{COMMANDS, NOT_COMMANDS, is_not_command};
use estel_ui::floating_keys::Over;
use estel_ui::keymap::{KEYMAP, Platform, Shortcut, shown, shown_keys};
use gpui_kit::FocusHandle;

/// The namespaces GPUI (`zed::`) and gpui-base declare their own actions
/// in. Any other action is the program's: a namespace of the program's own
/// outside `estel` fails below, so it cannot escape the check.
const TOOLKIT: &[&str] = &[
    "zed::",
    "grid_layout::",
    "input::",
    "number_input::",
    "root::",
    "ui::",
];

/// Every action registered is the toolkit's or the program's; every action
/// of the program is a command of the palette or is listed by its name as
/// none, never both; and every listed name is an action that exists.
#[gpui_kit::test]
async fn every_action_is_a_command_or_listed_as_none(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(estel_ui::prepare_app);
    let names: Vec<&str> = cx.update(|cx| cx.all_action_names().to_vec());
    let commands: Vec<&str> = COMMANDS
        .iter()
        .filter_map(|command| command.action())
        .map(|action| action.name())
        .collect();
    let ours: Vec<&str> = names
        .iter()
        .copied()
        .filter(|name| !TOOLKIT.iter().any(|toolkit| name.starts_with(toolkit)))
        .collect();
    for name in &ours {
        let namespace = name.split("::").next().unwrap_or_default();
        assert!(
            ["estel", "estel_menu", "estel_toast"].contains(&namespace),
            "{name}: an action in no known namespace"
        );
        let command = commands.contains(name);
        let none = is_not_command(name);
        assert!(
            command != none,
            "{name}: command {command}, listed as none {none}"
        );
    }
    for (listed, why) in NOT_COMMANDS {
        assert!(ours.contains(listed), "{listed} ({why}) is no action");
    }
    let mut ids: Vec<&str> = COMMANDS.iter().map(|command| command.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), COMMANDS.len(), "every id once");
}

/// What the window looks like to its keys.
#[derive(Debug, PartialEq)]
struct State {
    over: Over,
    palette: Option<Mode>,
    panes: Vec<(Vec<Place>, Option<usize>)>,
    dock: bool,
    new_project: bool,
    folder_asked: bool,
    focus: Option<String>,
    active_pane: usize,
}

fn state(cx: &mut TestAppContext, win: &Win) -> State {
    let dock = shows(cx, win, "left-dock");
    let folder_asked = cx.did_prompt_for_paths();
    let panes = panes(cx, win);
    let focus = with(cx, win, |window, cx| {
        window.focused(cx).map(|focus| format!("{focus:?}"))
    });
    win.view.read_with(cx, |main, _| State {
        focus,
        active_pane: main.panes.workspace.active_pane(),
        over: main.over(),
        palette: main.palette().map(|palette| palette.mode),
        panes,
        dock,
        new_project: main.new_project_dialog().is_some(),
        folder_asked,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Surface {
    Settings,
    Palette(Mode),
    Answer,
    Menu,
}

/// Opens `surface` over the window.
fn float(cx: &mut TestAppContext, win: &Win, surface: Surface) {
    match surface {
        Surface::Settings => press(cx, win, "ctrl-,"),
        Surface::Palette(Mode::Scenes) => press(cx, win, "ctrl-p"),
        Surface::Palette(Mode::Commands) => press(cx, win, "ctrl-shift-p"),
        Surface::Answer => {}
        Surface::Menu => {
            let tab = win
                .view
                .read_with(cx, |main, _| main.panes.workspace.panes()[0].tabs()[0].id);
            let tab: gpui_kit::ElementId = ("tab", tab.0 as usize).into();
            with(cx, win, |window, cx| window.right_click(tab, cx));
        }
    }
}

/// Closes whatever floats, a waiting dialog aside.
fn settle(cx: &mut TestAppContext, win: &Win) {
    for _ in 0..4 {
        let over = win.view.read_with(cx, |main, _| main.over());
        if matches!(over, Over::Nothing | Over::Answer) {
            break;
        }
        press(cx, win, "escape");
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(300));
        cx.run_until_parked();
        draw(cx, win);
    }
}

/// Every window shortcut of the keymap, with each surface open over a
/// story of two tabs: saving acts and leaves the surface open; the palette
/// keys switch to the palette, except over a dialog that waits; every
/// other key does nothing.
#[gpui_kit::test]
async fn under_a_surface_only_saving_and_the_palette_keys_act(cx: &mut TestAppContext) {
    let keys: Vec<&str> = KEYMAP
        .iter()
        .filter(|entry| entry.context == estel_ui::WINDOW_CONTEXT)
        .map(|entry| entry.keys)
        // The two region keys are bound beside the keymap.
        .chain(["f6", "shift-f6"])
        .collect();
    assert!(keys.len() >= 14, "{keys:?}");
    for surface in [
        Surface::Settings,
        Surface::Palette(Mode::Scenes),
        Surface::Palette(Mode::Commands),
        Surface::Answer,
        Surface::Menu,
    ] {
        let left = (surface == Surface::Answer).then_some("Left behind.");
        let win = open_story(cx, "", MANIFEST, left).await;
        if surface != Surface::Answer {
            // A second tab and a second pane, so that the tab and pane
            // keys would have work to do.
            with(cx, &win, |window, cx| {
                window.double_click(estel_ui::tree::row_id(&scene("s3")), cx)
            });
            click(cx, &win, "split-pane");
            assert_eq!(panes(cx, &win).len(), 2);
        }
        for keys in &keys {
            settle(cx, &win);
            float(cx, &win, surface);
            let before = state(cx, &win);
            let floating = match surface {
                Surface::Settings => Over::Settings,
                Surface::Palette(_) => Over::Palette,
                Surface::Answer => Over::Answer,
                Surface::Menu => Over::Menu,
            };
            assert_eq!(before.over, floating, "{surface:?} {keys}");
            press(cx, &win, keys);
            let after = state(cx, &win);
            let case = format!("{surface:?} {keys}");
            let palette_key = match *keys {
                "ctrl-p" => Some(Mode::Scenes),
                "ctrl-shift-p" => Some(Mode::Commands),
                _ => None,
            };
            match (surface, palette_key) {
                // Settings' own key closes it.
                (Surface::Settings, None) if *keys == "ctrl-," => {
                    assert_eq!(after.over, Over::Nothing, "{case}");
                    assert_eq!(after.panes, before.panes, "{case}");
                }
                (Surface::Answer, _) | (_, None) => assert_eq!(after, before, "{case}"),
                (Surface::Palette(shown), Some(mode)) if shown == mode => {
                    assert_eq!(after.over, Over::Nothing, "{case}");
                    assert_eq!(after.panes, before.panes, "{case}");
                }
                (_, Some(mode)) => {
                    assert_eq!(after.over, Over::Palette, "{case}");
                    assert_eq!(after.palette, Some(mode), "{case}");
                    assert_eq!(after.panes, before.panes, "{case}");
                }
            }
        }
    }
}

/// Every place that shows a key shows the one bound to what it runs, and
/// pressing that key runs it.
#[gpui_kit::test]
async fn every_key_shown_is_the_key_bound(cx: &mut TestAppContext) {
    let platform = Platform::WindowsLinux;
    let spoken_of = |shortcut| shown(shortcut, platform).spoken;
    // The rows of the Command Palette.
    let win = open(cx, "").await;
    press(cx, &win, "ctrl-shift-p");
    let palette = win
        .view
        .read_with(cx, |main, _| main.palette().unwrap().rows.clone());
    let mut with_keys = 0;
    for (index, row) in palette.iter().enumerate() {
        let Row::Command { index: command, .. } = row else {
            continue;
        };
        let command = &COMMANDS[*command];
        win.view.read_with(cx, |main, _| {
            main.palette()
                .unwrap()
                .scroll
                .scroll_to_item(index, gpui_kit::ScrollStrategy::Top)
        });
        draw(cx, &win);
        let read = label(cx, &win, ("palette-row", index));
        let bound = command.action().and_then(|action| {
            KEYMAP.iter().find_map(|entry| {
                let binding = (entry.bind)(entry.keys, Some(entry.context));
                binding
                    .action()
                    .partial_eq(action.as_ref())
                    .then(|| shown_keys(entry.keys, platform).unwrap().spoken)
            })
        });
        match bound {
            Some(spoken) => {
                with_keys += 1;
                assert_eq!(
                    read,
                    format!("{}, {spoken}", command.name),
                    "{}",
                    command.id
                );
            }
            None => assert_eq!(read, command.name, "{}", command.id),
        }
    }
    assert!(with_keys >= 10, "{with_keys} rows show keys");
    press(cx, &win, "escape");
    // The title bar's icon: its tooltip, then its key.
    with(cx, &win, |window, cx| {
        window.hover("title-bar-quick-open", cx)
    });
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(550));
    assert_eq!(label(cx, &win, "tooltip-text"), shown::QUICK_OPEN);
    assert_eq!(
        label(cx, &win, "tooltip-keys"),
        spoken_of(Shortcut::QuickOpen)
    );
    with(cx, &win, |window, cx| window.hover("status-bar", cx));
    // The left-dock toggle: its tooltip, its spoken name, then its key.
    with(cx, &win, |window, cx| {
        window.hover("title-bar-left-dock", cx)
    });
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(550));
    assert_eq!(label(cx, &win, "tooltip-text"), shown::TOGGLE_LEFT_DOCK);
    assert_eq!(
        label(cx, &win, "tooltip-keys"),
        spoken_of(Shortcut::ToggleLeftDock)
    );
    assert_eq!(
        label(cx, &win, "title-bar-left-dock"),
        format!(
            "{} ({})",
            shown::TOGGLE_LEFT_DOCK,
            shown(Shortcut::ToggleLeftDock, platform).plain()
        )
    );
    with(cx, &win, |window, cx| window.hover("status-bar", cx));
    let dock = shows(cx, &win, "left-dock");
    click(cx, &win, "title-bar-left-dock");
    assert_ne!(
        shows(cx, &win, "left-dock"),
        dock,
        "the toggle runs its action"
    );
    press(cx, &win, "ctrl-k b");
    assert_eq!(shows(cx, &win, "left-dock"), dock, "and so does its key");
    // The empty pane's sentence, then its key.
    press(cx, &win, "ctrl-w");
    let menu = shown(Shortcut::QuickOpen, platform).plain();
    assert_eq!(
        label(cx, &win, "empty-pane"),
        format!("No tab open · Press {menu} to jump to a scene")
    );
    press(cx, &win, "ctrl-p");
    assert_eq!(mode(cx, &win), Some(Mode::Scenes));
    // The row of a project with no scene, then its key.
    let empty = open_story(cx, "", NO_SCENES, None).await;
    assert_eq!(
        label(cx, &empty, "empty-project-palette-keys"),
        spoken_of(Shortcut::CommandPalette)
    );
    press(cx, &empty, "ctrl-shift-p");
    assert_eq!(mode(cx, &empty), Some(Mode::Commands));
}

/// The centre of element `id`.
fn centre(
    cx: &mut TestAppContext,
    win: &Win,
    id: impl Into<gpui_kit::ElementId>,
) -> gpui_kit::Point<gpui_kit::Pixels> {
    let id = id.into();
    with(cx, win, |window, _| window.find(id).bounds().center())
}

fn press_at(cx: &mut TestAppContext, win: &Win, at: gpui_kit::Point<gpui_kit::Pixels>) {
    with(cx, win, |window, cx| {
        let cover = window.find("palette-cover").bounds();
        window.click_at("palette-cover", at - cover.origin, cx);
    });
}

/// Over the palette nothing under it takes a press or the wheel: a press
/// on its field or a row stays inside it, and a press outside only closes
/// it.
#[gpui_kit::test]
async fn a_press_over_the_palette_reaches_nothing_under_it(cx: &mut TestAppContext) {
    let win = open(cx, "").await;
    let tree_row = centre(cx, &win, estel_ui::tree::row_id(&scene("s3")));
    let icon = centre(cx, &win, "title-bar-quick-open");
    press(cx, &win, "ctrl-p");
    let before = panes(cx, &win);
    // The field: the palette stays, the field keeps the focus.
    click(cx, &win, "palette-input-row");
    assert_eq!(mode(cx, &win), Some(Mode::Scenes));
    assert_eq!(panes(cx, &win), before);
    // The wheel over the list and outside it scrolls nothing under it.
    for id in ["palette-list-box", "palette-cover"] {
        with(cx, &win, |window, cx| {
            window.scroll(
                id,
                gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.0), px(-200.0))),
                cx,
            )
        });
        assert_eq!(mode(cx, &win), Some(Mode::Scenes), "{id}");
    }
    // A press outside, over a row of the tree: the palette closes and the
    // row is neither opened nor chosen.
    press_at(cx, &win, tree_row);
    assert_eq!(mode(cx, &win), None);
    assert_eq!(panes(cx, &win), before);
    assert!(
        page_focused(cx, &win),
        "the focus goes back, not to the tree"
    );
    // A press outside on the title bar's icon closes; it does not open
    // Quick Open again.
    press(cx, &win, "ctrl-p");
    press_at(cx, &win, icon);
    assert_eq!(mode(cx, &win), None);
    // A press on a row runs that row only.
    press(cx, &win, "ctrl-p");
    click(cx, &win, ("palette-row", 1usize));
    assert_eq!(mode(cx, &win), None);
    let (tabs, active) = panes(cx, &win).remove(0);
    assert_eq!(tabs[active.unwrap()], scene("s2"));
    assert_eq!(tabs.len(), before[0].0.len() + 1);
}

/// The number typed in Settings.
fn type_font_size(cx: &mut TestAppContext, win: &Win) {
    click(
        cx,
        win,
        estel_ui::settings_window::form::field_id(Key::FontSize),
    );
    let field = win.view.read_with(cx, |main, _| {
        main.settings_panel()
            .and_then(|panel| panel.field(Key::FontSize).cloned())
            .unwrap()
    });
    cx.update_window(win.handle, |_, window, cx| {
        field.update(cx, |field, cx| field.set_value("23", window, cx));
    })
    .unwrap();
}

#[derive(Debug, Clone, Copy)]
enum Event {
    TabCloses,
    ProjectChanges,
    WindowCloses,
    /// The window is asked to close while a scene cannot be written: the
    /// save prompt stays, and nothing else floats.
    WindowCloseRefused,
    CategorySwitches,
}

/// A tab closing, Close Project and the window closing close whatever
/// floats first, Settings with the number being typed kept; a
/// switch of category in Settings keeps it too.
#[gpui_kit::test]
async fn what_floats_closes_first_and_keeps_a_typed_number(cx: &mut TestAppContext) {
    for surface in [
        Surface::Settings,
        Surface::Palette(Mode::Scenes),
        Surface::Menu,
    ] {
        for event in [
            Event::TabCloses,
            Event::ProjectChanges,
            Event::WindowCloses,
            Event::WindowCloseRefused,
            Event::CategorySwitches,
        ] {
            if matches!(event, Event::CategorySwitches) && surface != Surface::Settings {
                continue;
            }
            let case = format!("{surface:?} {event:?}");
            let win = open(cx, "").await;
            let mut _refusing = None;
            if matches!(event, Event::WindowCloseRefused) {
                with(cx, &win, |window, cx| {
                    let page = win.view.read(cx).prose().read(cx).focus_handle().clone();
                    window.focus(&page, cx);
                    window.input("Kept ", cx);
                });
                let scene = win
                    ._folder
                    .as_ref()
                    .unwrap()
                    .path()
                    .join("manuscript/One/a.md");
                _refusing = super::support::refuse_writes(&scene);
                if _refusing.is_none() {
                    continue;
                }
            }
            float(cx, &win, surface);
            if surface == Surface::Settings {
                type_font_size(cx, &win);
            }
            match event {
                Event::TabCloses => {
                    with(cx, &win, |window, cx| {
                        win.view
                            .update(cx, |main, cx| main.close_tab(0, 0, window, cx))
                    });
                }
                // Close Project, as its command runs it: the window shows
                // the Launcher after.
                Event::ProjectChanges => {
                    let command = COMMANDS.iter().find(|c| c.id == "close-project").unwrap();
                    let estel_ui::commands::Run::Window(run) = command.run else {
                        unreachable!("Close Project is a step of the window")
                    };
                    with(cx, &win, |window, cx| {
                        win.view.update(cx, |main, cx| run(main, window, cx))
                    });
                }
                Event::WindowCloses => {
                    let closes = VisualTestContext::from_window(win.handle, cx).simulate_close();
                    assert!(closes, "{case}");
                }
                Event::WindowCloseRefused => {
                    let closes = VisualTestContext::from_window(win.handle, cx).simulate_close();
                    assert!(!closes, "{case}");
                    cx.run_until_parked();
                    draw(cx, &win);
                    let left = win.view.read_with(cx, |main, _| {
                        (
                            main.over(),
                            main.palette().is_some(),
                            main.overlays.menu.is_some(),
                            main.settings_panel()
                                .is_some_and(|panel| !panel.is_closing()),
                        )
                    });
                    assert_eq!(left, (Over::Answer, false, false, false), "{case}");
                }
                Event::CategorySwitches => click(cx, &win, "settings-category-editor"),
            }
            cx.run_until_parked();
            if matches!(event, Event::TabCloses | Event::ProjectChanges) {
                let over = win.view.read_with(cx, |main, _| main.over());
                assert_eq!(over, Over::Nothing, "{case}");
            }
            if surface == Surface::Settings {
                let config = config_file(&win);
                assert!(config.contains("font_size: 23"), "{case}:\n{config}");
            }
        }
    }
}

/// Where the focus stands before a surface opens.
#[derive(Debug, Clone, Copy)]
enum Place0 {
    Page,
    Tree,
    TabStrip,
    Rail,
    EmptyPage,
    Launcher,
}

fn handle_of(cx: &mut TestAppContext, win: &Win, place: Place0) -> FocusHandle {
    win.view.read_with(cx, |main, cx| match place {
        Place0::Page => main.prose().read(cx).focus_handle().clone(),
        Place0::Tree => main.dock_focus().clone(),
        Place0::TabStrip => main.panes.strip_focus[0].clone(),
        Place0::Rail => main.rail_focus().clone(),
        Place0::EmptyPage => main.panes.empty_focus.clone(),
        Place0::Launcher => main.launcher_focus().open_folder.clone(),
    })
}

/// How a surface is closed.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Closing {
    Escape,
    PressOutside,
    OwnKey,
    /// A command that does not move the focus itself: the system's folder
    /// dialog is asked for, and the focus stays in the window.
    Command,
}

/// Closes `surface` by `closing`.
fn close_by(cx: &mut TestAppContext, win: &Win, surface: Surface, closing: Closing) {
    match closing {
        Closing::Escape => press(cx, win, "escape"),
        Closing::PressOutside => {
            let mut visual = VisualTestContext::from_window(win.handle, cx);
            visual.simulate_click(gpui_kit::point(px(20.0), px(880.0)), Default::default());
        }
        Closing::OwnKey => match surface {
            Surface::Settings => press(cx, win, "ctrl-,"),
            _ => float(cx, win, surface),
        },
        Closing::Command => {
            if win
                .view
                .read_with(cx, |main, _| main.palette().unwrap().mode)
                == Mode::Scenes
            {
                press(cx, win, "ctrl-shift-p");
            }
            super::acting::run_command(cx, win, "open-project-folder");
            cx.simulate_path_prompt_response(|_| None);
        }
    }
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(300));
    cx.run_until_parked();
    draw(cx, win);
}

/// Closing Settings or the palette, however it closes, gives the focus back
/// where it stood, and the page its caret; a palette opened over Settings
/// gives it back where it stood before Settings opened.
#[gpui_kit::test]
async fn closing_a_surface_gives_the_focus_back(cx: &mut TestAppContext) {
    for surface in [
        Surface::Settings,
        Surface::Palette(Mode::Scenes),
        Surface::Palette(Mode::Commands),
    ] {
        for closing in [
            Closing::Escape,
            Closing::PressOutside,
            Closing::OwnKey,
            Closing::Command,
        ] {
            if surface == Surface::Settings && closing == Closing::Command {
                continue;
            }
            for over_settings in [false, true] {
                if over_settings && surface == Surface::Settings {
                    continue;
                }
                for place in [
                    Place0::Page,
                    Place0::Tree,
                    Place0::TabStrip,
                    Place0::Rail,
                    Place0::EmptyPage,
                    Place0::Launcher,
                ] {
                    let case =
                        format!("{surface:?} {closing:?} over Settings {over_settings} {place:?}");
                    let win = match place {
                        Place0::Launcher => open_launcher(cx).await,
                        Place0::EmptyPage => open_story(cx, "", NO_SCENES, None).await,
                        _ => open(cx, "").await,
                    };
                    let focus = handle_of(cx, &win, place);
                    with(cx, &win, |window, cx| window.focus(&focus, cx));
                    if matches!(place, Place0::Page) {
                        press(cx, &win, "ctrl-end left left");
                    }
                    let caret = win.view.read_with(cx, |main, cx| {
                        format!("{:?}", main.prose().read(cx).selection())
                    });
                    if over_settings {
                        press(cx, &win, "ctrl-,");
                    }
                    float(cx, &win, surface);
                    let over = win.view.read_with(cx, |main, _| main.over());
                    assert_ne!(over, Over::Nothing, "{case} opens");
                    close_by(cx, &win, surface, closing);
                    let over = win.view.read_with(cx, |main, _| main.over());
                    assert_eq!(over, Over::Nothing, "{case} closes");
                    let back = with(cx, &win, |window, _| focus.is_focused(window));
                    assert!(back, "{case}: the focus is back");
                    let after = win.view.read_with(cx, |main, cx| {
                        format!("{:?}", main.prose().read(cx).selection())
                    });
                    assert_eq!(after, caret, "{case}: the caret is back");
                }
            }
        }
    }
}

/// `Ctrl+S` saves with Settings or the palette open, which stay open.
#[gpui_kit::test]
async fn saving_acts_under_settings_and_the_palette(cx: &mut TestAppContext) {
    for surface in [Surface::Settings, Surface::Palette(Mode::Scenes)] {
        let win = open(cx, "").await;
        with(cx, &win, |window, cx| {
            let main = win.view.read(cx);
            let page = main.prose().read(cx).focus_handle().clone();
            window.focus(&page, cx);
            window.input("Kept. ", cx);
        });
        float(cx, &win, surface);
        press(cx, &win, "ctrl-s");
        win.view
            .read_with(cx, |main, cx| main.session().read(cx).wait_for_writes());
        cx.run_until_parked();
        let folder = win._folder.as_ref().unwrap().path();
        let text = std::fs::read_to_string(folder.join("manuscript/One/a.md")).unwrap();
        assert!(text.contains("Kept. "), "{surface:?}: {text}");
        let over = win.view.read_with(cx, |main, _| main.over());
        assert_ne!(over, Over::Nothing, "{surface:?} stays open");
    }
}
