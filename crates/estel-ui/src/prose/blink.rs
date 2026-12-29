//! The caret's blink: the one timer of the page.
//!
//! It runs only while the page has the keyboard focus and the window is
//! active; with neither there is no timer and no caret. A tick flips one
//! flag and asks for a new frame, which draws the caret or leaves it out and
//! lays nothing out again.

use std::time::Duration;

use gpui_kit::{AsyncApp, Context, Task, WeakEntity};

use super::view::ProseView;

/// Whether the caret is shown at this moment, and the timer that flips it.
#[derive(Default)]
pub struct Blink {
    shown: bool,
    timer: Option<Task<()>>,
    /// How often the caret has turned on or off, for the driver.
    #[cfg(feature = "driver")]
    flips: u64,
}

impl Blink {
    /// Whether the timer runs.
    pub fn running(&self) -> bool {
        self.timer.is_some()
    }

    /// Whether the caret is drawn: while the timer runs, in its shown phase.
    pub fn caret_shown(&self) -> bool {
        self.timer.is_some() && self.shown
    }

    /// Starts the cycle with the caret shown; the first change comes after
    /// half a period. The timer of an earlier cycle ends.
    pub fn start(&mut self, phase: Duration, cx: &mut Context<ProseView>) {
        self.shown = true;
        self.timer = Some(cx.spawn(
            async move |this: WeakEntity<ProseView>, cx: &mut AsyncApp| {
                loop {
                    cx.background_executor().timer(phase).await;
                    let alive = this
                        .update(cx, |view, cx| {
                            view.flip_blink();
                            cx.notify();
                        })
                        .is_ok();
                    if !alive {
                        break;
                    }
                }
            },
        ));
    }

    /// Ends the cycle: no timer and no caret.
    pub fn stop(&mut self) {
        self.shown = false;
        self.timer = None;
    }

    /// Shows the caret now and starts the cycle again, as any key, press or
    /// movement does. Nothing happens while the timer does not run.
    pub fn restart(&mut self, phase: Duration, cx: &mut Context<ProseView>) {
        if self.running() {
            self.start(phase, cx);
        }
    }

    pub(super) fn flip(&mut self) {
        self.shown = !self.shown;
        #[cfg(feature = "driver")]
        {
            self.flips += 1;
        }
    }

    /// How often the timer turned the caret on or off.
    #[cfg(feature = "driver")]
    pub fn flips(&self) -> u64 {
        self.flips
    }
}
