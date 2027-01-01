//! The system's title of each window: the story's title and the program's
//! name for a project window, the program's name for the Launcher, kept up
//! as a project opens in a window and closes back to the Launcher.

use estel_ui::theme::ThemeName;
use estel_workspace::WorkspaceSession;
use gpui_kit::{TestAppContext, VisualTestContext};

use crate::{Settings, Win, choose, open, press, project_titled, session, type_text, wait};

fn title(cx: &mut TestAppContext, win: &Win) -> Option<String> {
    VisualTestContext::from_window(win.handle, cx).window_title()
}

#[gpui_kit::test]
async fn each_window_is_named_for_the_taskbar_by_what_it_shows(cx: &mut TestAppContext) {
    let settings = Settings::new();
    let iron = project_titled("Iron", "Iron words.");
    let glass = project_titled("Glass", "Glass words.");
    let story = open(cx, session(iron.path()), &settings, ThemeName::SlateDark).await;
    assert_eq!(title(cx, &story).as_deref(), Some("Iron – Estel"));
    let launcher = open(
        cx,
        WorkspaceSession::empty(),
        &settings,
        ThemeName::SlateDark,
    )
    .await;
    assert_eq!(title(cx, &launcher).as_deref(), Some("Estel"));
    // A project opened in the Launcher's window, then closed back to it.
    choose(cx, &launcher, glass.path());
    assert_eq!(title(cx, &launcher).as_deref(), Some("Glass – Estel"));
    press(cx, &launcher, "ctrl-shift-p");
    type_text(cx, &launcher, "Close Project");
    press(cx, &launcher, "enter");
    wait(cx, 50);
    assert_eq!(title(cx, &launcher).as_deref(), Some("Estel"));
    assert_eq!(title(cx, &story).as_deref(), Some("Iron – Estel"));
}
