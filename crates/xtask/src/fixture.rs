//! The large test project: a generated story of over 500,000 words, written
//! as an Estel project folder.
//!
//! The whole project is made in memory from one seed, then written. Nothing
//! in it depends on the clock, the system, or the order a folder lists its
//! files in, so every run writes the same bytes on every system.

use std::collections::HashSet;
use std::io;
use std::path::Path;

use estel_io::frontmatter::{Frontmatter, SceneMeta};
use estel_io::manifest::{Container, Extra, Manifest, Node, SceneEntry};
use estel_io::paths::{Siblings, container_stem, safe_name};
use estel_io::templates::{starter_templates, to_yaml as templates_yaml};

use crate::prose;
use crate::rng::Rng;

/// How big a generated story is.
pub struct Size {
    /// How many chapters each arc has.
    pub chapters_per_arc: &'static [usize],
}

/// The full story: six arcs, 345 chapters.
pub const FULL: Size = Size {
    chapters_per_arc: &[52, 61, 58, 55, 63, 56],
};

/// A small story with the same kinds of content, for quick tests.
#[cfg(test)]
pub const SMALL: Size = Size {
    chapters_per_arc: &[4, 5],
};

const SEED: u64 = 0x5EED_E57E_1500_0000;

const STORY_TITLE: &str = "Salt & Ember";

const ARC_TITLES: &[&str] = &[
    "The Salt Road",
    "Ember Year",
    "The Drowned Archive",
    "Winter at Hask",
    "The Long Tide",
    "What the River Kept",
];

/// Titles a file name cannot hold as they are. Some scenes get one of them.
const AWKWARD_TITLES: &[&str] = &[
    "Who Is Sera?",
    "Ash: Before Dawn",
    "Either/Or",
    "Back\\Slash",
    "“Run,” She Said",
    "CON",
    "aux",
    "And Then...",
    "<Untitled>",
    "Star*Crossed",
    "A Pipe | A Line",
    "  Spaces Around  ",
    "???",
    "The Night the Bells of the Drowned Chapel Rang Out over the Salt Flats and Nobody in the Harbour Town Would Admit to Having Heard Them",
];

const DAY_PARTS: &[&str] = &["Dawn", "Morning", "Noon", "Dusk", "Night"];

/// The folders a new project has, besides the manuscript's own.
const EMPTY_FOLDERS: &[&str] = &["canon", "notes", "archive", "assets/canon"];

/// What a run wrote.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub arcs: usize,
    pub chapters: usize,
    pub scenes: usize,
    pub files: usize,
    pub bytes: usize,
}

/// One file of the project: its path under the project folder, with `/`,
/// and its text.
pub struct File {
    pub path: String,
    pub text: String,
}

/// Makes ids of the form `scn_` or `con_` and eight hex digits, never the
/// same one twice.
struct Ids {
    rng: Rng,
    used: HashSet<u32>,
}

impl Ids {
    fn next(&mut self, prefix: &str) -> String {
        loop {
            let id = (self.rng.next() >> 32) as u32;
            if self.used.insert(id) {
                return format!("{prefix}_{id:08x}");
            }
        }
    }
}

struct Generator {
    rng: Rng,
    ids: Ids,
    scene_number: usize,
    day: usize,
}

impl Generator {
    fn scene_title(&mut self) -> String {
        self.scene_number += 1;
        if self.scene_number % 37 == 0 {
            let at = (self.scene_number / 37) % AWKWARD_TITLES.len();
            AWKWARD_TITLES[at].to_owned()
        } else {
            prose::title(&mut self.rng)
        }
    }

    fn scene_words(&mut self) -> usize {
        if self.rng.chance(1, 10) {
            self.rng.between(1200, 2400)
        } else {
            self.rng.between(150, 950)
        }
    }

    fn scene(&mut self, folder: &str, siblings: &mut Siblings, files: &mut Vec<File>) -> Node {
        let id = self.ids.next("scn");
        let title = self.scene_title();
        let path = format!("{folder}/{}.md", siblings.claim(&safe_name(&title)));
        let mut meta = SceneMeta {
            id: Some(id.clone()),
            title: Some(title),
            extra: Extra::new(),
        };
        if self.rng.chance(1, 6) {
            self.day += self.rng.between(0, 2);
            let part = DAY_PARTS[self.rng.below(DAY_PARTS.len())];
            let label = format!("Day {} — {part}", self.day);
            meta.extra.insert("chronology".to_owned(), label.into());
        }
        let yaml = Frontmatter::new(meta)
            .to_yaml()
            .expect("plain values always serialize");
        let mut text = format!("---\n{yaml}---\n\n");
        let words = self.scene_words();
        text.push_str(&prose::body(&mut self.rng, words));
        files.push(File {
            path: path.clone(),
            text,
        });
        Node::Scene(SceneEntry {
            id,
            path,
            extra: Extra::new(),
        })
    }
}

/// Every file of the project of `size`, in a fixed order, the manifest
/// first.
pub fn generate(size: &Size) -> Vec<File> {
    let mut generator = Generator {
        rng: Rng::new(SEED),
        ids: Ids {
            rng: Rng::new(SEED ^ 0x1D5),
            used: HashSet::new(),
        },
        scene_number: 0,
        day: 1,
    };
    let mut files = Vec::new();
    let mut manuscript = Vec::new();
    let mut arc_folders = Siblings::default();
    for (arc, &chapters) in size.chapters_per_arc.iter().enumerate() {
        let title = ARC_TITLES[arc % ARC_TITLES.len()];
        let folder = format!(
            "manuscript/{}",
            arc_folders.claim(&container_stem(title, "Arc"))
        );
        let id = generator.ids.next("con");
        let mut arc_node = Container::new(id, "Arc", title, folder.clone());
        let mut chapter_folders = Siblings::default();
        for _ in 0..chapters {
            let title = if generator.rng.chance(1, 2) {
                prose::title(&mut generator.rng)
            } else {
                String::new()
            };
            let chapter_folder = format!(
                "{folder}/{}",
                chapter_folders.claim(&container_stem(&title, "Chapter"))
            );
            let id = generator.ids.next("con");
            let mut chapter = Container::new(id, "Chapter", &title, chapter_folder.clone());
            let mut scene_files = Siblings::default();
            for _ in 0..generator.rng.between(1, 4) {
                let scene = generator.scene(&chapter_folder, &mut scene_files, &mut files);
                chapter.children.push(scene);
            }
            arc_node.children.push(Node::Container(chapter));
        }
        manuscript.push(Node::Container(arc_node));
    }
    let manifest = Manifest {
        title: STORY_TITLE.to_owned(),
        manuscript,
        chronology_order: Vec::new(),
        extra: Extra::new(),
    };
    files.insert(
        0,
        File {
            path: ".story/manifest.yaml".to_owned(),
            text: manifest.to_yaml().expect("plain values always serialize"),
        },
    );
    files.push(File {
        path: ".story/templates.yaml".to_owned(),
        text: templates_yaml(&starter_templates()).expect("plain values always serialize"),
    });
    files
}

/// Writes the project of `size` into `out`, replacing what an earlier run
/// wrote there. Any other folder that is not empty, an Estel project among
/// them, is left alone and the run fails.
///
/// The manifest is written first and removed last, so a run that stops
/// halfway leaves a folder the next run still knows as its own.
pub fn build(out: &Path, size: &Size) -> io::Result<Stats> {
    if out.exists() && std::fs::read_dir(out)?.next().is_some() {
        if !is_earlier_run(out) {
            return Err(io::Error::other(format!(
                "{} is not a story this command generated (its .story/manifest.yaml \
                 does not name the story {STORY_TITLE:?}); nothing was changed",
                out.display(),
            )));
        }
        clear(out)?;
    }
    let files = generate(size);
    let mut stats = Stats {
        arcs: size.chapters_per_arc.len(),
        chapters: size.chapters_per_arc.iter().sum(),
        ..Stats::default()
    };
    for file in &files {
        let path = out.join(&file.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, &file.text)?;
        stats.files += 1;
        stats.bytes += file.text.len();
        if file.path.starts_with("manuscript/") {
            stats.scenes += 1;
        }
    }
    for folder in EMPTY_FOLDERS {
        std::fs::create_dir_all(out.join(folder))?;
    }
    Ok(stats)
}

/// Whether `out` holds a manifest that names this generator's own story.
fn is_earlier_run(out: &Path) -> bool {
    std::fs::read_to_string(out.join(".story/manifest.yaml")).is_ok_and(|text| {
        Manifest::parse(&text).is_ok_and(|manifest| manifest.title == STORY_TITLE)
    })
}

/// Removes everything in `out` but `.story/manifest.yaml`.
fn clear(out: &Path) -> io::Result<()> {
    for entry in std::fs::read_dir(out)? {
        let entry = entry?;
        if entry.file_name() == ".story" && entry.file_type()?.is_dir() {
            for inner in std::fs::read_dir(entry.path())? {
                let inner = inner?;
                if inner.file_name() != "manifest.yaml" {
                    remove(&inner)?;
                }
            }
        } else {
            remove(&entry)?;
        }
    }
    Ok(())
}

fn remove(entry: &std::fs::DirEntry) -> io::Result<()> {
    if entry.file_type()?.is_dir() {
        std::fs::remove_dir_all(entry.path())
    } else {
        std::fs::remove_file(entry.path())
    }
}

#[cfg(test)]
mod tests;
