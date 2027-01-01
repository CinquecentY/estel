//! One window's close, whatever else is open: the close button and Close
//! Project write that window's project and let go of it, and touch nothing
//! of any other window.

use std::collections::BTreeMap;
use std::path::Path;

use estel_io::recent;
use estel_ui::theme::ThemeName;
use estel_workspace::WorkspaceSession;
use gpui_kit::{AppContext, TestAppContext};

use crate::quit::words_kept;
use crate::support::refuse_writes;
use crate::{Settings, close, open, press, project_titled, session, type_text, wait, windows};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    CloseButton,
    CloseProject,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Other {
    None,
    Launcher,
    ProjectClean,
    ProjectDirty,
    ProjectShowingItsPrompt,
    SettingsOpen,
}

/// Every file of a folder, by its path, with its bytes.
fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut all = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(folder) = stack.pop() {
        for entry in std::fs::read_dir(&folder).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let name = path.strip_prefix(root).unwrap().display().to_string();
                all.insert(name, std::fs::read(&path).unwrap_or_default());
            }
        }
    }
    all
}

#[gpui_kit::test]
async fn one_window_s_close_touches_nothing_of_another(cx: &mut TestAppContext) {
    for way in [Way::CloseButton, Way::CloseProject] {
        for other_kind in [
            Other::None,
            Other::Launcher,
            Other::ProjectClean,
            Other::ProjectDirty,
            Other::ProjectShowingItsPrompt,
            Other::SettingsOpen,
        ] {
            let case = format!("{way:?} with {other_kind:?}");
            let settings = Settings::new();
            let mine = project_titled("Mine", "Mine.");
            let theirs = project_titled("Theirs", "Theirs.");
            let other = match other_kind {
                Other::None => None,
                Other::Launcher => Some(
                    open(
                        cx,
                        WorkspaceSession::empty(),
                        &settings,
                        ThemeName::SlateDark,
                    )
                    .await,
                ),
                _ => Some(open(cx, session(theirs.path()), &settings, ThemeName::SlateDark).await),
            };
            let mut _refusing = None;
            if let Some(other) = &other {
                match other_kind {
                    Other::ProjectDirty => type_text(cx, other, "Unsaved "),
                    Other::ProjectShowingItsPrompt => {
                        type_text(cx, other, "Asked ");
                        let scene = theirs.path().join("manuscript/Chapter/a.md");
                        let Some(refusing) = refuse_writes(&scene) else {
                            return;
                        };
                        _refusing = Some(refusing);
                        assert!(!close(cx, other), "{case}: the other window asks");
                    }
                    Other::SettingsOpen => {
                        press(cx, other, "ctrl-,");
                        wait(cx, 300);
                    }
                    _ => {}
                }
            }
            let win = open(cx, session(mine.path()), &settings, ThemeName::SlateDark).await;
            type_text(cx, &win, "Typed ");
            let theirs_before = files(theirs.path());
            let entry = |settings: &Settings, folder: &Path| {
                recent::read(&settings.list_file()).into_iter().find(|e| {
                    std::fs::canonicalize(&e.path).ok() == std::fs::canonicalize(folder).ok()
                })
            };
            let their_entry = entry(&settings, theirs.path());
            let shown_before = other.as_ref().map(|other| {
                other.view.read_with(cx, |main, cx| {
                    (
                        main.session().read(cx).folder().map(Path::to_path_buf),
                        main.save_prompt.is_some(),
                        main.settings_panel().is_some_and(|p| !p.is_closing()),
                    )
                })
            });
            match way {
                Way::CloseButton => assert!(close(cx, &win), "{case}: the window closes"),
                Way::CloseProject => crate::support::close_project(cx, &win),
            }
            wait(cx, 10);
            // This window's project: written and let go of.
            let writing = crate::quit::Writing::of(mine, win.clone(), vec!["Typed"]);
            assert!(
                writing.dir.path().join(".story/workspace.json").is_file(),
                "{case}"
            );
            let mine_entry = entry(&settings, writing.dir.path()).expect("its entry");
            assert_eq!(
                mine_entry.word_count,
                Some(2),
                "{case}: its entry took its count"
            );
            words_kept(&writing, true, &case);
            // The other window: as it was.
            assert_eq!(
                files(theirs.path()),
                theirs_before,
                "{case}: the other project's files"
            );
            assert_eq!(
                entry(&settings, theirs.path()),
                their_entry,
                "{case}: the other entry"
            );
            if let Some(other) = &other {
                let shown_after = other.view.read_with(cx, |main, cx| {
                    (
                        main.session().read(cx).folder().map(Path::to_path_buf),
                        main.save_prompt.is_some(),
                        main.settings_panel().is_some_and(|p| !p.is_closing()),
                    )
                });
                assert_eq!(
                    Some(shown_after),
                    shown_before,
                    "{case}: the other window shows the same"
                );
            }
            drop(_refusing);
            for each in windows(cx) {
                crate::support::with(cx, &each, |_, _| {});
                let _ = each.view.update(cx, |main, _| main.save_prompt.take());
                close(cx, &each);
                if crate::is_open(cx, &each) {
                    cx.update_window(each.handle, |_, window, _| window.remove_window())
                        .unwrap();
                }
            }
            cx.run_until_parked();
        }
    }
}
