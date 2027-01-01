//! The project's writer: one thread that makes every write of an open
//! project in the order it was asked for, through the project's write gate.
//! Scene saves, the crash journal's live entries and the removal of a
//! pending entry all queue here, so a journal entry is never cleared before
//! an older one lands, and nothing is written once the gate is closed.
//!
//! The thread sleeps while the queue is empty.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
#[cfg(feature = "driver")]
use std::time::Duration;

use estel_core::SceneDoc;
use estel_io::gate::{GateError, WriteGate};
use estel_io::journal::{self, Entry};

use crate::document_store::{DocId, text_of};
use crate::reply::{Answer, Reply, pair};

/// What a mirror of one scene needs: a copy of its document as it is now.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// The scene's id in the reading order.
    pub scene: String,
    /// The scene's file from the project folder, with `/`.
    pub path: String,
    /// The file on this system, for the stamp's title.
    pub file: PathBuf,
    pub revision: u64,
    pub base_hash: String,
    pub doc: SceneDoc,
    pub stamp: Option<String>,
}

/// What the journal holds, as the writer's thread leaves it after each
/// mirror: the window reads it to tell whether crash recovery works.
#[derive(Debug, Default)]
pub struct JournalReport {
    /// The highest revision of each scene written to its live entry.
    pub written: HashMap<String, u64>,
    /// The scenes whose last mirror could not be written.
    pub failing: HashSet<String>,
    /// The thread has ended: nothing more is written.
    pub ended: bool,
}

/// What a save of one scene gives back.
#[derive(Debug)]
pub struct SaveReply {
    pub doc: DocId,
    pub revision: u64,
    /// Which save of the scene this answers.
    pub attempt: u64,
    pub text_hash: String,
    pub result: Result<(), GateError>,
}

enum Job {
    Save {
        doc: DocId,
        revision: u64,
        attempt: u64,
        path: PathBuf,
        text: String,
        reply: Answer<SaveReply>,
    },
    /// Write the newest waiting snapshot of the scene.
    Mirror(String),
    /// The scene's file now holds `revision`: its live entry goes, unless a
    /// newer one was written since.
    Clear {
        scene: String,
        revision: u64,
    },
    /// Remove a pending entry once the scene's text at `revision` is safe in
    /// its live entry (`scene` none: at once).
    RemoveAfter {
        scene: Option<String>,
        revision: u64,
        file: PathBuf,
        reply: Option<Answer<bool>>,
    },
    Barrier(Answer<()>),
    /// Ends the thread at once. For tests.
    #[cfg(feature = "driver")]
    Halt,
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    /// The newest snapshot of each scene whose mirror waits in `jobs`.
    mirrors: HashMap<String, Snapshot>,
    stop: bool,
    /// The thread has ended, however it ended: nothing queued is done, and
    /// whoever waits for an answer gets none at once.
    ended: bool,
    /// A mirror came after the thread ended, and the log was told.
    dropped_told: bool,
}

/// Locks the queue, also after a thread that held it ended in a panic.
fn queue_of(shared: &Shared) -> std::sync::MutexGuard<'_, Queue> {
    shared
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Marks the queue and the report ended when the thread ends, also by a
/// panic, and drops the jobs left in it, so that no one waits for an answer
/// that never comes.
struct Ending<'a>(&'a Shared, &'a Report);

impl Drop for Ending<'_> {
    fn drop(&mut self) {
        report_of(self.1).ended = true;
        let mut queue = queue_of(self.0);
        queue.ended = true;
        queue.jobs.clear();
        queue.mirrors.clear();
    }
}

type Shared = Arc<(Mutex<Queue>, Condvar)>;
type Report = Arc<Mutex<JournalReport>>;

/// Locks the report, also after a thread that held it ended in a panic.
fn report_of(report: &Report) -> std::sync::MutexGuard<'_, JournalReport> {
    report
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What holds writes back, as a slow disk or a write that hangs would.
/// Only in builds for tests and the driver.
#[cfg(feature = "driver")]
#[derive(Default)]
struct Holds {
    /// Every scene save waits this long first.
    slow_saves: Option<Duration>,
    /// Scene saves wait while it is set.
    saves: bool,
    /// Journal writes wait while it is set.
    journal: bool,
}

#[cfg(feature = "driver")]
type Hold = Arc<(Mutex<Holds>, Condvar)>;

/// Waits while `held` says so.
#[cfg(feature = "driver")]
fn wait_while(hold: &Hold, held: impl Fn(&Holds) -> bool) {
    let (lock, wake) = &**hold;
    let mut holds = lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    while held(&holds) {
        holds = wake
            .wait(holds)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
    }
}

pub struct Writer {
    shared: Shared,
    thread: Option<JoinHandle<()>>,
    /// How many failed mirrors were logged.
    logged: Arc<AtomicUsize>,
    report: Report,
    #[cfg(feature = "driver")]
    hold: Hold,
    root: PathBuf,
}

impl std::fmt::Debug for Writer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Writer")
    }
}

impl Writer {
    /// Starts the writer of the project in `root`.
    pub fn start(root: &Path, gate: WriteGate) -> Self {
        let shared: Shared = Arc::default();
        let logged = Arc::new(AtomicUsize::new(0));
        let report = Report::default();
        #[cfg(feature = "driver")]
        let hold = Hold::default();
        let work = Work {
            logged: logged.clone(),
            report: report.clone(),
            root: root.to_path_buf(),
            gate,
            #[cfg(feature = "driver")]
            hold: hold.clone(),
            live: HashMap::new(),
        };
        let thread = {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("estel-writer".to_owned())
                .spawn(move || work.run(&shared))
                .expect("a thread can be started")
        };
        Self {
            shared,
            thread: Some(thread),
            logged,
            report,
            #[cfg(feature = "driver")]
            hold,
            root: root.to_path_buf(),
        }
    }

    /// Reads what the journal holds now.
    pub fn with_report<T>(&self, read: impl FnOnce(&JournalReport) -> T) -> T {
        read(&report_of(&self.report))
    }

    /// Holds every scene save back from now on, as a write that hangs
    /// would, until `held` is false again. For tests.
    #[cfg(feature = "driver")]
    #[doc(hidden)]
    pub fn hold_saves(&self, held: bool) {
        self.change_holds(|holds| holds.saves = held);
    }

    /// Holds every journal write back from now on, as a write that hangs
    /// would, until `held` is false again. For tests.
    #[cfg(feature = "driver")]
    #[doc(hidden)]
    pub fn hold_journal(&self, held: bool) {
        self.change_holds(|holds| holds.journal = held);
    }

    /// Makes every scene save wait `delay` first, as a slow disk would.
    /// For tests and the driver.
    #[cfg(feature = "driver")]
    #[doc(hidden)]
    pub fn slow_saves(&self, delay: Option<Duration>) {
        self.change_holds(|holds| holds.slow_saves = delay);
    }

    #[cfg(feature = "driver")]
    fn change_holds(&self, change: impl FnOnce(&mut Holds)) {
        let (lock, wake) = &*self.hold;
        change(
            &mut lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        wake.notify_all();
    }

    /// How many failed mirrors were logged since the writer started.
    pub fn failures_logged(&self) -> usize {
        self.logged.load(Ordering::SeqCst)
    }

    /// Queues `job`; once the thread has ended the job is dropped, and with
    /// it the channel of its answer.
    fn push(&self, job: Job) {
        let mut queue = queue_of(&self.shared);
        if queue.ended {
            return;
        }
        queue.jobs.push_back(job);
        self.shared.1.notify_one();
    }

    /// Queues the save of a scene; the reply comes on the returned channel.
    /// No reply comes when the thread has ended.
    pub fn save(
        &self,
        doc: DocId,
        revision: u64,
        attempt: u64,
        path: PathBuf,
        text: String,
    ) -> Reply<SaveReply> {
        let (reply, answer) = pair();
        self.push(Job::Save {
            doc,
            revision,
            attempt,
            path,
            text,
            reply,
        });
        answer
    }

    /// Queues a mirror of a scene. While an earlier mirror of it still
    /// waits, only its snapshot is replaced: the queue never grows behind a
    /// slow disk.
    /// Once the thread has ended the mirror is dropped, and the first one
    /// dropped is logged.
    pub fn mirror(&self, snapshot: Snapshot) {
        let mut queue = queue_of(&self.shared);
        if queue.ended {
            if !std::mem::replace(&mut queue.dropped_told, true) {
                self.logged.fetch_add(1, Ordering::SeqCst);
                let file = journal::live_file(&self.root, &snapshot.scene);
                let shown = file.strip_prefix(&self.root).unwrap_or(&file);
                estel_io::log::line(
                    &self.root,
                    &format!(
                        "{} was not written: the journal has stopped; the unsaved text stays in memory",
                        shown.to_string_lossy().replace('\\', "/")
                    ),
                );
            }
            return;
        }
        let scene = snapshot.scene.clone();
        if queue.mirrors.insert(scene.clone(), snapshot).is_none() {
            queue.jobs.push_back(Job::Mirror(scene));
        }
        self.shared.1.notify_one();
    }

    /// Ends the thread where it is, as a writer that failed would end:
    /// the jobs queued behind this one are dropped. For tests.
    #[cfg(feature = "driver")]
    #[doc(hidden)]
    pub fn halt(&self) {
        self.push(Job::Halt);
    }

    pub fn clear(&self, scene: String, revision: u64) {
        self.push(Job::Clear { scene, revision });
    }

    /// Queues the removal of a pending entry, made only once the scene's
    /// text at `revision` is safe; the answer says whether it was removed.
    pub fn remove_after(&self, scene: Option<String>, revision: u64, file: PathBuf) -> Reply<bool> {
        let (reply, answer) = pair();
        self.push(Job::RemoveAfter {
            scene,
            revision,
            file,
            reply: Some(reply),
        });
        answer
    }

    /// Waits until everything queued so far is done.
    pub fn wait(&self) {
        let (reply, answer) = pair();
        self.push(Job::Barrier(reply));
        let _ = answer.recv();
    }

    /// Ends the thread after the jobs queued so far.
    pub fn finish(mut self) {
        self.wait();
        self.stop(false);
    }

    /// Ends the thread at once; queued jobs are dropped, as a stopped
    /// program would drop them. For tests.
    pub fn drop_now(mut self) {
        self.stop(true);
    }

    fn stop(&mut self, now: bool) {
        // A test that fails while a write is held must not wait for ever.
        #[cfg(feature = "driver")]
        self.change_holds(|holds| {
            holds.saves = false;
            holds.journal = false;
        });
        {
            let mut queue = queue_of(&self.shared);
            if now {
                queue.jobs.clear();
                queue.mirrors.clear();
            }
            queue.stop = true;
            self.shared.1.notify_one();
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        if self.thread.is_some() {
            self.stop(false);
        }
    }
}

/// What the thread keeps between jobs.
struct Work {
    logged: Arc<AtomicUsize>,
    /// What the journal holds. A pending entry is removed after a Restore
    /// only once the scene's written revision reaches the restored one; a
    /// failing scene is logged once until a mirror of it works.
    report: Report,
    root: PathBuf,
    gate: WriteGate,
    /// Only in builds for tests and the driver: never in the program.
    #[cfg(feature = "driver")]
    hold: Hold,
    /// The revision each scene's live entry holds.
    live: HashMap<String, u64>,
}

impl Work {
    fn run(mut self, shared: &Shared) {
        let report = self.report.clone();
        let _ending = Ending(shared, &report);
        let wake = &shared.1;
        loop {
            let (job, snapshot) = {
                let mut queue = queue_of(shared);
                loop {
                    if let Some(job) = queue.jobs.pop_front() {
                        let snapshot = match &job {
                            Job::Mirror(scene) => queue.mirrors.remove(scene),
                            _ => None,
                        };
                        break (job, snapshot);
                    }
                    if queue.stop {
                        return;
                    }
                    queue = wake
                        .wait(queue)
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                }
            };
            #[cfg(feature = "driver")]
            if matches!(job, Job::Halt) {
                return;
            }
            self.run_job(job, snapshot);
        }
    }

    fn run_job(&mut self, job: Job, snapshot: Option<Snapshot>) {
        match job {
            Job::Save {
                doc,
                revision,
                attempt,
                path,
                text,
                reply,
            } => {
                #[cfg(feature = "driver")]
                {
                    let slow = self.hold.0.lock().map_or(None, |holds| holds.slow_saves);
                    if let Some(delay) = slow {
                        std::thread::sleep(delay);
                    }
                    wait_while(&self.hold, |holds| holds.saves);
                }
                let result = self.gate.write(&path, &text);
                reply.send(SaveReply {
                    doc,
                    revision,
                    attempt,
                    text_hash: estel_io::hash::hex16(text.as_bytes()),
                    result,
                });
            }
            Job::Mirror(_) => {
                if let Some(snapshot) = snapshot {
                    self.mirror(snapshot);
                }
            }
            Job::Clear { scene, revision } => {
                let newer = self.live.get(&scene).is_some_and(|live| *live > revision);
                if !newer && journal::clear_live(&self.root, &self.gate, &scene).is_ok() {
                    self.live.remove(&scene);
                }
            }
            Job::RemoveAfter {
                scene,
                revision,
                file,
                reply,
            } => {
                let safe = scene.as_ref().is_none_or(|scene| {
                    report_of(&self.report)
                        .written
                        .get(scene)
                        .is_some_and(|safe| *safe >= revision)
                });
                let removed =
                    safe && journal::remove_pending(&self.root, &self.gate, &file).is_ok();
                if let Some(reply) = reply {
                    reply.send(removed);
                }
            }
            Job::Barrier(reply) => reply.send(()),
            #[cfg(feature = "driver")]
            Job::Halt => {}
        }
    }

    fn mirror(&mut self, snapshot: Snapshot) {
        let Snapshot {
            scene,
            path,
            file,
            revision,
            base_hash,
            mut doc,
            stamp,
        } = snapshot;
        #[cfg(feature = "driver")]
        wait_while(&self.hold, |holds| holds.journal);
        // An older text never replaces a newer one in the journal.
        let older = report_of(&self.report)
            .written
            .get(&scene)
            .is_some_and(|written| *written > revision);
        if older {
            return;
        }
        let written = text_of(&mut doc, stamp.as_deref(), &file)
            .map_err(|error| error.to_string())
            .and_then(|text| {
                let entry = Entry::new(&scene, &path, text, base_hash);
                journal::write_live(&self.root, &self.gate, &entry).map_err(|e| e.to_string())
            });
        match written {
            Ok(()) => {
                self.live.insert(scene.clone(), revision);
                let mut report = report_of(&self.report);
                let safe = report.written.entry(scene.clone()).or_default();
                *safe = (*safe).max(revision);
                report.failing.remove(&scene);
            }
            Err(_) => {
                if report_of(&self.report).failing.insert(scene.clone()) {
                    self.logged.fetch_add(1, Ordering::SeqCst);
                    let file = journal::live_file(&self.root, &scene);
                    let shown = file.strip_prefix(&self.root).unwrap_or(&file);
                    estel_io::log::line(
                        &self.root,
                        &format!(
                            "{} could not be written; the unsaved text stays in memory",
                            shown.display()
                        ),
                    );
                }
            }
        }
    }
}
