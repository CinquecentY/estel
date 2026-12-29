//! A sweep of random documents through random runs of typing, waiting,
//! saving, stopping, starting, Restore, Discard and deciding later. After
//! every start, the last text of each scene that was safe (saved, or in the
//! journal) is in its file or offered, and every offered text that was not
//! restored or discarded is offered still.
//!
//! It runs only when `ESTEL_RECOVERY_SWEEP_SECONDS` names how long it may
//! take: `ESTEL_RECOVERY_SWEEP_SECONDS=540 cargo test -p estel-workspace
//! --test recovery_sweep -- --nocapture`. A failing seed is printed; set
//! `ESTEL_RECOVERY_SWEEP_SEED` to run that one alone.

mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use estel_io::journal::body_of;
use estel_workspace::{MIRROR_EVERY, WorkspaceSession};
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

struct Counts {
    steps: usize,
    starts: usize,
    stops: usize,
    restores: usize,
    discards: usize,
}

fn settle(session: &Entity<WorkspaceSession>, cx: &mut TestAppContext) {
    cx.executor().advance_clock(MIRROR_EVERY);
    cx.run_until_parked();
    session.read_with(cx, |s, _| s.wait_for_writes());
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

fn run(seed: u64, cx: &mut TestAppContext, counts: &mut Counts) {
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
    for _ in 0..20 + random.below(40) {
        counts.steps += 1;
        match random.below(12) {
            0..=4 => {
                let ids = session.read_with(cx, |s, _| s.store().ids().to_vec());
                let doc = ids[random.below(ids.len())];
                common::type_at_end(&session, doc, random.pick(WORDS), cx);
                let (scene, text) = session.read_with(cx, |s, _| {
                    let scene = s.store().get(doc).unwrap().scene_id.clone().unwrap();
                    (scene, s.body_now(doc).unwrap())
                });
                model.later.entry(scene).or_default().push(text);
            }
            5 => {
                settle(&session, cx);
                // Every changed scene is in a live entry now.
                model.all_safe(bodies(&session, cx));
            }
            6 => {
                let failed = session.update(cx, |s, _| s.save_dirty());
                assert!(failed.is_empty(), "seed {seed}: a save failed");
                session.read_with(cx, |s, _| s.wait_for_writes());
                model.all_safe(bodies(&session, cx));
            }
            7 | 8 => {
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
            // Deciding later changes nothing.
            _ => {}
        }
        assert_eq!(
            offered(&session, cx),
            model.offered,
            "seed {seed}: the offered texts changed by themselves"
        );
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
    let mut counts = Counts {
        steps: 0,
        starts: 0,
        stops: 0,
        restores: 0,
        discards: 0,
    };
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
        run(seed, cx, &mut counts);
        seeds += 1;
        if std::env::var("ESTEL_RECOVERY_SWEEP_SEED").is_ok() {
            break;
        }
    }
    println!(
        "seeds {first}..{} ({seeds}), steps {}, starts {}, stops {}, restores {}, discards {}, {:.0?}",
        first + seeds,
        counts.steps,
        counts.starts,
        counts.stops,
        counts.restores,
        counts.discards,
        began.elapsed()
    );
}

/// Seeds that once found a fault, run every time.
#[gpui_kit::test]
async fn runs_that_once_failed_keep_every_safe_text(cx: &mut TestAppContext) {
    let mut counts = Counts {
        steps: 0,
        starts: 0,
        stops: 0,
        restores: 0,
        discards: 0,
    };
    // A newer text saved by a stopped save; a restore over the same words
    // written another way; a restore of the very text the scene held, not
    // yet saved.
    for seed in [1798559019, 1798559297, 1798561274] {
        run(seed, cx, &mut counts);
    }
}
