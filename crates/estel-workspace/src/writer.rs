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
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use estel_core::SceneDoc;
use estel_io::gate::{GateError, WriteGate};
use estel_io::journal::{self, Entry};

use crate::document_store::{DocId, text_of};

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

/// What a save of one scene gives back.
#[derive(Debug)]
pub struct SaveReply {
    pub doc: DocId,
    pub revision: u64,
    pub text_hash: String,
    pub result: Result<(), GateError>,
}

enum Job {
    Save {
        doc: DocId,
        revision: u64,
        path: PathBuf,
        text: String,
        reply: Sender<SaveReply>,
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
        reply: Option<Sender<bool>>,
    },
    Barrier(Sender<()>),
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    /// The newest snapshot of each scene whose mirror waits in `jobs`.
    mirrors: HashMap<String, Snapshot>,
    stop: bool,
}

type Shared = Arc<(Mutex<Queue>, Condvar)>;

pub struct Writer {
    shared: Shared,
    thread: Option<JoinHandle<()>>,
    /// How many failed mirrors were logged.
    logged: Arc<AtomicUsize>,
}

impl std::fmt::Debug for Writer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Writer")
    }
}

impl Writer {
    /// Starts the writer of the project in `root`.
    pub fn start(root: &Path, gate: WriteGate, slow_saves: Option<Duration>) -> Self {
        let shared: Shared = Arc::default();
        let logged = Arc::new(AtomicUsize::new(0));
        #[cfg(not(feature = "driver"))]
        let _ = slow_saves;
        let work = Work {
            logged: logged.clone(),
            root: root.to_path_buf(),
            gate,
            #[cfg(feature = "driver")]
            slow_saves,
            live: HashMap::new(),
            safe: HashMap::new(),
            failing: HashSet::new(),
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
        }
    }

    /// How many failed mirrors were logged since the writer started.
    pub fn failures_logged(&self) -> usize {
        self.logged.load(Ordering::SeqCst)
    }

    fn push(&self, job: Job) {
        let (lock, wake) = &*self.shared;
        let mut queue = lock.lock().expect("the writer's queue");
        queue.jobs.push_back(job);
        wake.notify_one();
    }

    /// Queues the save of a scene; the reply comes on the returned channel.
    pub fn save(
        &self,
        doc: DocId,
        revision: u64,
        path: PathBuf,
        text: String,
    ) -> Receiver<SaveReply> {
        let (reply, answer) = channel();
        self.push(Job::Save {
            doc,
            revision,
            path,
            text,
            reply,
        });
        answer
    }

    /// Queues a mirror of a scene. While an earlier mirror of it still
    /// waits, only its snapshot is replaced: the queue never grows behind a
    /// slow disk.
    pub fn mirror(&self, snapshot: Snapshot) {
        let (lock, wake) = &*self.shared;
        let mut queue = lock.lock().expect("the writer's queue");
        let scene = snapshot.scene.clone();
        if queue.mirrors.insert(scene.clone(), snapshot).is_none() {
            queue.jobs.push_back(Job::Mirror(scene));
        }
        wake.notify_one();
    }

    pub fn clear(&self, scene: String, revision: u64) {
        self.push(Job::Clear { scene, revision });
    }

    /// Queues the removal of a pending entry, made only once the scene's
    /// text at `revision` is safe; the answer says whether it was removed.
    pub fn remove_after(
        &self,
        scene: Option<String>,
        revision: u64,
        file: PathBuf,
    ) -> Receiver<bool> {
        let (reply, answer) = channel();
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
        let (reply, answer) = channel();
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
        {
            let (lock, wake) = &*self.shared;
            let mut queue = lock.lock().expect("the writer's queue");
            if now {
                queue.jobs.clear();
                queue.mirrors.clear();
            }
            queue.stop = true;
            wake.notify_one();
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
    root: PathBuf,
    gate: WriteGate,
    /// Only in builds for tests and the driver: never in the program.
    #[cfg(feature = "driver")]
    slow_saves: Option<Duration>,
    /// The revision each scene's live entry holds.
    live: HashMap<String, u64>,
    /// The highest revision of each scene written to its live entry. A
    /// pending entry is removed after a Restore only once this reaches the
    /// restored revision.
    safe: HashMap<String, u64>,
    /// Scenes whose last mirror failed: logged once until one works.
    failing: HashSet<String>,
}

impl Work {
    fn run(mut self, shared: &Shared) {
        let (lock, wake) = &**shared;
        loop {
            let (job, snapshot) = {
                let mut queue = lock.lock().expect("the writer's queue");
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
                    queue = wake.wait(queue).expect("the writer's queue");
                }
            };
            self.run_job(job, snapshot);
        }
    }

    fn run_job(&mut self, job: Job, snapshot: Option<Snapshot>) {
        match job {
            Job::Save {
                doc,
                revision,
                path,
                text,
                reply,
            } => {
                #[cfg(feature = "driver")]
                if let Some(delay) = self.slow_saves {
                    std::thread::sleep(delay);
                }
                let result = self.gate.write(&path, &text);
                let _ = reply.send(SaveReply {
                    doc,
                    revision,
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
                let safe = scene
                    .as_ref()
                    .is_none_or(|scene| self.safe.get(scene).is_some_and(|safe| *safe >= revision));
                let removed =
                    safe && journal::remove_pending(&self.root, &self.gate, &file).is_ok();
                if let Some(reply) = reply {
                    let _ = reply.send(removed);
                }
            }
            Job::Barrier(reply) => {
                let _ = reply.send(());
            }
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
        let written = text_of(&mut doc, stamp.as_deref(), &file)
            .map_err(|error| error.to_string())
            .and_then(|text| {
                let entry = Entry::new(&scene, &path, text, base_hash);
                journal::write_live(&self.root, &self.gate, &entry).map_err(|e| e.to_string())
            });
        match written {
            Ok(()) => {
                self.live.insert(scene.clone(), revision);
                let safe = self.safe.entry(scene.clone()).or_default();
                *safe = (*safe).max(revision);
                self.failing.remove(&scene);
            }
            Err(_) => {
                if self.failing.insert(scene.clone()) {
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
