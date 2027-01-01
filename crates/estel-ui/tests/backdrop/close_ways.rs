//! Close Project and Quit Estel, by the menu row, the key and the palette:
//! each goes through the one clean close, so the text, the place and the
//! recent entry are written and the lock is let go.

use estel_io::recent;
use estel_ui::commands::COMMANDS;
use estel_ui::launcher::splash::Splash;
use estel_ui::palette::Row;
use estel_workspace::WorkspaceSession;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, TestAppContext};

use crate::close::{opened, type_text};
use crate::support::refuse_writes;
use crate::{Settings, Win, draw, press, tree, with};

/// What the writer asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Act {
    CloseProject,
    Quit,
}

/// How it is asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    MenuRow,
    Key,
    Palette,
}

fn wait(cx: &mut TestAppContext, win: &Win, millis: u64) {
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(millis));
    cx.run_until_parked();
    if window_open(cx, win) {
        draw(cx, win);
    }
}

fn window_open(cx: &mut TestAppContext, win: &Win) -> bool {
    cx.update(|cx| cx.windows().contains(&win.handle))
}

fn click(cx: &mut TestAppContext, win: &Win, id: impl Into<gpui_kit::ElementId>) {
    let id = id.into();
    cx.update_window(win.handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

fn run_command(cx: &mut TestAppContext, win: &Win, id: &str) {
    press(cx, win, "ctrl-shift-p");
    let row = win.view.read_with(cx, |main, _| {
        let palette = main.palette().expect("the palette is open");
        let row = palette
            .rows
            .iter()
            .position(|row| matches!(row, Row::Command { index, .. } if COMMANDS[*index].id == id));
        let row = row.unwrap_or_else(|| panic!("{id} is offered"));
        palette
            .scroll
            .scroll_to_item(row, gpui_kit::ScrollStrategy::Top);
        row
    });
    draw(cx, win);
    click(cx, win, ("palette-row", row));
}

fn offered(cx: &mut TestAppContext, win: &Win, id: &str) -> bool {
    press(cx, win, "ctrl-shift-p");
    let offered = win.view.read_with(cx, |main, _| {
        main.palette()
            .unwrap()
            .rows
            .iter()
            .any(|row| matches!(row, Row::Command { index, .. } if COMMANDS[*index].id == id))
    });
    press(cx, win, "escape");
    offered
}

fn ask(cx: &mut TestAppContext, win: &Win, act: Act, way: Way) {
    match (act, way) {
        (Act::CloseProject, Way::MenuRow) => {
            click(cx, win, "title-story-menu");
            click(cx, win, ("menu-row", 2usize));
        }
        (Act::Quit, Way::MenuRow) => {
            click(cx, win, "title-estel-menu");
            click(cx, win, ("menu-row", 5usize));
        }
        // The window may be gone after the key: nothing is drawn after it.
        (Act::Quit, Way::Key) => {
            cx.update_window(win.handle, |_, window, cx| window.press("ctrl-q", cx))
                .unwrap();
            cx.run_until_parked();
        }
        (Act::CloseProject, Way::Key) => unreachable!("Close Project has no key"),
        (Act::CloseProject, Way::Palette) => run_command(cx, win, "close-project"),
        (Act::Quit, Way::Palette) => run_command(cx, win, "quit-estel"),
    }
    wait(cx, win, 300);
}

fn splash(cx: &mut TestAppContext) -> Option<Splash> {
    cx.update(|cx| cx.try_global::<Splash>().copied())
}

/// Every way to each act, right after typing: the text is in its file, the
/// place and the entry are written, the lock is let go so the project opens
/// again at once; Close Project leaves the Launcher with the same splash
/// line and the project first, Quit closes the window.
#[gpui_kit::test]
async fn every_way_closes_cleanly(cx: &mut TestAppContext) {
    let ways = [
        (Act::CloseProject, Way::MenuRow),
        (Act::CloseProject, Way::Palette),
        (Act::Quit, Way::MenuRow),
        (Act::Quit, Way::Key),
        (Act::Quit, Way::Palette),
    ];
    for zen in [false, true] {
        // Zen Mode hides the bar, so its menus are out of reach there.
        for (act, way) in ways
            .into_iter()
            .filter(|(_, way)| !zen || *way != Way::MenuRow)
        {
            let name = format!(
                "{act:?} by {way:?}{}",
                if zen { " in Zen Mode" } else { "" }
            );
            let project = tempfile::tempdir().unwrap();
            let settings = Settings::new();
            let win = opened(cx, &project, &settings).await;
            // A line picked earlier in this run stays; a run that started
            // in the project picks one now.
            let before = (way == Way::Palette).then_some(Splash::Line(3));
            if let Some(line) = before {
                cx.update(|cx| cx.set_global(line));
            }
            type_text(cx, &win, "Fresh ");
            if zen {
                press(cx, &win, "ctrl-k z");
            }
            ask(cx, &win, act, way);
            let root = project.path();
            let files = tree(root);
            let scene = String::from_utf8(files["manuscript/Chapter/a.md"].clone()).unwrap();
            assert!(scene.contains("\n\nFresh Alpha.\n"), "{name}: {scene}");
            assert!(files.contains_key(".story/workspace.json"), "{name}");
            let list = recent::read(&settings.list_file());
            assert_eq!(list[0].path, root, "{name}");
            assert_eq!(list[0].word_count, Some(3), "{name}");
            assert_ne!(list[0].time, "2026-12-30T10:00:00Z", "{name}");
            assert!(
                WorkspaceSession::open_project(root).is_ok(),
                "{name}: the lock is let go"
            );
            match act {
                Act::CloseProject => {
                    assert!(window_open(cx, &win), "{name}: the window stays");
                    let (launcher, zen_on, first) = win.view.read_with(cx, |main, cx| {
                        (
                            main.session().read(cx).folder().is_none(),
                            main.zen_on(),
                            main.launcher_recents()
                                .list
                                .first()
                                .map(|entry| entry.path.clone()),
                        )
                    });
                    assert!(launcher, "{name}: the Launcher shows");
                    assert!(!zen_on, "{name}: Zen Mode ended");
                    assert_eq!(first.as_deref(), Some(root), "{name}: the project is first");
                    let after = splash(cx);
                    assert!(after.is_some(), "{name}: a splash line shows");
                    if before.is_some() {
                        assert_eq!(after, before, "{name}: the same splash line");
                    }
                }
                Act::Quit => assert!(!window_open(cx, &win), "{name}: the window closes"),
            }
        }
    }
}

/// What is up when `Ctrl+Q` is pressed.
#[derive(Debug, Clone, Copy)]
enum Up {
    Palette,
    Settings,
    About,
    Menu,
}

/// Over the palette, Settings, About or a menu, `Ctrl+Q` does nothing, as
/// the window's shortcuts do over what floats.
#[gpui_kit::test]
async fn the_quit_key_does_nothing_over_what_floats(cx: &mut TestAppContext) {
    for up in [Up::Palette, Up::Settings, Up::About, Up::Menu] {
        let project = tempfile::tempdir().unwrap();
        let settings = Settings::new();
        let win = opened(cx, &project, &settings).await;
        match up {
            Up::Palette => press(cx, &win, "ctrl-shift-p"),
            Up::Settings => press(cx, &win, "ctrl-,"),
            Up::About => run_command(cx, &win, "about-estel"),
            Up::Menu => click(cx, &win, "title-estel-menu"),
        }
        wait(cx, &win, 300);
        press(cx, &win, "ctrl-q");
        wait(cx, &win, 300);
        assert!(window_open(cx, &win), "{up:?}");
        let session = win
            .view
            .read_with(cx, |main, cx| main.session().read(cx).folder().is_some());
        assert!(session, "{up:?}: the project stays open");
    }
}

/// The answer to the prompt when the scene cannot be saved.
#[derive(Debug, Clone, Copy)]
enum Answer {
    Cancel,
    CloseAnyway,
    RetryOnceWritable,
}

/// Whether `word` is in any file under `folder`.
fn somewhere_in(folder: &std::path::Path, word: &str) -> bool {
    tree(folder)
        .values()
        .any(|bytes| String::from_utf8_lossy(bytes).contains(word))
}

/// Close Project and Quit, by every way to each, with a scene that cannot
/// be saved ask as the window's close asks. Cancel: nothing closes and the
/// word stays on the page. Close Anyway: the act goes on, the word is in
/// the journal and nothing of it is in the settings folder. Retry Save:
/// once the scene can be written, the act goes on and the word is in the
/// scene's file.
#[gpui_kit::test]
async fn a_scene_that_cannot_be_saved_asks_first(cx: &mut TestAppContext) {
    let ways = [
        (Act::CloseProject, Way::MenuRow),
        (Act::CloseProject, Way::Palette),
        (Act::Quit, Way::Key),
        (Act::Quit, Way::MenuRow),
        (Act::Quit, Way::Palette),
    ];
    let answers = [
        Answer::Cancel,
        Answer::CloseAnyway,
        Answer::RetryOnceWritable,
    ];
    for (act, way) in ways {
        for answer in answers {
            let name = format!("{act:?} by {way:?}, {answer:?}");
            let project = tempfile::tempdir().unwrap();
            let settings = Settings::new();
            let win = opened(cx, &project, &settings).await;
            type_text(cx, &win, "Kept ");
            let scene = project.path().join("manuscript/Chapter/a.md");
            let Some(refusing) = refuse_writes(&scene) else {
                return;
            };
            ask(cx, &win, act, way);
            // The act has gone on: the Launcher shows, or the window is gone.
            let went_on = |cx: &mut TestAppContext| match act {
                Act::Quit => !window_open(cx, &win),
                Act::CloseProject => win
                    .view
                    .read_with(cx, |main, cx| main.session().read(cx).folder().is_none()),
            };
            assert!(window_open(cx, &win), "{name}: the prompt holds the close");
            assert!(!went_on(cx), "{name}: the prompt holds the close");
            match answer {
                Answer::Cancel => {
                    click(cx, &win, "dialog-cancel");
                    wait(cx, &win, 300);
                    drop(refusing);
                    assert!(!went_on(cx), "{name}: nothing closes");
                    let body = win.view.read_with(cx, |main, cx| {
                        let session = main.session().read(cx);
                        let doc = session.store().ids()[0];
                        session.body_now(doc).unwrap()
                    });
                    assert!(body.contains("Kept Alpha."), "{name}: {body}");
                    press(cx, &win, "ctrl-s");
                }
                Answer::CloseAnyway => {
                    click(cx, &win, "dialog-middle");
                    wait(cx, &win, 300);
                    drop(refusing);
                    assert!(went_on(cx), "{name}: it goes on");
                    let live = estel_io::journal::recovery_dir(project.path())
                        .join(estel_io::journal::LIVE);
                    assert!(somewhere_in(&live, "Kept Alpha."), "{name}: in the journal");
                    assert!(
                        !somewhere_in(settings.0.path(), "Kept"),
                        "{name}: nothing of it in the settings folder"
                    );
                }
                Answer::RetryOnceWritable => {
                    drop(refusing);
                    click(cx, &win, "dialog-primary");
                    wait(cx, &win, 300);
                    assert!(went_on(cx), "{name}: it goes on");
                    let text = std::fs::read_to_string(&scene).unwrap();
                    assert!(text.contains("Kept Alpha."), "{name}: {text}");
                }
            }
            // A quit reaches every window: none is left for the next case.
            for (handle, _) in cx.update(|cx| estel_ui::main_windows(cx)) {
                cx.update_window(handle, |_, window, _| window.remove_window())
                    .unwrap();
            }
            cx.run_until_parked();
        }
    }
}

/// On the Launcher, Close Project is not offered and there is no story
/// button; Quit Estel closes the window.
#[gpui_kit::test]
async fn on_the_launcher_only_quit_is_offered(cx: &mut TestAppContext) {
    let settings = Settings::new();
    let win = crate::open(
        cx,
        WorkspaceSession::empty(),
        &settings,
        estel_ui::theme::ThemeName::SlateDark,
    )
    .await;
    assert!(!offered(cx, &win, "close-project"));
    assert!(offered(cx, &win, "quit-estel"));
    let story = with(cx, &win, |window, _| {
        window.try_find("title-story-menu").is_some()
    });
    assert!(!story);
    run_command(cx, &win, "quit-estel");
    wait(cx, &win, 300);
    assert!(!window_open(cx, &win));
}
