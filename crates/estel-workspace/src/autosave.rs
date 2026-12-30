//! Saving after a pause: a while after the last change of any scene's text
//! or marks (two seconds unless the writer sets another pause), the changed
//! scenes are written. Moving the caret or scrolling changes nothing and
//! starts no pause.

use std::time::Duration;

use gpui_kit::{App, Context, Entity, Subscription, Task};

use crate::workspace_session::{SessionEvent, WorkspaceSession};

/// How long the writer pauses before the changed scenes are written, until
/// the writer sets another pause.
pub const AUTOSAVE_DELAY: Duration = Duration::from_secs(2);

/// Watches a session and saves it after a pause.
pub struct Autosave {
    session: Entity<WorkspaceSession>,
    delay: Duration,
    /// Whether an input method is composing text now: no save is made then,
    /// and the pause starts again.
    busy: Box<dyn Fn(&App) -> bool>,
    pending: Option<Task<()>>,
    _watch: Subscription,
}

impl Autosave {
    pub fn new(
        session: Entity<WorkspaceSession>,
        busy: impl Fn(&App) -> bool + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let watch = cx.subscribe(&session, |this: &mut Self, _, event: &SessionEvent, cx| {
            let SessionEvent::Changed { .. } = event;
            this.restart(cx);
        });
        Self {
            session,
            delay: AUTOSAVE_DELAY,
            busy: Box::new(busy),
            pending: None,
            _watch: watch,
        }
    }

    /// Whether a save is waiting for the pause to end.
    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// How long the pause after a change is.
    pub fn delay(&self) -> Duration {
        self.delay
    }

    /// The pause from now on. A pause that is running starts again with the
    /// new length; with nothing waiting, the next change starts one.
    pub fn set_delay(&mut self, delay: Duration, cx: &mut Context<Self>) {
        if delay == self.delay {
            return;
        }
        self.delay = delay;
        if self.is_pending() {
            self.restart(cx);
        }
    }

    /// Starts the pause again; a waiting save is dropped.
    fn restart(&mut self, cx: &mut Context<Self>) {
        let delay = self.delay;
        self.pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| this.fire(cx));
        }));
    }

    fn fire(&mut self, cx: &mut Context<Self>) {
        self.pending = None;
        if self.session.read(cx).is_released() {
            return;
        }
        if (self.busy)(cx) {
            self.restart(cx);
            return;
        }
        // The writes go to the project's writer; their answers come back to
        // the session, which keeps what failed for the status bar.
        self.session
            .update(cx, |session, cx| session.save_dirty_in_background(cx));
    }
}
