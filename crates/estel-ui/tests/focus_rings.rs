//! Where the focus ring shows when a floating surface opens and while `Tab`
//! walks it: the recovery window and the prompt about unsaved scenes.

mod support;

use std::path::Path;

use estel_io::journal::{Entry, PENDING, recovery_dir};
use estel_ui::theme::ThemeName;
use estel_workspace::WorkspaceSession;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{TestAppContext, VisualTestContext};
use support::{Win, first_text, label, open, press, project, refuse_writes, shows, with};

const ONE: (&str, &str) = (
    "a.md",
    "---\nid: scn_0000000a\ntitle: The Arrival\n---\n\nAlpha.\n",
);

fn leave_pending(root: &Path) {
    let mut entry = Entry::new(
        "scn_0000000a",
        "manuscript/Chapter/a.md",
        "---\nid: scn_0000000a\ntitle: The Arrival\n---\n\nAlpha. More.\n".to_owned(),
        String::new(),
    );
    entry.written_at = "2026-12-29T18:51:00Z".to_owned();
    let folder = recovery_dir(root).join(PENDING);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(entry.pending_name(1)), entry.to_json()).unwrap();
}

/// Which stop of the recovery window has the focus, by name.
fn stop(cx: &mut TestAppContext, win: &Win) -> &'static str {
    with(cx, win, |window, cx| {
        let main = win.view.read(cx);
        let focus = &main.recovery.as_ref().expect("the window").focus;
        [
            ("list", &focus.list),
            ("restore", &focus.restore),
            ("discard", &focus.discard),
            ("close", &focus.close),
        ]
        .into_iter()
        .find(|(_, handle)| handle.is_focused(window))
        .map_or("elsewhere", |(name, _)| name)
    })
}

#[gpui_kit::test]
async fn every_tab_stop_of_the_recovery_window_shows_its_ring(cx: &mut TestAppContext) {
    let dir = project(&[ONE]);
    leave_pending(dir.path());
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let win = open(cx, session, ThemeName::SlateDark).await;
    assert_eq!(stop(cx, &win), "list");
    assert!(!shows(cx, &win, "focus-ring"), "no ring before a key");
    let mut walked = Vec::new();
    for key in ["tab"; 8].into_iter().chain(["shift-tab"; 8]) {
        press(cx, &win, key);
        let at = stop(cx, &win);
        assert!(shows(cx, &win, "focus-ring"), "{key} to {at}: no ring");
        walked.push(at);
    }
    assert_eq!(
        walked,
        [
            "restore", "discard", "close", "list", "restore", "discard", "close", "list", "close",
            "discard", "restore", "list", "close", "discard", "restore", "list"
        ]
    );
}

#[gpui_kit::test]
async fn the_save_prompt_opens_without_a_ring_even_after_a_key(cx: &mut TestAppContext) {
    let dir = project(&[ONE]);
    let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    let win = open(cx, session, ThemeName::SlateDark).await;
    with(cx, &win, |window, cx| window.input("Kept ", cx));
    let Some(_refusing) = refuse_writes(&dir.path().join("manuscript/Chapter/a.md")) else {
        return;
    };
    // The last input was a key.
    press(cx, &win, "left right");
    assert!(!VisualTestContext::from_window(win.handle, cx).simulate_close());
    cx.run_until_parked();
    assert_eq!(
        label(cx, &win, "dialog-title").as_deref(),
        Some("Estel couldn’t save 1 file.")
    );
    assert!(!shows(cx, &win, "focus-ring"), "no ring at open");
    // A key that moves the focus shows it.
    press(cx, &win, "tab");
    assert!(shows(cx, &win, "focus-ring"));
    press(cx, &win, "escape");
}

#[gpui_kit::test]
async fn enter_or_space_on_the_recovery_windows_close_closes_it_once(cx: &mut TestAppContext) {
    for key in ["enter", "space"] {
        let dir = project(&[ONE]);
        leave_pending(dir.path());
        let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
        let win = open(cx, session, ThemeName::SlateDark).await;
        let before = first_text(cx, &win);
        press(cx, &win, "tab tab tab");
        assert_eq!(stop(cx, &win), "close", "{key}");
        press(cx, &win, key);
        let open = win.view.read_with(cx, |main, _| main.recovery.is_some());
        assert!(!open, "{key}: the recovery window closed");
        assert_eq!(
            first_text(cx, &win),
            before,
            "{key}: nothing reached the page"
        );
    }
}
