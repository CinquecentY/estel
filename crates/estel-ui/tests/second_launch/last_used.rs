//! A start without a folder brings the window used last forward; when
//! that window has closed, the first one left.

use gpui_kit::{AppContext, TestAppContext};

use crate::{Settings, activate, active, hand_over, open, open_project, project_titled, windows};

#[derive(Debug, Clone, Copy)]
enum Windows {
    One,
    TwoSecondUsedLast,
    TwoFirstUsedLast,
    LastUsedClosed,
}

#[gpui_kit::test]
async fn a_start_without_a_folder_brings_the_last_used_window_forward(cx: &mut TestAppContext) {
    for case in [
        Windows::One,
        Windows::TwoSecondUsedLast,
        Windows::TwoFirstUsedLast,
        Windows::LastUsedClosed,
    ] {
        let settings = Settings::new();
        let glass = project_titled("Glass", "Glass words.");
        let first = open_project(cx, glass.path(), &settings).await;
        let expected = match case {
            Windows::One => first.handle,
            _ => {
                let second = open(cx, estel_workspace::WorkspaceSession::empty(), &settings).await;
                match case {
                    Windows::TwoSecondUsedLast => second.handle,
                    Windows::TwoFirstUsedLast => {
                        activate(cx, &first);
                        first.handle
                    }
                    _ => {
                        cx.update_window(second.handle, |_, window, _| window.remove_window())
                            .unwrap();
                        cx.run_until_parked();
                        first.handle
                    }
                }
            }
        };
        // Another program has the focus when the start runs.
        crate::refuse_focus(cx, expected);
        let count = windows(cx).len();
        assert_eq!(hand_over(cx, None), Some(true), "{case:?}");
        assert_eq!(active(cx), Some(expected), "{case:?}");
        assert_eq!(windows(cx).len(), count, "{case:?}: nothing opened");
        for win in windows(cx) {
            cx.update_window(win.handle, |_, window, _| window.remove_window())
                .unwrap();
        }
        cx.run_until_parked();
    }
}
