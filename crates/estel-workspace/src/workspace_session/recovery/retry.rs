//! A save that failed is tried again by itself until it lands.

use std::time::Duration;

use gpui_kit::Context;

use super::WorkspaceSession;
use crate::document_store::DocId;

/// How often a scene whose save failed is saved again by itself.
pub const RETRY_EVERY: Duration = Duration::from_secs(5);

/// Whether a timed try saves a scene: its last save failed, its text still
/// differs from the file, and no save of this very text is on its way.
fn timed_try_due(failed: bool, dirty: bool, running_same_text: bool) -> bool {
    failed && dirty && !running_same_text
}

impl WorkspaceSession {
    /// Whether a save of the text `doc` has now is on its way.
    pub(super) fn on_its_way(&self, doc: DocId) -> bool {
        let version = self.store.get(doc).map(|open| open.version);
        let newest = self.journal.newest.get(&doc);
        newest.is_some_and(|a| a.running && Some(a.revision) == version)
    }

    /// Tries the failed saves again every [`RETRY_EVERY`] until none is
    /// left or the project is let go; one timer at a time.
    pub(super) fn keep_trying(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.journal.retrying, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(RETRY_EVERY).await;
                let goes_on = this.update(cx, |session, cx| session.timed_try(cx));
                if !matches!(goes_on, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Saves the scenes a timed try is due for; whether to look again.
    fn timed_try(&mut self, cx: &mut Context<Self>) -> bool {
        let failed: Vec<DocId> = self.journal.failed.iter().copied().collect();
        let waiting = failed.iter().any(|doc| self.is_dirty(*doc));
        if self.is_released() || !waiting {
            self.journal.retrying = false;
            return false;
        }
        let due = failed
            .into_iter()
            .filter(|doc| timed_try_due(true, self.is_dirty(*doc), self.on_its_way(*doc)))
            .collect();
        self.save_in_background(due, cx);
        true
    }
}

#[cfg(test)]
mod tests;
