//! The story's menu lists the projects opened lately, after Close Project:
//! up to five others, newest first, each with how long ago it was open. A
//! row opens its project as the Launcher's row does: in a window of its
//! own, or by bringing forward the window that holds it.

use std::path::{Path, PathBuf};

use estel_io::recent;
use estel_ui::kit::menu::MenuEntry;
use estel_ui::shown_text as shown;
use estel_ui::theme::ThemeName;
use gpui_kit::TestAppContext;

use crate::{Settings, Win, folder_of, new_window, open, project_titled, session, wait, windows};

/// What the open menu holds after Close Project: the heading, then each
/// row's icon, label and hint; `None` for the hairline.
fn after_close_project(
    cx: &mut TestAppContext,
    win: &Win,
) -> Vec<Option<(String, String, String)>> {
    win.view.read_with(cx, |main, cx| {
        let menu = main.overlays.menu.as_ref().expect("a menu is open");
        menu.view
            .read(cx)
            .entries()
            .iter()
            .skip(3)
            .map(|entry| match entry {
                MenuEntry::Item(item) => Some((
                    item.icon.unwrap_or("").to_owned(),
                    item.label.to_string(),
                    item.hint
                        .as_ref()
                        .map(|h| h.to_string())
                        .unwrap_or_default(),
                )),
                MenuEntry::Heading(words) => {
                    Some((String::new(), words.to_string(), String::new()))
                }
                MenuEntry::Separator => None,
            })
            .collect()
    })
}

fn open_story_menu(cx: &mut TestAppContext, win: &Win) {
    crate::support::click(cx, win, "title-story-menu");
}

/// A list of `titles`, newest first, each just now.
fn list_of(entries: &[(&Path, &str)]) -> Vec<recent::RecentProject> {
    let mut list = Vec::new();
    for (path, title) in entries.iter().rev() {
        list = recent::touched(list, path, title, None, recent::now());
    }
    list
}

#[gpui_kit::test]
async fn the_story_menu_lists_up_to_five_other_projects_newest_first(cx: &mut TestAppContext) {
    let settings = Settings::new();
    let mine = project_titled("Mine", "Mine.");
    let others: Vec<(PathBuf, String)> = (1..=6)
        .map(|n| {
            (
                settings.0.path().join(format!("p{n}")),
                format!("Project {n}"),
            )
        })
        .collect();
    let mut entries: Vec<(&Path, &str)> = others
        .iter()
        .map(|(path, title)| (path.as_path(), title.as_str()))
        .collect();
    entries.insert(2, (mine.path(), "Mine"));
    recent::write(&settings.list_file(), &list_of(&entries)).unwrap();
    let win = open(cx, session(mine.path()), &settings, ThemeName::SlateDark).await;
    open_story_menu(cx, &win);
    let mut expected = vec![
        None,
        Some((
            String::new(),
            shown::RECENT_PROJECTS.to_owned(),
            String::new(),
        )),
    ];
    for n in 1..=5 {
        expected.push(Some((
            "book-open-text".to_owned(),
            format!("Project {n}"),
            format!("1{} {}", shown::AGE_MINUTES, shown::AGO),
        )));
    }
    assert_eq!(after_close_project(cx, &win), expected);
    // The heading is passed over by the keys, as the hairline is.
    let first_row = estel_ui::kit::menu::step(
        &win.view.read_with(cx, |main, cx| {
            main.overlays
                .menu
                .as_ref()
                .unwrap()
                .view
                .read(cx)
                .entries()
                .to_vec()
        }),
        Some(2),
        false,
    );
    assert_eq!(
        first_row,
        Some(5),
        "Down from Close Project skips the hairline and the heading"
    );
}

#[gpui_kit::test]
async fn with_no_other_project_the_menu_ends_at_close_project(cx: &mut TestAppContext) {
    let settings = Settings::new();
    let mine = project_titled("Mine", "Mine.");
    let win = open(cx, session(mine.path()), &settings, ThemeName::SlateDark).await;
    open_story_menu(cx, &win);
    assert_eq!(after_close_project(cx, &win), Vec::new());
}

/// A row opens its project in a window of its own; a row of a project open
/// in another window brings that window forward; a row of a folder that is
/// gone says so over this window.
#[gpui_kit::test]
async fn a_row_opens_its_project_as_the_launcher_does(cx: &mut TestAppContext) {
    let settings = Settings::new();
    let mine = project_titled("Mine", "Mine.");
    let theirs = project_titled("Theirs", "Theirs.");
    let fresh = project_titled("Fresh", "Fresh.");
    let gone = settings.0.path().join("gone");
    recent::write(
        &settings.list_file(),
        &list_of(&[
            (fresh.path(), "Fresh"),
            (theirs.path(), "Theirs"),
            (&gone, "Gone"),
        ]),
    )
    .unwrap();
    let other = open(cx, session(theirs.path()), &settings, ThemeName::SlateDark).await;
    let win = open(cx, session(mine.path()), &settings, ThemeName::SlateDark).await;
    let row_of = |cx: &mut TestAppContext, title: &str| {
        after_close_project(cx, &win)
            .iter()
            .position(|row| row.as_ref().is_some_and(|(_, label, _)| label == title))
            .map(|at| at + 3)
            .unwrap_or_else(|| panic!("{title} is listed"))
    };
    // Open elsewhere: that window comes forward.
    open_story_menu(cx, &win);
    let at = row_of(cx, "Theirs");
    crate::support::click(cx, &win, ("menu-row", at));
    wait(cx, 10);
    assert_eq!(cx.update(|cx| cx.active_window()), Some(other.handle));
    assert_eq!(windows(cx).len(), 2);
    // Gone: the dialog over this window, which keeps its project.
    open_story_menu(cx, &win);
    let at = row_of(cx, "Gone");
    crate::support::click(cx, &win, ("menu-row", at));
    wait(cx, 10);
    let title = win
        .view
        .read_with(cx, |main, _| main.notice().map(|n| n.title.clone()));
    assert_eq!(title.as_deref(), Some(shown::NOT_FOUND_TITLE));
    assert_eq!(folder_of(cx, &win).as_deref(), Some(mine.path()));
    crate::support::press(cx, &win, "escape");
    // Not open: a window of its own.
    open_story_menu(cx, &win);
    let at = row_of(cx, "Fresh");
    crate::support::click(cx, &win, ("menu-row", at));
    wait(cx, 10);
    let new = new_window(cx, &[&other, &win]).expect("a window of its own");
    assert_eq!(folder_of(cx, &new).as_deref(), Some(fresh.path()));
    assert_eq!(folder_of(cx, &win).as_deref(), Some(mine.path()));
}
