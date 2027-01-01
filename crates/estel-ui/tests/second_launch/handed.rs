//! A folder handed over by another start opens through the one lookup of
//! the program: the window that holds it comes forward; a folder no window
//! holds opens as if the last used window had asked for it; a folder that
//! does not open shows its dialog there. A waiting prompt stands, a busy
//! Launcher is left as it is, a quit that goes on takes the new window
//! with it, and a program that has begun to end, or has no window left,
//! does not take it.

use std::path::PathBuf;
use std::time::Instant;

use estel_io::single_instance;

use estel_ui::shown_text as shown;
use estel_workspace::WorkspaceSession;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, TestAppContext};

use crate::support::{press, refuse_writes};
use crate::{
    Settings, Win, activate, active, folder_of, hand_over, open, open_project, project_titled,
    refuse_focus, wait, windows,
};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Folder {
    /// The last used window's own project.
    HeldByLast,
    /// The project of another window.
    HeldByOther,
    /// The same, spelled another way.
    HeldByOtherSpelledAnotherWay,
    NotOpen,
    Missing,
    NotAProject,
    /// Held by a lock no window of this program has.
    HeldElsewhere,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Last {
    Launcher,
    /// The Launcher with New Project open and a name typed.
    LauncherWithDialog,
    Project,
    /// A project window whose save prompt shows.
    ProjectWithPrompt,
    /// A project window whose prompt a waiting quit shows.
    QuitWaiting,
}

#[derive(Debug, Clone, PartialEq)]
enum Expect {
    /// This window comes forward and nothing opens.
    Forward(Which),
    /// The folder opens in the last used window.
    Here,
    /// The folder opens in a new window, in front.
    NewWindow,
    /// This dialog shows over the last used window, in front.
    Dialog(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Which {
    Last,
    Other,
}

const ROWS: &[(Folder, Last, Expect)] = &[
    (
        Folder::HeldByLast,
        Last::Project,
        Expect::Forward(Which::Last),
    ),
    (
        Folder::HeldByOther,
        Last::Project,
        Expect::Forward(Which::Other),
    ),
    (
        Folder::HeldByOther,
        Last::Launcher,
        Expect::Forward(Which::Other),
    ),
    (
        Folder::HeldByOtherSpelledAnotherWay,
        Last::Launcher,
        Expect::Forward(Which::Other),
    ),
    (Folder::NotOpen, Last::Launcher, Expect::Here),
    (Folder::NotOpen, Last::Project, Expect::NewWindow),
    (Folder::NotOpen, Last::LauncherWithDialog, Expect::NewWindow),
    (
        Folder::Missing,
        Last::Launcher,
        Expect::Dialog(shown::NOT_FOUND_TITLE),
    ),
    (
        Folder::Missing,
        Last::Project,
        Expect::Dialog(shown::NOT_FOUND_TITLE),
    ),
    (
        Folder::NotAProject,
        Last::Project,
        Expect::Dialog(shown::NOT_PROJECT_TITLE),
    ),
    (
        Folder::HeldElsewhere,
        Last::Launcher,
        Expect::Dialog(shown::ALREADY_OPEN_TITLE),
    ),
    (
        Folder::HeldByLast,
        Last::ProjectWithPrompt,
        Expect::Forward(Which::Last),
    ),
    (Folder::NotOpen, Last::ProjectWithPrompt, Expect::NewWindow),
    (Folder::NotOpen, Last::QuitWaiting, Expect::NewWindow),
    (
        Folder::HeldByOther,
        Last::LauncherWithDialog,
        Expect::Forward(Which::Other),
    ),
];

fn prompt_shows(cx: &mut TestAppContext, win: &Win) -> bool {
    win.view.read_with(cx, |main, _| main.save_prompt.is_some())
}

fn notice_title(cx: &mut TestAppContext, win: &Win) -> Option<String> {
    win.view
        .read_with(cx, |main, _| main.notice().map(|n| n.title.clone()))
}

fn dialog_name(cx: &mut TestAppContext, win: &Win) -> Option<String> {
    win.view.read_with(cx, |main, cx| {
        main.new_project_dialog()
            .map(|dialog| dialog.name.read(cx).value().to_string())
    })
}

#[gpui_kit::test]
async fn a_handed_over_folder_opens_through_the_one_lookup(cx: &mut TestAppContext) {
    for (folder_kind, last_kind, expected) in ROWS {
        let case = format!("{folder_kind:?} with {last_kind:?}");
        let settings = Settings::new();
        let glass = project_titled("Glass", "Glass words.");
        let iron = project_titled("Iron", "Iron words.");
        let opened = project_titled("Opened", "Opened words.");
        let plain = tempfile::tempdir().unwrap();
        let held = project_titled("Held", "Held words.");
        let _elsewhere = (*folder_kind == Folder::HeldElsewhere)
            .then(|| WorkspaceSession::open_project(held.path()).unwrap().0);
        let other = open_project(cx, iron.path(), &settings).await;
        let last = match last_kind {
            Last::Launcher | Last::LauncherWithDialog => {
                open(cx, WorkspaceSession::empty(), &settings).await
            }
            _ => open_project(cx, glass.path(), &settings).await,
        };
        let mut _refusing = None;
        match last_kind {
            Last::LauncherWithDialog => {
                press(cx, &last, "ctrl-n");
                crate::with(cx, &last, |window, cx| window.input("Draft", cx));
            }
            Last::ProjectWithPrompt | Last::QuitWaiting => {
                crate::with(cx, &last, |window, cx| window.input("More ", cx));
                _refusing = refuse_writes(&glass.path().join("manuscript/Chapter/a.md"));
                if _refusing.is_none() {
                    continue;
                }
                let keys = if *last_kind == Last::QuitWaiting {
                    "ctrl-q"
                } else {
                    "ctrl-s"
                };
                press(cx, &last, keys);
                wait(cx, 1000);
                if *last_kind == Last::ProjectWithPrompt && !prompt_shows(cx, &last) {
                    crate::support::close_project(cx, &last);
                    wait(cx, 100);
                }
                assert!(prompt_shows(cx, &last), "{case}: the prompt shows");
            }
            _ => {}
        }
        activate(cx, &last);
        let before: Vec<_> = windows(cx).iter().map(|w| w.handle).collect();
        let name_before = dialog_name(cx, &last);
        let target = match folder_kind {
            Folder::HeldByLast => glass.path().to_path_buf(),
            Folder::HeldByOther => iron.path().to_path_buf(),
            Folder::HeldByOtherSpelledAnotherWay => iron.path().join(".").join("."),
            Folder::NotOpen => opened.path().to_path_buf(),
            Folder::Missing => glass.path().join("gone"),
            Folder::NotAProject => plain.path().to_path_buf(),
            Folder::HeldElsewhere => held.path().to_path_buf(),
        };
        refuse_focus(cx, last.handle);
        assert_eq!(hand_over(cx, Some(&target)), Some(true), "{case}: taken");
        wait(cx, 10);
        let after = windows(cx);
        let new: Vec<&Win> = after
            .iter()
            .filter(|w| !before.contains(&w.handle))
            .collect();
        let last_folder: Option<PathBuf> = folder_of(cx, &last);
        match expected {
            Expect::Forward(which) => {
                let front = if *which == Which::Last { &last } else { &other };
                assert_eq!(active(cx), Some(front.handle), "{case}: forward");
                assert!(new.is_empty(), "{case}: nothing opens");
                assert_eq!(notice_title(cx, &last), None, "{case}: no notice");
            }
            Expect::Here => {
                assert!(new.is_empty(), "{case}: no new window");
                assert_eq!(last_folder.as_deref(), Some(opened.path()), "{case}");
                assert_eq!(active(cx), Some(last.handle), "{case}: forward");
            }
            Expect::NewWindow => {
                assert_eq!(new.len(), 1, "{case}: one new window");
                assert_eq!(
                    folder_of(cx, new[0]).as_deref(),
                    Some(opened.path()),
                    "{case}"
                );
                assert_eq!(active(cx), Some(new[0].handle), "{case}: in front");
            }
            Expect::Dialog(title) => {
                assert!(new.is_empty(), "{case}: no new window");
                assert_eq!(notice_title(cx, &last).as_deref(), Some(*title), "{case}");
                assert_eq!(active(cx), Some(last.handle), "{case}: forward");
            }
        }
        if matches!(last_kind, Last::ProjectWithPrompt | Last::QuitWaiting) {
            assert!(prompt_shows(cx, &last), "{case}: the prompt stands");
            assert_eq!(last_folder.as_deref(), Some(glass.path()), "{case}");
        }
        if *last_kind == Last::LauncherWithDialog {
            assert_eq!(
                dialog_name(cx, &last),
                name_before,
                "{case}: the dialog is left"
            );
            assert_eq!(last_folder, None, "{case}: the Launcher is left");
        }
        if *last_kind == Last::QuitWaiting {
            // Close Anyway: the quit goes on and takes the new window too,
            // its project let go of.
            cx.update_window(last.handle, |_, window, cx| {
                window.render_frame(cx);
                window.click("dialog-middle", cx);
            })
            .unwrap();
            wait(cx, 100);
            assert!(windows(cx).is_empty(), "{case}: every window closed");
            let lock = opened.path().join(".story/.lock");
            assert!(!lock.exists(), "{case}: the new project is let go of");
            continue;
        }
        for win in windows(cx) {
            cx.update_window(win.handle, |_, window, _| window.remove_window())
                .unwrap();
        }
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
async fn a_program_with_no_window_left_does_not_take_it(cx: &mut TestAppContext) {
    let settings = Settings::new();
    let glass = project_titled("Glass", "Glass words.");
    let win = open_project(cx, glass.path(), &settings).await;
    cx.update_window(win.handle, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    assert_eq!(hand_over(cx, Some(glass.path())), Some(false));
    assert_eq!(hand_over(cx, None), Some(false));
    assert!(windows(cx).is_empty(), "nothing opens");
}

#[derive(Debug, Clone, Copy)]
enum Ending {
    /// `Quit Estel` with nothing to ask about: every window goes.
    QuitGoesOn,
    /// The system quits the program.
    SystemQuit,
}

#[gpui_kit::test]
async fn a_program_that_has_begun_to_end_does_not_take_it(cx: &mut TestAppContext) {
    for ending in [Ending::QuitGoesOn, Ending::SystemQuit] {
        for handed in [true, false] {
            let case = format!("{ending:?}, a folder handed over: {handed}");
            let settings = Settings::new();
            let glass = project_titled("Glass", "Glass words.");
            let opened = project_titled("Opened", "Opened words.");
            let win = open_project(cx, glass.path(), &settings).await;
            match ending {
                Ending::QuitGoesOn => {
                    cx.update_window(win.handle, |_, window, cx| window.press("ctrl-q", cx))
                        .unwrap();
                }
                Ending::SystemQuit => cx.quit(),
            }
            let folder = handed.then(|| opened.path());
            assert_eq!(hand_over(cx, folder), Some(false), "{case}");
            wait(cx, 200);
            assert!(windows(cx).is_empty(), "{case}: nothing opens");
            let lock = opened.path().join(".story/.lock");
            assert!(!lock.exists(), "{case}: the folder is not opened");
        }
    }
}

#[gpui_kit::test]
async fn a_hand_over_that_waited_past_its_starts_bound_is_dropped(cx: &mut TestAppContext) {
    let settings = Settings::new();
    let glass = project_titled("Glass", "Glass words.");
    let opened = project_titled("Opened", "Opened words.");
    let win = open_project(cx, glass.path(), &settings).await;
    let late = Instant::now() - single_instance::ANSWER_WITHIN;
    for folder in [
        Some(opened.path().to_path_buf()),
        Some(glass.path().join("gone")),
    ] {
        let case = format!("{folder:?}");
        assert_eq!(
            crate::hand_over_received(cx, folder.as_deref(), late),
            None,
            "{case}: no answer, the start has gone on"
        );
        wait(cx, 200);
        assert_eq!(windows(cx).len(), 1, "{case}: nothing opens");
        assert_eq!(notice_title(cx, &win), None, "{case}: no dialog");
        assert_eq!(folder_of(cx, &win).as_deref(), Some(glass.path()), "{case}");
    }
}
