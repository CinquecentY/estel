//! How far the crash journal is behind the text, and the one rule that says
//! when crash recovery is off.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// The longest the journal may be behind the text before crash recovery
/// counts as off.
pub const BEHIND_LIMIT: Duration = Duration::from_secs(5);

/// Whether crash recovery is off at `now`: the journal cannot be written,
/// or the oldest change it does not hold was made more than
/// [`BEHIND_LIMIT`] before.
pub fn recovery_off(cannot_write: bool, oldest_unjournaled: Option<Instant>, now: Instant) -> bool {
    cannot_write
        || oldest_unjournaled
            .is_some_and(|since| now.saturating_duration_since(since) > BEHIND_LIMIT)
}

/// The changes of one scene that the journal may not hold yet.
#[derive(Debug, Default, Clone)]
pub(crate) struct Lag {
    /// The first change not yet handed to the writer.
    unsent: Option<Instant>,
    /// Copies handed to the writer, oldest first: the revision each holds
    /// and the first change it carries that no earlier copy did.
    sent: VecDeque<(u64, Instant)>,
}

impl Lag {
    /// The scene changed at `at`.
    pub(crate) fn changed(&mut self, at: Instant) {
        self.unsent.get_or_insert(at);
    }

    /// A copy of the scene at `revision` went to the writer.
    pub(crate) fn sent(&mut self, revision: u64) {
        if let Some(since) = self.unsent.take() {
            self.sent.push_back((revision, since));
        }
    }

    /// The journal holds the scene at `revision`: what it carried is safe.
    pub(crate) fn written(&mut self, revision: u64) {
        while self.sent.front().is_some_and(|(sent, _)| *sent <= revision) {
            self.sent.pop_front();
        }
    }

    /// When the oldest change was made that the journal, holding the scene
    /// at `written`, does not hold.
    pub(crate) fn oldest(&self, written: u64) -> Option<Instant> {
        self.sent
            .iter()
            .find(|(sent, _)| *sent > written)
            .map(|(_, since)| *since)
            .or(self.unsent)
    }

    /// Nothing waits to be known written.
    pub(crate) fn is_empty(&self) -> bool {
        self.unsent.is_none() && self.sent.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_is_off_only_past_five_seconds_behind_or_when_unwritable() {
        let start = Instant::now();
        let at = |gap: Duration| start + gap;
        // Written out, so that the limit itself is held to five seconds.
        let five = Duration::from_secs(5);
        let just_over = five + Duration::from_nanos(1);
        assert!(!recovery_off(false, None, at(Duration::from_secs(60))));
        assert!(!recovery_off(false, Some(start), start));
        assert!(
            !recovery_off(false, Some(start), at(five)),
            "exactly five seconds"
        );
        assert!(recovery_off(false, Some(start), at(just_over)), "just over");
        assert!(recovery_off(true, None, start), "cannot be written");
        assert!(recovery_off(true, Some(start), start));
        // A change stamped after `now` is not behind.
        assert!(!recovery_off(false, Some(at(just_over)), start));
    }

    #[test]
    fn the_oldest_change_the_journal_lacks_is_the_first_after_what_it_holds() {
        let start = Instant::now();
        let second = |n: u64| start + Duration::from_secs(n);
        let mut lag = Lag::default();
        assert!(lag.is_empty());
        assert_eq!(lag.oldest(0), None);
        lag.changed(second(0));
        // A second change before the copy goes keeps the first one's time.
        lag.changed(second(1));
        assert_eq!(lag.oldest(0), Some(second(0)));
        lag.sent(3);
        lag.changed(second(2));
        lag.sent(5);
        lag.changed(second(4));
        // A copy sent again without a change in between carries nothing new.
        lag.sent(6);
        lag.sent(6);
        assert_eq!(lag.oldest(0), Some(second(0)));
        assert_eq!(lag.oldest(3), Some(second(2)));
        assert_eq!(lag.oldest(5), Some(second(4)));
        assert_eq!(lag.oldest(6), None);
        lag.written(3);
        assert_eq!(
            lag.oldest(0),
            Some(second(2)),
            "what is written is forgotten"
        );
        lag.written(6);
        assert!(lag.is_empty());
        // A change after everything was written waits as unsent.
        lag.changed(second(9));
        assert_eq!(lag.oldest(6), Some(second(9)));
    }
}
