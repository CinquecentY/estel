//! Opening a project folder: the check that it is one, the lock, and the
//! pass over the manuscript that lists the scene files put there by hand.
//!
//! A folder without `.story/manifest.yaml` is not read or changed in any way.
//! Nothing is written before the lock is held. A manifest that cannot be read
//! is left as it is and the project does not open. Only `.md` files under
//! `manuscript/` are looked at; every other file is never listed, changed,
//! moved or deleted, and `.story/summaries/` is never entered.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::frontmatter::{Frontmatter, split};
use crate::fs::{FileError, Reach, hide, is_leftover_temp, reach, read_text, write_atomic};
use crate::gate::{GateError, WriteGate};
use crate::lock::{LockError, ProjectLock};
use crate::manifest::{Container, Manifest, Node, SceneEntry};
use crate::paths::folder_holds;
use crate::text::normalize;

/// The folder of a project's own files.
pub const STORY_DIR: &str = ".story";
/// The folder the scenes live in.
pub const MANUSCRIPT_DIR: &str = "manuscript";

/// Why a folder did not open. In every case the project's files are as they
/// were.
#[derive(Debug, Error)]
pub enum OpenError {
    #[error("{} is not there or is not a folder", path.display())]
    NotFound { path: PathBuf },
    #[error("{} has no .story/manifest.yaml", path.display())]
    NotProject { path: PathBuf },
    #[error("{} is open in another Estel", path.display())]
    AlreadyOpen { path: PathBuf },
    #[error("{} cannot be written to: {source}", path.display())]
    Unwritable {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{} cannot be read and was left untouched: {reason}", file.display())]
    Damaged { file: PathBuf, reason: String },
}

/// One scene of the reading order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedScene {
    /// The id the manifest gives it.
    pub id: String,
    /// Its file. A file found under another case of the listed name is named
    /// as it is on disk.
    pub path: PathBuf,
    /// The listed file is not on disk. It stays in the manifest.
    pub missing: bool,
    /// Set when the walk over `manuscript/` found the file: see [`Walked`].
    pub walked: Option<Walked>,
}

/// A file the walk over `manuscript/` found. The walk follows no link, so the
/// file is inside the project and reading it needs no other check. Only the
/// walk makes one: the field is private and there is no other way to build
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Walked {
    path: PathBuf,
}

impl Walked {
    /// The file the walk found.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// An open project. The lock is held for as long as this lives.
#[derive(Debug)]
pub struct OpenedProject {
    pub root: PathBuf,
    pub manifest: Manifest,
    /// The scenes in reading order, each file once.
    pub scenes: Vec<ListedScene>,
    /// The id of every scene in the manifest.
    pub scene_ids: HashSet<String>,
    /// `.md` files under `manuscript/` that no listed container holds. They
    /// are left alone.
    pub unlisted: Vec<PathBuf>,
    /// Whether the pass changed the manifest and wrote it.
    pub manifest_written: bool,
    pub lock: ProjectLock,
}

impl OpenedProject {
    pub fn story_dir(&self) -> PathBuf {
        self.root.join(STORY_DIR)
    }

    pub fn workspace_file(&self) -> PathBuf {
        self.story_dir().join("workspace.json")
    }

    /// What `.story/workspace.json` holds. A file reached through a link is
    /// not read.
    pub fn read_session(&self) -> SessionRead {
        let path = self.workspace_file();
        match reach(&self.root, &path) {
            Reach::Outside => {
                eprintln!(
                    "estel: {} is a link and was not read; the page starts fresh",
                    path.display()
                );
                SessionRead::Fresh
            }
            Reach::Missing => SessionRead::Fresh,
            Reach::Inside => match std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| crate::session_file::WorkspaceFile::parse(&text))
            {
                Some(file) => SessionRead::Read(file),
                None => SessionRead::Unreadable(path),
            },
        }
    }

    /// Where a project file that cannot be read is put aside:
    /// `.story/recovery/corrupt/<stem>-<time>.<extension>`, with ` (2)`,
    /// ` (3)` when that name is taken.
    pub fn corrupt_place(&self, stem: &str, extension: &str) -> PathBuf {
        let folder = self.story_dir().join("recovery").join("corrupt");
        let time = jiff::Timestamp::now()
            .strftime("%Y%m%dT%H%M%SZ")
            .to_string();
        let mut name = format!("{stem}-{time}.{extension}");
        let mut count = 1;
        while folder.join(&name).exists() {
            count += 1;
            name = format!("{stem}-{time} ({count}).{extension}");
        }
        folder.join(name)
    }
}

/// What reading `.story/workspace.json` gave.
#[derive(Debug, Clone, PartialEq)]
pub enum SessionRead {
    Read(crate::session_file::WorkspaceFile),
    /// No file, or one reached through a link: the default tabs.
    Fresh,
    /// A file that is not a session: put aside, then the default tabs.
    Unreadable(PathBuf),
}

/// Opens the project in `folder`.
pub fn open(folder: &Path) -> Result<OpenedProject, OpenError> {
    if !std::fs::metadata(folder).is_ok_and(|meta| meta.is_dir()) {
        return Err(OpenError::NotFound {
            path: folder.to_path_buf(),
        });
    }
    let story = folder.join(STORY_DIR);
    let manifest_path = story.join("manifest.yaml");
    // Nothing under the folder is touched before this says where it leads.
    match reach(folder, &manifest_path) {
        Reach::Missing => {
            return Err(OpenError::NotProject {
                path: folder.to_path_buf(),
            });
        }
        Reach::Outside => {
            return Err(OpenError::Damaged {
                file: manifest_path,
                reason: "it is reached through a link".to_owned(),
            });
        }
        Reach::Inside if !std::fs::metadata(&manifest_path).is_ok_and(|meta| meta.is_file()) => {
            return Err(OpenError::NotProject {
                path: folder.to_path_buf(),
            });
        }
        Reach::Inside => {}
    }
    let lock_path = story.join(".lock");
    if reach(folder, &lock_path) == Reach::Outside {
        return Err(OpenError::Unwritable {
            path: folder.to_path_buf(),
            source: std::io::Error::other("the lock file is a link"),
        });
    }
    let lock = ProjectLock::acquire_in(folder, &lock_path).map_err(|error| match error {
        LockError::Held { .. } => OpenError::AlreadyOpen {
            path: folder.to_path_buf(),
        },
        LockError::Io { source, .. } => OpenError::Unwritable {
            path: folder.to_path_buf(),
            source,
        },
    })?;
    let damaged = |reason: String| OpenError::Damaged {
        file: manifest_path.clone(),
        reason,
    };
    let text = read_text(&manifest_path).map_err(|error| damaged(error.to_string()))?;
    let mut manifest =
        Manifest::parse(&normalize(&text)).map_err(|error| damaged(error.to_string()))?;

    remove_leftover_temps(folder, &story);
    if let Err(error) = hide(&story) {
        eprintln!("estel: {error}");
    }

    let pass = startup_pass(folder, &mut manifest);
    if pass.changed {
        let yaml = manifest
            .to_yaml()
            .map_err(|error| damaged(error.to_string()))?;
        // Through the gate: `.story` is looked at again just before.
        let gate = WriteGate::new(Some(folder));
        gate.write(&manifest_path, &yaml)
            .map_err(|error| match error {
                GateError::File(
                    FileError::Write { path, source } | FileError::Read { path, source },
                ) => OpenError::Unwritable { path, source },
                GateError::File(FileError::NotUtf8 { path }) => OpenError::Unwritable {
                    path,
                    source: std::io::Error::other("not text"),
                },
                GateError::Outside { path } => OpenError::Unwritable {
                    path,
                    source: std::io::Error::other("reached through a link"),
                },
                GateError::Closed { path } => OpenError::Unwritable {
                    path,
                    source: std::io::Error::other("the project is closed"),
                },
            })?;
    }
    for file in &pass.unlisted {
        let line = unlisted_line(folder, file);
        eprintln!("estel: {line}");
        crate::log::line(folder, &line);
    }
    let scene_ids = manifest.scenes().iter().map(|s| s.id.clone()).collect();
    let scenes = listed_scenes(folder, &manifest, &pass.found_as, &pass.on_disk);
    Ok(OpenedProject {
        root: folder.to_path_buf(),
        manifest,
        scenes,
        scene_ids,
        unlisted: pass.unlisted,
        manifest_written: pass.changed,
        lock,
    })
}

/// Removes the temporary files a stopped write left: only files whose name
/// is exactly the pattern of [`crate::fs::write_atomic`], directly in
/// `.story/` and anywhere under `manuscript/`.
fn remove_leftover_temps(root: &Path, story: &Path) {
    fn sweep(folder: &Path, deep: bool) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() && deep {
                sweep(&entry.path(), deep);
            } else if kind.is_file() && entry.file_name().to_str().is_some_and(is_leftover_temp) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    sweep(story, false);
    let manuscript = root.join(MANUSCRIPT_DIR);
    if reach(root, &manuscript) == Reach::Inside {
        sweep(&manuscript, true);
    }
}

/// What the pass over the manuscript found.
#[derive(Debug, Default)]
struct Pass {
    changed: bool,
    unlisted: Vec<PathBuf>,
    /// Listed paths found on disk under another case of the name.
    found_as: HashMap<String, String>,
    /// Every `.md` file the walk over `manuscript/` found.
    on_disk: HashSet<String>,
}

/// Every `.md` file under `manuscript/`, as a path from the project folder
/// with `/`. Links are not followed; a name that is not text is skipped.
fn markdown_files(root: &Path) -> Vec<String> {
    fn walk(root: &Path, folder: &Path, into: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                walk(root, &path, into);
                continue;
            }
            let is_markdown = path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("md"));
            if !kind.is_file() || !is_markdown {
                continue;
            }
            let Ok(relative) = path.strip_prefix(root) else {
                continue;
            };
            let parts: Option<Vec<&str>> = relative.iter().map(|part| part.to_str()).collect();
            match parts {
                Some(parts) => into.push(parts.join("/")),
                None => eprintln!(
                    "estel: {} has a name that is not text and was left as it is",
                    path.display()
                ),
            }
        }
    }
    let mut files = Vec::new();
    let manuscript = root.join(MANUSCRIPT_DIR);
    if reach(root, &manuscript) == Reach::Inside {
        walk(root, &manuscript, &mut files);
    }
    files
}

/// The line for a file no chapter or arc lists, by its path inside the
/// project at `root`.
fn unlisted_line(root: &Path, file: &Path) -> String {
    format!(
        "{} is in no chapter or arc of the reading order and was left as it is",
        inside(root, file)
    )
}

/// The line for a listed scene whose file is not there.
fn gone_line(root: &Path, file: &Path) -> String {
    format!(
        "{} is listed in the reading order but is not there; it stays listed",
        inside(root, file)
    )
}

/// `file` by its path inside the project at `root`, with forward slashes.
fn inside(root: &Path, file: &Path) -> String {
    file.strip_prefix(root)
        .unwrap_or(file)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Lists the untracked scene files and gives every scene an id of its own.
fn startup_pass(root: &Path, manifest: &mut Manifest) -> Pass {
    let mut pass = Pass::default();
    let on_disk = markdown_files(root);
    let disk: HashSet<&str> = on_disk.iter().map(String::as_str).collect();
    let listed: Vec<String> = manifest.scenes().iter().map(|s| s.path.clone()).collect();
    let exact: HashSet<&str> = listed
        .iter()
        .map(String::as_str)
        .filter(|path| disk.contains(path))
        .collect();
    let mut matched: HashSet<String> = exact.iter().map(|path| (*path).to_owned()).collect();
    // A listed path with no file of exactly that name takes the one file
    // that differs only by case, when there is exactly one.
    for path in &listed {
        if disk.contains(path.as_str()) {
            continue;
        }
        let lower = path.to_lowercase();
        let candidates: Vec<&String> = on_disk
            .iter()
            .filter(|file| !exact.contains(file.as_str()) && file.to_lowercase() == lower)
            .collect();
        if let [only] = candidates.as_slice() {
            matched.insert((*only).clone());
            pass.found_as.insert(path.clone(), (*only).clone());
        }
    }

    let mut ids = Ids::of(manifest);
    pass.changed |= give_doubled_ids_fresh_ones(manifest, &mut ids);

    let mut untracked: Vec<&String> = on_disk.iter().filter(|f| !matched.contains(*f)).collect();
    untracked.sort_by_key(|path| (path.to_lowercase(), (*path).clone()));
    for path in untracked {
        let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
        let Some(container) = nearest_container(&mut manifest.manuscript, folder) else {
            pass.unlisted.push(relative_path(root, path));
            continue;
        };
        let id = match frontmatter_id(&root.join(path)) {
            Some(id) if !ids.used.contains(&id) => {
                ids.used.insert(id.clone());
                id
            }
            _ => ids.fresh("scn"),
        };
        container.children.push(Node::Scene(SceneEntry {
            id,
            path: path.clone(),
            extra: Default::default(),
        }));
        pass.changed = true;
    }
    pass.on_disk = on_disk.iter().cloned().collect();
    pass
}

/// The container whose folder is the longest one that holds `folder`.
fn nearest_container<'a>(nodes: &'a mut [Node], folder: &str) -> Option<&'a mut Container> {
    let mut best: Option<&'a mut Container> = None;
    for node in nodes {
        if let Node::Container(container) = node
            && folder_holds(&container.folder, folder)
        {
            let longer = best
                .as_ref()
                .is_none_or(|known| container.folder.len() > known.folder.len());
            if longer {
                best = Some(container);
            }
        }
    }
    let best = best?;
    // A container inside it may hold the folder more closely.
    let inner_holds = best
        .children
        .iter()
        .any(|node| matches!(node, Node::Container(inner) if folder_holds(&inner.folder, folder)));
    if inner_holds {
        let deeper = nearest_container(&mut best.children, folder);
        return deeper;
    }
    Some(best)
}

/// A scene listed a second time under another path with an id already used
/// gets a fresh id. The same path listed twice keeps its id: it is one file.
fn give_doubled_ids_fresh_ones(manifest: &mut Manifest, ids: &mut Ids) -> bool {
    fn walk(nodes: &mut [Node], seen: &mut HashMap<String, Option<String>>, ids: &mut Ids) -> bool {
        let mut changed = false;
        for node in nodes {
            match node {
                Node::Container(container) => {
                    seen.entry(container.id.clone()).or_insert(None);
                    changed |= walk(&mut container.children, seen, ids);
                }
                Node::Scene(scene) => match seen.get(&scene.id) {
                    None => {
                        seen.insert(scene.id.clone(), Some(scene.path.clone()));
                    }
                    Some(Some(path)) if *path == scene.path => {}
                    Some(_) => {
                        scene.id = ids.fresh("scn");
                        seen.insert(scene.id.clone(), Some(scene.path.clone()));
                        changed = true;
                    }
                },
            }
        }
        changed
    }
    walk(&mut manifest.manuscript, &mut HashMap::new(), ids)
}

/// The scenes of the reading order, each file once, with the name a file
/// was found under.
fn listed_scenes(
    root: &Path,
    manifest: &Manifest,
    found_as: &HashMap<String, String>,
    walked: &HashSet<String>,
) -> Vec<ListedScene> {
    let mut seen = HashSet::new();
    let mut scenes = Vec::new();
    for scene in manifest.scenes() {
        let on_disk = found_as.get(&scene.path).unwrap_or(&scene.path);
        if !seen.insert(on_disk.clone()) {
            continue;
        }
        let path = relative_path(root, on_disk);
        // The walk follows no link, so a file it found is inside and there.
        if walked.contains(on_disk.as_str()) {
            scenes.push(ListedScene {
                id: scene.id.clone(),
                walked: Some(Walked { path: path.clone() }),
                path,
                missing: false,
            });
            continue;
        }
        let missing = match reach(root, &path) {
            Reach::Inside if std::fs::metadata(&path).is_ok_and(|meta| meta.is_file()) => false,
            Reach::Inside | Reach::Missing => {
                crate::log::line(root, &gone_line(root, &path));
                true
            }
            Reach::Outside => {
                eprintln!(
                    "estel: {} is reached through a link and is neither read nor written",
                    path.display()
                );
                true
            }
        };
        scenes.push(ListedScene {
            id: scene.id.clone(),
            path,
            missing,
            walked: None,
        });
    }
    scenes
}

/// A path the manifest stores (checked: relative, `/`, under `manuscript/`)
/// as a path on this system.
pub fn relative_path(root: &Path, path: &str) -> PathBuf {
    path.split('/')
        .fold(root.to_path_buf(), |path, part| path.join(part))
}

/// The id in a file's frontmatter, when it has one that can be read.
fn frontmatter_id(path: &Path) -> Option<String> {
    let text = read_text(path).ok()?;
    let text = normalize(&text);
    let yaml = split(&text).ok()?.yaml?;
    Frontmatter::parse(yaml).ok()?.meta.id
}

/// The ids a project uses, and new ones that are never among them.
struct Ids {
    used: HashSet<String>,
    seed: std::collections::hash_map::RandomState,
    count: u64,
}

impl Ids {
    fn of(manifest: &Manifest) -> Self {
        Self {
            used: manifest.ids().into_iter().collect(),
            seed: Default::default(),
            count: 0,
        }
    }

    /// `prefix_` and eight hex digits, checked against every id in use.
    fn fresh(&mut self, prefix: &str) -> String {
        loop {
            self.count += 1;
            let mut hasher = self.seed.build_hasher();
            hasher.write_u64(self.count);
            let id = format!("{prefix}_{:08x}", hasher.finish() as u32);
            if self.used.insert(id.clone()) {
                return id;
            }
        }
    }
}

/// A new id of `prefix_` and eight hex digits that is none of `used`.
pub fn fresh_id(prefix: &str, used: &HashSet<String>) -> String {
    let mut ids = Ids {
        used: used.clone(),
        seed: Default::default(),
        count: 0,
    };
    ids.fresh(prefix)
}

/// Makes a small project in `folder`: one unnamed chapter whose folder holds
/// `files` (name and text). The next open lists them in name order.
pub fn write_plain_project(
    folder: &Path,
    title: &str,
    files: &[(&str, &str)],
) -> Result<(), FileError> {
    let fail = |path: &Path| {
        let path = path.to_path_buf();
        move |source| FileError::Write { path, source }
    };
    let story = folder.join(STORY_DIR);
    let chapter = folder.join(MANUSCRIPT_DIR).join("Chapter");
    std::fs::create_dir_all(&story).map_err(fail(&story))?;
    std::fs::create_dir_all(&chapter).map_err(fail(&chapter))?;
    let manifest = Manifest {
        title: title.to_owned(),
        manuscript: vec![Node::Container(Container::new(
            fresh_id("con", &HashSet::new()),
            "Chapter",
            "",
            "manuscript/Chapter".to_owned(),
        ))],
        chronology_order: Vec::new(),
        extra: Default::default(),
    };
    for (name, text) in files {
        write_atomic(&chapter.join(name), text)?;
    }
    let yaml = manifest
        .to_yaml()
        .expect("a manifest of plain values always serializes");
    write_atomic(&story.join("manifest.yaml"), &yaml)
}
