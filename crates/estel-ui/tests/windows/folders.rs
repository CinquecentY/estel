//! Which window has a folder. One place answers: the window that holds it
//! comes forward and nothing opens; a folder no window holds opens, in the
//! asking window when it shows the Launcher and in a new window when it
//! holds a project; a folder that does not open shows its dialog over the
//! asking window, which keeps what it holds.

use std::path::{Path, PathBuf};

use estel_io::recent;
use estel_ui::shown_text as shown;
use estel_ui::theme::ThemeName;
use estel_workspace::WorkspaceSession;
use gpui_kit::{AnyWindowHandle, AppContext, TestAppContext};

use crate::{
    Settings, Win, choose, draw, folder_of, new_window, open, press, project_titled, session,
    support, wait, windows,
};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Asker {
    Launcher,
    Project,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Folder {
    /// The folder of the asking window's own project.
    This,
    /// The folder another window holds.
    Other,
    /// The same, spelled another way.
    OtherSpelledAnotherWay,
    NotOpen,
    /// Held by a lock no window of this program has.
    HeldElsewhere,
    Missing,
    NotAProject,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    OpenProjectFolder,
    LauncherRow,
    NewProject,
}

#[derive(Debug, Clone, PartialEq)]
enum Expect {
    /// Nothing changes and nothing shows.
    Nothing,
    /// The other window comes forward; nothing opens.
    Forward,
    /// The folder opens in the asking window.
    Here,
    /// The folder opens in a new window, in front.
    NewWindow,
    /// This dialog shows over the asking window.
    Dialog(&'static str),
    /// The Launcher's "Folder not found" card shows.
    Card,
}

fn expected(asker: Asker, folder: Folder, way: Way) -> Expect {
    match (folder, way) {
        (Folder::This, _) => Expect::Nothing,
        (Folder::Other | Folder::OtherSpelledAnotherWay, _) => Expect::Forward,
        (Folder::NotOpen, _) if asker == Asker::Launcher => Expect::Here,
        (Folder::NotOpen, _) => Expect::NewWindow,
        (Folder::HeldElsewhere, _) => Expect::Dialog(shown::ALREADY_OPEN_TITLE),
        (Folder::Missing, Way::LauncherRow) => Expect::Card,
        (Folder::Missing, _) => Expect::Dialog(shown::NOT_FOUND_TITLE),
        (Folder::NotAProject, _) => Expect::Dialog(shown::NOT_PROJECT_TITLE),
    }
}

/// Every row of the table that can happen: the Launcher has no folder of
/// its own and the only Launcher rows are its own; a new project is never
/// open anywhere.
fn rows() -> Vec<(Asker, Folder, Way)> {
    let mut rows = Vec::new();
    for asker in [Asker::Launcher, Asker::Project] {
        for folder in [
            Folder::This,
            Folder::Other,
            Folder::OtherSpelledAnotherWay,
            Folder::NotOpen,
            Folder::HeldElsewhere,
            Folder::Missing,
            Folder::NotAProject,
        ] {
            for way in [Way::OpenProjectFolder, Way::LauncherRow, Way::NewProject] {
                let possible = !(asker == Asker::Launcher && folder == Folder::This)
                    && !(way == Way::LauncherRow && asker != Asker::Launcher)
                    && !(way == Way::NewProject && folder != Folder::NotOpen);
                if possible {
                    rows.push((asker, folder, way));
                }
            }
        }
    }
    rows
}

fn same(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn active(cx: &mut TestAppContext) -> Option<AnyWindowHandle> {
    cx.update(|cx| cx.active_window())
}

fn notice_title(cx: &mut TestAppContext, win: &Win) -> Option<String> {
    win.view
        .read_with(cx, |main, _| main.notice().map(|n| n.title.clone()))
}

fn bounds(cx: &mut TestAppContext, win: &Win) -> gpui_kit::Bounds<gpui_kit::Pixels> {
    cx.update_window(win.handle, |_, window, _| window.bounds())
        .unwrap()
}

#[gpui_kit::test]
async fn one_place_answers_which_window_has_a_folder(cx: &mut TestAppContext) {
    for (asker_kind, folder_kind, way) in rows() {
        let case = format!("{asker_kind:?} asks for {folder_kind:?} by {way:?}");
        let settings = Settings::new();
        let parent = tempfile::tempdir().unwrap();
        std::fs::write(
            settings.config_file(),
            format!(
                "last_parent_folder: '{}'\n",
                parent.path().display().to_string().replace('\'', "''")
            ),
        )
        .unwrap();
        let mine = project_titled("Mine", "Mine.");
        let theirs = project_titled("Theirs", "Theirs.");
        let fresh = project_titled("Fresh", "Fresh.");
        let held = project_titled("Held", "Held.");
        let plain = tempfile::tempdir().unwrap();
        let missing = settings.0.path().join("gone");
        // Another spelling of the other window's folder.
        std::fs::create_dir(theirs.path().join("x")).unwrap();
        let spelled = theirs.path().join("x").join("..");
        let target: PathBuf = match folder_kind {
            Folder::This => mine.path().to_path_buf(),
            Folder::Other => theirs.path().to_path_buf(),
            Folder::OtherSpelledAnotherWay => spelled.clone(),
            Folder::NotOpen => fresh.path().to_path_buf(),
            Folder::HeldElsewhere => held.path().to_path_buf(),
            Folder::Missing => missing.clone(),
            Folder::NotAProject => plain.path().to_path_buf(),
        };
        let list = recent::touched(Vec::new(), &target, "Target", None, "t".into());
        recent::write(&settings.list_file(), &list).unwrap();
        let _holder = (folder_kind == Folder::HeldElsewhere).then(|| session(held.path()));
        let other = open(cx, session(theirs.path()), &settings, ThemeName::SlateDark).await;
        let asker_session = match asker_kind {
            Asker::Launcher => WorkspaceSession::empty(),
            Asker::Project => session(mine.path()),
        };
        let asker = open(cx, asker_session, &settings, ThemeName::SlateDark).await;
        let before = windows(cx).len();
        let asker_folder = folder_of(cx, &asker);
        let asker_bounds = bounds(cx, &asker);
        let new_root = parent.path().join("Brand New");
        match way {
            Way::OpenProjectFolder => choose(cx, &asker, &target),
            Way::LauncherRow => {
                let at = recent::read(&settings.list_file())
                    .iter()
                    .position(|entry| same(&entry.path, &target))
                    .unwrap_or_else(|| panic!("{case}: the row is listed"));
                support::click(cx, &asker, ("launcher-recent", at));
                wait(cx, 50);
            }
            Way::NewProject => {
                press(cx, &asker, "ctrl-n");
                support::with(cx, &asker, |window, cx| {
                    use gpui_kit::test::TestWindowExt;
                    window.input("Brand New", cx)
                });
                support::click(cx, &asker, "new-project-create");
                wait(cx, 50);
            }
        }
        let target = if way == Way::NewProject {
            new_root.clone()
        } else {
            target
        };
        let after = windows(cx).len();
        let shown_here = notice_title(cx, &asker);
        let shown_there = notice_title(cx, &other);
        match expected(asker_kind, folder_kind, way) {
            Expect::Nothing => {
                assert_eq!(after, before, "{case}: no window opens");
                assert_eq!(
                    folder_of(cx, &asker),
                    asker_folder,
                    "{case}: the asker keeps its project"
                );
                assert_eq!(shown_here, None, "{case}: nothing shows");
            }
            Expect::Forward => {
                assert_eq!(after, before, "{case}: no window opens");
                assert_eq!(
                    active(cx),
                    Some(other.handle),
                    "{case}: the other window comes forward"
                );
                assert_eq!(
                    folder_of(cx, &asker),
                    asker_folder,
                    "{case}: the asker keeps what it holds"
                );
                assert_eq!(
                    (shown_here, shown_there),
                    (None, None),
                    "{case}: nothing shows"
                );
            }
            Expect::Here => {
                assert_eq!(after, before, "{case}: no window opens");
                let now = folder_of(cx, &asker)
                    .unwrap_or_else(|| panic!("{case}: the asker holds the project"));
                assert!(same(&now, &target), "{case}: it opens in the asker");
            }
            Expect::NewWindow => {
                assert_eq!(after, before + 1, "{case}: one window opens");
                let new = new_window(cx, &[&other, &asker])
                    .unwrap_or_else(|| panic!("{case}: a new window"));
                draw(cx, &new);
                let now = folder_of(cx, &new)
                    .unwrap_or_else(|| panic!("{case}: the new window holds the project"));
                assert!(
                    same(&now, &target),
                    "{case}: it opens in the new window: {now:?} for {target:?}"
                );
                assert_eq!(
                    folder_of(cx, &asker),
                    asker_folder,
                    "{case}: the asker keeps its project"
                );
                assert_eq!(
                    active(cx),
                    Some(new.handle),
                    "{case}: the new window is in front"
                );
                let placed = bounds(cx, &new);
                assert_eq!(placed.size, asker_bounds.size, "{case}: the asker's size");
                assert_eq!(
                    placed.origin,
                    asker_bounds.origin + gpui_kit::point(gpui_kit::px(24.0), gpui_kit::px(24.0)),
                    "{case}: 24 px right of and below the asker"
                );
            }
            Expect::Dialog(title) => {
                assert_eq!(after, before, "{case}: no window opens");
                assert_eq!(
                    shown_here.as_deref(),
                    Some(title),
                    "{case}: the dialog over the asker"
                );
                assert_eq!(
                    folder_of(cx, &asker),
                    asker_folder,
                    "{case}: the asker keeps what it holds"
                );
            }
            Expect::Card => {
                assert_eq!(after, before, "{case}: no window opens");
                assert!(
                    support::shows(cx, &asker, "launcher-card"),
                    "{case}: the card shows"
                );
            }
        }
        for win in windows(cx) {
            assert!(crate::close(cx, &win), "{case}: every window closes after");
        }
        cx.run_until_parked();
    }
}
