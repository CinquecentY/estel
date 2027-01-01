//! The bar's two menus: their rows, where they hang, how they open and
//! close, and that each row acts once, after its menu has closed.

use estel_ui::keymap::Shortcut;
use estel_ui::kit::menu::MenuEntry;
use estel_ui::title_bar::TitleMenu;

use std::rc::Rc;

use super::*;

/// A row as the design writes it: icon, label, shortcut; `None` for the
/// hairline.
type Expected = Option<(&'static str, &'static str, Option<Shortcut>)>;

const ESTEL_ROWS: [Expected; 6] = [
    Some(("plus", "New Project…", Some(Shortcut::NewProject))),
    Some((
        "folder-simple",
        "Open Project Folder…",
        Some(Shortcut::OpenProjectFolder),
    )),
    Some(("gear-six", "Settings…", Some(Shortcut::OpenSettings))),
    None,
    Some(("info", "About Estel", None)),
    Some(("sign-out", "Quit Estel", Some(Shortcut::Quit))),
];

const STORY_ROWS: [Expected; 3] = [
    Some(("gear-six", "Project Settings…", None)),
    Some(("folder-open", "Show Project Folder", None)),
    Some(("x", "Close Project", None)),
];

/// What the open menu holds, as the expected rows are written.
fn rows(cx: &mut TestAppContext, win: &Win) -> Vec<Expected> {
    win.view.read_with(cx, |main, cx| {
        let menu = main.overlays.menu.as_ref().expect("a menu is open");
        menu.view
            .read(cx)
            .entries()
            .iter()
            .map(|entry| match entry {
                MenuEntry::Item(item) => {
                    let label: &'static str = Box::leak(item.label.to_string().into_boxed_str());
                    Some((item.icon.unwrap_or(""), label, item.shortcut))
                }
                MenuEntry::Separator | MenuEntry::Heading(_) => None,
            })
            .collect()
    })
}

fn open_menu(cx: &mut TestAppContext, win: &Win) -> Option<TitleMenu> {
    win.view.read_with(cx, |main, _| main.title_menu_open())
}

fn any_menu(cx: &mut TestAppContext, win: &Win) -> bool {
    win.view
        .read_with(cx, |main, _| main.overlays.menu.is_some())
}

fn button(menu: TitleMenu) -> &'static str {
    match menu {
        TitleMenu::Estel => "title-estel-menu",
        TitleMenu::Story => "title-story-menu",
    }
}

/// Both menus hold the design's rows in its order, one hairline in the
/// Estel menu, nothing after Close Project, and neither holds Save Now,
/// Save Milestone or Copy-Out; on the Launcher the Estel menu is the same
/// and there is no story menu.
#[gpui_kit::test]
async fn each_menu_holds_the_designs_rows_and_nothing_else(cx: &mut TestAppContext) {
    let settings = Settings::default();
    let (win, _dir) = open_project(cx, &settings).await;
    for (menu, expected) in [
        (TitleMenu::Estel, &ESTEL_ROWS[..]),
        (TitleMenu::Story, &STORY_ROWS[..]),
    ] {
        click(cx, &win, button(menu));
        assert_eq!(open_menu(cx, &win), Some(menu));
        let got = rows(cx, &win);
        assert_eq!(got, expected, "{menu:?}");
        for label in ["Save Now", "Save Milestone", "Copy-Out", "Copy Out"] {
            assert!(
                !got.iter().flatten().any(|(_, l, _)| l.starts_with(label)),
                "{menu:?} holds {label}"
            );
        }
        press(cx, &win, "escape");
        wait(cx, &win, 200);
    }
    let launcher = open_with(cx, WorkspaceSession::empty(), Some(&settings), record_open).await;
    click(cx, &launcher, button(TitleMenu::Estel));
    assert_eq!(rows(cx, &launcher), ESTEL_ROWS);
    assert!(place(cx, &launcher, button(TitleMenu::Story)).is_none());
}

/// Each menu hangs from the bar's lower edge, its width as the design's,
/// never over its own button, each from its button's fill.
#[gpui_kit::test]
async fn each_menu_hangs_from_the_bars_edge_under_its_button(cx: &mut TestAppContext) {
    let slack = 1.0 / 1.25 + 0.001;
    for width in [1024.0, 1440.0] {
        let settings = Settings::default();
        let (win, _dir) = open_project(cx, &settings).await;
        let visual = VisualTestContext::from_window(win.handle, cx);
        visual.simulate_resize(size(px(width), px(800.0)));
        visual.simulate_scale_factor_change(1.25);
        draw(cx, &win);
        // Opened by the keys, the menu has no motion: it is drawn in place.
        with(cx, &win, |window, cx| window.blur(cx));
        for (menu, wide) in [(TitleMenu::Estel, 272.0), (TitleMenu::Story, 256.0)] {
            let at = place(cx, &win, button(menu)).unwrap();
            press(cx, &win, "tab");
            press(cx, &win, "enter");
            let drawn = place(cx, &win, "menu").expect("the menu is drawn");
            let expected_left = at.0;
            assert!(
                (drawn.1 - 36.0).abs() <= slack,
                "{menu:?} at {width}: top {drawn:?}"
            );
            assert!(
                (drawn.0 - expected_left).abs() <= slack,
                "{menu:?} at {width}: {drawn:?}"
            );
            assert!(
                (drawn.2 - wide).abs() <= slack,
                "{menu:?} at {width}: {drawn:?}"
            );
            assert!(drawn.1 >= at.1 + at.3 - slack, "{menu:?} covers its button");
            press(cx, &win, "escape");
            wait(cx, &win, 200);
        }
    }
}

/// With one menu open, a press on the other button closes it and opens the
/// other; a press anywhere else only closes it, and the focus is where it
/// was.
#[gpui_kit::test]
async fn a_press_on_the_other_button_opens_it_and_anywhere_else_only_closes(
    cx: &mut TestAppContext,
) {
    let settings = Settings::default();
    let (win, _dir) = open_project(cx, &settings).await;
    for (first, second) in [
        (TitleMenu::Estel, TitleMenu::Story),
        (TitleMenu::Story, TitleMenu::Estel),
    ] {
        click(cx, &win, button(first));
        assert_eq!(open_menu(cx, &win), Some(first));
        click(cx, &win, button(second));
        assert_eq!(open_menu(cx, &win), Some(second), "from {first:?}");
        click(cx, &win, "title-bar-caption");
        assert!(!any_menu(cx, &win), "a press outside closes {second:?}");
        wait(cx, &win, 200);
        assert!(!any_menu(cx, &win), "and opens nothing");
    }
}

/// `Tab` reaches the Estel button first, then the story's; `Enter` or
/// `Space` opens its menu once with the first row lit, `Esc` closes it and
/// gives back the focus and the ring.
#[gpui_kit::test]
async fn tab_then_enter_or_space_opens_each_menu_once_and_esc_gives_back(cx: &mut TestAppContext) {
    for key in ["enter", "space"] {
        let settings = Settings::default();
        let (win, _dir) = open_project(cx, &settings).await;
        with(cx, &win, |window, cx| window.blur(cx));
        for (tabs, menu) in [("tab", TitleMenu::Estel), ("tab", TitleMenu::Story)] {
            press(cx, &win, tabs);
            press(cx, &win, key);
            assert_eq!(open_menu(cx, &win), Some(menu), "{key} on {menu:?}");
            let lit = win.view.read_with(cx, |main, cx| {
                main.overlays
                    .menu
                    .as_ref()
                    .unwrap()
                    .view
                    .read(cx)
                    .highlighted()
            });
            assert_eq!(lit, Some(0), "{key} on {menu:?}");
            press(cx, &win, "escape");
            wait(cx, &win, 200);
            assert!(!any_menu(cx, &win), "{key} on {menu:?}: Esc closes");
            assert!(
                place(cx, &win, "focus-ring-edge").is_some_and(|ring| {
                    place(cx, &win, button(menu))
                        .is_some_and(|b| ring.0 < b.0 && ring.0 + ring.2 > b.0 + b.2)
                }),
                "{key} on {menu:?}: the focus and the ring are back on the button"
            );
        }
    }
}

/// Which surface is up when a button is pressed.
#[derive(Debug, Clone, Copy)]
enum Up {
    Settings,
    Palette,
    About,
    NewProject,
}

/// Neither menu opens over Settings, the palette, About or the New Project
/// dialog.
#[gpui_kit::test]
async fn no_menu_opens_over_a_floating_window(cx: &mut TestAppContext) {
    for up in [Up::Settings, Up::Palette, Up::About, Up::NewProject] {
        for menu in [TitleMenu::Estel, TitleMenu::Story] {
            let settings = Settings::default();
            let (win, _dir) = open_project(cx, &settings).await;
            match up {
                Up::Settings => press(cx, &win, "ctrl-,"),
                Up::Palette => press(cx, &win, "ctrl-shift-p"),
                Up::About => run_command(cx, &win, "about-estel"),
                Up::NewProject => press(cx, &win, "ctrl-n"),
            }
            wait(cx, &win, 300);
            if let Some((x, y, w, h)) = place(cx, &win, button(menu)) {
                let at = gpui_kit::point(px(x + w / 2.0), px(y + h / 2.0));
                VisualTestContext::from_window(win.handle, cx)
                    .simulate_click(at, gpui_kit::Modifiers::none());
                wait(cx, &win, 50);
            }
            assert_eq!(open_menu(cx, &win), None, "{menu:?} over {up:?}");
        }
    }
}

/// What a row did, seen from outside: how many times each surface
/// opened, the opener was handed a path, and the Launcher came; and
/// whether a folder was asked for (the test platform only says whether).
#[derive(Debug, Clone, PartialEq, Default)]
struct Done {
    new_project: usize,
    folder_asked: bool,
    settings: usize,
    about: usize,
    opened: usize,
    launcher: usize,
}

/// Counts every time a surface opens or the Launcher comes, from each
/// change of the window on.
fn count_opens(cx: &mut TestAppContext, win: &Win) -> (Rc<RefCell<Done>>, gpui_kit::Subscription) {
    let done = Rc::new(RefCell::new(Done::default()));
    let state = |main: &estel_ui::MainWindow, cx: &gpui_kit::App| {
        [
            main.new_project_dialog().is_some(),
            main.settings_panel()
                .is_some_and(|panel| !panel.is_closing()),
            main.about().is_some(),
            main.session().read(cx).folder().is_none(),
        ]
    };
    let was = RefCell::new(win.view.read_with(cx, |main, cx| state(main, cx)));
    let counts = done.clone();
    let subscription = cx.update(|cx| {
        cx.observe(&win.view, move |view, cx| {
            let now = state(view.read(cx), cx);
            let came: Vec<usize> = was
                .borrow()
                .iter()
                .zip(now)
                .map(|(before, now)| usize::from(now && !before))
                .collect();
            let counts = &mut *counts.borrow_mut();
            counts.new_project += came[0];
            counts.settings += came[1];
            counts.about += came[2];
            counts.launcher += came[3];
            *was.borrow_mut() = now;
        })
    });
    (done, subscription)
}

fn done(cx: &mut TestAppContext, counts: &Rc<RefCell<Done>>) -> Done {
    Done {
        opened: opened().len(),
        folder_asked: cx.did_prompt_for_paths(),
        ..counts.borrow().clone()
    }
}

/// How a row is chosen.
#[derive(Debug, Clone, Copy)]
enum Choose {
    Press,
    Keys,
    Palette,
}

/// Every row but Quit, by a press, by the keys and from the palette: it
/// acts once, its menu is gone, and it did what its line says.
#[gpui_kit::test]
async fn each_row_acts_once_after_its_menu_closed(cx: &mut TestAppContext) {
    let rows: [(TitleMenu, usize, &str, Done); 6] = [
        (
            TitleMenu::Estel,
            0,
            "new-project",
            Done {
                new_project: 1,
                ..Done::default()
            },
        ),
        (
            TitleMenu::Estel,
            2,
            "settings",
            Done {
                settings: 1,
                ..Done::default()
            },
        ),
        (
            TitleMenu::Estel,
            4,
            "about-estel",
            Done {
                about: 1,
                ..Done::default()
            },
        ),
        (
            TitleMenu::Story,
            0,
            "project-settings",
            Done {
                settings: 1,
                ..Done::default()
            },
        ),
        (
            TitleMenu::Story,
            1,
            "show-project-folder",
            Done {
                opened: 1,
                ..Done::default()
            },
        ),
        // Last: the test platform remembers that a folder was asked for.
        (
            TitleMenu::Estel,
            1,
            "open-project-folder",
            Done {
                folder_asked: true,
                ..Done::default()
            },
        ),
    ];
    let mut wrong = Vec::new();
    for (menu, row, command, expected) in rows {
        for how in [Choose::Press, Choose::Keys, Choose::Palette] {
            let settings = Settings::default();
            let (win, _dir) = open_project(cx, &settings).await;
            let (counts, _watch) = count_opens(cx, &win);
            match how {
                Choose::Press => {
                    click(cx, &win, button(menu));
                    click(cx, &win, ("menu-row", row));
                }
                Choose::Keys => {
                    with(cx, &win, |window, cx| window.blur(cx));
                    let tabs = if menu == TitleMenu::Estel {
                        "tab"
                    } else {
                        "tab tab"
                    };
                    press(cx, &win, tabs);
                    press(cx, &win, "enter");
                    // The hairline is passed over.
                    let downs = if row > 3 { row - 1 } else { row };
                    for _ in 0..downs {
                        press(cx, &win, "down");
                    }
                    press(cx, &win, "enter");
                }
                Choose::Palette => run_command(cx, &win, command),
            }
            wait(cx, &win, 300);
            if open_menu(cx, &win).is_some() {
                wrong.push(format!("{command} by {how:?}: the menu stays"));
            }
            let got = done(cx, &counts);
            if got != expected {
                wrong.push(format!("{command} by {how:?}: {got:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
