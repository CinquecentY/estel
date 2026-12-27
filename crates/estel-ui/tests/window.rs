use estel_core::edit::{Point, Selection, splice};
use estel_ui::prose::typography::ParagraphStyle;
use estel_ui::theme::{ActiveTheme, ThemeName};
use estel_ui::{MainWindow, Options, SaveAll, SetTheme, open_main_window, prepare_app};
use estel_workspace::{DocSelection, Intent, Stamp, WorkspaceSession};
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
    let held = view.read_with(cx, |window, cx| {
        window.session().read(cx).store().ids().len()
    });
    assert_eq!(held, 2);
}

#[gpui_kit::test]
async fn the_save_action_writes_nothing_when_nothing_changed(cx: &mut TestAppContext) {
    let original = "---\r\nid: a\r\n---\r\nOne __bold__ word.\r\n";
    let folder = throwaway_folder(&[("a.md", original)]);
    let (session, _) = WorkspaceSession::open_folder(folder.path()).expect("a folder");
    let (handle, _) = open(cx, ThemeName::SlateDark, session).await;
    cx.dispatch_action(handle, SaveAll);
    let saved = std::fs::read_to_string(folder.path().join("a.md")).expect("the file");
    assert_eq!(saved, original);
}

/// Puts `text` at the end of the first block of the first scene, as the
/// session takes an edit from the page.
fn type_at_end_of_first_scene(cx: &mut TestAppContext, view: &Entity<MainWindow>, text: &str) {
    let (doc, edit) = view.read_with(cx, |window, cx| {
        let session = window.session().read(cx);
        let doc = session.store().ids()[0];
        let blocks = &session.store().get(doc).expect("a scene").doc.blocks;
        let end = Point {
            index: 0,
            byte: blocks[0].text().len(),
        };
        (
            doc,
            splice(blocks, Selection::caret(end), text, None).expect("an edit"),
        )
    });
    view.update(cx, |window, cx| {
        window.session().update(cx, |session, cx| {
            let before = DocSelection {
                doc,
                anchor: edit.head,
                head: edit.head,
            };
            let stamp = Stamp {
                origin: None,
                now: std::time::Instant::now(),
            };
            session
                .apply_edit(doc, edit, Intent::Atomic, before, stamp, cx)
                .expect("the edit applies");
        });
    });
}

#[gpui_kit::test]
async fn the_save_action_writes_a_changed_scene_through_the_save_path(cx: &mut TestAppContext) {
    let folder = throwaway_folder(&[
        ("a.md", "---\r\nid: a\r\n---\r\nOne __bold__ word.\r\n"),
        ("b.md", "Untouched.\r\n"),
    ]);
    let (session, _) = WorkspaceSession::open_folder(folder.path()).expect("a folder");
    let (handle, view) = open(cx, ThemeName::SlateDark, session).await;
    type_at_end_of_first_scene(cx, &view, "!");
    cx.dispatch_action(handle, SaveAll);
    let saved = std::fs::read_to_string(folder.path().join("a.md")).expect("the file");
    assert_eq!(saved, "---\nid: a\n---\n\nOne **bold** word.!\n");
    // The other scene was not changed and is not written.
    let other = std::fs::read(folder.path().join("b.md")).expect("the file");
    assert_eq!(other, b"Untouched.\r\n");
    let leftovers: Vec<_> = std::fs::read_dir(folder.path())
        .expect("the folder")
        .collect();
    assert_eq!(leftovers.len(), 2);
}

#[cfg(not(feature = "driver"))]
const DRIVER_CHORDS: &str =
    "ctrl-shift-f1 ctrl-shift-f2 ctrl-shift-f3 ctrl-shift-f4 ctrl-shift-f5 ctrl-shift-f6";

/// The scenes of a folder as `(name, bytes)`, in name order.
#[cfg(not(feature = "driver"))]
fn folder_files(folder: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .expect("the folder")
        .map(|entry| {
            let path = entry.expect("an entry").path();
            let name = path
                .file_name()
                .expect("a name")
                .to_string_lossy()
                .into_owned();
            (name, std::fs::read(&path).expect("a file"))
        })
        .collect();
    files.sort();
    files
}

#[cfg(not(feature = "driver"))]
#[gpui_kit::test]
async fn the_chords_of_the_driver_build_do_nothing_in_the_program_people_use(
    cx: &mut TestAppContext,
) {
    // Text a save would change: Windows line endings and another bold style.
    let original = "One word.\r\n\r\n\r\nNext.\r\n";
    let folder = throwaway_folder(&[("a.md", original)]);
    let before = folder_files(folder.path());
    let (session, _) = WorkspaceSession::open_folder(folder.path()).expect("a folder");

    cx.update(prepare_app);
    let (handle, view) = cx
        .update(|cx| open_main_window(cx, ThemeName::SlateDark, session))
        .await
        .expect("the main window opens");
    cx.simulate_keystrokes(handle, DRIVER_CHORDS);

    assert_eq!(running_theme(cx), ThemeName::SlateDark);
    let style = view.read_with(cx, |window, cx| window.prose().read(cx).style());
    assert_eq!(style, ParagraphStyle::WebSerialBlock);
    assert_eq!(folder_files(folder.path()), before);
}

#[cfg(feature = "driver")]
#[gpui_kit::test]
async fn the_chords_of_the_driver_build_choose_the_theme_and_save(cx: &mut TestAppContext) {
    let original = "One word.\r\n\r\n\r\nNext.\r\n";
    let folder = throwaway_folder(&[("a.md", original)]);
    let (session, _) = WorkspaceSession::open_folder(folder.path()).expect("a folder");

    cx.update(prepare_app);
    let (handle, view) = cx
        .update(|cx| open_main_window(cx, ThemeName::SlateDark, session))
        .await
        .expect("the main window opens");
    let style =
        |cx: &TestAppContext| view.read_with(cx, |window, cx| window.prose().read(cx).style());
    cx.simulate_keystrokes(handle, "ctrl-shift-f6");
    assert_eq!(style(cx), ParagraphStyle::BookIndent);
    cx.simulate_keystrokes(handle, "ctrl-shift-f5");
    assert_eq!(style(cx), ParagraphStyle::WebSerialBlock);
    cx.simulate_keystrokes(handle, "ctrl-shift-f2");
    assert_eq!(running_theme(cx), ThemeName::WarmLight);
    cx.simulate_keystrokes(handle, "ctrl-shift-f3");
    assert_eq!(running_theme(cx), ThemeName::SepiaDark);
    cx.simulate_keystrokes(handle, "ctrl-shift-f1");
    assert_eq!(running_theme(cx), ThemeName::SlateDark);
    // Nothing was edited: the save chord leaves the file as it was read.
    cx.simulate_keystrokes(handle, "ctrl-shift-f4");
    let saved = std::fs::read(folder.path().join("a.md")).expect("the file");
    assert_eq!(saved, original.as_bytes());
    // After an edit the same chord writes the scene, with line ends as LF.
    type_at_end_of_first_scene(cx, &view, "!");
    cx.simulate_keystrokes(handle, "ctrl-shift-f4");
    let saved = std::fs::read_to_string(folder.path().join("a.md")).expect("the file");
    assert_eq!(saved, "One word.!\n\nNext.\n");
}
