//! The menu of an entry: its rows, where it opens, and what each row does
//! with the folder and the cover.

use super::*;
use gpui_kit::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent};

#[gpui_kit::test]
async fn the_menu_shows_remove_cover_only_with_a_cover(cx: &mut TestAppContext) {
    for view in VIEWS {
        let places = Places::new().showing(view);
        let a = places.project("A", "Alpha");
        places.list(&[(&a, "Alpha", None)]);
        let win = launcher(cx, &places).await;
        right_click(cx, &win, entry(0));
        assert_eq!(
            menu_rows(cx, &win),
            ["Open", "Set Cover…", "Show in Folder", "Remove from Recent"],
            "{view:?}"
        );
        assert_eq!(f32::from(bounds(cx, &win, "menu").size.width), 220.0);
        press(cx, &win, "escape");
        settle(cx, &win);
        assert_eq!(stop(cx, &win), "list", "the focus comes back to the list");
        std::fs::create_dir_all(a.join("assets")).unwrap();
        std::fs::write(a.join("assets/cover.jpg"), b"x").unwrap();
        right_click(cx, &win, entry(0));
        assert_eq!(
            menu_rows(cx, &win),
            [
                "Open",
                "Set Cover…",
                "Remove Cover",
                "Show in Folder",
                "Remove from Recent"
            ],
        );
        press(cx, &win, "escape");
        let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
    }
}

#[gpui_kit::test]
async fn shift_f10_and_the_menu_key_open_the_menu_at_the_focused_entry_at_once(
    cx: &mut TestAppContext,
) {
    for (view, key) in VIEWS
        .into_iter()
        .flat_map(|view| [(view, "shift-f10"), (view, "menu")])
    {
        let places = Places::new().showing(view);
        let a = places.project("A", "Alpha");
        let b = places.project("B", "Beta");
        places.list(&[(&a, "Alpha", None), (&b, "Beta", None)]);
        let win = launcher(cx, &places).await;
        focus_entry(cx, &win, 1);
        press(cx, &win, key);
        assert!(menu_open(cx, &win), "{view:?} {key}");
        assert_eq!(current(cx, &win), Some(1), "{view:?} {key}");
        let menu = bounds(cx, &win, "menu");
        let item = match view {
            View::Rows => bounds(cx, &win, entry(1)),
            View::Tiles => bounds(cx, &win, ("launcher-placeholder", 1usize)),
        };
        // Under the entry, clear of a tile's ring: 3 px out, then 4 px.
        let clear = f32::from(menu.top() - item.bottom());
        let want = if view == View::Tiles { 7.0 } else { 0.0 };
        assert!(
            (clear - want).abs() <= 1.0,
            "{view:?} {key}: {clear} px under, not {want}"
        );
        press(cx, &win, "escape");
        let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
    }
}

#[gpui_kit::test]
async fn open_and_show_in_folder_do_what_they_say(cx: &mut TestAppContext) {
    let places = Places::new();
    let a = places.project("A", "Alpha");
    places.list(&[(&a, "Alpha", None)]);
    let win = launcher(cx, &places).await;
    right_click(cx, &win, entry(0));
    choose(cx, &win, "Show in Folder");
    assert_eq!(handed(), (Vec::new(), vec![a.clone()]));
    right_click(cx, &win, entry(0));
    choose(cx, &win, "Open");
    assert_eq!(
        win.view.read_with(cx, |main, cx| main
            .session()
            .read(cx)
            .folder()
            .map(Path::to_path_buf)),
        Some(a)
    );
}

#[gpui_kit::test]
async fn show_in_folder_of_a_gone_folder_opens_its_card(cx: &mut TestAppContext) {
    let places = Places::new();
    let gone = places.parent.path().join("Gone");
    places.list(&[(&gone, "Gone", None)]);
    let win = launcher(cx, &places).await;
    right_click(cx, &win, entry(0));
    choose(cx, &win, "Show in Folder");
    assert!(shows(cx, &win, "launcher-card"));
    assert_eq!(handed(), (Vec::new(), Vec::new()));
}

#[gpui_kit::test]
async fn remove_cover_hands_only_the_cover_to_the_trash(cx: &mut TestAppContext) {
    let places = Places::new().showing(View::Tiles);
    let a = places.project("A", "Alpha");
    std::fs::create_dir_all(a.join("assets")).unwrap();
    std::fs::write(a.join("assets/cover.jpg"), b"x").unwrap();
    places.list(&[(&a, "Alpha", None)]);
    let win = launcher(cx, &places).await;
    right_click(cx, &win, entry(0));
    choose(cx, &win, "Remove Cover");
    assert_eq!(
        handed(),
        (vec![a.join("assets").join("cover.jpg")], Vec::new())
    );
}

#[gpui_kit::test]
async fn the_entry_whose_menu_was_open_lets_go_when_any_menu_closes(cx: &mut TestAppContext) {
    let places = Places::new().showing(View::Tiles);
    let a = places.project("A", "Alpha");
    let b = places.project("B", "Beta");
    places.list(&[(&a, "Alpha", None), (&b, "Beta", None)]);
    let win = launcher(cx, &places).await;
    let menu_for = |cx: &mut TestAppContext| {
        win.view
            .read_with(cx, |main, _| main.launcher_recents().menu_for.clone())
    };
    right_click(cx, &win, entry(0));
    assert_eq!(menu_for(cx), Some(a.clone()));
    press(cx, &win, "escape");
    settle(cx, &win);
    assert_eq!(menu_for(cx), None, "Esc");
    right_click(cx, &win, entry(1));
    click(cx, &win, "launcher-wordmark");
    settle(cx, &win);
    assert_eq!(menu_for(cx), None, "a press outside");
    right_click(cx, &win, entry(0));
    choose(cx, &win, "Show in Folder");
    assert_eq!(menu_for(cx), None, "a chosen row");
    handed();
}

/// What a press outside the menu may not change.
#[derive(Debug, PartialEq)]
struct Under {
    stop: &'static str,
    current: Option<usize>,
    tiles: bool,
    card: bool,
    menu_for: Option<PathBuf>,
    surfaces: [bool; 4],
    project: Option<PathBuf>,
    titles: Vec<String>,
}

fn under(cx: &mut TestAppContext, win: &Win, places: &Places) -> Under {
    let surfaces = [
        "launcher-new-project",
        "launcher-open-folder",
        "launcher-palette",
        "launcher-settings",
    ]
    .map(|row| super::actions::opened(cx, win, row));
    Under {
        stop: stop(cx, win),
        current: current(cx, win),
        tiles: win
            .view
            .read_with(cx, |main, _| main.launcher_recents().tiles),
        card: shows(cx, win, "launcher-card"),
        menu_for: win
            .view
            .read_with(cx, |main, _| main.launcher_recents().menu_for.clone()),
        surfaces,
        project: win.view.read_with(cx, |main, cx| {
            main.session().read(cx).folder().map(Path::to_path_buf)
        }),
        titles: places.titles(),
    }
}

fn press_at(cx: &mut TestAppContext, win: &Win, at: gpui_kit::Point<Pixels>, button: MouseButton) {
    let mut visual = VisualTestContext::from_window(win.handle, cx);
    visual.simulate_mouse_move(at, None, Modifiers::default());
    visual.simulate_event(MouseDownEvent {
        button,
        position: at,
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    visual.simulate_event(MouseUpEvent {
        button,
        position: at,
        modifiers: Modifiers::default(),
        click_count: 1,
    });
    cx.run_until_parked();
    settle(cx, win);
}

/// For both views and every place outside an entry's menu: a left or right
/// press only closes it, nothing under it acts, and the focus is back on the
/// entry; `Tab` leaves the menu open and its focus where it was.
#[gpui_kit::test]
async fn a_press_outside_the_entry_menu_only_closes_it(cx: &mut TestAppContext) {
    let places_outside: [gpui_kit::ElementId; 6] = [
        ("launcher-recent", 1usize).into(),
        ("launcher-recent", 2usize).into(),
        "launcher-new-project".into(),
        "launcher-settings".into(),
        ("launcher-view", 0usize).into(),
        "launcher-wordmark".into(),
    ];
    let mut tried = Vec::new();
    for view in VIEWS {
        for place in &places_outside {
            for button in [MouseButton::Left, MouseButton::Right] {
                let what = format!("{view:?}, {button:?} press on {place:?}");
                let places = Places::new().showing(view);
                let folders: Vec<PathBuf> = ["A", "B", "C"]
                    .map(|name| places.project(name, name))
                    .into();
                places.list(&[
                    (&folders[0], "A", None),
                    (&folders[1], "B", None),
                    (&folders[2], "C", None),
                ]);
                let win = launcher(cx, &places).await;
                let at = bounds(cx, &win, place.clone()).center();
                focus_entry(cx, &win, 0);
                let before = under(cx, &win, &places);
                press(cx, &win, "shift-f10");
                assert!(menu_open(cx, &win), "{what}: the menu opens");
                if bounds(cx, &win, "menu").contains(&at) {
                    let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
                    continue;
                }
                let focus = with(cx, &win, |window, cx| window.focused(cx));
                press(cx, &win, "tab");
                assert!(menu_open(cx, &win), "{what}: Tab leaves the menu open");
                assert_eq!(
                    with(cx, &win, |window, cx| window.focused(cx)),
                    focus,
                    "{what}: Tab moves no focus"
                );
                press_at(cx, &win, at, button);
                assert!(!menu_open(cx, &win), "{what}: the menu closes");
                assert_eq!(under(cx, &win, &places), before, "{what}");
                assert!(!cx.did_prompt_for_paths(), "{what}: no folder asked for");
                // With nothing open, the same left press does reach what is there.
                let acts = !matches!(place, gpui_kit::ElementId::Name(name)
                    if name == "launcher-wordmark")
                    && !matches!(place, gpui_kit::ElementId::NamedInteger(name, _)
                    if name == "launcher-view");
                if acts && button == MouseButton::Left {
                    press_at(cx, &win, at, button);
                    assert_ne!(under(cx, &win, &places), before, "{what}: with no menu");
                }
                tried.push(what);
                let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
            }
        }
    }
    assert!(tried.len() >= 16, "{tried:#?}");
    handed();
}

/// The window's four shortcuts with an entry's menu open and with the card
/// of a gone folder open. With the menu open, the palette's key closes the
/// menu and opens the palette, as over every menu of the window, and the
/// other three are refused and leave the menu open. With the card open each
/// opens its surface and the card stays.
#[gpui_kit::test]
async fn the_window_shortcuts_with_the_menu_or_the_card_open(cx: &mut TestAppContext) {
    let shortcuts = [
        ("ctrl-n", "launcher-new-project"),
        ("ctrl-o", "launcher-open-folder"),
        ("ctrl-shift-p", "launcher-palette"),
        ("ctrl-,", "launcher-settings"),
    ];
    for card in [false, true] {
        for (key, row) in shortcuts {
            let places = Places::new();
            let here = places.project("Here", "Here");
            let gone = places.parent.path().join("Gone");
            places.list(&[(&here, "Here", None), (&gone, "Gone", None)]);
            let win = launcher(cx, &places).await;
            focus_entry(cx, &win, 1);
            if card {
                press(cx, &win, "enter");
                assert!(shows(cx, &win, "launcher-card"));
            } else {
                press(cx, &win, "shift-f10");
                assert!(menu_open(cx, &win));
            }
            press(cx, &win, key);
            settle(cx, &win);
            let acted = super::actions::opened(cx, &win, row);
            let still = if card {
                shows(cx, &win, "launcher-card")
            } else {
                menu_open(cx, &win)
            };
            let palette = key == "ctrl-shift-p";
            let want = if card {
                (true, true)
            } else {
                (palette, !palette)
            };
            assert_eq!((acted, still), want, "{key}, card open: {card}");
            if row == "launcher-open-folder" && acted {
                cx.simulate_path_prompt_response(|_| None);
                cx.run_until_parked();
            }
            let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
        }
    }
}
