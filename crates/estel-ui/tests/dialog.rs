//! The dialog shown when a folder does not open: the approved texts, Cancel
//! and Choose Another…, the focus kept inside, `Esc` and Cancel closing only
//! the dialog, and a chosen folder opening in the same window.

use std::path::{Path, PathBuf};

use estel_io::project::OpenError;
use estel_ui::theme::ThemeName;
use estel_ui::{MainWindow, Notice, open_notice_window};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, AppContext, Entity, TestAppContext};

struct Opened {
    handle: AnyWindowHandle,
    view: Entity<MainWindow>,
}

async fn open(cx: &mut TestAppContext, notice: Notice) -> Opened {
    cx.update(estel_ui::prepare_app);
    let (handle, view) = cx
        .update(|cx| open_notice_window(cx, ThemeName::SlateDark, notice))
        .await
        .expect("the window opens");
    cx.run_until_parked();
    draw(cx, handle);
    Opened { handle, view }
}

fn draw(cx: &mut TestAppContext, handle: AnyWindowHandle) {
    let _ = cx.update_window(handle, |_, window, cx| window.render_frame(cx));
}

fn not_found(path: &Path) -> Notice {
    Notice::of(&OpenError::NotFound {
        path: path.to_path_buf(),
    })
}

fn project() -> tempfile::TempDir {
    let folder = tempfile::tempdir().expect("a folder");
    estel_io::project::write_plain_project(folder.path(), "Iron Road", &[("a.md", "Words.\n")])
        .expect("a project");
    folder
}

fn label_of(cx: &mut TestAppContext, handle: AnyWindowHandle, id: &str) -> Option<String> {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window
            .try_find(id.to_owned())
            .and_then(|found| found.label().map(|label| label.to_string()))
    })
    .expect("the window is open")
}

fn focused_button(cx: &mut TestAppContext, opened: &Opened) -> Option<&'static str> {
    let focus = opened
        .view
        .read_with(cx, |window, _| window.overlays.dialog.clone());
    cx.update_window(opened.handle, |_, window, _| {
        if focus.cancel.is_focused(window) {
            Some("cancel")
        } else if focus.primary.is_focused(window) {
            Some("primary")
        } else {
            None
        }
    })
    .expect("the window is open")
}

fn is_open(cx: &mut TestAppContext, handle: AnyWindowHandle) -> bool {
    cx.update_window(handle, |_, _, _| ()).is_ok()
}

fn press(cx: &mut TestAppContext, handle: AnyWindowHandle, key: &str) {
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press(key, cx);
    });
    cx.run_until_parked();
}

fn click(cx: &mut TestAppContext, handle: AnyWindowHandle, id: &'static str) {
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
async fn each_failure_shows_its_approved_texts_with_cancel_and_choose_another(
    cx: &mut TestAppContext,
) {
    let path = PathBuf::from("stories").join("Iron Road");
    let cases = [
        OpenError::NotFound { path: path.clone() },
        OpenError::NotProject { path: path.clone() },
        OpenError::AlreadyOpen { path: path.clone() },
        OpenError::Damaged {
            file: path.join(".story/manifest.yaml"),
            reason: "x".into(),
        },
        OpenError::Unwritable {
            path: path.clone(),
            source: std::io::Error::other("x"),
        },
    ];
    for error in cases {
        let notice = Notice::of(&error);
        let opened = open(cx, notice.clone()).await;
        assert_eq!(
            label_of(cx, opened.handle, "dialog-title").as_deref(),
            Some(notice.title.as_str())
        );
        assert_eq!(
            label_of(cx, opened.handle, "dialog-body").as_deref(),
            Some(notice.body.as_str())
        );
        assert_eq!(
            label_of(cx, opened.handle, "dialog-cancel").as_deref(),
            Some("Cancel")
        );
        assert_eq!(
            label_of(cx, opened.handle, "dialog-primary").as_deref(),
            Some("Choose Another…")
        );
        assert_eq!(focused_button(cx, &opened), Some("primary"));
        // Cancel stands left of the primary button, both at the right.
        let (cancel, primary, dialog) = cx
            .update_window(opened.handle, |_, window, _| {
                (
                    window.find("dialog-cancel").bounds(),
                    window.find("dialog-primary").bounds(),
                    window.find("dialog").bounds(),
                )
            })
            .expect("open");
        assert!(cancel.origin.x < primary.origin.x);
        assert_eq!(f32::from(dialog.size.width), 420.0);
        assert_eq!(f32::from(primary.size.height), 28.0);
        let _ = cx.update_window(opened.handle, |_, window, _| window.remove_window());
    }
}

#[gpui_kit::test]
async fn tab_keeps_the_focus_on_the_two_buttons(cx: &mut TestAppContext) {
    let opened = open(cx, not_found(Path::new("nowhere"))).await;
    let mut seen = Vec::new();
    for _ in 0..4 {
        press(cx, opened.handle, "tab");
        seen.push(focused_button(cx, &opened));
    }
    assert!(
        seen.iter().all(Option::is_some),
        "the focus stays inside: {seen:?}"
    );
    assert!(seen.contains(&Some("cancel")) && seen.contains(&Some("primary")));
}

/// The dialog is gone and the window shows the launcher behind it.
fn only_the_dialog_went(cx: &mut TestAppContext, opened: &Opened) {
    assert!(is_open(cx, opened.handle));
    assert!(
        opened
            .view
            .read_with(cx, |window, _| window.notice().is_none())
    );
    assert!(label_of(cx, opened.handle, "dialog-title").is_none());
    assert_eq!(
        label_of(cx, opened.handle, "launcher-new-project").as_deref(),
        Some("New Project")
    );
}

#[gpui_kit::test]
async fn escape_closes_only_the_dialog(cx: &mut TestAppContext) {
    let opened = open(cx, not_found(Path::new("nowhere"))).await;
    press(cx, opened.handle, "escape");
    only_the_dialog_went(cx, &opened);
}

#[gpui_kit::test]
async fn cancel_closes_only_the_dialog(cx: &mut TestAppContext) {
    let opened = open(cx, not_found(Path::new("nowhere"))).await;
    click(cx, opened.handle, "dialog-cancel");
    only_the_dialog_went(cx, &opened);
}

#[gpui_kit::test]
async fn a_chosen_project_opens_in_the_same_window(cx: &mut TestAppContext) {
    let folder = project();
    let opened = open(cx, not_found(Path::new("nowhere"))).await;
    click(cx, opened.handle, "dialog-primary");
    assert!(cx.did_prompt_for_paths());
    let chosen = folder.path().to_path_buf();
    cx.simulate_path_prompt_response(move |_| Some(vec![chosen]));
    cx.run_until_parked();
    draw(cx, opened.handle);
    assert!(is_open(cx, opened.handle));
    let (notice, folder_open) = opened.view.read_with(cx, |window, cx| {
        (
            window.notice().cloned(),
            window.session().read(cx).folder().is_some(),
        )
    });
    assert_eq!(notice, None);
    assert!(folder_open);
    assert!(label_of(cx, opened.handle, "dialog-title").is_none());
    let found = cx
        .update_window(opened.handle, |_, window, _| {
            window.try_find("title-bar-story").is_some()
        })
        .expect("open");
    assert!(found, "the title bar shows the story's title");
    let _ = cx.update_window(opened.handle, |_, window, _| window.remove_window());
}

#[gpui_kit::test]
async fn a_chosen_folder_that_fails_too_shows_its_own_texts(cx: &mut TestAppContext) {
    let loose = tempfile::tempdir().expect("a folder");
    let opened = open(cx, not_found(Path::new("nowhere"))).await;
    click(cx, opened.handle, "dialog-primary");
    let chosen = loose.path().to_path_buf();
    cx.simulate_path_prompt_response(move |_| Some(vec![chosen]));
    cx.run_until_parked();
    assert_eq!(
        label_of(cx, opened.handle, "dialog-title").as_deref(),
        Some("This folder isn’t an Estel project")
    );
    assert!(
        std::fs::read_dir(loose.path())
            .expect("a folder")
            .next()
            .is_none()
    );
}

#[gpui_kit::test]
async fn a_cancelled_choice_leaves_the_dialog_as_it_was(cx: &mut TestAppContext) {
    let opened = open(cx, not_found(Path::new("nowhere"))).await;
    click(cx, opened.handle, "dialog-primary");
    cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
    assert_eq!(
        label_of(cx, opened.handle, "dialog-title").as_deref(),
        Some("Folder not found")
    );
    assert!(is_open(cx, opened.handle));
}

#[gpui_kit::test]
async fn a_second_press_while_the_folder_dialog_is_open_asks_nothing_more(cx: &mut TestAppContext) {
    let opened = open(cx, not_found(Path::new("nowhere"))).await;
    click(cx, opened.handle, "dialog-primary");
    click(cx, opened.handle, "dialog-primary");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
    assert!(
        !cx.did_prompt_for_paths(),
        "only one folder dialog was asked for"
    );
    // Once it is answered, the button asks again.
    click(cx, opened.handle, "dialog-primary");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
}
