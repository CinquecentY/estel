//! The edits of a session that can be taken back and done again.
//!
//! One history serves every open scene. An undo is scoped by the scenes a
//! page shows: it takes the newest edit of those scenes, whatever scene it
//! was made in. The history holds data and no scene; the session applies what
//! it hands out and tells it how that went.

use std::time::{Duration, Instant};

use estel_core::edit::{Change, Cursor};

use crate::document_store::DocId;

/// How long after the last keystroke the next one still belongs to the same
/// step.
pub const GROUP_WINDOW: Duration = Duration::from_millis(500);

/// What a step stored besides its text and marks, counted as bytes.
const TRANSACTION_OVERHEAD: usize = 128;
const OP_OVERHEAD: usize = 32;

/// A selection of one scene that stays true while blocks come and go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocSelection {
    pub doc: DocId,
    pub anchor: Cursor,
    pub head: Cursor,
}

/// What made an edit. Typing and the two deletions that go one character at a
/// time join into one step; everything else is a step of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    Typing,
    Backspace,
    DeleteForward,
    Atomic,
}

impl Intent {
    fn joins(self) -> bool {
        self != Self::Atomic
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Applied,
    Undone,
}

/// One step of the history: a burst of typing, one deletion, one `Enter`.
#[derive(Debug, Clone)]
pub struct EditTransaction {
    pub seq: u64,
    pub intent: Intent,
    /// When the last keystroke of the step came.
    pub at: Instant,
    pub status: Status,
    pub doc: DocId,
    pub ops: Vec<Change>,
    /// Where each operation's edit began, as an offset into its change's
    /// text, when that is known; the same place for the operation taken back.
    pub places: Vec<Option<usize>>,
    pub selection_before: DocSelection,
    pub selection_after: DocSelection,
    pub size: usize,
}

impl EditTransaction {
    fn count(&mut self) {
        self.size = TRANSACTION_OVERHEAD
            + self
                .ops
                .iter()
                .map(|op| OP_OVERHEAD + op.size())
                .sum::<usize>();
    }
}

/// How much a history may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryLimits {
    /// Bytes of stored text and marks, with a fixed overhead per step.
    pub bytes: usize,
    pub per_doc: usize,
}

impl Default for HistoryLimits {
    fn default() -> Self {
        Self {
            bytes: 16 * 1024 * 1024,
            per_doc: 1000,
        }
    }
}

/// One edit that is put in the history.
#[derive(Debug, Clone)]
pub struct Step {
    pub doc: DocId,
    pub change: Change,
    pub intent: Intent,
    pub before: DocSelection,
    pub after: DocSelection,
    /// The step is closed once it holds this edit (a typed space after a
    /// word; the end of a composition).
    pub closes: bool,
}

/// Where the edit of `change`, made from `before` and leaving `after`,
/// began: the selection before an edit and the one after it never stand
/// before that place.
pub fn edit_place(change: &Change, before: DocSelection, after: DocSelection) -> Option<usize> {
    change.place_of(&[before.anchor, before.head, after.anchor, after.head])
}

#[derive(Debug)]
pub struct EditHistory {
    limits: HistoryLimits,
    transactions: Vec<EditTransaction>,
    next_seq: u64,
    /// The step the next keystroke may join.
    open: Option<u64>,
}

impl Default for EditHistory {
    fn default() -> Self {
        Self::new(HistoryLimits::default())
    }
}

impl EditHistory {
    pub fn new(limits: HistoryLimits) -> Self {
        Self {
            limits,
            transactions: Vec::new(),
            next_seq: 0,
            open: None,
        }
    }

    pub fn transactions(&self) -> &[EditTransaction] {
        &self.transactions
    }

    pub fn total_size(&self) -> usize {
        self.transactions.iter().map(|t| t.size).sum()
    }

    /// Empties the history, when the project closes.
    pub fn clear(&mut self) {
        self.transactions.clear();
        self.open = None;
    }

    /// Forgets every step of one scene.
    pub fn clear_doc(&mut self, doc: DocId) {
        self.transactions.retain(|t| t.doc != doc);
        self.open = None;
    }

    /// Ends the step that is open: a caret move, a click or any other thing
    /// that is not a keystroke of the same kind.
    pub fn close_group(&mut self) {
        self.open = None;
    }

    /// Puts an edit that was applied in the history. `live` are the scenes the
    /// page shows; eviction takes the others first and never changes a scene.
    pub fn record(&mut self, step: Step, now: Instant, live: &[DocId]) {
        // A new edit of a scene ends what was undone in it.
        self.transactions
            .retain(|t| t.doc != step.doc || t.status == Status::Applied);
        let joined = self.try_join(&step, now);
        if !joined {
            let mut transaction = EditTransaction {
                seq: self.next_seq,
                intent: step.intent,
                at: now,
                status: Status::Applied,
                doc: step.doc,
                places: vec![edit_place(&step.change, step.before, step.after)],
                ops: vec![step.change],
                selection_before: step.before,
                selection_after: step.after,
                size: 0,
            };
            transaction.count();
            self.next_seq += 1;
            self.open = (step.intent.joins() && !step.closes).then_some(transaction.seq);
            self.transactions.push(transaction);
        } else if step.closes {
            self.open = None;
        }
        self.evict(step.doc, live);
    }

    fn try_join(&mut self, step: &Step, now: Instant) -> bool {
        let Some(seq) = self.open else {
            return false;
        };
        let Some(last) = self.transactions.last_mut() else {
            return false;
        };
        let can_join = last.seq == seq
            && last.status == Status::Applied
            && last.doc == step.doc
            && last.intent == step.intent
            && step.intent.joins()
            && now.saturating_duration_since(last.at) <= GROUP_WINDOW
            && last.selection_after == step.before;
        if !can_join {
            return false;
        }
        let place = edit_place(&step.change, step.before, step.after);
        match last.ops.last_mut() {
            Some(op) if op.is_followed_by(&step.change) => {
                // A run of keystrokes in one block begins at the earliest of
                // their places.
                if let Some(last_place) = last.places.last_mut() {
                    *last_place = match (*last_place, place) {
                        (Some(a), Some(b)) => Some(a.min(b)),
                        _ => None,
                    };
                }
                let merged = std::mem::replace(
                    op,
                    Change {
                        at: 0,
                        removed: Vec::new(),
                        inserted: Vec::new(),
                    },
                )
                .then(step.change.clone());
                *op = merged;
            }
            _ => {
                last.ops.push(step.change.clone());
                last.places.push(place);
            }
        }
        last.selection_after = step.after;
        last.at = now;
        last.count();
        true
    }

    fn evict(&mut self, doc: DocId, live: &[DocId]) {
        // One scene holds at most `per_doc` steps: its oldest go.
        while self.transactions.iter().filter(|t| t.doc == doc).count() > self.limits.per_doc {
            let oldest = self
                .transactions
                .iter()
                .position(|t| t.doc == doc)
                .expect("a scene over its bound has a step");
            self.remove(oldest);
        }
        // The whole history holds at most `bytes`: steps of scenes that are
        // not on the page go first, then the oldest of all. The step just made
        // stays, however large.
        while self.total_size() > self.limits.bytes && self.transactions.len() > 1 {
            let newest = self.transactions.len() - 1;
            let off_page = self.transactions[..newest]
                .iter()
                .position(|t| !live.contains(&t.doc));
            self.remove(off_page.unwrap_or(0));
        }
    }

    fn remove(&mut self, index: usize) {
        let gone = self.transactions.remove(index);
        if self.open == Some(gone.seq) {
            self.open = None;
        }
    }

    /// The step an undo takes: the newest one of the `visible` scenes that is
    /// still done.
    pub fn undo_target(&self, visible: &[DocId]) -> Option<&EditTransaction> {
        self.transactions
            .iter()
            .rev()
            .find(|t| t.status == Status::Applied && visible.contains(&t.doc))
    }

    /// The step a redo takes: the oldest one of the `visible` scenes that was
    /// undone.
    pub fn redo_target(&self, visible: &[DocId]) -> Option<&EditTransaction> {
        self.transactions
            .iter()
            .find(|t| t.status == Status::Undone && visible.contains(&t.doc))
    }

    /// The step `seq` was taken back.
    pub fn mark_undone(&mut self, seq: u64) {
        self.set_status(seq, Status::Undone);
    }

    /// The step `seq` was done again.
    pub fn mark_redone(&mut self, seq: u64) {
        self.set_status(seq, Status::Applied);
    }

    fn set_status(&mut self, seq: u64, status: Status) {
        if let Some(t) = self.transactions.iter_mut().find(|t| t.seq == seq) {
            t.status = status;
        }
        self.open = None;
    }
}

/// Whether the edit ended in a space typed after a word: the space closes the
/// step and belongs to it.
pub fn typed_space_after_word(change: &Change, after: &DocSelection) -> bool {
    let Some(block) = change
        .inserted
        .iter()
        .find(|block| block.id == after.head.block)
    else {
        return false;
    };
    let text = block.text();
    let Some(before) = text.get(..after.head.byte) else {
        return false;
    };
    let mut chars = before.chars().rev();
    let space = |c: char| c.is_whitespace() && c != '\n';
    matches!((chars.next(), chars.next()), (Some(last), Some(word)) if space(last) && !word.is_whitespace())
}

#[cfg(test)]
mod tests {
    use super::*;
    use estel_core::{Block, BlockId, BlockKind};

    fn doc(n: u64) -> DocId {
        DocId(n)
    }

    fn at(doc: DocId, byte: usize) -> DocSelection {
        let cursor = Cursor {
            block: BlockId(0),
            byte,
        };
        DocSelection {
            doc,
            anchor: cursor,
            head: cursor,
        }
    }

    /// One paragraph that grows by a letter at a time.
    struct Paragraph {
        doc: DocId,
        block: Block,
    }

    impl Paragraph {
        fn new(doc: DocId) -> Self {
            Self {
                doc,
                block: Block::created(BlockId(0), BlockKind::Paragraph, String::new(), Vec::new()),
            }
        }

        fn typed(&mut self, ch: char) -> Step {
            let before = at(self.doc, self.block.text().len());
            let mut text = self.block.text().to_owned();
            text.push(ch);
            let next = Block::created(BlockId(0), BlockKind::Paragraph, text, Vec::new());
            let change = Change {
                at: 0,
                removed: vec![std::mem::replace(&mut self.block, next.clone())],
                inserted: vec![next],
            };
            let after = at(self.doc, self.block.text().len());
            let closes = typed_space_after_word(&change, &after);
            Step {
                doc: self.doc,
                change,
                intent: Intent::Typing,
                before,
                after,
                closes,
            }
        }
    }

    fn atomic(doc: DocId) -> Step {
        let block = Block::created(BlockId(0), BlockKind::Paragraph, "x".into(), Vec::new());
        let next = Block::created(BlockId(0), BlockKind::Heading(1), "x".into(), Vec::new());
        Step {
            doc,
            change: Change {
                at: 0,
                removed: vec![block],
                inserted: vec![next],
            },
            intent: Intent::Atomic,
            before: at(doc, 0),
            after: at(doc, 0),
            closes: false,
        }
    }

    fn ms(base: Instant, n: u64) -> Instant {
        base + Duration::from_millis(n)
    }

    #[test]
    fn a_burst_of_typing_is_one_step_that_stores_the_block_twice() {
        let (mut history, base) = (EditHistory::default(), Instant::now());
        let mut page = Paragraph::new(doc(0));
        for (n, ch) in "hello".chars().enumerate() {
            history.record(page.typed(ch), ms(base, n as u64 * 100), &[doc(0)]);
        }
        assert_eq!(history.transactions().len(), 1);
        let step = &history.transactions()[0];
        assert_eq!(step.ops.len(), 1);
        assert_eq!(step.ops[0].removed[0].text(), "");
        assert_eq!(step.ops[0].inserted[0].text(), "hello");
        assert_eq!(step.selection_before, at(doc(0), 0));
        assert_eq!(step.selection_after, at(doc(0), 5));
    }

    #[test]
    fn the_pause_is_measured_from_the_last_keystroke_and_500_ms_still_joins() {
        let (mut history, base) = (EditHistory::default(), Instant::now());
        let mut page = Paragraph::new(doc(0));
        history.record(page.typed('a'), ms(base, 0), &[doc(0)]);
        history.record(page.typed('b'), ms(base, 500), &[doc(0)]);
        // 500 ms after the second key, so 1000 after the first: still one step.
        history.record(page.typed('c'), ms(base, 1000), &[doc(0)]);
        assert_eq!(history.transactions().len(), 1);
        history.record(page.typed('d'), ms(base, 1501), &[doc(0)]);
        assert_eq!(history.transactions().len(), 2);
    }

    #[test]
    fn a_space_after_a_word_closes_the_step_and_belongs_to_it() {
        let (mut history, base) = (EditHistory::default(), Instant::now());
        let mut page = Paragraph::new(doc(0));
        for (n, ch) in "ab cd".chars().enumerate() {
            history.record(page.typed(ch), ms(base, n as u64 * 10), &[doc(0)]);
        }
        let texts: Vec<String> = history
            .transactions()
            .iter()
            .map(|t| t.ops.last().unwrap().inserted[0].text().to_owned())
            .collect();
        assert_eq!(texts, ["ab ", "ab cd"]);
    }

    #[test]
    fn a_space_after_a_space_does_not_close_the_step() {
        let (mut history, base) = (EditHistory::default(), Instant::now());
        let mut page = Paragraph::new(doc(0));
        for (n, ch) in "a  b".chars().enumerate() {
            history.record(page.typed(ch), ms(base, n as u64 * 10), &[doc(0)]);
        }
        // "a " closed the step; the second space and "b" are one more.
        assert_eq!(history.transactions().len(), 2);
    }

    #[test]
    fn a_caret_move_a_new_scene_or_another_kind_of_edit_ends_the_step() {
        let (mut history, base) = (EditHistory::default(), Instant::now());
        let mut page = Paragraph::new(doc(0));
        history.record(page.typed('a'), ms(base, 0), &[doc(0)]);
        history.close_group();
        history.record(page.typed('b'), ms(base, 10), &[doc(0)]);
        assert_eq!(history.transactions().len(), 2);
        // Another scene.
        let mut other = Paragraph::new(doc(1));
        history.record(other.typed('x'), ms(base, 20), &[doc(0), doc(1)]);
        history.record(page.typed('c'), ms(base, 30), &[doc(0), doc(1)]);
        assert_eq!(history.transactions().len(), 4);
        // Another intent.
        let mut step = page.typed('d');
        step.intent = Intent::Backspace;
        history.record(step, ms(base, 40), &[doc(0), doc(1)]);
        assert_eq!(history.transactions().len(), 5);
        // Forward deletion joins like the others.
        let mut forward = page.typed('f');
        forward.intent = Intent::DeleteForward;
        history.record(forward, ms(base, 45), &[doc(0), doc(1)]);
        assert_eq!(history.transactions().len(), 6);
        // An atomic edit never joins and closes the group.
        history.record(atomic(doc(0)), ms(base, 50), &[doc(0), doc(1)]);
        history.record(page.typed('e'), ms(base, 60), &[doc(0), doc(1)]);
        assert_eq!(history.transactions().len(), 8);
    }

    #[test]
    fn typing_that_does_not_start_where_the_last_ended_is_a_new_step() {
        let (mut history, base) = (EditHistory::default(), Instant::now());
        let mut page = Paragraph::new(doc(0));
        history.record(page.typed('a'), ms(base, 0), &[doc(0)]);
        let mut step = page.typed('b');
        step.before = at(doc(0), 0);
        history.record(step, ms(base, 10), &[doc(0)]);
        assert_eq!(history.transactions().len(), 2);
    }

    #[test]
    fn undo_takes_the_newest_step_of_the_visible_scenes_across_three_scenes() {
        let (mut history, base) = (EditHistory::default(), Instant::now());
        let all = [doc(0), doc(1), doc(2)];
        for (n, d) in [0u64, 1, 2, 1, 0, 2].iter().enumerate() {
            history.record(atomic(doc(*d)), ms(base, n as u64), &all);
        }
        let seq_of = |visible: &[DocId]| history.undo_target(visible).map(|t| t.seq);
        assert_eq!(seq_of(&all), Some(5));
        assert_eq!(seq_of(&[doc(0)]), Some(4));
        assert_eq!(seq_of(&[doc(1)]), Some(3));
        assert_eq!(seq_of(&[doc(0), doc(1)]), Some(4));
        assert_eq!(seq_of(&[doc(7)]), None);
    }

    #[test]
    fn redo_takes_the_oldest_undone_step_of_the_visible_scenes() {
        let (mut history, base) = (EditHistory::default(), Instant::now());
        let all = [doc(0), doc(1)];
        for (n, d) in [0u64, 1, 0, 1].iter().enumerate() {
            history.record(atomic(doc(*d)), ms(base, n as u64), &all);
        }
        for seq in [3, 2, 1] {
            assert_eq!(history.undo_target(&all).map(|t| t.seq), Some(seq));
            history.mark_undone(seq);
        }
        assert_eq!(history.redo_target(&all).map(|t| t.seq), Some(1));
        assert_eq!(history.redo_target(&[doc(0)]).map(|t| t.seq), Some(2));
        history.mark_redone(1);
        assert_eq!(history.redo_target(&all).map(|t| t.seq), Some(2));
        assert_eq!(history.undo_target(&all).map(|t| t.seq), Some(1));
    }

    #[test]
    fn a_new_edit_drops_only_the_undone_steps_of_its_own_scene() {
        let (mut history, base) = (EditHistory::default(), Instant::now());
        let all = [doc(0), doc(1)];
        for (n, d) in [0u64, 1].iter().enumerate() {
            history.record(atomic(doc(*d)), ms(base, n as u64), &all);
        }
        history.mark_undone(0);
        history.mark_undone(1);
        history.record(atomic(doc(0)), ms(base, 5), &all);
        let left: Vec<(u64, Status)> = history
            .transactions()
            .iter()
            .map(|t| (t.seq, t.status))
            .collect();
        assert_eq!(left, [(1, Status::Undone), (2, Status::Applied)]);
    }

    #[test]
    fn a_scene_keeps_at_most_its_bound_and_loses_its_oldest() {
        let limits = HistoryLimits {
            bytes: usize::MAX,
            per_doc: 3,
        };
        let (mut history, base) = (EditHistory::new(limits), Instant::now());
        let all = [doc(0), doc(1)];
        history.record(atomic(doc(1)), ms(base, 0), &all);
        for n in 0..5 {
            history.record(atomic(doc(0)), ms(base, 1 + n), &all);
        }
        let seqs: Vec<u64> = history.transactions().iter().map(|t| t.seq).collect();
        assert_eq!(seqs, [0, 3, 4, 5]);
    }

    #[test]
    fn over_the_byte_bound_scenes_off_the_page_go_first_then_the_oldest() {
        let one = {
            let mut probe = EditHistory::default();
            probe.record(atomic(doc(0)), Instant::now(), &[]);
            probe.total_size()
        };
        let limits = HistoryLimits {
            bytes: one * 3,
            per_doc: 1000,
        };
        let (mut history, base) = (EditHistory::new(limits), Instant::now());
        // Scene 0 is on the page; scene 1 is not.
        let live = [doc(0)];
        history.record(atomic(doc(0)), ms(base, 0), &live); // seq 0
        history.record(atomic(doc(1)), ms(base, 1), &live); // seq 1
        history.record(atomic(doc(0)), ms(base, 2), &live); // seq 2
        history.record(atomic(doc(0)), ms(base, 3), &live); // seq 3: over
        let seqs: Vec<u64> = history.transactions().iter().map(|t| t.seq).collect();
        assert_eq!(seqs, [0, 2, 3], "the scene off the page lost its step");
        history.record(atomic(doc(0)), ms(base, 4), &live);
        let seqs: Vec<u64> = history.transactions().iter().map(|t| t.seq).collect();
        assert_eq!(seqs, [2, 3, 4], "then the oldest of all");
        assert!(history.total_size() <= one * 3);
    }

    #[test]
    fn a_step_larger_than_the_whole_bound_stays_alone() {
        let limits = HistoryLimits {
            bytes: 1,
            per_doc: 1000,
        };
        let (mut history, base) = (EditHistory::new(limits), Instant::now());
        history.record(atomic(doc(0)), ms(base, 0), &[doc(0)]);
        history.record(atomic(doc(0)), ms(base, 1), &[doc(0)]);
        assert_eq!(history.transactions().len(), 1);
        assert_eq!(history.transactions()[0].seq, 1);
    }

    #[test]
    fn clearing_a_scene_forgets_only_that_scene() {
        let (mut history, base) = (EditHistory::default(), Instant::now());
        let all = [doc(0), doc(1)];
        history.record(atomic(doc(0)), ms(base, 0), &all);
        history.record(atomic(doc(1)), ms(base, 1), &all);
        history.clear_doc(doc(0));
        assert_eq!(history.transactions().len(), 1);
        history.clear();
        assert!(history.transactions().is_empty());
    }
}
