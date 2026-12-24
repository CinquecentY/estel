use estel_ui::theme::{ActiveTheme, ThemeName};
use estel_ui::{MainWindow, Options, SaveAll, SetTheme, open_main_window};
use estel_workspace::WorkspaceSession;
use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{AnyWindowHandle, AppContext, Entity, TestAppContext};

async fn open(
    cx: &mut TestAppContext,
    theme: ThemeName,
    session: WorkspaceSession,
) -> (AnyWindowHandle, Entity<MainWindow>) {
    cx.update(gpui_kit::init);
    cx.update(|cx| open_main_window(cx, theme, session))
        .await
        .expect("the main window opens")
}

fn running_theme(cx: &TestAppContext) -> ThemeName {
    cx.read_global(|active: &ActiveTheme, _| active.0.name())
}

fn throwaway_folder(files: &[(&str, &str)]) -> tempfile::TempDir {
    let folder = tempfile::tempdir().expect("a temporary folder");
    for (name, text) in files {
        std::fs::write(folder.path().join(name), text).expect("a file");
    }
    folder
}

#[gpui_kit::test]
async fn the_window_shows_nothing_but_the_theme(cx: &mut TestAppContext) {
    let (handle, _) = open(cx, ThemeName::SlateDark, WorkspaceSession::empty()).await;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.elements().is_empty(), "the window shows nothing yet");
    })
    .expect("the window is open");
}

#[gpui_kit::test]
async fn a_start_without_an_argument_is_slate_dark(cx: &mut TestAppContext) {
    let options = Options::parse([]);
    open(cx, options.theme, WorkspaceSession::empty()).await;
    assert_eq!(running_theme(cx), ThemeName::SlateDark);
}

#[gpui_kit::test]
async fn a_theme_argument_chooses_the_theme(cx: &mut TestAppContext) {
    let options = Options::parse(["--theme=warm-light".to_owned()]);
    open(cx, options.theme, WorkspaceSession::empty()).await;
    assert_eq!(running_theme(cx), ThemeName::WarmLight);
}

#[gpui_kit::test]
async fn the_theme_action_switches_the_running_theme(cx: &mut TestAppContext) {
    let (handle, _) = open(cx, ThemeName::SlateDark, WorkspaceSession::empty()).await;
    for theme in [
        ThemeName::WarmLight,
        ThemeName::SepiaDark,
        ThemeName::SlateDark,
    ] {
        cx.dispatch_action(handle, SetTheme(theme));
        assert_eq!(running_theme(cx), theme);
    }
}

#[gpui_kit::test]
async fn the_window_holds_the_scenes_of_the_folder_it_was_given(cx: &mut TestAppContext) {
    let folder = throwaway_folder(&[
        ("b.md", "Second.\n"),
        ("a.md", "First.\n"),
        ("notes.txt", "not a scene\n"),
    ]);
    let (session, skipped) = WorkspaceSession::open_folder(folder.path()).expect("a folder");
    assert!(skipped.is_empty());
    let (_, view) = open(cx, ThemeName::SlateDark, session).await;
    let held = view.read_with(cx, |window, _| window.session().store().ids().len());
    assert_eq!(held, 2);
}

#[gpui_kit::test]
async fn the_save_action_writes_every_open_scene_through_the_save_path(cx: &mut TestAppContext) {
    let folder = throwaway_folder(&[("a.md", "---\r\nid: a\r\n---\r\nOne __bold__ word.\r\n")]);
    let (session, _) = WorkspaceSession::open_folder(folder.path()).expect("a folder");
    let (handle, _) = open(cx, ThemeName::SlateDark, session).await;
    cx.dispatch_action(handle, SaveAll);
    let saved = std::fs::read_to_string(folder.path().join("a.md")).expect("the file");
    assert_eq!(saved, "---\nid: a\n---\n\nOne __bold__ word.\n");
    let leftovers: Vec<_> = std::fs::read_dir(folder.path())
        .expect("the folder")
        .collect();
    assert_eq!(leftovers.len(), 1);
}
