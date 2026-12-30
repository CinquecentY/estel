//! A sweep of random documents through random runs of typing, marks, undo,
//! waiting, saving (at once or in the background), writes that hang or fail,
//! stopping, starting, `Close Anyway`, Restore, Discard and deciding later.
//! After every start, the last text of each scene that was safe (saved, or
//! in the journal) is in its file or offered, and every offered text that
//! was not restored or discarded is offered still.
//!
//! It runs only when `ESTEL_RECOVERY_SWEEP_SECONDS` names how long it may
//! take: `ESTEL_RECOVERY_SWEEP_SECONDS=540 cargo test -p estel-workspace
//! --test recovery_sweep -- --nocapture`. A failing seed is printed; set
//! `ESTEL_RECOVERY_SWEEP_SEED` to run that one alone.

mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use estel_core::MarkFlags;
use estel_core::edit::{Cursor, Point, Selection, toggle_mark};
use estel_io::journal::body_of;
use estel_workspace::{
    DocId, DocSelection, Intent, JOURNAL_CHECK_EVERY, MIRROR_EVERY, Stamp, WorkspaceSession,
};
use gpui_kit::{AppContext, Entity, TestAppContext};

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

const WORDS: &[&str] = &[
    " the",
    " lamp",
    " Mara’s",
    " river",
    " *quiet*",
    " —",
    " “Wait,”",
    " don’t",
    " café",
    " 日本",
    " 👩‍👩‍👧",
    "  ",
    "...",
    " [TODO: fix]",
];

fn scene_text(random: &mut Lcg, n: usize) -> String {
    let mut text = format!("---\nid: scn_{n:08x}\ntitle: Scene {n}\n---\n\n");
    for _ in 0..1 + random.below(4) {
        for _ in 0..1 + random.below(10) {
            text.push_str(random.pick(WORDS).trim_start());
            text.push(' ');
        }
        text.push_str("end.\n\n");
    }
    text
}

/// Which text each scene must still have somewhere, and which offered
/// texts must still be offered.
#[derive(Default)]
struct Model {
    safe: BTreeMap<String, String>,
    /// The texts a scene had after its safe one: a stop may have let one
    /// of them through to the file or the journal as well.
    later: BTreeMap<String, Vec<String>>,
    offered: Vec<String>,
}

impl Model {
    fn all_safe(&mut self, now: BTreeMap<String, String>) {
        self.safe = now;
        self.later.clear();
    }
}

#[derive(Default)]
struct Counts {
    steps: usize,
    starts: usize,
    stops: usize,
    restores: usize,
    discards: usize,
    marks: usize,
    undos: usize,
    background: usize,
    hangs: usize,
    failing: usize,
    /// Waits after which the session said crash recovery is off.
    off: usize,
    closes: usize,
}

fn settle(session: &Entity<WorkspaceSession>, cx: &mut TestAppContext) {
    cx.executor().advance_clock(MIRROR_EVERY);
    cx.run_until_parked();
    session.read_with(cx, |s, _| s.wait_for_writes());
}

/// Waits long enough for the session to try a failed journal write again.
fn settle_and_retry(session: &Entity<WorkspaceSession>, cx: &mut TestAppContext) {
    settle(session, cx);
    cx.executor().advance_clock(JOURNAL_CHECK_EVERY);
    cx.run_until_parked();
    session.read_with(cx, |s, _| s.wait_for_writes());
}

/// Lets the answers of saves already written come back to the session.
fn settle_saves(session: &Entity<WorkspaceSession>, cx: &mut TestAppContext) {
    session.read_with(cx, |s, _| s.wait_for_writes());
    cx.executor()
        .advance_clock(estel_workspace::SAVE_LOOK_EVERY);
    cx.run_until_parked();
}

/// Makes every scene file and live journal entry read-only, or writable
/// again: saves and journal writes over them fail while it lasts. Only on
/// Windows, where a read-only file cannot be replaced.
#[cfg_attr(not(windows), allow(unused_variables))]
fn set_blocked(root: &Path, on: bool) {
    #[cfg(windows)]
    for folder in [
        root.join("manuscript").join("Chapter"),
        estel_io::journal::recovery_dir(root).join(estel_io::journal::LIVE),
    ] {
        let Ok(items) = std::fs::read_dir(folder) else {
            continue;
        };
        // The writer may take an entry away meanwhile.
        for item in items.flatten() {
            let Ok(metadata) = item.metadata() else {
                continue;
            };
            let mut permissions = metadata.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            permissions.set_readonly(on);
            let _ = std::fs::set_permissions(item.path(), permissions);
        }
    }
}

fn scene_of(session: &Entity<WorkspaceSession>, doc: DocId, cx: &TestAppContext) -> String {
    session.read_with(cx, |s, _| {
        s.store().get(doc).unwrap().scene_id.clone().unwrap()
    })
}

/// The scene of `doc` changed: its new text may reach its file or the
/// journal from now on.
fn note_change(
    session: &Entity<WorkspaceSession>,
    doc: DocId,
    model: &mut Model,
    cx: &TestAppContext,
) {
    let scene = scene_of(session, doc, cx);
    let text = session.read_with(cx, |s, _| s.body_now(doc).unwrap());
    model.later.entry(scene).or_default().push(text);
}

/// The scenes whose files hold their text now are safe.
fn promote_saved(session: &Entity<WorkspaceSession>, model: &mut Model, cx: &TestAppContext) {
    let now = bodies(session, cx);
    let clean: Vec<DocId> = session.read_with(cx, |s, _| {
        s.store()
            .ids()
            .iter()
            .copied()
            .filter(|doc| !s.is_dirty(*doc))
            .collect()
    });
    for doc in clean {
        let scene = scene_of(session, doc, cx);
        if let Some(text) = now.get(&scene) {
            model.safe.insert(scene.clone(), text.clone());
            model.later.remove(&scene);
        }
    }
}

fn any_doc(session: &Entity<WorkspaceSession>, random: &mut Lcg, cx: &TestAppContext) -> DocId {
    let ids = session.read_with(cx, |s, _| s.store().ids().to_vec());
    ids[random.below(ids.len())]
}

fn type_word(
    session: &Entity<WorkspaceSession>,
    model: &mut Model,
    random: &mut Lcg,
    cx: &mut TestAppContext,
) {
    let doc = any_doc(session, random, cx);
    common::type_at_end(session, doc, random.pick(WORDS), cx);
    note_change(session, doc, model, cx);
}

/// Bold, italic or strike over a random stretch of the first paragraph.
fn mark(
    session: &Entity<WorkspaceSession>,
    model: &mut Model,
    random: &mut Lcg,
    cx: &mut TestAppContext,
) -> bool {
    let doc = any_doc(session, random, cx);
    let flag = [MarkFlags::BOLD, MarkFlags::ITALIC, MarkFlags::STRIKE][random.below(3)];
    let marked = session.update(cx, |s, cx| {
        let blocks = s.store().get(doc).unwrap().doc.blocks.clone();
        let text = blocks[0].text();
        let edges: Vec<usize> = text
            .char_indices()
            .map(|(at, _)| at)
            .chain([text.len()])
            .collect();
        if edges.len() < 2 {
            return false;
        }
        let a = random.below(edges.len() - 1);
        let b = a + 1 + random.below(edges.len() - 1 - a);
        let (start, end) = (edges[a], edges[b]);
        let selection = Selection {
            anchor: Point {
                index: 0,
                byte: start,
            },
            head: Point {
                index: 0,
                byte: end,
            },
        };
        let Some(edit) = toggle_mark(&blocks, selection, flag) else {
            return false;
        };
        let block = blocks[0].id;
        let before = DocSelection {
            doc,
            anchor: Cursor { block, byte: start },
            head: Cursor { block, byte: end },
        };
        let stamp = Stamp {
            origin: None,
            now: Instant::now(),
        };
        s.apply_edit(doc, edit, Intent::Atomic, before, stamp, cx)
            .expect("a mark applies");
        true
    });
    if marked {
        note_change(session, doc, model, cx);
    }
    marked
}

/// Every scene's text now, by its id.
fn bodies(session: &Entity<WorkspaceSession>, cx: &TestAppContext) -> BTreeMap<String, String> {
    session.read_with(cx, |s, _| {
        s.store()
            .ids()
            .iter()
            .filter_map(|doc| {
                let scene = s.store().get(*doc)?.scene_id.clone()?;
                Some((scene, s.body_now(*doc)?))
            })
            .collect()
    })
}

fn offered(session: &Entity<WorkspaceSession>, cx: &TestAppContext) -> Vec<String> {
    session.read_with(cx, |s, _| {
        s.recovery()
            .iter()
            .map(|offered| body_of(&offered.entry.text))
            .collect()
    })
}

fn start(
    root: &Path,
    model: &mut Model,
    seed: u64,
    cx: &mut TestAppContext,
) -> Entity<WorkspaceSession> {
    let (session, skipped) = WorkspaceSession::open_project(root).unwrap();
    assert!(skipped.is_empty(), "seed {seed}: a scene was not read");
    let session = cx.new(|_| session);
    assert!(
        session.update(cx, |s, _| s.take_damaged()).is_empty(),
        "seed {seed}: a journal file was damaged"
    );
    let files = bodies(&session, cx);
    let now = offered(&session, cx);
    for (scene, text) in &model.safe {
        let later = model
            .later
            .get(scene)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let held = |found: &String| found == text || later.contains(found);
        assert!(
            files.get(scene).is_some_and(held) || now.iter().any(held),
            "seed {seed}: the safe text of {scene} is gone: {text:?}\nfiles {files:?}\noffered {now:?}"
        );
    }
    let mut left = now.clone();
    for text in &model.offered {
        let at = left.iter().position(|t| t == text);
        assert!(
            at.is_some(),
            "seed {seed}: an offered text is gone: {text:?}"
        );
        left.remove(at.unwrap());
    }
    model.all_safe(files);
    model.offered = now;
    session
}

/// One random run. With `wide`, it also marks, undoes, saves in the
/// background, holds a save back, fails writes and closes with unsaved text;
/// without it, the runs of the seeds kept below stay as they were.
fn run(seed: u64, wide: bool, cx: &mut TestAppContext, counts: &mut Counts) {
    let mut random = Lcg(seed);
    let dir = tempfile::tempdir().unwrap();
    let names: Vec<String> = (0..1 + random.below(3))
        .map(|n| format!("s{n}.md"))
        .collect();
    let texts: Vec<String> = (0..names.len())
        .map(|n| scene_text(&mut random, n + 1))
        .collect();
    let files: Vec<(&str, &str)> = names
        .iter()
        .zip(&texts)
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    estel_io::project::write_plain_project(dir.path(), "Sweep", &files).unwrap();
    let mut model = Model::default();
    let mut session = start(dir.path(), &mut model, seed, cx);
    counts.starts += 1;
    // Whether the files and live entries are read-only now.
    let mut blocked = false;
    for _ in 0..20 + random.below(40) {
        counts.steps += 1;
        let step = if wide {
            random.below(20)
        } else {
            random.below(12)
        };
        match step {
            0..=4 | 18 | 19 => type_word(&session, &mut model, &mut random, cx),
            5 if !wide => {
                settle(&session, cx);
                // Every changed scene is in a live entry now.
                model.all_safe(bodies(&session, cx));
            }
            5 => {
                settle_and_retry(&session, cx);
                if session.read_with(cx, |s, _| s.recovery_off(Instant::now())) {
                    counts.off += 1;
                }
                if blocked {
                    promote_saved(&session, &mut model, cx);
                } else {
                    // Every changed scene is in a live entry now.
                    model.all_safe(bodies(&session, cx));
                }
            }
            6 => {
                let failed = session.update(cx, |s, _| s.save_dirty());
                session.read_with(cx, |s, _| s.wait_for_writes());
                if blocked {
                    promote_saved(&session, &mut model, cx);
                } else {
                    assert!(failed.is_empty(), "seed {seed}: a save failed");
                    model.all_safe(bodies(&session, cx));
                }
            }
            7 | 8 => {
                if blocked {
                    set_blocked(dir.path(), false);
                    blocked = false;
                }
                // A stop, sometimes in the middle of a mirror or a save.
                if random.below(2) == 0 {
                    let changes = random.below(6) as u32;
                    session.read_with(cx, |s, _| s.store().gate().stop_after(changes));
                    if random.below(2) == 0 {
                        settle(&session, cx);
                    } else {
                        session.update(cx, |s, _| {
                            s.save_dirty();
                            s.wait_for_writes();
                        });
                    }
                }
                session.update(cx, |s, _| s.abandon());
                counts.stops += 1;
                session = start(dir.path(), &mut model, seed, cx);
                counts.starts += 1;
            }
            9 => {
                if model.offered.is_empty() {
                    continue;
                }
                let index = random.below(model.offered.len());
                let was = bodies(&session, cx);
                let restored = session.update(cx, |s, cx| s.restore(index, Instant::now(), cx));
                if let Ok(doc) = restored {
                    counts.restores += 1;
                    let text = model.offered.remove(index);
                    let scene = session
                        .read_with(cx, |s, _| s.store().get(doc).unwrap().scene_id.clone())
                        .unwrap();
                    assert_eq!(
                        bodies(&session, cx).get(&scene),
                        Some(&text),
                        "seed {seed}: Restore put in another text; was {was:?}"
                    );
                    model.later.remove(&scene);
                    model.safe.insert(scene, text);
                } else {
                    // A Restore the journal could not take may still have
                    // put its text in, as a step that can be undone.
                    for (scene, text) in bodies(&session, cx) {
                        if was.get(&scene) != Some(&text) {
                            model.later.entry(scene).or_default().push(text);
                        }
                    }
                }
            }
            10 => {
                if model.offered.is_empty() {
                    continue;
                }
                let index = random.below(model.offered.len());
                if session.update(cx, |s, _| s.discard(index)).is_ok() {
                    counts.discards += 1;
                    model.offered.remove(index);
                }
            }
            12 => {
                if mark(&session, &mut model, &mut random, cx) {
                    counts.marks += 1;
                }
            }
            13 => {
                let ids = session.read_with(cx, |s, _| s.store().ids().to_vec());
                let undone = session.update(cx, |s, cx| s.undo(&ids, None, cx));
                if let Some(selection) = undone {
                    counts.undos += 1;
                    note_change(&session, selection.doc, &mut model, cx);
                }
            }
            14 => {
                // `Ctrl+S`: the saves go to the writer and the typing goes on.
                counts.background += 1;
                session.update(cx, |s, cx| s.save_dirty_in_background(cx));
                if random.below(2) == 0 {
                    settle_saves(&session, cx);
                    promote_saved(&session, &mut model, cx);
                }
            }
            15 => {
                // A save that hangs while the writer types on.
                counts.hangs += 1;
                session.read_with(cx, |s, _| s.hold_saves(true));
                session.update(cx, |s, cx| s.save_dirty_in_background(cx));
                cx.run_until_parked();
                for _ in 0..random.below(3) {
                    type_word(&session, &mut model, &mut random, cx);
                }
                cx.executor().advance_clock(MIRROR_EVERY);
                cx.run_until_parked();
                if random.below(2) == 0 {
                    session.read_with(cx, |s, _| s.hold_saves(false));
                    settle_saves(&session, cx);
                    promote_saved(&session, &mut model, cx);
                } else {
                    // Stopped while the save hangs.
                    let changes = random.below(3) as u32;
                    session.read_with(cx, |s, _| {
                        s.store().gate().stop_after(changes);
                        s.hold_saves(false);
                    });
                    if blocked {
                        set_blocked(dir.path(), false);
                        blocked = false;
                    }
                    session.update(cx, |s, _| s.abandon());
                    counts.stops += 1;
                    session = start(dir.path(), &mut model, seed, cx);
                    counts.starts += 1;
                }
            }
            16 => {
                blocked = !blocked;
                if blocked {
                    counts.failing += 1;
                    // Mostly with unsaved text in the journal, so that its
                    // next writes fail too.
                    if random.below(4) != 0 {
                        type_word(&session, &mut model, &mut random, cx);
                        settle(&session, cx);
                    }
                }
                set_blocked(dir.path(), blocked);
            }
            17 => {
                // `Close Anyway`: every unsaved text goes to the journal.
                if blocked {
                    set_blocked(dir.path(), false);
                    blocked = false;
                }
                counts.closes += 1;
                model.all_safe(bodies(&session, cx));
                session.update(cx, |s, _| s.release());
                session = start(dir.path(), &mut model, seed, cx);
                counts.starts += 1;
            }
            // Deciding later changes nothing.
            _ => {}
        }
        assert_eq!(
            offered(&session, cx),
            model.offered,
            "seed {seed}: the offered texts changed by themselves"
        );
    }
    if blocked {
        set_blocked(dir.path(), false);
    }
    session.update(cx, |s, _| s.abandon());
    start(dir.path(), &mut model, seed, cx);
}

#[gpui_kit::test]
async fn random_runs_keep_every_safe_text(cx: &mut TestAppContext) {
    let seconds: u64 = match std::env::var("ESTEL_RECOVERY_SWEEP_SECONDS") {
        Ok(value) => value.parse().expect("a number of seconds"),
        Err(_) => return,
    };
    let mut counts = Counts::default();
    let began = Instant::now();
    let first: u64 = std::env::var("ESTEL_RECOVERY_SWEEP_SEED")
        .ok()
        .and_then(|seed| seed.parse().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs()
        });
    println!("first seed {first}");
    let mut seeds = 0;
    while began.elapsed() < Duration::from_secs(seconds) {
        let seed = first + seeds;
        run(seed, true, cx, &mut counts);
        seeds += 1;
        if std::env::var("ESTEL_RECOVERY_SWEEP_SEED").is_ok() {
            break;
        }
    }
    println!(
        "seeds {first}..{} ({seeds}), steps {}, starts {}, stops {}, restores {}, discards {}, \
         marks {}, undos {}, saves in the background {}, hanging saves {}, failing spells {}, \
         recovery off {}, closes with unsaved text {}, {:.0?}",
        first + seeds,
        counts.steps,
        counts.starts,
        counts.stops,
        counts.restores,
        counts.discards,
        counts.marks,
        counts.undos,
        counts.background,
        counts.hangs,
        counts.failing,
        counts.off,
        counts.closes,
        began.elapsed()
    );
}

/// Seeds that once found a fault, run every time.
#[gpui_kit::test]
async fn runs_that_once_failed_keep_every_safe_text(cx: &mut TestAppContext) {
    let mut counts = Counts::default();
    // A newer text saved by a stopped save; a restore over the same words
    // written another way; a restore of the very text the scene held, not
    // yet saved.
    for seed in [1798559019, 1798559297, 1798561274] {
        run(seed, false, cx, &mut counts);
    }
}
