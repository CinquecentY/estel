//! The large test project: a generated story of over 500,000 words, written
//! as an Estel project folder.
//!
//! The whole project is made in memory from one seed, then written. Nothing
//! in it depends on the clock, the system, or the order a folder lists its
//! files in, so every run writes the same bytes on every system.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::io;
use std::path::Path;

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

/// The five starting Canon types: id, name, folder and colour token.
const TEMPLATES: &[(&str, &str, &str, &str)] = &[
    ("character", "Character", "Characters", "canon-character"),
    ("location", "Location", "Locations", "canon-location"),
    ("item", "Item", "Items", "canon-item"),
    ("lore", "Lore", "Lore", "canon-lore"),
    ("faction", "Faction", "Factions", "canon-faction"),
];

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

/// The folder and file names already used in one folder, compared without
/// case as on every system.
#[derive(Default)]
struct Siblings(HashSet<String>);

impl Siblings {
    /// `stem` itself, or `stem (2)`, `stem (3)` and on when that is taken.
    fn claim(&mut self, stem: &str) -> String {
        let mut name = stem.to_owned();
        let mut n = 1;
        while !self.0.insert(name.to_lowercase()) {
            n += 1;
            name = format!("{stem} ({n})");
        }
        name
    }
}

/// A title made safe for a file or folder name: no character a system
/// forbids, no blanks around it, no dot at its end, no name Windows
/// reserves, and at most 120 bytes.
pub fn safe_name(title: &str) -> String {
    let kept: String = title
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .filter(|c| !c.is_control())
        .collect();
    let mut name = trim(&kept).to_owned();
    if name.len() > 120 {
        let mut end = 120;
        while !name.is_char_boundary(end) {
            end -= 1;
        }
        name.truncate(end);
        name = trim(&name).to_owned();
    }
    if name.is_empty() {
        return "Untitled".to_owned();
    }
    // Windows reserves these names with any extension, so the mark goes
    // before the first dot.
    let base_end = name.find('.').unwrap_or(name.len());
    let base = name[..base_end].to_ascii_uppercase();
    let reserved = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((base.starts_with("COM") || base.starts_with("LPT"))
            && base.len() == 4
            && matches!(base.as_bytes()[3], b'1'..=b'9'));
    if reserved {
        name.insert(base_end, '_');
    }
    name
}

fn trim(text: &str) -> &str {
    text.trim().trim_end_matches(['.', ' ']).trim()
}

/// `text` as a YAML scalar: as it is when YAML reads it back unchanged,
/// otherwise in double quotes.
pub fn yaml(text: &str) -> String {
    let plain = text.chars().next().is_some_and(char::is_alphabetic)
        && !text.ends_with(' ')
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || " ._-/()’—'".contains(c))
        && !matches!(
            text.to_ascii_lowercase().as_str(),
            "true" | "false" | "null" | "yes" | "no" | "on" | "off" | "y" | "n"
        );
    if plain {
        return text.to_owned();
    }
    let mut quoted = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\t' => quoted.push_str("\\t"),
            '\n' => quoted.push_str("\\n"),
            c if c.is_control() => {
                let _ = write!(quoted, "\\u{:04x}", u32::from(c));
            }
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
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

    fn scene(&mut self, folder: &str, siblings: &mut Siblings, files: &mut Vec<File>) -> String {
        let id = self.ids.next("scn");
        let title = self.scene_title();
        let path = format!("{folder}/{}.md", siblings.claim(&safe_name(&title)));
        let mut text = format!("---\nid: {id}\ntitle: {}\n", yaml(&title));
        if self.rng.chance(1, 6) {
            self.day += self.rng.between(0, 2);
            let part = DAY_PARTS[self.rng.below(DAY_PARTS.len())];
            let label = format!("Day {} — {part}", self.day);
            let _ = writeln!(text, "chronology: {}", yaml(&label));
        }
        text.push_str("---\n\n");
        let words = self.scene_words();
        text.push_str(&prose::body(&mut self.rng, words));
        let entry = format!("{{ id: {id}, path: {} }}", yaml(&path));
        files.push(File { path, text });
        entry
    }
}

fn container(
    manifest: &mut String,
    indent: usize,
    id: &str,
    label: &str,
    title: &str,
    folder: &str,
) {
    let pad = " ".repeat(indent);
    let _ = write!(
        manifest,
        "{pad}- id: {id}\n\
         {pad}  label: {label}\n\
         {pad}  title: {}\n\
         {pad}  folder: {}\n\
         {pad}  auto_number: true\n\
         {pad}  exclude_from_story: false\n\
         {pad}  children:\n",
        yaml(title),
        yaml(folder),
    );
}

/// The manifest's first line, which marks a folder as one this generator
/// wrote.
fn title_line() -> String {
    format!("title: {}", yaml(STORY_TITLE))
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
    let mut manifest = format!("{}\nmanuscript:\n", title_line());
    let mut arc_folders = Siblings::default();
    for (arc, &chapters) in size.chapters_per_arc.iter().enumerate() {
        let title = ARC_TITLES[arc % ARC_TITLES.len()];
        let folder = format!("manuscript/{}", arc_folders.claim(&safe_name(title)));
        let id = generator.ids.next("con");
        container(&mut manifest, 2, &id, "Arc", title, &folder);
        let mut chapter_folders = Siblings::default();
        for _ in 0..chapters {
            let title = if generator.rng.chance(1, 2) {
                prose::title(&mut generator.rng)
            } else {
                String::new()
            };
            let stem = if title.is_empty() {
                "Chapter".to_owned()
            } else {
                safe_name(&title)
            };
            let chapter_folder = format!("{folder}/{}", chapter_folders.claim(&stem));
            let id = generator.ids.next("con");
            container(&mut manifest, 6, &id, "Chapter", &title, &chapter_folder);
            let mut scene_files = Siblings::default();
            for _ in 0..generator.rng.between(1, 4) {
                let entry = generator.scene(&chapter_folder, &mut scene_files, &mut files);
                let _ = writeln!(manifest, "          - {entry}");
            }
        }
    }
    manifest.push_str("chronology_order: []\n");
    files.insert(
        0,
        File {
            path: ".story/manifest.yaml".to_owned(),
            text: manifest,
        },
    );
    let mut templates = String::new();
    for (id, name, folder, colour) in TEMPLATES {
        let _ = write!(
            templates,
            "- id: {id}\n  name: {name}\n  folder: {folder}\n  colour: {colour}\n"
        );
    }
    files.push(File {
        path: ".story/templates.yaml".to_owned(),
        text: templates,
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
                 does not start with `{}`); nothing was changed",
                out.display(),
                title_line()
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

/// Whether `out` holds a manifest that starts with this generator's own
/// title line.
fn is_earlier_run(out: &Path) -> bool {
    std::fs::read_to_string(out.join(".story/manifest.yaml"))
        .is_ok_and(|text| text.split('\n').next() == Some(title_line().as_str()))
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
