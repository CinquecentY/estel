//! Every main window of the program, and the one way a change made in one
//! window reaches the others.

use gpui_kit::{AnyWindowHandle, App, Context, Entity, Window};

use crate::MainWindow;

/// Runs `body` on every main window: the one way a change made in one
/// window reaches the others.
pub(crate) fn every_window(
    cx: &mut App,
    body: impl Fn(&mut MainWindow, &mut Window, &mut Context<MainWindow>),
) {
    for (handle, main) in main_windows(cx) {
        // A window being dealt with now is left out: it has the change.
        let _ = handle.update(cx, |_, window, cx| {
            main.update(cx, |main, cx| body(main, window, cx))
        });
    }
}

/// Every main window open now, in the order the system keeps them.
pub fn main_windows(cx: &App) -> Vec<(AnyWindowHandle, Entity<MainWindow>)> {
    let root = |handle: AnyWindowHandle| handle.downcast::<gpui_kit::base::Root>();
    cx.windows()
        .into_iter()
        .filter_map(|handle| {
            let view = root(handle)?.read(cx).ok()?.view().clone();
            Some((handle, view.downcast::<MainWindow>().ok()?))
        })
        .collect()
}
