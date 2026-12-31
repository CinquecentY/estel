//! A clean close, by each of its three ways, writes the changed scene, then
//! `workspace.json`, then the window's place in `config.yaml`, then the
//! project's entry in the recent list, and lets go of the lock last.
//! Watched from beside it as it runs, as a program stopped at that moment
//! would leave them, every file is whole, old or new, and the typed word is
//! in the scene's file or in the journal, also halfway through the list's
//! own write.
//!
//! The watch only lists folders: a file held open, even to read it, makes
//! the atomic replace of that file fail on Windows.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::SystemTime;

use estel_io::journal::{LIVE, recovery_dir};
use estel_io::recent;
use estel_workspace::MIRROR_EVERY;
use gpui_kit::TestAppContext;

use crate::close::{close, opened, type_text};
use crate::{Settings, with};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Close,
    Quit,
    Switch,
}

/// What reaches the disk, in the order a close must keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Scene,
    Workspace,
    Config,
    List,
    Journal,
    Lock,
}

/// A file's time and size, as its folder's listing gives them. Every write
/// is a new file put in place, so a new stamp is a new version.
type Stamp = Option<(SystemTime, u64)>;

/// Where each watched file is: its folder and its name.
struct Paths {
    files: [(PathBuf, &'static str); 6],
    settings: PathBuf,
}

impl Paths {
    fn new(root: &Path, settings: &Settings) -> Self {
        let folder = settings.0.path().to_path_buf();
        Self {
            files: [
                (root.join("manuscript/Chapter"), "a.md"),
                (root.join(".story"), "workspace.json"),
                (folder.clone(), estel_io::config::FILE_NAME),
                (folder.clone(), recent::FILE_NAME),
                (recovery_dir(root).join(LIVE), "a1.json"),
                (root.join(".story"), ".lock"),
            ],
            settings: folder,
        }
    }

    fn path(&self, step: Step) -> PathBuf {
        let (folder, name) = &self.files[step as usize];
        folder.join(name)
    }

    /// One look: the stamp of every watched file, and the atomic writer's
    /// own temporary file in the settings folder, when one is there. The
    /// files are looked at last step first, each in a listing of its own,
    /// so a step this look sees has every step before it seen too.
    fn look(&self) -> ([Stamp; 6], Option<String>) {
        let mut stamps = [None; 6];
        for (at, (folder, name)) in self.files.iter().enumerate().rev() {
            stamps[at] = listing(folder).get(*name).copied();
        }
        let leftover = listing(&self.settings)
            .into_keys()
            .find(|name| estel_io::fs::is_leftover_temp(name));
        (stamps, leftover)
    }
}

fn listing(folder: &Path) -> HashMap<String, (SystemTime, u64)> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return HashMap::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            // From the listing itself; the file is never opened.
            let meta = entry.metadata().ok()?;
            let name = entry.file_name().to_string_lossy().into_owned();
            Some((name, (meta.modified().ok()?, meta.len())))
        })
        .collect()
}

const STEPS: [Step; 6] = [
    Step::Scene,
    Step::Workspace,
    Step::Config,
    Step::List,
    Step::Journal,
    Step::Lock,
];

/// What a stop at one moment leaves.
#[derive(Debug, Clone)]
struct Snapshot {
    stamps: [Stamp; 6],
    leftover: Option<String>,
    /// The steps seen by this look and those before it.
    after: Vec<Step>,
}

struct Seen {
    before: [Stamp; 6],
    /// Each step, the look that first saw it, and its file's stamp then.
    steps: Vec<(Step, u64, Stamp)>,
    snapshots: Vec<Snapshot>,
}

impl Seen {
    fn first(&self, step: Step) -> Option<Stamp> {
        self.steps
            .iter()
            .find(|(s, _, _)| *s == step)
            .map(|(_, _, stamp)| *stamp)
    }
}

/// Looks at the folders again and again from another thread until told to
/// stop, noting when each step first shows and what a stop there leaves.
struct Watch {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<Seen>,
}

impl Watch {
    fn start(paths: Paths) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let told = stop.clone();
        let before = paths.look().0;
        let thread = std::thread::spawn(move || {
            let mut seen = Seen {
                before,
                steps: Vec::new(),
                snapshots: Vec::new(),
            };
            let mut look = 0;
            let mut last = false;
            while !last {
                last = told.load(Ordering::SeqCst);
                look += 1;
                let (stamps, leftover) = paths.look();
                let fresh: Vec<Step> = STEPS
                    .into_iter()
                    .filter(|step| match step {
                        // The writer may write the journal's entry again;
                        // its step is the entry gone.
                        Step::Journal => stamps[*step as usize].is_none(),
                        _ => stamps[*step as usize] != before[*step as usize],
                    })
                    .filter(|step| !seen.steps.iter().any(|(s, _, _)| s == step))
                    .collect();
                let after: Vec<Step> = seen
                    .steps
                    .iter()
                    .map(|(s, _, _)| *s)
                    .chain(fresh.iter().copied())
                    .collect();
                let new_leftover = leftover.is_some()
                    && !seen
                        .snapshots
                        .iter()
                        .any(|s| s.leftover.is_some() && s.after == after);
                if !after.contains(&Step::Lock) && (!fresh.is_empty() || new_leftover) {
                    seen.snapshots.push(Snapshot {
                        stamps,
                        leftover,
                        after,
                    });
                }
                seen.steps.extend(
                    fresh
                        .into_iter()
                        .map(|step| (step, look, stamps[step as usize])),
                );
            }
            seen
        });
        Self { stop, thread }
    }

    fn end(self) -> Seen {
        self.stop.store(true, Ordering::SeqCst);
        self.thread.join().unwrap()
    }
}

/// The steps in the order they reached the disk. Two that one look saw
/// first together are taken in the order `wanted` gives them, the
/// journal's entry right after the scene, so only a step seen before one
/// it must follow breaks the order.
fn order(seen: &Seen, wanted: &[Step]) -> Vec<Step> {
    let rank = |step: &Step| match step {
        Step::Journal => 1,
        _ => {
            2 * wanted
                .iter()
                .position(|s| s == step)
                .unwrap_or(usize::MAX / 2)
        }
    };
    let mut steps = seen.steps.clone();
    steps.sort_by_key(|(step, look, _)| (*look, rank(step)));
    steps.into_iter().map(|(step, _, _)| step).collect()
}

/// Runs the close until one look falls inside the list's write: the look
/// races the writer, so a busy machine may miss it once.
async fn run(cx: &mut TestAppContext, way: Way) {
    for _ in 0..5 {
        if once(cx, way).await {
            return;
        }
    }
    panic!("{way:?}: no look inside the list's write in five closes");
}

/// One close by `way`; whether a look fell inside the list's write.
async fn once(cx: &mut TestAppContext, way: Way) -> bool {
    let project = tempfile::tempdir().unwrap();
    let settings = Settings::new();
    let win = opened(cx, &project, &settings).await;
    let root = project.path();
    let other = tempfile::tempdir().unwrap();
    estel_io::project::write_plain_project(
        other.path(),
        "Other",
        &[("o.md", "---\nid: o1\ntitle: Over\n---\n\nOver.\n")],
    )
    .unwrap();
    let paths = Paths::new(root, &settings);
    // The typed word reaches the journal first.
    type_text(cx, &win, "Fresh ");
    cx.executor().advance_clock(MIRROR_EVERY);
    cx.run_until_parked();
    win.view
        .read_with(cx, |main, cx| main.session().read(cx).wait_for_writes());
    let journal = std::fs::read_to_string(paths.path(Step::Journal)).unwrap();
    assert!(journal.contains("Fresh"), "{way:?}: {journal}");

    let watch = Watch::start(Paths::new(root, &settings));
    match way {
        Way::Close => assert!(close(cx, &win)),
        Way::Quit => cx.quit(),
        Way::Switch => {
            let folder = other.path().to_path_buf();
            with(cx, &win, |window, cx| {
                win.view
                    .update(cx, |main, cx| main.open_chosen(folder, window, cx));
            });
        }
    }
    let seen = watch.end();

    // The order.
    let wanted = match way {
        Way::Close | Way::Quit => {
            vec![
                Step::Scene,
                Step::Workspace,
                Step::Config,
                Step::List,
                Step::Lock,
            ]
        }
        Way::Switch => vec![Step::Scene, Step::Workspace, Step::List, Step::Lock],
    };
    let order = order(&seen, &wanted);
    let writes: Vec<Step> = order
        .iter()
        .copied()
        .filter(|s| *s != Step::Journal)
        .collect();
    assert_eq!(writes, wanted, "{way:?}: {order:?}");
    let at = |step: Step| order.iter().position(|s| *s == step).unwrap();
    assert!(
        at(Step::Scene) < at(Step::Journal) && at(Step::Journal) < at(Step::Lock),
        "{way:?}: the journal's entry goes once the scene holds its text, and before the lock: {order:?}"
    );

    // What the close wrote: the word in the scene, and this project's
    // entry with its new count.
    let scene = std::fs::read_to_string(paths.path(Step::Scene)).unwrap();
    assert!(scene.contains("Fresh Alpha."), "{way:?}: {scene}");
    let list = recent::read(&paths.path(Step::List));
    let entry = list.iter().find(|e| e.path == root).unwrap();
    assert_eq!(entry.word_count, Some(3), "{way:?}");

    // Each look: every file whole, old or new, and the word kept.
    let mut inside_the_list = 0;
    for look in &seen.snapshots {
        let steps = &look.after;
        for step in [Step::Scene, Step::Workspace, Step::Config, Step::List] {
            let now = look.stamps[step as usize];
            assert!(
                now == seen.before[step as usize] || Some(now) == seen.first(step),
                "{way:?} after {steps:?}: {step:?} is neither old nor new"
            );
        }
        let scene_new = look.stamps[Step::Scene as usize] != seen.before[Step::Scene as usize];
        // Every entry the journal holds since the typing has the word.
        let journal_kept = look.stamps[Step::Journal as usize].is_some();
        assert!(
            scene_new || journal_kept,
            "{way:?} after {steps:?}: the word is lost"
        );
        let before_list = match way {
            Way::Switch => true,
            _ => steps.contains(&Step::Config),
        };
        if look.leftover.is_some() && before_list && !steps.contains(&Step::List) {
            inside_the_list += 1;
        }
    }
    inside_the_list > 0
}

#[gpui_kit::test]
async fn closing_the_project_keeps_the_order_and_every_look_whole(cx: &mut TestAppContext) {
    run(cx, Way::Close).await;
}

#[gpui_kit::test]
async fn quitting_keeps_the_order_and_every_look_whole(cx: &mut TestAppContext) {
    run(cx, Way::Quit).await;
}

#[gpui_kit::test]
async fn switching_projects_keeps_the_order_and_every_look_whole(cx: &mut TestAppContext) {
    run(cx, Way::Switch).await;
}
