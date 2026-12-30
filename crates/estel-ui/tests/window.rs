mod support;

use estel_core::edit::{Point, Selection, splice};
use estel_ui::prose::typography::ParagraphStyle;
use estel_ui::theme::{ActiveTheme, ThemeName};
use estel_ui::{
    MainWindow, Notice, Options, SaveAll, SetTheme, open_main_window, open_notice_window,
    prepare_app,
};
use estel_workspace::{DocSelection, Intent, Stamp, WorkspaceSession};
use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{AnyWindowHandle, AppContext, Entity, TestAppContext, VisualTestContext};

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

/// A project of one chapter holding `files`, in a new throwaway folder.
fn throwaway_project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let folder = tempfile::tempdir().expect("a temporary folder");
    estel_io::project::write_plain_project(folder.path(), "Test", files).expect("a project");
    folder
}

/// The file of the scene `name` in a project of [`throwaway_project`].
fn scene_file(folder: &tempfile::TempDir, name: &str) -> std::path::PathBuf {
    folder.path().join("manuscript").join("Chapter").join(name)
}

fn open_project(folder: &tempfile::TempDir) -> WorkspaceSession {
    let (session, skipped) = WorkspaceSession::open_project(folder.path()).expect("a project");
    assert!(skipped.is_empty());
    session
}

#[gpui_kit::test]
async fn a_window_without_a_project_shows_the_title_bar_and_nothing_else(cx: &mut TestAppContext) {
    let (handle, _) = open(cx, ThemeName::SlateDark, WorkspaceSession::empty()).await;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let elements = window.elements();
        assert!(!elements.is_empty(), "the bar is there");
        for element in elements {
            let path = element.path();
            assert!(
                path.contains(&"title-bar".into())
                    || path.contains(&"window-content".into())
                    || path.contains(&"frame-counter".into())
                    || path.contains(&"probe".into()),
                "only the bar, the empty content and, in a driver build, the frame counter \
                 and the probe: {path:?}"
            );
        }
        assert!(window.try_find("prose-editor").is_none());
        assert!(
            window.try_find("title-bar-story").is_none(),
            "no title without a story"
        );
    })
    .expect("the window is open");
}

#[gpui_kit::test]
async fn a_start_without_an_argument_is_slate_dark(cx: &mut TestAppContext) {
    let options = Options::parse([]);
    open(
        cx,
        options.theme.unwrap_or_default(),
        WorkspaceSession::empty(),
    )
    .await;
    assert_eq!(running_theme(cx), ThemeName::SlateDark);
}

#[gpui_kit::test]
async fn a_theme_argument_chooses_the_theme(cx: &mut TestAppContext) {
    let options = Options::parse(["--theme=warm-light".to_owned()]);
    open(
        cx,
        options.theme.unwrap_or_default(),
        WorkspaceSession::empty(),
    )
    .await;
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
    let folder = throwaway_project(&[
        ("b.md", "Second.\n"),
        ("a.md", "First.\n"),
        ("notes.txt", "not a scene\n"),
    ]);
    let session = open_project(&folder);
    let (_, view) = open(cx, ThemeName::SlateDark, session).await;
    let held = view.read_with(cx, |window, cx| {
        window.session().read(cx).store().ids().len()
    });
    assert_eq!(held, 2);
}

#[gpui_kit::test]
async fn the_save_action_writes_nothing_when_nothing_changed(cx: &mut TestAppContext) {
    let original = "---\r\nid: a\r\n---\r\nOne __bold__ word.\r\n";
    let folder = throwaway_project(&[("a.md", original)]);
    let session = open_project(&folder);
    let (handle, _) = open(cx, ThemeName::SlateDark, session).await;
    cx.dispatch_action(handle, SaveAll);
    let saved = std::fs::read_to_string(scene_file(&folder, "a.md")).expect("the file");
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
    let folder = throwaway_project(&[
        ("a.md", "---\r\nid: a\r\n---\r\nOne __bold__ word.\r\n"),
        ("b.md", "Untouched.\r\n"),
    ]);
    let session = open_project(&folder);
    let (handle, view) = open(cx, ThemeName::SlateDark, session).await;
    type_at_end_of_first_scene(cx, &view, "!");
    cx.dispatch_action(handle, SaveAll);
    support::settle_saves(cx, &view);
    let saved = std::fs::read_to_string(scene_file(&folder, "a.md")).expect("the file");
    assert_eq!(saved, "---\nid: a\n---\n\nOne **bold** word.!\n");
    // The other scene was not changed and is not written.
    let other = std::fs::read(scene_file(&folder, "b.md")).expect("the file");
    assert_eq!(other, b"Untouched.\r\n");
    let leftovers: Vec<_> = std::fs::read_dir(scene_file(&folder, ""))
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
    let folder = throwaway_project(&[("a.md", original)]);
    let before = folder_files(&scene_file(&folder, ""));
    let session = open_project(&folder);

    cx.update(prepare_app);
    let (handle, view) = cx
        .update(|cx| open_main_window(cx, ThemeName::SlateDark, session))
        .await
        .expect("the main window opens");
    cx.simulate_keystrokes(handle, DRIVER_CHORDS);

    assert_eq!(running_theme(cx), ThemeName::SlateDark);
    let style = view.read_with(cx, |window, cx| window.prose().read(cx).style());
    assert_eq!(style, ParagraphStyle::WebSerialBlock);
    assert_eq!(folder_files(&scene_file(&folder, "")), before);
}

#[cfg(feature = "driver")]
#[gpui_kit::test]
async fn the_chords_of_the_driver_build_choose_the_theme_and_save(cx: &mut TestAppContext) {
    let original = "One word.\r\n\r\n\r\nNext.\r\n";
    let folder = throwaway_project(&[("a.md", original)]);
    let session = open_project(&folder);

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
    support::settle_saves(cx, &view);
    let saved = std::fs::read(scene_file(&folder, "a.md")).expect("the file");
    assert_eq!(saved, original.as_bytes());
    // After an edit the same chord writes the scene, with line ends as LF.
    type_at_end_of_first_scene(cx, &view, "!");
    cx.simulate_keystrokes(handle, "ctrl-shift-f4");
    support::settle_saves(cx, &view);
    let saved = std::fs::read_to_string(scene_file(&folder, "a.md")).expect("the file");
    assert!(
        saved.starts_with("---\nid: scn_"),
        "a first edited save adds the id"
    );
    assert!(saved.ends_with("---\n\nOne word.!\n\nNext.\n"), "{saved}");
}

/// Every file under `root` but the lock, with its bytes.
fn tree(root: &std::path::Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn walk(
        root: &std::path::Path,
        dir: &std::path::Path,
        into: &mut std::collections::BTreeMap<String, Vec<u8>>,
    ) {
        for entry in std::fs::read_dir(dir).expect("a folder") {
            let path = entry.expect("an entry").path();
            let name = path
                .strip_prefix(root)
                .expect("inside")
                .to_string_lossy()
                .replace('\\', "/");
            if path.is_dir() {
                into.insert(name.clone() + "/", Vec::new());
                walk(root, &path, into);
            } else if name != ".story/.lock" {
                into.insert(name, std::fs::read(&path).expect("a file"));
            }
        }
    }
    let mut files = std::collections::BTreeMap::new();
    walk(root, root, &mut files);
    files
}

#[gpui_kit::test]
async fn the_save_key_writes_at_once_before_the_pause_ends(cx: &mut TestAppContext) {
    let folder = throwaway_project(&[("a.md", "---\nid: a\n---\n\nOne.\n")]);
    let session = open_project(&folder);
    cx.update(prepare_app);
    let (handle, view) = cx
        .update(|cx| open_main_window(cx, ThemeName::SlateDark, session))
        .await
        .expect("the main window opens");
    type_at_end_of_first_scene(cx, &view, "!");
    cx.simulate_keystrokes(handle, "ctrl-s");
    support::settle_saves(cx, &view);
    let saved = std::fs::read_to_string(scene_file(&folder, "a.md")).expect("the file");
    assert_eq!(saved, "---\nid: a\n---\n\nOne.!\n");
}

#[gpui_kit::test]
async fn a_changed_scene_is_saved_after_a_pause_of_two_seconds(cx: &mut TestAppContext) {
    let folder = throwaway_project(&[("a.md", "---\nid: a\n---\n\nOne.\n"), ("b.md", "Two.\r\n")]);
    let (_, view) = open(cx, ThemeName::SlateDark, open_project(&folder)).await;
    assert!(view.read_with(cx, |window, _| window.autosave().is_some()));
    type_at_end_of_first_scene(cx, &view, "!");
    let read = || std::fs::read_to_string(scene_file(&folder, "a.md")).expect("the file");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(1900));
    cx.run_until_parked();
    assert_eq!(read(), "---\nid: a\n---\n\nOne.\n");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(200));
    cx.run_until_parked();
    support::settle_saves(cx, &view);
    assert_eq!(read(), "---\nid: a\n---\n\nOne.!\n");
    assert_eq!(
        std::fs::read(scene_file(&folder, "b.md")).expect("the file"),
        b"Two.\r\n",
        "an unedited scene is never written"
    );
}

#[gpui_kit::test]
async fn closing_writes_the_text_and_the_page_then_lets_go_of_the_lock(cx: &mut TestAppContext) {
    let long = format!(
        "---\nid: b\n---\n\n{}",
        "A paragraph of the second scene.\n\n".repeat(400)
    );
    let folder = throwaway_project(&[
        ("a.md", "---\nid: a\n---\n\nOne.\n\nTwo words here.\n"),
        ("b.md", &long),
    ]);
    let (handle, view) = open(cx, ThemeName::SlateDark, open_project(&folder)).await;
    assert!(folder.path().join(".story/.lock").exists());
    type_at_end_of_first_scene(cx, &view, "!");
    // The caret goes to the second block of the first scene.
    view.update(cx, |window, cx| {
        window.prose().update(cx, |prose, cx| {
            let session = window.session().read(cx);
            let doc = session.store().ids()[0];
            let mut page = prose.page_state(cx);
            page.caret = Some((doc, 9, 12));
            page.scroll = Some((session.store().ids()[1], 400.0));
            prose.restore_page(page, cx);
        });
    });
    let closed = VisualTestContext::from_window(handle, cx).simulate_close();
    assert!(closed);
    assert_eq!(
        std::fs::read_to_string(scene_file(&folder, "a.md")).expect("the file"),
        "---\nid: a\n---\n\nOne.!\n\nTwo words here.\n"
    );
    let session_file =
        std::fs::read_to_string(folder.path().join(".story/workspace.json")).expect("written");
    assert!(session_file.contains("\"anchor\": 9"), "{session_file}");
    assert!(
        !folder.path().join(".story/.lock").exists(),
        "the lock is gone"
    );

    // Opening again puts the caret back.
    let (_, again) = open(cx, ThemeName::SlateDark, open_project(&folder)).await;
    let page = again.read_with(cx, |window, cx| window.prose().read(cx).page_state(cx));
    let ids = again.read_with(cx, |window, cx| {
        window.session().read(cx).store().ids().to_vec()
    });
    assert_eq!(page.caret, Some((ids[0], 9, 12)));
    assert_eq!(page.scroll, Some((ids[1], 400.0)));
}

#[gpui_kit::test]
async fn a_close_that_cannot_save_keeps_the_lock_until_the_window_really_closes(
    cx: &mut TestAppContext,
) {
    let folder = throwaway_project(&[("a.md", "---\nid: a\n---\n\nOne.\n")]);
    let (handle, view) = open(cx, ThemeName::SlateDark, open_project(&folder)).await;
    type_at_end_of_first_scene(cx, &view, "!");
    let path = scene_file(&folder, "a.md");
    std::fs::remove_file(&path).expect("the file");
    std::fs::create_dir(&path).expect("a folder in its place");
    assert!(!VisualTestContext::from_window(handle, cx).simulate_close());
    assert!(folder.path().join(".story/.lock").exists(), "still open");
    let prompt = |cx: &mut TestAppContext| {
        view.read_with(cx, |main, _| {
            main.save_prompt
                .as_ref()
                .map(|prompt| (prompt.failed, prompt.then.clone()))
        })
    };
    let asked = prompt(cx);
    assert_eq!(asked, Some((1, estel_ui::save_guard::AfterSave::Close)));
    // A second request while the prompt asks does nothing: the same prompt,
    // with the focus where it was.
    assert!(!VisualTestContext::from_window(handle, cx).simulate_close());
    assert!(folder.path().join(".story/.lock").exists(), "still open");
    assert_eq!(prompt(cx), asked);
    let primary_focused = cx
        .update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            view.read(cx).overlays.dialog.primary.is_focused(window)
        })
        .unwrap();
    assert!(primary_focused, "the focus stays on Retry Save");
    // `Close Anyway`.
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("dialog-middle", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(!folder.path().join(".story/.lock").exists());
    // Once closed, nothing writes to the project any more, also when the
    // way is clear again and the program quits.
    std::fs::remove_dir(&path).expect("the folder");
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(5));
    cx.run_until_parked();
    cx.quit();
    assert!(!path.exists(), "no write after the project was closed");
}

async fn notice_for(cx: &mut TestAppContext, folder: &std::path::Path) -> Notice {
    let error = match WorkspaceSession::open_project(folder) {
        Ok(_) => panic!("{} must not open", folder.display()),
        Err(error) => error,
    };
    let notice = Notice::of(&error);
    cx.update(gpui_kit::init);
    let (_, view) = cx
        .update(|cx| open_notice_window(cx, ThemeName::SlateDark, notice.clone()))
        .await
        .expect("the window opens");
    let shown = view.read_with(cx, |window, _| window.notice().cloned());
    assert_eq!(shown.as_ref(), Some(&notice));
    notice
}

#[gpui_kit::test]
async fn a_folder_that_is_no_project_is_named_and_left_exactly_as_it_was(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    let folder = dir.path().join("Loose Pages");
    std::fs::create_dir_all(folder.join(".git")).expect("a folder");
    std::fs::write(folder.join(".git/HEAD"), "ref: refs/heads/main\n").expect("a file");
    std::fs::write(folder.join("a.md"), "Some words.\n").expect("a file");
    let before = tree(&folder);
    let notice = notice_for(cx, &folder).await;
    assert_eq!(notice.title, "This folder isn’t an Estel project");
    assert_eq!(
        notice.body,
        "“Loose Pages” has no story in it. Start a new project, or choose another folder."
    );
    assert_eq!(tree(&folder), before);
}

#[gpui_kit::test]
async fn a_project_open_in_another_window_is_refused_and_left_as_it_was(cx: &mut TestAppContext) {
    let folder = throwaway_project(&[("a.md", "One.\n")]);
    let first = open_project(&folder);
    let before = tree(folder.path());
    let notice = notice_for(cx, folder.path()).await;
    assert_eq!(notice.title, "This project is already open");
    assert!(notice.body.ends_with("” is open in another Estel window."));
    assert_eq!(tree(folder.path()), before);
    drop(first);
}

#[gpui_kit::test]
async fn a_damaged_reading_order_is_named_and_its_file_left_untouched(cx: &mut TestAppContext) {
    let folder = throwaway_project(&[("a.md", "One.\n")]);
    std::fs::write(
        folder.path().join(".story/manifest.yaml"),
        "title: [broken\n",
    )
    .expect("a file");
    let before = tree(folder.path());
    let notice = notice_for(cx, folder.path()).await;
    assert_eq!(notice.title, "This story can’t be opened");
    assert_eq!(
        notice.body,
        "Its reading order can’t be read. The file .story/manifest.yaml was left untouched."
    );
    assert_eq!(tree(folder.path()), before);
}

#[gpui_kit::test]
async fn a_folder_that_is_not_there_is_named_and_not_made(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    let missing = dir.path().join("gone");
    let notice = notice_for(cx, &missing).await;
    assert_eq!(notice.title, "Folder not found");
    assert_eq!(notice.body, missing.display().to_string());
    assert!(!missing.exists());
}

#[gpui_kit::test]
async fn reopening_shows_what_is_on_disk(cx: &mut TestAppContext) {
    let folder = throwaway_project(&[("a.md", "---\nid: a\n---\n\nOne.\n")]);
    drop(open_project(&folder));
    std::fs::write(
        scene_file(&folder, "a.md"),
        "---\nid: a\n---\n\nChanged outside.\n",
    )
    .expect("a file");
    let (_, view) = open(cx, ThemeName::SlateDark, open_project(&folder)).await;
    let text = view.read_with(cx, |window, cx| {
        let session = window.session().read(cx);
        let doc = session.store().ids()[0];
        session.store().get(doc).expect("open").doc.blocks[0]
            .text()
            .to_owned()
    });
    assert_eq!(text, "Changed outside.");
}

#[gpui_kit::test]
async fn quitting_without_closing_the_window_still_closes_the_project_cleanly(
    cx: &mut TestAppContext,
) {
    let folder = throwaway_project(&[("a.md", "---\nid: a\n---\n\nOne.\n")]);
    let (_, view) = open(cx, ThemeName::SlateDark, open_project(&folder)).await;
    type_at_end_of_first_scene(cx, &view, "!");
    cx.quit();
    assert_eq!(
        std::fs::read_to_string(scene_file(&folder, "a.md")).expect("the file"),
        "---\nid: a\n---\n\nOne.!\n"
    );
    assert!(folder.path().join(".story/workspace.json").exists());
    assert!(!folder.path().join(".story/.lock").exists());
}

#[cfg(feature = "driver")]
#[gpui_kit::test]
async fn the_driver_reads_the_frames_drawn_and_the_blinks(cx: &mut TestAppContext) {
    let folder = throwaway_project(&[("a.md", "One.\n")]);
    let (handle, _) = open(cx, ThemeName::SlateDark, open_project(&folder)).await;
    let value = |cx: &mut TestAppContext| {
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window
                .find("frame-counter")
                .value()
                .map(str::to_owned)
                .expect("the counter has a value")
        })
        .expect("the window is open")
    };
    let first = value(cx);
    assert!(
        first.starts_with("frames ") && first.contains("; blinks "),
        "{first}"
    );
    assert_ne!(value(cx), first, "a frame later the count has grown");
}
