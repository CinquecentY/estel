//! A sweep over random creations: scenes, chapters and arcs from `+` and
//! from container rows, with names that hold forbidden characters, clash
//! with others, differ only by case, are blank or are left by `Esc`; some
//! stopped part of the way. After each one the project is closed and opened
//! again: the reading order and the disk agree, ids are unique, no file that
//! was there changed, and no container stands at a fourth level.
//!
//! It runs only when `ESTEL_SWEEP_SECONDS` names how long it may take:
//! `ESTEL_SWEEP_SECONDS=540 cargo test -p estel-workspace --test creation_sweep -- --nocapture`.

mod common;

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use common::{tree, write};
use estel_io::creation::{Kind, MOST_LEVELS, Origin, node_at, path_of};
use estel_io::manifest::{Manifest, Node};
use estel_workspace::WorkspaceSession;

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
}

const NAMES: &[Option<&str>] = &[
    None,
    Some(""),
    Some("   "),
    Some("Who is Sera?"),
    Some("who is sera"),
    Some("WHO IS SERA"),
    Some("Untitled Scene"),
    Some("untitled scene"),
    Some("CON"),
    Some("a/b\\c:d*e?f\"g<h>i|j"),
    Some("Trailing dots..."),
    Some(" Spaces Around "),
    Some("New Chapter"),
    Some("Chapter"),
    Some("Arc"),
    Some("“Run,” She Said"),
    Some("Line\nbreak"),
    Some("???"),
    Some("Ünïcödé — Ελληνικά 日本語"),
];

/// How many containers stand at or above the node with `id`.
fn level_of(manifest: &Manifest, id: &str) -> Option<usize> {
    let path = path_of(manifest, id)?;
    Some(
        (1..=path.len())
            .filter(|end| matches!(node_at(manifest, &path[..*end]), Some(Node::Container(_))))
            .count(),
    )
}

fn manifest_of(root: &Path) -> Manifest {
    Manifest::parse(&std::fs::read_to_string(root.join(".story/manifest.yaml")).unwrap()).unwrap()
}

/// Checks a project at rest: every entry has its file or folder, ids are
/// unique, no container is deeper than the limit.
fn check(root: &Path, context: &str) -> Manifest {
    let manifest = manifest_of(root);
    let ids = manifest.ids();
    let unique: HashSet<&String> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "{context}: doubled id");
    manifest.visit(&mut |node| match node {
        Node::Scene(scene) => {
            assert!(
                root.join(&scene.path).is_file(),
                "{context}: {}",
                scene.path
            )
        }
        Node::Container(container) => {
            assert!(
                root.join(&container.folder).is_dir(),
                "{context}: {}",
                container.folder
            );
            assert!(
                level_of(&manifest, &container.id).unwrap() <= MOST_LEVELS,
                "{context}: fourth level"
            );
        }
    });
    manifest
}

#[test]
fn random_creations_keep_the_reading_order_and_the_disk_in_step() {
    let Some(seconds) = std::env::var("ESTEL_SWEEP_SECONDS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
    else {
        return;
    };
    let end = Instant::now() + Duration::from_secs(seconds);
    let mut rng = Lcg(0x5eed_c0de);
    let (mut projects, mut creations, mut stopped) = (0usize, 0usize, 0usize);
    while Instant::now() < end {
        projects += 1;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        if rng.below(2) == 0 {
            write(
                root,
                ".story/manifest.yaml",
                "title: Sweep\nmanuscript: []\n",
            );
            std::fs::create_dir_all(root.join("manuscript")).unwrap();
        } else {
            estel_io::project::write_plain_project(
                root,
                "Sweep",
                &[(
                    "a.md",
                    "---\nid: scn_00000001\ntitle: A\n---\n\nWords of A.\n",
                )],
            )
            .unwrap();
        }
        for step in 0..12 {
            let before: BTreeMap<String, Vec<u8>> = tree(root);
            let (mut session, skipped) = WorkspaceSession::open_project(root).unwrap();
            assert!(skipped.is_empty());
            let manifest = manifest_of(root);
            let ids = manifest.ids();
            let containers: Vec<String> = {
                let mut all = Vec::new();
                manifest.visit(&mut |node| {
                    if let Node::Container(c) = node {
                        all.push(c.id.clone());
                    }
                });
                all
            };
            let kind = [Kind::Scene, Kind::Chapter, Kind::Arc][rng.below(3)];
            let origin = match rng.below(3) {
                0 if !containers.is_empty() => {
                    Origin::Row(containers[rng.below(containers.len())].clone())
                }
                1 if !ids.is_empty() => Origin::Plus {
                    selected: Some(ids[rng.below(ids.len())].clone()),
                },
                _ => Origin::Plus { selected: None },
            };
            let name = NAMES[rng.below(NAMES.len())];
            let context = format!("project {projects} step {step}: {kind:?} {origin:?} {name:?}");
            let stop = rng.below(6) == 0;
            let result = if stop {
                stopped += 1;
                let writes = rng.below(3);
                session.plan_creation(kind, &origin, name).and_then(|made| {
                    for write in made.writes.iter().take(writes) {
                        session.write_step(write)?;
                    }
                    Ok(())
                })
            } else {
                session.create(kind, &origin, name).map(|_| ())
            };
            match result {
                Ok(()) => creations += 1,
                // A place that is not offered (a fourth level) makes nothing.
                Err(estel_workspace::CreateError::NoPlace) => {}
                Err(error) => panic!("{context}: {error}"),
            }
            if stop {
                session.abandon();
            } else {
                session.release();
            }
            drop(session);
            // Reopen: the startup pass may list what a stop left.
            let (again, _) = WorkspaceSession::open_project(root).unwrap();
            drop(again);
            let after = tree(root);
            for (name, bytes) in &before {
                if name.ends_with(".md") {
                    assert_eq!(after.get(name), Some(bytes), "{context}: {name} changed");
                }
            }
            let manifest_now = check(root, &context);
            // Nothing that was listed went.
            let now: HashSet<String> = manifest_now.ids().into_iter().collect();
            for id in &ids {
                assert!(now.contains(id), "{context}: {id} went");
            }
        }
    }
    eprintln!(
        "creation sweep: {projects} projects, {creations} creations, {stopped} stopped part of the way, in {seconds} s"
    );
}
