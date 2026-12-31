//! The recent list is shared by every window: whatever one window writes,
//! another window's later write keeps it, and a list that cannot be read is
//! never written over.

use estel_io::recent::{self, RecentProject};
use estel_ui::theme::ThemeName;
use estel_workspace::WorkspaceSession;
use gpui_kit::TestAppContext;

use crate::{Settings, choose, close, open, project_titled, session, type_text, wait};

fn entry(path: &std::path::Path, title: &str, words: u64) -> RecentProject {
    RecentProject {
        path: path.to_path_buf(),
        title: title.into(),
        time: "2026-12-30T10:00:00Z".into(),
        word_count: Some(words),
        backdrop: None,
        extra: Default::default(),
    }
}

/// What the Launcher window writes after the project window has closed.
#[derive(Debug, Clone, Copy)]
enum Later {
    OpensAProject,
    RemovesAnEntry,
}

/// A project window closes and writes its entry; then a Launcher window
/// that read the list before writes it. The closed project's count stays,
/// and the Launcher's own change is there too.
#[gpui_kit::test]
async fn a_later_write_keeps_what_another_window_wrote(cx: &mut TestAppContext) {
    for later in [Later::OpensAProject, Later::RemovesAnEntry] {
        let settings = Settings::new();
        let glass = project_titled("Glass", "Alpha.");
        let iron = project_titled("Iron", "Iron words.");
        let gone = settings.0.path().join("gone");
        recent::write(
            &settings.list_file(),
            &[
                entry(glass.path(), "Glass", 1),
                entry(&gone, "Gone", 9),
                entry(iron.path(), "Iron", 2),
            ],
        )
        .unwrap();
        let writing = open(cx, session(glass.path()), &settings, ThemeName::SlateDark).await;
        let launcher = open(
            cx,
            WorkspaceSession::empty(),
            &settings,
            ThemeName::SlateDark,
        )
        .await;
        type_text(cx, &writing, "two three four ");
        assert!(close(cx, &writing), "{later:?}: the clean window closes");
        match later {
            Later::OpensAProject => choose(cx, &launcher, iron.path()),
            Later::RemovesAnEntry => {
                let at = recent::read(&settings.list_file())
                    .iter()
                    .position(|e| e.path == gone)
                    .unwrap();
                crate::support::click(cx, &launcher, ("launcher-recent", at));
                crate::support::click(cx, &launcher, "launcher-card-remove");
            }
        }
        wait(cx, 50);
        let list = recent::read(&settings.list_file());
        let glass_entry = list.iter().find(|e| e.path == glass.path());
        assert_eq!(
            glass_entry.and_then(|e| e.word_count),
            Some(4),
            "{later:?}: the closed window's count stays"
        );
        match later {
            Later::OpensAProject => assert_eq!(list[0].path, iron.path(), "{later:?}"),
            Later::RemovesAnEntry => {
                assert!(list.iter().all(|e| e.path != gone), "{later:?}")
            }
        }
    }
}

/// Every way a window writes the list leaves a list that cannot be read
/// byte for byte as it was.
#[gpui_kit::test]
async fn no_window_writes_over_a_list_that_cannot_be_read(cx: &mut TestAppContext) {
    #[derive(Debug, Clone, Copy)]
    enum Way {
        OpensWithAProject,
        OpensFromTheLauncher,
        Closes,
    }
    for way in [
        Way::OpensWithAProject,
        Way::OpensFromTheLauncher,
        Way::Closes,
    ] {
        let settings = Settings::new();
        let glass = project_titled("Glass", "Alpha.");
        let damaged = b"[{\"path\": not json".to_vec();
        std::fs::write(settings.list_file(), &damaged).unwrap();
        match way {
            Way::OpensWithAProject => {
                open(cx, session(glass.path()), &settings, ThemeName::SlateDark).await;
            }
            Way::OpensFromTheLauncher => {
                let launcher = open(
                    cx,
                    WorkspaceSession::empty(),
                    &settings,
                    ThemeName::SlateDark,
                )
                .await;
                choose(cx, &launcher, glass.path());
            }
            Way::Closes => {
                let win = open(cx, session(glass.path()), &settings, ThemeName::SlateDark).await;
                close(cx, &win);
            }
        }
        assert_eq!(
            std::fs::read(settings.list_file()).unwrap(),
            damaged,
            "{way:?}"
        );
    }
}

/// A Global Default that could not be written holds for the run in every
/// window: a later write by another window keeps it, and writes it too.
#[gpui_kit::test]
async fn a_default_that_could_not_be_written_holds_through_another_window_s_write(
    cx: &mut TestAppContext,
) {
    use estel_io::settings::{Key, Toolbar, Value};
    use estel_ui::settings_state::Scope;

    let settings = Settings::new();
    std::fs::write(settings.config_file(), "first_launch_completed: true\n").unwrap();
    let glass = project_titled("Glass", "Alpha.");
    let iron = project_titled("Iron", "Iron words.");
    let first = open(cx, session(glass.path()), &settings, ThemeName::SlateDark).await;
    let second = open(cx, session(iron.path()), &settings, ThemeName::SlateDark).await;
    let font = Value::Font("JetBrains Mono".into());
    let toolbar = Value::Toolbar(Toolbar::Off);
    let Some(refusing) = crate::support::refuse_writes(&settings.config_file()) else {
        return;
    };
    crate::spread::change(cx, &first, Scope::Global, Key::ProseFont, font.clone());
    drop(refusing);
    crate::spread::change(
        cx,
        &second,
        Scope::Global,
        Key::FormattingToolbar,
        toolbar.clone(),
    );
    for (name, win) in [("first", &first), ("second", &second)] {
        let held = win.view.read_with(cx, |main, cx| {
            let now = main.effective_settings(cx);
            (now.get(Key::ProseFont), now.get(Key::FormattingToolbar))
        });
        assert_eq!(held, (font.clone(), toolbar.clone()), "the {name} window");
    }
    let written = std::fs::read_to_string(settings.config_file()).unwrap();
    assert!(written.contains("JetBrains Mono"), "{written}");
}
