//! A folder that opens in a new window is answered only once that window
//! holds it; hand-overs that come one after another each get their answer.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use gpui_kit::{AppContext, TestAppContext};

use crate::{Settings, folder_of, open_project, project_titled, windows};

/// Hands `folders` over one after another as the listener does, the next
/// once the one before has ended; what each was told.
async fn hand_over_all(cx: &mut TestAppContext, folders: &[&Path]) -> Vec<Option<bool>> {
    let told = Rc::new(RefCell::new(vec![None; folders.len()]));
    for (at, folder) in folders.iter().enumerate() {
        let answer = told.clone();
        let folder = folder.to_path_buf();
        let opening = cx.update(|cx| {
            estel_ui::second_launch::take(
                Some(folder),
                Instant::now(),
                move |taken| answer.borrow_mut()[at] = Some(taken),
                cx,
            )
        });
        if let Some(opening) = opening {
            opening.await;
        }
    }
    told.take()
}

fn holders(cx: &mut TestAppContext, folder: &Path) -> usize {
    windows(cx)
        .iter()
        .filter(|win| {
            folder_of(cx, win).is_some_and(|open| estel_io::fs::same_folder(&open, folder))
        })
        .count()
}

#[gpui_kit::test]
async fn a_folder_for_a_new_window_is_answered_once_the_window_holds_it(cx: &mut TestAppContext) {
    let settings = Settings::new();
    let glass = project_titled("Glass", "Glass words.");
    let opened = project_titled("Opened", "Opened words.");
    let _win = open_project(cx, glass.path(), &settings).await;
    let told = Rc::new(RefCell::new(None));
    let answer = told.clone();
    let folder = opened.path().to_path_buf();
    let opening = cx.update(|cx| {
        estel_ui::second_launch::take(
            Some(folder),
            Instant::now(),
            move |taken| *answer.borrow_mut() = Some(taken),
            cx,
        )
    });
    assert_eq!(*told.borrow(), None, "no answer before the window is open");
    opening.expect("a new window opens").await;
    assert_eq!(*told.borrow(), Some(true));
    assert_eq!(holders(cx, opened.path()), 1);
    assert!(
        opened.path().join(".story/.lock").exists(),
        "its lock is held"
    );
    for win in windows(cx) {
        cx.update_window(win.handle, |_, window, _| window.remove_window())
            .unwrap();
    }
    cx.run_until_parked();
}

#[gpui_kit::test]
async fn hand_overs_one_after_another_each_get_their_answer(cx: &mut TestAppContext) {
    for same in [true, false] {
        let case = if same {
            "the same folder twice"
        } else {
            "two folders"
        };
        let settings = Settings::new();
        let glass = project_titled("Glass", "Glass words.");
        let one = project_titled("One", "One words.");
        let two = project_titled("Two", "Two words.");
        let folders = [one.path(), if same { one.path() } else { two.path() }];
        let _win = open_project(cx, glass.path(), &settings).await;
        let told = hand_over_all(cx, &folders).await;
        cx.run_until_parked();
        assert_eq!(told, [Some(true); 2], "{case}");
        for folder in folders {
            assert_eq!(holders(cx, folder), 1, "{case}: {folder:?} opens once");
        }
        for win in windows(cx) {
            let notice = win
                .view
                .read_with(cx, |main, _| main.notice().map(|n| n.title.clone()));
            assert_eq!(notice, None, "{case}: no notice shows");
        }
        for win in windows(cx) {
            cx.update_window(win.handle, |_, window, _| window.remove_window())
                .unwrap();
        }
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
async fn a_program_whose_last_window_went_never_answers_taken(cx: &mut TestAppContext) {
    let settings = Settings::new();
    let glass = project_titled("Glass", "Glass words.");
    let late = project_titled("Late", "Late words.");
    let win = open_project(cx, glass.path(), &settings).await;
    let told = Rc::new(RefCell::new(None));
    let answer = told.clone();
    let folder = late.path().to_path_buf();
    let opening = cx.update(|cx| {
        estel_ui::second_launch::take(
            Some(folder),
            Instant::now(),
            move |taken| *answer.borrow_mut() = Some(taken),
            cx,
        )
    });
    // The close of the last window is handled before the folder's window
    // opens: the program is ending.
    cx.update_window(win.handle, |_, window, _| window.remove_window())
        .unwrap();
    if let Some(opening) = opening {
        opening.await;
    }
    cx.run_until_parked();
    assert_eq!(
        *told.borrow(),
        None,
        "no answer: the start goes on by itself"
    );
    assert_eq!(holders(cx, late.path()), 0, "no window opens for it");
    assert!(
        !late.path().join(".story/.lock").exists(),
        "its lock is let go"
    );
    assert!(
        !late.path().join(".story/workspace.json").exists(),
        "nothing is written in it"
    );
    for win in windows(cx) {
        cx.update_window(win.handle, |_, window, _| window.remove_window())
            .unwrap();
    }
    cx.run_until_parked();
}
