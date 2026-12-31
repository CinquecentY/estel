//! The cue when the system refuses to bring a window forward: after
//! 150 ms without the focus the window asks for attention, and a toast in
//! the asking window, or the system's notification after another start
//! (Linux only), names the story. When the focus works nothing shows.

use estel_ui::second_launch::CUE_AFTER;
use estel_ui::shown_text as shown;
use gpui_kit::TestAppContext;

use crate::{
    Settings, activate, hand_over, open_project, project_titled, refuse_focus, toast, wait, with,
};

#[derive(Debug, Clone, Copy, PartialEq)]
enum From {
    AnotherWindow,
    SecondLaunch,
}

#[gpui_kit::test]
async fn the_cue_shows_only_when_the_focus_is_refused_and_only_after_150_ms(
    cx: &mut TestAppContext,
) {
    let just_before = CUE_AFTER.as_millis() as u64 - 1;
    for from in [From::AnotherWindow, From::SecondLaunch] {
        for refused in [false, true] {
            let case = format!("{from:?}, focus refused: {refused}");
            let settings = Settings::new();
            let glass = project_titled("Glass", "Glass words.");
            let iron = project_titled("Iron", "Iron words.");
            let asker = open_project(cx, glass.path(), &settings).await;
            let target = open_project(cx, iron.path(), &settings).await;
            activate(cx, &asker);
            let before = cx.shown_system_notifications().len();
            match from {
                From::AnotherWindow => {
                    let folder = iron.path().to_path_buf();
                    with(cx, &asker, |window, cx| {
                        asker
                            .view
                            .update(cx, |main, cx| main.open_chosen(folder, window, cx));
                    });
                    cx.run_until_parked();
                }
                From::SecondLaunch => {
                    assert_eq!(hand_over(cx, Some(iron.path())), Some(true), "{case}");
                }
            }
            assert_eq!(
                crate::active(cx),
                Some(target.handle),
                "{case}: asked forward"
            );
            if refused {
                refuse_focus(cx, target.handle);
            }
            wait(cx, just_before);
            assert_eq!(toast(cx, &asker), None, "{case}: nothing before 150 ms");
            assert_eq!(cx.shown_system_notifications().len(), before, "{case}");
            wait(cx, 1);
            let cue = shown::ALREADY_OPEN_ELSEWHERE.replace(shown::TITLE, "Iron");
            let toasted = refused && from == From::AnotherWindow;
            assert_eq!(toast(cx, &asker), toasted.then(|| cue.clone()), "{case}");
            assert_eq!(toast(cx, &target), None, "{case}: never in the target");
            let notified = refused && from == From::SecondLaunch && cfg!(target_os = "linux");
            let shown_now = cx.shown_system_notifications();
            assert_eq!(shown_now.len(), before + usize::from(notified), "{case}");
            if notified {
                let last = shown_now.last().unwrap();
                assert_eq!(last.title.as_ref(), cue, "{case}");
                activate(cx, &target);
                assert!(
                    cx.dismissed_system_notifications().contains(&last.tag),
                    "{case}: gone once the window has the focus"
                );
            }
        }
    }
    // Windows has no notification as a cue, so the program never names
    // itself to the system there.
    assert_eq!(cx.app_identity().is_some(), cfg!(target_os = "linux"));
}
