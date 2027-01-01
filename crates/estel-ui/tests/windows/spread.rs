//! A change that holds for every window reaches every window: the Global
//! Defaults (and the switch of the command line they release) and the list
//! of projects opened lately.

use estel_io::recent;
use estel_io::settings::{Key, ThemeKey, Toolbar, Value};
use estel_ui::settings_state::Scope;
use estel_ui::theme::ThemeName;
use estel_workspace::WorkspaceSession;
use gpui_kit::TestAppContext;

use crate::{Settings, Win, choose, close, draw, open, press, project_titled, session, wait, with};

/// What the other window shows when the change comes.
#[derive(Debug, Clone, Copy)]
enum Other {
    Launcher,
    Project,
    /// The story holds its own value of the key.
    Overridden,
    SettingsOnGlobal,
    SettingsOnStory,
}

/// The new Global Default of each key, and a story's own value of it.
fn values(key: Key) -> (Value, Value) {
    match key {
        Key::Theme => (
            Value::Theme(ThemeKey::WarmLight),
            Value::Theme(ThemeKey::SepiaDark),
        ),
        Key::ProseFont => (
            Value::Font("Inter".into()),
            Value::Font("JetBrains Mono".into()),
        ),
        Key::AutosaveDelay => (Value::Number(7.0), Value::Number(3.0)),
        Key::FormattingToolbar => (
            Value::Toolbar(Toolbar::Off),
            Value::Toolbar(Toolbar::Bubble),
        ),
        _ => unreachable!(),
    }
}

pub(crate) fn change(cx: &mut TestAppContext, win: &Win, scope: Scope, key: Key, value: Value) {
    with(cx, win, |window, cx| {
        win.view.update(cx, |main, cx| {
            main.change_setting(scope, key, value, window, cx)
        });
    });
    wait(cx, 10);
}

/// The number the Settings window's field of `key` shows, while it is open.
fn field(cx: &mut TestAppContext, win: &Win, key: Key) -> Option<String> {
    win.view.read_with(cx, |main, cx| {
        let panel = main.settings_panel()?;
        let field = panel.fields.iter().find(|(each, _)| *each == key)?;
        Some(field.1.read(cx).value().to_string())
    })
}

/// A Global Default changed in one window holds in every other, unless that
/// window's story holds its own value; it releases the theme the command
/// line named; an open Settings window shows it.
#[gpui_kit::test]
async fn a_global_default_reaches_every_window(cx: &mut TestAppContext) {
    let keys = [
        Key::Theme,
        Key::ProseFont,
        Key::AutosaveDelay,
        Key::FormattingToolbar,
    ];
    let others = [
        Other::Launcher,
        Other::Project,
        Other::Overridden,
        Other::SettingsOnGlobal,
        Other::SettingsOnStory,
    ];
    for key in keys {
        for other in others {
            let case = format!("{key:?} with the other window {other:?}");
            let settings = Settings::new();
            let first = project_titled("First", "Alpha.");
            let second = project_titled("Second", "Beta.");
            let (global, own) = values(key);
            let changer = open(cx, session(first.path()), &settings, ThemeName::SlateDark).await;
            let session_b = match other {
                Other::Launcher => WorkspaceSession::empty(),
                _ => session(second.path()),
            };
            let b = open(cx, session_b, &settings, ThemeName::SlateDark).await;
            if let Other::Overridden = other {
                change(cx, &b, Scope::Story, key, own.clone());
            }
            if let Other::SettingsOnGlobal | Other::SettingsOnStory = other {
                press(cx, &b, "ctrl-,");
                wait(cx, 300);
            }
            if let Other::SettingsOnStory = other {
                crate::support::click(cx, &b, "settings-scope-story");
                wait(cx, 10);
            }
            change(cx, &changer, Scope::Global, key, global.clone());
            draw(cx, &b);
            let expected = match other {
                Other::Overridden => own.clone(),
                _ => global.clone(),
            };
            let held = b
                .view
                .read_with(cx, |main, cx| main.effective_settings(cx).get(key));
            assert_eq!(held, expected, "{case}: the value in effect");
            let in_changer = changer
                .view
                .read_with(cx, |main, cx| main.effective_settings(cx).get(key));
            assert_eq!(in_changer, global, "{case}: the changing window");
            if let (Other::SettingsOnGlobal | Other::SettingsOnStory, Value::Number(number)) =
                (other, &global)
            {
                assert_eq!(
                    field(cx, &b, key),
                    Some(key.format(*number)),
                    "{case}: the open Settings window's field"
                );
            }
        }
    }
}

/// The titles of the list as the file holds it.
fn titles_on_disk(settings: &Settings) -> Vec<String> {
    recent::read(&settings.list_file())
        .into_iter()
        .map(|entry| entry.title)
        .collect()
}

/// The titles of the Launcher's rows, as the window shows them.
fn titles_shown(cx: &mut TestAppContext, win: &Win) -> Vec<String> {
    (0usize..)
        .map_while(|at| crate::support::label(cx, win, ("launcher-recent", at)))
        .collect()
}

/// What changes the list of projects opened lately.
#[derive(Debug, Clone, Copy)]
enum Change {
    Opened,
    Closed,
    Removed,
    /// Removed while the other window shows the card of that entry.
    RemovedWhileShown,
}

/// A window that writes the list gives every other window the list as
/// written.
#[gpui_kit::test]
async fn the_recent_list_as_written_reaches_every_window(cx: &mut TestAppContext) {
    for change in [
        Change::Opened,
        Change::Closed,
        Change::Removed,
        Change::RemovedWhileShown,
    ] {
        let settings = Settings::new();
        let first = project_titled("First", "Alpha.");
        let second = project_titled("Second", "Beta.");
        let gone = settings.0.path().join("gone");
        let list = recent::touched(Vec::new(), &gone, "Gone", None, "t".into());
        recent::write(&settings.list_file(), &list).unwrap();
        let writing = open(cx, session(first.path()), &settings, ThemeName::SlateDark).await;
        let launcher = open(
            cx,
            WorkspaceSession::empty(),
            &settings,
            ThemeName::SlateDark,
        )
        .await;
        let watcher = open(
            cx,
            WorkspaceSession::empty(),
            &settings,
            ThemeName::SlateDark,
        )
        .await;
        let at = recent::read(&settings.list_file())
            .iter()
            .position(|e| e.path == gone)
            .unwrap();
        if let Change::RemovedWhileShown = change {
            crate::support::click(cx, &watcher, ("launcher-recent", at));
            assert!(
                crate::support::shows(cx, &watcher, "launcher-card"),
                "the other window shows the entry's card"
            );
        }
        match change {
            Change::Opened => choose(cx, &launcher, second.path()),
            Change::Closed => assert!(close(cx, &writing)),
            Change::Removed | Change::RemovedWhileShown => {
                crate::support::click(cx, &launcher, ("launcher-recent", at));
                crate::support::click(cx, &launcher, "launcher-card-remove");
            }
        }
        wait(cx, 10);
        draw(cx, &watcher);
        let on_disk = titles_on_disk(&settings);
        assert_eq!(
            titles_shown(cx, &watcher),
            on_disk,
            "{change:?}: the window that wrote nothing shows the list as written"
        );
        assert!(
            !crate::support::shows(cx, &watcher, "launcher-card"),
            "{change:?}: no card of an entry that left the list"
        );
    }
}
