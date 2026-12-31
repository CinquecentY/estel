//! Zen hides the status bar, so a failed save shows its words as a toast:
//! once when a save fails in Zen, once when Zen begins while one stands,
//! never again for each timed try, and never outside Zen.

use estel_workspace::RETRY_EVERY;
use gpui_kit::base::ToastTransitionStatus;

use super::*;

/// Makes the three scenes refuse to be replaced, or lets them be again:
/// read-only on Windows, their folder elsewhere.
fn refuse(win: &Win, on: bool) {
    let folder = win.folder.join("manuscript/One");
    #[cfg(windows)]
    for name in ["a.md", "b.md", "c.md"] {
        let file = folder.join(name);
        let mut permissions = std::fs::metadata(&file).unwrap().permissions();
        permissions.set_readonly(on);
        std::fs::set_permissions(&file, permissions).unwrap();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if on { 0o555 } else { 0o755 };
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode)).unwrap();
    }
}

/// Lets every write asked for end and the window take its answers.
fn settle(cx: &mut TestAppContext, win: &Win) {
    win.view
        .read_with(cx, |main, cx| main.session().read(cx).wait_for_writes());
    wait(cx, win, 100);
}

fn toast(cx: &mut TestAppContext, win: &Win) -> Option<String> {
    win.view
        .read_with(cx, |main, cx| main.overlays.toast.read(cx).state().text())
}

/// Sends the toast that is up away, as its close does.
fn let_toast_go(cx: &mut TestAppContext, win: &Win) {
    win.view.update(cx, |main, cx| {
        main.overlays
            .toast
            .update(cx, |toast, cx| toast.dismiss(cx))
    });
    assert_eq!(status(cx, win), Some(ToastTransitionStatus::Ending));
}

fn status(cx: &mut TestAppContext, win: &Win) -> Option<ToastTransitionStatus> {
    win.view
        .read_with(cx, |main, cx| main.overlays.toast.read(cx).state().status())
}

#[gpui_kit::test]
async fn a_failed_save_in_zen_shows_its_words_once_per_failure(cx: &mut TestAppContext) {
    let win = open(cx, Setup::default()).await;
    focus_page(cx, &win);
    refuse(&win, true);
    // Outside Zen the status bar says it; no toast.
    type_in(cx, &win, "Word ");
    save(cx, &win);
    settle(cx, &win);
    assert_eq!(toast(cx, &win), None, "outside Zen, no toast");
    // Zen begins while the failure stands: once.
    press(cx, &win, "f11");
    wait(cx, &win, 100);
    assert!(in_zen(cx, &win));
    assert_eq!(toast(cx, &win).as_deref(), Some("Couldn’t save · Retry"));
    let_toast_go(cx, &win);
    // The timed tries fail again: still one failure, no new toast.
    wait(cx, &win, RETRY_EVERY.as_millis() as u64);
    settle(cx, &win);
    assert_ne!(
        status(cx, &win),
        Some(ToastTransitionStatus::Starting),
        "a timed try shows nothing"
    );
    // It lands, then a new failure in Zen: once.
    refuse(&win, false);
    wait(cx, &win, RETRY_EVERY.as_millis() as u64);
    settle(cx, &win);
    refuse(&win, true);
    type_in(cx, &win, "More ");
    save(cx, &win);
    settle(cx, &win);
    assert_eq!(toast(cx, &win).as_deref(), Some("Couldn’t save · Retry"));
    refuse(&win, false);
    save(cx, &win);
    settle(cx, &win);
}
