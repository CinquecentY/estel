//! The crash journal of an open project, and saving through its writer.
//!
//! Every change of a scene marks it; at most `MIRROR_EVERY` after the first
//! unmirrored change, a copy of each marked scene goes to the writer, which
//! writes its live entry. More typing never puts that off. With nothing
//! marked, nothing waits.
//!
//! Saves go to the same writer with the document's revision. A scene counts
//! as saved, and its live entry is cleared, only when the reply comes for
//! the revision it still has.
//!
//! Crash recovery is off while the journal cannot be written or is too far
//! behind the text (see `crate::lag`). While it is off and text is unsaved,
//! the session keeps sending that text to the writer.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use estel_core::SceneDoc;
use estel_core::edit::replace_all;
use estel_io::creation::{Kind, Origin};
use estel_io::fs::{Reach, reach, read_text};
use estel_io::gate::WriteGate;
use estel_io::journal::{self, Entry, Offered, Quarantined, SceneOnDisk, body_of};
use estel_io::manifest::Node;
use estel_io::project::OpenedProject;
use gpui_kit::{Context, Task};
use std::collections::BTreeMap;

use super::{Stamp, WorkspaceSession};
use crate::document_store::{DocId, StoreError, text_of};
use crate::history::{DocSelection, Intent};
use crate::lag::{Lag, recovery_off};
use crate::reply::Taken;
use crate::writer::{SaveReply, Snapshot, Writer};

/// The longest a changed scene waits before its text is in the journal.
pub const MIRROR_EVERY: Duration = Duration::from_millis(250);
/// How often a save on its way is looked at for its answer.
pub const SAVE_LOOK_EVERY: Duration = Duration::from_millis(20);
/// How often the session looks again at a journal that is behind or cannot
/// be written, and tries again.
pub const JOURNAL_CHECK_EVERY: Duration = Duration::from_millis(500);

mod retry;
pub use retry::RETRY_EVERY;

/// Why Restore or Discard did nothing.
#[derive(Debug, thiserror::Error)]
pub enum RecoveryError {
    #[error("no such recovered text")]
    NoEntry,
    #[error("the recovered text has no scene to go into: {0}")]
    NoScene(String),
    #[error("the recovered text is kept: it could not be put in a safe place first")]
    Kept,
}

/// What the status bar says about saving.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SaveState {
    /// A write has been on its way since then.
    pub saving_since: Option<Instant>,
    /// The scenes whose last save failed and that have not saved since.
    pub failed: Vec<DocId>,
    /// How many times a scene's saves began to fail: a new count is a new
    /// failure to tell, however often a failing scene is tried again.
    pub failures: u64,
}

/// The journal's part of a session.
#[derive(Default)]
pub(super) struct Journal {
    writer: Option<Writer>,
    offered: Vec<Offered>,
    damaged: Vec<Quarantined>,
    marked: BTreeSet<DocId>,
    timer: Option<Task<()>>,
    failed: BTreeSet<DocId>,
    /// See [`SaveState::failures`].
    failures: u64,
    /// Failed saves are being tried again on a timer.
    retrying: bool,
    in_flight: usize,
    saving_since: Option<Instant>,
    /// How many saves were sent to the writer in this session.
    attempts: u64,
    /// The newest save sent of each scene: only its answer counts.
    newest: HashMap<DocId, Attempt>,
    /// The changes of each scene the journal may not hold yet.
    lag: BTreeMap<DocId, Lag>,
    /// Looks at the journal again while it is behind or cannot be written.
    check: Option<Task<()>>,
    /// Whether crash recovery was off when last looked at.
    off: bool,
}

/// One save sent to the writer.
#[derive(Debug, Clone, Copy)]
struct Attempt {
    id: u64,
    revision: u64,
    /// No answer has come yet.
    running: bool,
}

impl std::fmt::Debug for Journal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Journal")
            .field("offered", &self.offered.len())
            .field("failed", &self.failed)
            .finish_non_exhaustive()
    }
}

impl Journal {
    fn mark_failed(&mut self, doc: DocId) {
        if self.failed.insert(doc) {
            self.failures += 1;
        }
    }

    /// Looks at what a stopped program left, then starts the writer. The
    /// project's lock is held.
    pub(super) fn open(project: &OpenedProject, gate: &WriteGate) -> Self {
        let root = project.root.clone();
        let scenes: Vec<SceneOnDisk> = project
            .manifest
            .scenes()
            .iter()
            .map(|scene| SceneOnDisk {
                id: scene.id.clone(),
                path: scene.path.clone(),
                file: None,
            })
            .collect();
        let promotion = journal::promote_with(&root, gate, &scenes, |scene| {
            let file = estel_io::project::relative_path(&root, &scene.path);
            (reach(&root, &file) == Reach::Inside)
                .then(|| read_text(&file).ok())
                .flatten()
        });
        for damaged in &promotion.damaged {
            estel_io::log::line(&root, &damaged_line(&root, damaged));
        }
        Self {
            writer: Some(Writer::start(&root, gate.clone())),
            offered: promotion.offered,
            damaged: promotion.damaged,
            ..Self::default()
        }
    }

    pub(super) fn wait(&self) {
        if let Some(writer) = &self.writer {
            writer.wait();
        }
    }

    pub(super) fn finish(&mut self) {
        self.timer = None;
        self.check = None;
        if let Some(writer) = self.writer.take() {
            writer.finish();
        }
    }

    pub(super) fn drop_now(&mut self) {
        self.timer = None;
        self.check = None;
        if let Some(writer) = self.writer.take() {
            writer.drop_now();
        }
    }
}

impl WorkspaceSession {
    /// The scene of `doc` changed at `now`: its text goes to the journal
    /// soon.
    pub(super) fn mark_for_mirror(&mut self, doc: DocId, now: Instant, cx: &mut Context<Self>) {
        if self.journal.writer.is_none() {
            return;
        }
        self.journal.lag.entry(doc).or_default().changed(now);
        self.watch_journal(cx);
        self.journal.marked.insert(doc);
        if self.journal.timer.is_none() {
            self.journal.timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(MIRROR_EVERY).await;
                let _ = this.update(cx, |session, _| {
                    session.journal.timer = None;
                    session.mirror_marked();
                });
            }));
        }
    }

    /// Waits until every write asked for so far is made.
    pub fn wait_for_writes(&self) {
        self.journal.wait();
    }

    /// How many failed mirrors were logged in this session.
    #[doc(hidden)]
    pub fn mirror_failures_logged(&self) -> usize {
        self.journal
            .writer
            .as_ref()
            .map_or(0, Writer::failures_logged)
    }

    /// Ends the writer's thread as a writer that failed would end. For tests.
    #[cfg(feature = "driver")]
    #[doc(hidden)]
    pub fn halt_writer(&self) {
        if let Some(writer) = &self.journal.writer {
            writer.halt();
        }
    }

    /// Holds every scene save back while `held`, as a write that hangs
    /// would. For tests.
    #[cfg(feature = "driver")]
    #[doc(hidden)]
    pub fn hold_saves(&self, held: bool) {
        if let Some(writer) = &self.journal.writer {
            writer.hold_saves(held);
        }
    }

    /// Whether the session will look at its journal again. For tests.
    #[cfg(feature = "driver")]
    #[doc(hidden)]
    pub fn journal_watched(&self) -> bool {
        self.journal.check.is_some()
    }

    /// Holds every journal write back while `held`, as a write that hangs
    /// would. For tests.
    #[cfg(feature = "driver")]
    #[doc(hidden)]
    pub fn hold_journal(&self, held: bool) {
        if let Some(writer) = &self.journal.writer {
            writer.hold_journal(held);
        }
    }

    /// Makes every scene save wait `delay` first: a stand-in for a slow
    /// disk. For tests and the driver.
    #[cfg(feature = "driver")]
    #[doc(hidden)]
    pub fn slow_saves(&self, delay: Option<Duration>) {
        if let Some(writer) = &self.journal.writer {
            writer.slow_saves(delay);
        }
    }

    /// Whether crash recovery is off at `now`: the journal of this project
    /// has stopped, the newest journal write of a scene with unsaved text
    /// failed, or the journal holds the unsaved text of a scene only as it
    /// was more than five seconds before. A scene saved since its failed
    /// write counts no more. Never for a session without a project.
    pub fn recovery_off(&self, now: Instant) -> bool {
        let Some(writer) = &self.journal.writer else {
            return false;
        };
        writer.with_report(|report| {
            let failing_unsaved = self.store.ids().iter().any(|doc| {
                self.store.get(*doc).is_some_and(|open| {
                    open.is_dirty()
                        && open
                            .scene_id
                            .as_ref()
                            .is_some_and(|scene| report.failing.contains(scene))
                })
            });
            let cannot_write = report.ended || failing_unsaved;
            let oldest = self
                .journal
                .lag
                .iter()
                .filter(|(doc, _)| self.is_dirty(**doc))
                .filter_map(|(doc, lag)| {
                    let written = self
                        .store
                        .get(*doc)
                        .and_then(|open| open.scene_id.as_ref())
                        .and_then(|scene| report.written.get(scene).copied())
                        .unwrap_or(0);
                    lag.oldest(written)
                })
                .min();
            recovery_off(cannot_write, oldest, now)
        })
    }

    /// Whether the journal holds the current text of every scene that is
    /// not saved.
    pub fn journal_holds_unsaved(&self) -> bool {
        let Some(writer) = &self.journal.writer else {
            return false;
        };
        writer.with_report(|report| {
            !report.ended
                && self.store.ids().iter().all(|doc| {
                    self.store.get(*doc).is_none_or(|open| {
                        !open.is_dirty()
                            || open.scene_id.as_ref().is_some_and(|scene| {
                                report
                                    .written
                                    .get(scene)
                                    .is_some_and(|written| *written >= open.version)
                            })
                    })
                })
        })
    }

    /// Starts looking at the journal again and again, unless it is looked
    /// at already: until nothing waits to be known written, and nothing
    /// unsaved waits for a journal that cannot be written. Never once the
    /// journal has stopped: nothing could change then.
    fn watch_journal(&mut self, cx: &mut Context<Self>) {
        let Some(writer) = &self.journal.writer else {
            return;
        };
        if self.journal.check.is_some() || writer.with_report(|report| report.ended) {
            return;
        }
        self.journal.check = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(JOURNAL_CHECK_EVERY).await;
                let again = this
                    .update(cx, |session, cx| session.check_journal(Instant::now(), cx))
                    .unwrap_or(false);
                if !again {
                    break;
                }
            }
        }));
    }

    /// Looks at the journal at `now`: forgets what it holds, tells the
    /// window when crash recovery went off or on, and while it is off sends
    /// the unsaved text again. Returns whether to look again.
    fn check_journal(&mut self, now: Instant, cx: &mut Context<Self>) -> bool {
        let Some(writer) = &self.journal.writer else {
            self.journal.check = None;
            return false;
        };
        let (written, ended): (HashMap<DocId, u64>, bool) = writer.with_report(|report| {
            let written = self
                .journal
                .lag
                .keys()
                .filter_map(|doc| {
                    let scene = self.store.get(*doc)?.scene_id.as_ref()?;
                    Some((*doc, *report.written.get(scene)?))
                })
                .collect();
            (written, report.ended)
        });
        let store = &self.store;
        self.journal.lag.retain(|doc, lag| {
            if let Some(revision) = written.get(doc) {
                lag.written(*revision);
            }
            store.get(*doc).is_some_and(|open| open.is_dirty()) && !lag.is_empty()
        });
        let off = self.recovery_off(now);
        if off != self.journal.off {
            self.journal.off = off;
            cx.notify();
        }
        let unsaved = self.any_dirty();
        if off && !ended && unsaved {
            // The journal is tried again with the text as it is now.
            self.journal.marked.clear();
            for doc in self.store.ids().to_vec() {
                let behind = self.store.get(doc).is_some_and(|open| {
                    open.is_dirty() && written.get(&doc).is_none_or(|w| *w < open.version)
                });
                if behind {
                    self.mirror_now(doc);
                }
            }
        }
        let again = !ended && (!self.journal.lag.is_empty() || (off && unsaved));
        if !again {
            self.journal.check = None;
        }
        again
    }

    /// Whether a mirror is waiting to go out.
    pub fn mirror_waiting(&self) -> bool {
        self.journal.timer.is_some()
    }

    /// Sends a copy of every scene with unsaved text to the writer now,
    /// without waiting for the pause.
    pub fn mirror_unsaved(&mut self) {
        self.journal.timer = None;
        self.journal.marked.clear();
        for doc in self.store.ids().to_vec() {
            self.mirror_now(doc);
        }
    }

    /// Sends a copy of every marked scene to the writer.
    fn mirror_marked(&mut self) {
        let marked = std::mem::take(&mut self.journal.marked);
        for doc in marked {
            self.mirror_now(doc);
        }
    }

    /// Sends a copy of the scene of `doc` to the writer, when it has
    /// unsaved text and a place in the reading order.
    fn mirror_now(&mut self, doc: DocId) {
        if let (Some(writer), Some(snapshot)) = (&self.journal.writer, self.snapshot(doc)) {
            let revision = snapshot.revision;
            writer.mirror(snapshot);
            if let Some(lag) = self.journal.lag.get_mut(&doc) {
                lag.sent(revision);
            }
        }
    }

    fn snapshot(&self, doc: DocId) -> Option<Snapshot> {
        let open = self.store.get(doc)?;
        if !open.is_dirty() {
            return None;
        }
        let root = self.folder.as_deref()?;
        let path = open
            .path
            .strip_prefix(root)
            .ok()?
            .iter()
            .map(|part| part.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        Some(Snapshot {
            scene: open.scene_id.clone()?,
            path,
            file: open.path.clone(),
            revision: open.version,
            base_hash: open.base_hash.clone(),
            doc: open.doc.clone(),
            stamp: open.stamp.clone(),
        })
    }

    /// Saves `docs` and waits for every write. Returns the ones that failed.
    pub(super) fn save_now(&mut self, docs: &[DocId]) -> Vec<(DocId, StoreError)> {
        if self.journal.writer.is_none() {
            let mut failed = Vec::new();
            for &doc in docs {
                match self.store.save(doc) {
                    Ok(saved) => {
                        if let Some(note) = saved.note() {
                            eprintln!("{note}");
                        }
                    }
                    Err(error) => failed.push((doc, error)),
                }
            }
            return failed;
        }
        let mut failed = Vec::new();
        let mut answers = Vec::new();
        for &doc in docs {
            match self.store.prepare_save(doc) {
                Ok((saved, text, revision)) => {
                    if let Some(note) = saved.note() {
                        eprintln!("{note}");
                    }
                    let attempt = Self::begin_save(&mut self.journal, doc, revision);
                    let writer = self.journal.writer.as_ref().expect("checked above");
                    let answer = writer.save(doc, revision, attempt, saved.path.clone(), text);
                    answers.push((doc, attempt, saved.path, answer));
                }
                Err(error) => {
                    self.journal.mark_failed(doc);
                    failed.push((doc, error));
                }
            }
        }
        for (doc, attempt, path, answer) in answers {
            let reply = answer.recv().unwrap_or_else(|| lost(doc, attempt, path));
            if let Some(error) = self.take_reply(reply) {
                failed.push(error);
            }
        }
        failed
    }

    /// Notes a save of `doc` at `revision` as the newest one sent.
    fn begin_save(journal: &mut Journal, doc: DocId, revision: u64) -> u64 {
        journal.attempts += 1;
        let id = journal.attempts;
        journal.newest.insert(
            doc,
            Attempt {
                id,
                revision,
                running: true,
            },
        );
        id
    }

    /// Takes in the answer to one save. Only the answer to the newest save
    /// of the scene counts; it counts as saved, and its live entry goes,
    /// only when it is still at the revision written.
    fn take_reply(&mut self, reply: SaveReply) -> Option<(DocId, StoreError)> {
        let SaveReply {
            doc,
            revision,
            attempt,
            text_hash,
            result,
        } = reply;
        match self.journal.newest.get_mut(&doc) {
            Some(newest) if newest.id == attempt => newest.running = false,
            // An older save: a newer one decides.
            _ => return None,
        }
        match result {
            Ok(()) => {
                self.journal.failed.remove(&doc);
                self.store.mark_saved(doc, revision, text_hash);
                let open = self.store.get(doc)?;
                if !open.is_dirty() {
                    self.journal.lag.remove(&doc);
                }
                if open.version == revision
                    && let (Some(writer), Some(scene)) = (&self.journal.writer, &open.scene_id)
                {
                    writer.clear(scene.clone(), revision);
                }
                None
            }
            Err(error) => {
                self.journal.mark_failed(doc);
                Some((doc, error.into()))
            }
        }
    }

    /// Saves the changed scenes without waiting: the writes go to the
    /// writer, and their answers come back to the session. Failures are
    /// kept for the status bar and named on standard error.
    pub fn save_dirty_in_background(&mut self, cx: &mut Context<Self>) {
        let dirty: Vec<DocId> = self
            .store
            .ids()
            .iter()
            .copied()
            .filter(|doc| self.is_dirty(*doc))
            .collect();
        self.save_in_background(dirty, cx);
    }

    /// [`Self::save_dirty_in_background`] for the changed scenes of `docs`.
    pub(super) fn save_in_background(&mut self, dirty: Vec<DocId>, cx: &mut Context<Self>) {
        if self.journal.writer.is_none() {
            for (_, error) in self.save_now(&dirty) {
                eprintln!("estel: {error}");
            }
            return;
        }
        for doc in dirty {
            // A save of this very text is still on its way.
            if self.on_its_way(doc) {
                continue;
            }
            let prepared = self.store.prepare_save(doc);
            let (attempt, path, answer) = match prepared {
                Ok((saved, text, revision)) => {
                    if let Some(note) = saved.note() {
                        eprintln!("{note}");
                    }
                    let attempt = Self::begin_save(&mut self.journal, doc, revision);
                    let path = saved.path.clone();
                    let writer = self.journal.writer.as_ref().expect("checked above");
                    (
                        attempt,
                        path,
                        writer.save(doc, revision, attempt, saved.path, text),
                    )
                }
                Err(error) => {
                    // One line for a failure, not one for each try.
                    let told = self.journal.failures;
                    self.journal.mark_failed(doc);
                    if self.journal.failures != told {
                        eprintln!("estel: {error}");
                    }
                    self.keep_trying(cx);
                    cx.notify();
                    continue;
                }
            };
            self.journal.in_flight += 1;
            self.journal.saving_since.get_or_insert_with(Instant::now);
            cx.spawn(async move |this, cx| {
                // Looks for the answer now and then: no thread is held while
                // a write hangs.
                let reply = loop {
                    match answer.take() {
                        Taken::Came(reply) => break reply,
                        Taken::Lost => break lost(doc, attempt, path),
                        Taken::Waiting => cx.background_executor().timer(SAVE_LOOK_EVERY).await,
                    }
                };
                let _ = this.update(cx, |session, cx| {
                    session.journal.in_flight = session.journal.in_flight.saturating_sub(1);
                    if session.journal.in_flight == 0 {
                        session.journal.saving_since = None;
                    }
                    let told = session.journal.failures;
                    if let Some((_, error)) = session.take_reply(reply) {
                        // One line for a failure, not one for each try.
                        if session.journal.failures != told {
                            eprintln!("estel: {error}");
                        }
                        session.keep_trying(cx);
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// What the status bar says about saving.
    pub fn save_state(&self) -> SaveState {
        SaveState {
            saving_since: self.journal.saving_since,
            failed: self.journal.failed.iter().copied().collect(),
            failures: self.journal.failures,
        }
    }

    /// The pending entries offered to the writer, the newest first.
    pub fn recovery(&self) -> &[Offered] {
        &self.journal.offered
    }

    /// The journal files found damaged at open, once.
    pub fn take_damaged(&mut self) -> Vec<Quarantined> {
        std::mem::take(&mut self.journal.damaged)
    }

    /// The open document an entry belongs to: by its id, then by its path.
    pub fn doc_of_entry(&self, entry: &Entry) -> Option<DocId> {
        if let Some(doc) = self.scene_docs.get(&entry.doc_id) {
            return Some(*doc);
        }
        let root = self.folder.as_deref()?;
        let file = estel_io::project::relative_path(root, &entry.path);
        self.store
            .ids()
            .iter()
            .copied()
            .find(|doc| self.store.get(*doc).is_some_and(|open| open.path == file))
    }

    /// The body of a document as a save would write it now.
    pub fn body_now(&self, doc: DocId) -> Option<String> {
        let open = self.store.get(doc)?;
        let mut copy = open.doc.clone();
        let text = text_of(&mut copy, None, &open.path).ok()?;
        Some(body_of(&text))
    }

    /// Restore Recovered Text: the blocks of the entry's text become the
    /// scene's, as one step `Ctrl+Z` takes back; a scene that is not found
    /// is made new first. The pending entry is removed once the text is
    /// safe: in a live entry or the file, or at once when the scene already
    /// holds it saved. Returns the document restored into.
    pub fn restore(
        &mut self,
        index: usize,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> Result<DocId, RecoveryError> {
        let offered = self
            .journal
            .offered
            .get(index)
            .cloned()
            .ok_or(RecoveryError::NoEntry)?;
        let entry = &offered.entry;
        let recovered = SceneDoc::parse(&entry.text)
            .or_else(|_| SceneDoc::parse(&body_of(&entry.text)))
            .map_err(|error| RecoveryError::NoScene(error.to_string()))?;
        let doc = match self.doc_of_entry(entry) {
            Some(doc) => doc,
            None => self.remake_scene(entry, &recovered)?,
        };
        let current = self
            .store
            .get(doc)
            .ok_or(RecoveryError::NoEntry)?
            .doc
            .blocks
            .clone();
        let removal = match replace_all(&current, &recovered.blocks) {
            Some(edit) => {
                let caret = DocSelection {
                    doc,
                    anchor: edit.anchor,
                    head: edit.anchor,
                };
                self.close_group();
                let stamp = Stamp { origin: None, now };
                self.apply_edit(doc, edit, Intent::Atomic, caret, stamp, cx)
                    .map_err(|_| RecoveryError::Kept)?;
                self.close_group();
                // The text goes to the journal now, and the entry only after.
                self.journal.marked.remove(&doc);
                self.mirror_now(doc);
                let open = self.store.get(doc).ok_or(RecoveryError::NoEntry)?;
                (open.scene_id.clone(), open.version)
            }
            // The scene already holds this text. When that text is not yet
            // saved it goes to the journal first, as after an edit.
            None => {
                let open = self.store.get(doc).ok_or(RecoveryError::NoEntry)?;
                if open.is_dirty() {
                    let kept = (open.scene_id.clone(), open.version);
                    self.journal.marked.remove(&doc);
                    self.mirror_now(doc);
                    kept
                } else {
                    (None, 0)
                }
            }
        };
        self.remove_offered(&offered.file, removal.0, removal.1)?;
        cx.notify();
        Ok(doc)
    }

    /// Discard: the entry's file is removed; the scene is not touched.
    pub fn discard(&mut self, index: usize) -> Result<(), RecoveryError> {
        let file = self
            .journal
            .offered
            .get(index)
            .map(|offered| offered.file.clone())
            .ok_or(RecoveryError::NoEntry)?;
        self.remove_offered(&file, None, 0)
    }

    fn remove_offered(
        &mut self,
        file: &Path,
        scene: Option<String>,
        revision: u64,
    ) -> Result<(), RecoveryError> {
        let writer = self.journal.writer.as_ref().ok_or(RecoveryError::Kept)?;
        let removed = writer
            .remove_after(scene, revision, file.to_path_buf())
            .recv()
            .unwrap_or(false);
        if !removed {
            return Err(RecoveryError::Kept);
        }
        self.journal.offered.retain(|offered| offered.file != file);
        Ok(())
    }

    /// Makes an empty scene for an entry whose scene is not in the project:
    /// at the end of the container that held its folder, otherwise where a
    /// new scene goes; titled as the entry's text names it.
    fn remake_scene(
        &mut self,
        entry: &Entry,
        recovered: &SceneDoc,
    ) -> Result<DocId, RecoveryError> {
        let title = recovered
            .frontmatter
            .as_ref()
            .and_then(|frontmatter| frontmatter.meta.title.clone());
        let folder = entry.path.rsplit_once('/').map_or("", |(folder, _)| folder);
        let holder = self
            .manifest
            .as_ref()
            .and_then(|manifest| holder_of(&manifest.manuscript, folder));
        let origin = match holder {
            Some(id) => Origin::Row(id),
            None => Origin::Plus { selected: None },
        };
        let made = self
            .create(Kind::Scene, &origin, title.as_deref())
            .map_err(|error| RecoveryError::NoScene(error.to_string()))?;
        made.doc
            .ok_or_else(|| RecoveryError::NoScene("the new scene did not open".to_owned()))
    }
}

/// The log line of a journal file found damaged in the project in `root`:
/// its path and where it went, from the project folder, and why. Never a
/// title, never any text.
pub fn damaged_line(root: &Path, damaged: &Quarantined) -> String {
    let shown = |path: &Path| {
        path.strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    };
    match &damaged.to {
        Some(to) => format!(
            "{} moved to {}: {}",
            shown(&damaged.from),
            shown(to),
            damaged.damage.reason()
        ),
        None => format!(
            "{} could not be read ({}) and could not be moved",
            shown(&damaged.from),
            damaged.damage.reason()
        ),
    }
}

/// The answer to a save whose writer ended before it answered: the file
/// was not written.
fn lost(doc: DocId, attempt: u64, path: PathBuf) -> SaveReply {
    SaveReply {
        doc,
        revision: 0,
        attempt,
        text_hash: String::new(),
        result: Err(estel_io::gate::GateError::Closed { path }),
    }
}

/// The container whose folder is the longest one holding `folder`.
fn holder_of(nodes: &[Node], folder: &str) -> Option<String> {
    let mut best: Option<(usize, String)> = None;
    fn walk(nodes: &[Node], folder: &str, best: &mut Option<(usize, String)>) {
        for node in nodes {
            if let Node::Container(container) = node {
                if estel_io::paths::folder_holds(&container.folder, folder)
                    && best
                        .as_ref()
                        .is_none_or(|(length, _)| container.folder.len() > *length)
                {
                    *best = Some((container.folder.len(), container.id.clone()));
                }
                walk(&container.children, folder, best);
            }
        }
    }
    walk(nodes, folder, &mut best);
    best.map(|(_, id)| id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::AppContext;

    fn reply(doc: DocId, revision: u64, attempt: u64, worked: bool) -> SaveReply {
        let path = PathBuf::from("a.md");
        SaveReply {
            doc,
            revision,
            attempt,
            text_hash: String::new(),
            result: if worked {
                Ok(())
            } else {
                Err(estel_io::gate::GateError::Closed { path })
            },
        }
    }

    #[test]
    fn only_the_answer_to_the_newest_save_of_a_scene_counts() {
        let dir = tempfile::tempdir().unwrap();
        let file = ("a.md", "---\nid: scn_0000000a\ntitle: One\n---\n\nAlpha.\n");
        estel_io::project::write_plain_project(dir.path(), "Test", &[file]).unwrap();
        let (mut session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
        let doc = session.store.ids()[0];
        let revision = session.store.get(doc).unwrap().version;
        let send = |session: &mut WorkspaceSession| {
            WorkspaceSession::begin_save(&mut session.journal, doc, revision)
        };
        // A newer save works, then the older one's failure comes late.
        let (older, newer) = (send(&mut session), send(&mut session));
        assert!(
            session
                .take_reply(reply(doc, revision, newer, true))
                .is_none()
        );
        assert!(
            session
                .take_reply(reply(doc, revision, older, false))
                .is_none()
        );
        assert!(session.save_state().failed.is_empty());
        // A newer save fails, then the older one's success comes late.
        let (older, newer) = (send(&mut session), send(&mut session));
        assert!(
            session
                .take_reply(reply(doc, revision, newer, false))
                .is_some()
        );
        assert!(
            session
                .take_reply(reply(doc, revision, older, true))
                .is_none()
        );
        assert_eq!(session.save_state().failed, [doc]);
        session.release();
    }

    #[gpui_kit::test]
    async fn a_text_on_its_way_to_its_file_is_not_sent_again(cx: &mut gpui_kit::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let file = ("a.md", "---\nid: scn_0000000a\ntitle: One\n---\n\nAlpha.\n");
        estel_io::project::write_plain_project(dir.path(), "Test", &[file]).unwrap();
        let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
        session.slow_saves(Some(Duration::from_millis(300)));
        let doc = session.store.ids()[0];
        let session = cx.new(|_| session);
        session.update(cx, |s, cx| {
            let blocks = s.store.get(doc).unwrap().doc.blocks.clone();
            let edit = replace_all(&blocks, &SceneDoc::parse("Beta.\n").unwrap().blocks).unwrap();
            let caret = DocSelection {
                doc,
                anchor: edit.anchor,
                head: edit.anchor,
            };
            let stamp = Stamp {
                origin: None,
                now: Instant::now(),
            };
            s.apply_edit(doc, edit, Intent::Atomic, caret, stamp, cx)
                .unwrap();
            s.save_dirty_in_background(cx);
            s.save_dirty_in_background(cx);
            assert_eq!(s.journal.attempts, 1, "one save of one text");
        });
        cx.run_until_parked();
        session.update(cx, |s, _| {
            s.wait_for_writes();
        });
        std::thread::sleep(Duration::from_millis(400));
        cx.run_until_parked();
        session.update(cx, |s, _| s.release());
    }
}
