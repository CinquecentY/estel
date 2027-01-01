//! The open scenes: one shared document per file.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use estel_core::{SceneDoc, SceneError};

use estel_io::frontmatter::split;
use estel_io::frontmatter::{Frontmatter, SceneMeta};
use estel_io::fs::{FileError, Reach, reach, read_text};
use estel_io::gate::{GateError, WriteGate};
use estel_io::project::Walked;
use estel_io::text::{is_blank, normalize};
use thiserror::Error;

/// Names one open document for the length of a session. It is never written
/// to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DocId(pub(crate) u64);

/// A document could not be opened or saved. Every case names the file.
#[derive(Debug, Error)]
pub enum StoreError {
    #[error(transparent)]
    File(#[from] FileError),
    #[error("{} has damaged frontmatter and is left as it is: {source}", path.display())]
    Damaged { path: PathBuf, source: SceneError },
    #[error("{} could not be turned into text: {source}", path.display())]
    Unwritable { path: PathBuf, source: SceneError },
    #[error("no document is open under {0:?}")]
    NotOpen(DocId),
    #[error("{} was not written: the project is closed", path.display())]
    Closed { path: PathBuf },
    #[error("{} is reached through a link and is neither read nor written", path.display())]
    Outside { path: PathBuf },
    #[error("the day label of {} was not set and the file is left as it is: {source}", path.display())]
    Label {
        path: PathBuf,
        source: estel_io::chronology::ChronologyError,
    },
}

impl From<GateError> for StoreError {
    fn from(error: GateError) -> Self {
        match error {
            GateError::Closed { path } => StoreError::Closed { path },
            GateError::Outside { path } => StoreError::Outside { path },
            GateError::File(error) => StoreError::File(error),
        }
    }
}

/// One open scene.
#[derive(Debug)]
pub struct OpenDoc {
    pub path: PathBuf,
    pub doc: SceneDoc,
    /// Rises every time the blocks change: an edit, an undo, a redo or the
    /// rewrite of a composition.
    pub version: u64,
    /// The version that was last written to the file.
    pub saved_version: u64,
    /// The id the project's reading order gives the scene.
    pub scene_id: Option<String>,
    /// An id to write into the frontmatter with the next save: the file has
    /// none, or has the id of another scene. Only a changed scene is saved,
    /// so a file nobody edited keeps its bytes.
    pub stamp: Option<String>,
    /// How many words the scene holds by the app's one counting rule
    /// (markers left out), kept as its blocks change.
    pub words: usize,
    /// The hash of the file's text as it was read or last saved.
    pub base_hash: String,
}

impl OpenDoc {
    /// Whether the scene was changed since it was opened or saved. A scene
    /// edited and then undone back to its saved text still counts as changed:
    /// saving it writes the same bytes.
    pub fn is_dirty(&self) -> bool {
        self.version != self.saved_version
    }

    /// The name the scene goes by on the page: the `title` of its
    /// frontmatter, or, when the file has none or the title is empty or
    /// blank (only spaces, tabs and line breaks), the file's name without its
    /// `.md`. A line break or a tab inside a title counts as a space, so the
    /// name always fits on one line.
    pub fn title(&self) -> String {
        self.own_title().unwrap_or_else(|| {
            self.path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        })
    }

    /// The `title` of the frontmatter on one line, when there is one that
    /// is not blank.
    pub fn own_title(&self) -> Option<String> {
        self.doc.frontmatter.as_ref().and_then(|frontmatter| {
            let title = frontmatter.meta.title.as_deref()?;
            (!is_blank(title)).then(|| title.replace("\r\n", " ").replace(['\r', '\n', '\t'], " "))
        })
    }
}

/// A scene file read and parsed, not yet in the store: the file as the
/// system names it, and its document.
#[derive(Debug)]
pub struct ReadScene {
    file: PathBuf,
    doc: SceneDoc,
    words: usize,
    base_hash: String,
}

/// A file of a folder that was not opened, and why.
#[derive(Debug)]
pub struct SkippedFile {
    pub path: PathBuf,
    pub reason: StoreError,
}

impl SkippedFile {
    /// The line the log keeps for it: its path inside `root` and a fixed
    /// reason, never the text of an error that may quote the file.
    pub fn log_line(&self, root: &Path) -> String {
        let (reason, _) = self.reason.logged();
        format!(
            "{} {reason}; the scene was not opened and is left as it is",
            log_path(root, &self.path)
        )
    }
}

impl StoreError {
    /// A fixed reason for the log and the file it concerns.
    pub fn logged(&self) -> (&'static str, Option<&Path>) {
        match self {
            Self::File(FileError::Read { path, .. }) => ("could not be read", Some(path)),
            Self::File(FileError::NotUtf8 { path }) => ("is not UTF-8 text", Some(path)),
            Self::File(FileError::Write { path, .. }) => ("could not be written", Some(path)),
            Self::Damaged { path, .. } => ("has damaged frontmatter", Some(path)),
            Self::Unwritable { path, .. } => ("could not be turned into text", Some(path)),
            Self::NotOpen(_) => ("is not open", None),
            Self::Closed { path } => ("was not written: the project is closed", Some(path)),
            Self::Outside { path } => ("is reached through a link", Some(path)),
            Self::Label { path, .. } => ("did not take its day label", Some(path)),
        }
    }
}

/// `path` as the log shows it: inside `root` when it is, with `/`.
pub fn log_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// How a document was written to its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub path: PathBuf,
    /// How many times more than once the text was written to get the text a
    /// second save writes.
    pub rounds: usize,
    /// Whether the text got there. When it did not, the file holds the text of
    /// the last round: nothing is lost, but a second save may write other
    /// blank lines.
    pub settled: bool,
}

impl Saved {
    /// What to tell about the save, when there is something to tell.
    pub fn note(&self) -> Option<String> {
        (!self.settled).then(|| {
            format!(
                "estel: the text of {} did not settle after {} rounds of writing; saved as the last round wrote it",
                self.path.display(),
                self.rounds
            )
        })
    }
}

#[derive(Debug)]
pub struct DocumentStore {
    docs: HashMap<DocId, OpenDoc>,
    by_file: HashMap<PathBuf, DocId>,
    /// The order the documents were opened in.
    order: Vec<DocId>,
    next_id: u64,
    /// How many rounds of writing a save goes through at most.
    most_rounds: usize,
    /// The project folder the files belong to, when there is one: nothing
    /// outside it, and nothing reached through a link, is read or written.
    root: Option<PathBuf>,
    /// The one way anything is written: refuses after close and through
    /// links.
    gate: WriteGate,
}

impl Default for DocumentStore {
    fn default() -> Self {
        Self {
            docs: HashMap::new(),
            by_file: HashMap::new(),
            order: Vec::new(),
            next_id: 0,
            most_rounds: SceneDoc::MOST_ROUNDS,
            root: None,
            gate: WriteGate::new(None),
        }
    }
}

impl DocumentStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// A store for the files of the project in `root`.
    pub fn for_project(root: &Path) -> Self {
        Self {
            root: Some(root.to_path_buf()),
            gate: WriteGate::new(Some(root)),
            ..Self::default()
        }
    }

    /// Closes the store: from now on every write is refused, also through
    /// every clone of its gate.
    pub(crate) fn close(&mut self) {
        self.gate.close();
    }

    pub fn is_closed(&self) -> bool {
        self.gate.is_closed()
    }

    /// The store's write gate: the one way anything is written into the
    /// project. A clone shares its closed flag.
    pub fn gate(&self) -> &WriteGate {
        &self.gate
    }

    /// Whether `path` may be read or written: it is not reached through a
    /// link from the project folder.
    fn check(&self, path: &Path) -> Result<(), StoreError> {
        Ok(self.gate.check(path)?)
    }

    /// Writes `text` to `path` in one atomic step. Every write of the store
    /// goes through its gate: nothing is written once the project is
    /// closed, and nothing reached through a link.
    pub fn write(&self, path: &Path, text: &str) -> Result<(), StoreError> {
        Ok(self.gate.write(path, text)?)
    }

    /// Writes the new file `path`, never over one that is there, with the
    /// same guards as [`Self::write`].
    pub fn write_new(&self, path: &Path, text: &str) -> Result<(), StoreError> {
        Ok(self.gate.write_new(path, text)?)
    }

    /// Makes the new folder `path`, never one that is there, with the same
    /// guards as [`Self::write`]; the folders on the way are checked again
    /// once made.
    pub fn make_folder(&self, path: &Path) -> Result<(), StoreError> {
        Ok(self.gate.make_folder(path)?)
    }

    /// Moves the file at `from` to `to`, making the folders on the way, with
    /// the same guards as [`Self::write`]: nothing once the project is
    /// closed, nothing reached through a link at either end. The bytes are
    /// moved as they are.
    pub fn move_aside(&self, from: &Path, to: &Path) -> Result<(), StoreError> {
        Ok(self.gate.move_aside(from, to)?)
    }

    /// Opens a scene file, or returns the document that already holds it.
    pub fn open(&mut self, path: &Path) -> Result<DocId, StoreError> {
        Self::check_read(self.root.as_deref(), path, false)?;
        let file = canonical(path)?;
        if let Some(id) = self.by_file.get(&file) {
            return Ok(*id);
        }
        let (doc, base_hash) = parse_file(path)?;
        let words = estel_core::paste::words_of(&doc.blocks);
        Ok(self.insert_read(
            path,
            ReadScene {
                file,
                doc,
                words,
                base_hash,
            },
        ))
    }

    fn check_read(root: Option<&Path>, path: &Path, checked: bool) -> Result<(), StoreError> {
        match root {
            Some(root) if !checked && reach(root, path) == Reach::Outside => {
                Err(StoreError::Outside {
                    path: path.to_path_buf(),
                })
            }
            _ => Ok(()),
        }
    }

    /// Reads and parses a scene file for [`Self::insert_read`], without
    /// touching the store, so that many files can be read at once. The file
    /// the project's walk found at `path` (`walked`) is read without checking
    /// its path again; any other path below `root` is checked. Every write
    /// keeps its own check.
    pub fn read_scene(
        root: Option<&Path>,
        path: &Path,
        walked: Option<&Walked>,
    ) -> Result<ReadScene, StoreError> {
        let checked = walked.is_some_and(|walked| walked.path() == path);
        Self::check_read(root, path, checked)?;
        let file = canonical(path)?;
        let (doc, base_hash) = parse_file(path)?;
        // Counted here, so many scenes are counted at once.
        let words = estel_core::paste::words_of(&doc.blocks);
        Ok(ReadScene {
            file,
            doc,
            words,
            base_hash,
        })
    }

    /// Puts a scene read by [`Self::read_scene`] into the store, or returns
    /// the document that already holds its file.
    pub fn insert_read(&mut self, path: &Path, read: ReadScene) -> DocId {
        if let Some(id) = self.by_file.get(&read.file) {
            return *id;
        }
        let id = DocId(self.next_id);
        self.next_id += 1;
        self.docs.insert(
            id,
            OpenDoc {
                path: path.to_path_buf(),
                doc: read.doc,
                version: 0,
                saved_version: 0,
                scene_id: None,
                stamp: None,
                words: read.words,
                base_hash: read.base_hash,
            },
        );
        self.by_file.insert(read.file, id);
        self.order.push(id);
        id
    }

    /// The project folder the store belongs to, if any.
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub fn get(&self, id: DocId) -> Option<&OpenDoc> {
        self.docs.get(&id)
    }

    /// The document of the scene with the reading order's id `scene`.
    pub fn of_scene(&self, scene: &str) -> Option<DocId> {
        self.order
            .iter()
            .copied()
            .find(|id| self.docs[id].scene_id.as_deref() == Some(scene))
    }

    pub(crate) fn get_mut(&mut self, id: DocId) -> Option<&mut OpenDoc> {
        self.docs.get_mut(&id)
    }

    /// The documents in the order they were opened.
    pub fn ids(&self) -> &[DocId] {
        &self.order
    }

    /// Writes one document to its file in one atomic step.
    /// The scene counts as saved only after the write succeeded.
    pub fn save(&mut self, id: DocId) -> Result<Saved, StoreError> {
        let (saved, text, revision) = self.prepare_save(id)?;
        self.write(&saved.path, &text)?;
        self.mark_saved(id, revision, estel_io::hash::hex16(text.as_bytes()));
        Ok(saved)
    }

    /// The text a save of one document writes, with its revision: the id
    /// stamped in when the file needs it. Nothing is written.
    pub fn prepare_save(&mut self, id: DocId) -> Result<(Saved, String, u64), StoreError> {
        let open = self.docs.get_mut(&id).ok_or(StoreError::NotOpen(id))?;
        if let Some(scene_id) = &open.stamp {
            stamp_frontmatter(&mut open.doc, scene_id, &open.path);
        }
        let written = open
            .doc
            .to_markdown_report_within(self.most_rounds)
            .map_err(|source| StoreError::Unwritable {
                path: open.path.clone(),
                source,
            })?;
        Ok((
            Saved {
                path: open.path.clone(),
                rounds: written.rounds,
                settled: written.settled,
            },
            written.text,
            open.version,
        ))
    }

    /// The body of a document's file as the next save writes it, without its
    /// frontmatter and the blank line under it: the save's own text, made from a copy, so nothing is
    /// written, stamped or marked.
    pub fn markdown(&self, id: DocId) -> Result<String, StoreError> {
        let open = self.docs.get(&id).ok_or(StoreError::NotOpen(id))?;
        let unwritable = |source| StoreError::Unwritable {
            path: open.path.clone(),
            source,
        };
        let text = text_of(&mut open.doc.clone(), open.stamp.as_deref(), &open.path)
            .map_err(unwritable)?;
        let body = estel_io::frontmatter::split(&text)
            .map_err(|error| unwritable(error.into()))?
            .body;
        // The blank line a save puts under the frontmatter belongs to it.
        Ok(body.trim_start_matches('\n').to_owned())
    }

    /// The file of a document now holds its text at `revision`: it counts
    /// as saved when it is still at that revision.
    pub fn mark_saved(&mut self, id: DocId, revision: u64, text_hash: String) {
        if let Some(open) = self.docs.get_mut(&id) {
            open.base_hash = text_hash;
            if open.version == revision {
                open.saved_version = revision;
                open.stamp = None;
            }
        }
    }

    /// Says on standard error what a save has to tell.
    fn tell(saved: &Saved) {
        if let Some(note) = saved.note() {
            eprintln!("{note}");
        }
    }

    /// The day label of a document, as its front matter holds it.
    pub fn chronology(&self, id: DocId) -> Option<String> {
        estel_io::chronology::label_of(self.docs.get(&id)?.doc.frontmatter.as_ref())
    }

    /// Sets the day label of a document in its file: only the label's line
    /// of the front matter changes there, the body on disk keeps its bytes,
    /// and nothing the writer changed in the document since its last save
    /// is written. Once the file is written the document's front matter is
    /// the new one, so its next save writes the same block. A label that is
    /// already so writes nothing. Returns whether the file was written.
    pub fn set_chronology(&mut self, id: DocId, label: Option<&str>) -> Result<bool, StoreError> {
        let open = self.docs.get(&id).ok_or(StoreError::NotOpen(id))?;
        let path = open.path.clone();
        self.check(&path)?;
        let file = read_text(&path)?;
        let failed = |source| StoreError::Label {
            path: path.clone(),
            source,
        };
        let Some(text) = estel_io::chronology::set_label(&file, label).map_err(failed)? else {
            return Ok(false);
        };
        let normalized = normalize(&text);
        let yaml = split(&normalized)
            .map_err(|source| failed(source.into()))?
            .yaml
            .map(str::to_owned);
        let frontmatter = yaml
            .as_deref()
            .map(Frontmatter::parse)
            .transpose()
            .map_err(|source| failed(source.into()))?;
        self.write(&path, &text)?;
        self.docs.get_mut(&id).expect("still open").doc.frontmatter = frontmatter;
        Ok(true)
    }

    /// Saves every document and returns the ones that failed, each with its
    /// error. An empty list means all were written.
    pub fn save_all(&mut self) -> Vec<(DocId, StoreError)> {
        let ids = self.order.clone();
        ids.into_iter()
            .filter_map(|id| self.save_and_tell(id))
            .collect()
    }

    fn save_and_tell(&mut self, id: DocId) -> Option<(DocId, StoreError)> {
        match self.save(id) {
            Ok(saved) => {
                Self::tell(&saved);
                None
            }
            Err(error) => Some((id, error)),
        }
    }

    /// Saves the documents that changed since they were last written, and only
    /// those. A document that failed stays changed and is tried again by the
    /// next call; nothing else is touched.
    pub fn save_dirty(&mut self) -> Vec<(DocId, StoreError)> {
        let dirty: Vec<DocId> = self
            .order
            .iter()
            .copied()
            .filter(|id| self.docs.get(id).is_some_and(OpenDoc::is_dirty))
            .collect();
        dirty
            .into_iter()
            .filter_map(|id| self.save_and_tell(id))
            .collect()
    }
}

/// The file as the system names it, for telling two names of one file apart.
fn canonical(path: &Path) -> Result<PathBuf, StoreError> {
    std::fs::canonicalize(path).map_err(|source| {
        StoreError::File(FileError::Read {
            path: path.to_path_buf(),
            source,
        })
    })
}

/// The scene a file holds, and the hash of the file's text.
fn parse_file(path: &Path) -> Result<(SceneDoc, String), StoreError> {
    let text = read_text(path)?;
    let doc = SceneDoc::parse(&text).map_err(|source| StoreError::Damaged {
        path: path.to_path_buf(),
        source,
    })?;
    Ok((doc, estel_io::hash::hex16(text.as_bytes())))
}

/// The text a save of `doc` writes: its id stamped in first when `stamp`
/// names one, then the whole file as text.
pub fn text_of(doc: &mut SceneDoc, stamp: Option<&str>, path: &Path) -> Result<String, SceneError> {
    if let Some(scene_id) = stamp {
        stamp_frontmatter(doc, scene_id, path);
    }
    Ok(doc.to_markdown_report_within(SceneDoc::MOST_ROUNDS)?.text)
}

/// Puts `id` into the frontmatter, and the file's name as the title when
/// there is none. Every other key stays as it was.
fn stamp_frontmatter(doc: &mut SceneDoc, id: &str, path: &Path) {
    let title = || {
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    match &mut doc.frontmatter {
        Some(frontmatter) => {
            frontmatter.meta.id = Some(id.to_owned());
            if frontmatter.meta.title.is_none() {
                frontmatter.meta.title = Some(title());
            }
        }
        None => {
            doc.frontmatter = Some(Frontmatter::new(SceneMeta {
                id: Some(id.to_owned()),
                title: Some(title()),
                ..SceneMeta::default()
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DocumentStore, StoreError};

    fn scene(folder: &std::path::Path, name: &str, text: &str) -> std::path::PathBuf {
        let path = folder.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    fn title_of(name: &str, text: &str) -> String {
        let folder = tempfile::tempdir().unwrap();
        let path = scene(folder.path(), name, text);
        let mut store = DocumentStore::new();
        let id = store.open(&path).unwrap();
        store.get(id).unwrap().title()
    }

    #[test]
    fn a_scene_goes_by_its_frontmatter_title() {
        assert_eq!(
            title_of("a.md", "---\ntitle: The Gate\n---\nText.\n"),
            "The Gate"
        );
    }

    #[test]
    fn a_line_break_or_tab_in_a_title_is_shown_as_a_space() {
        assert_eq!(
            title_of(
                "a.md",
                "---\ntitle: \"One\\ntwo\\tthree\\r\\nfour\"\n---\nText.\n"
            ),
            "One two three four"
        );
    }

    #[test]
    fn a_missing_empty_or_blank_title_falls_back_to_the_file_name() {
        assert_eq!(title_of("chapter-one.md", "Text.\n"), "chapter-one");
        assert_eq!(title_of("b.md", "---\nid: b\n---\nText.\n"), "b");
        assert_eq!(title_of("c.md", "---\ntitle: \"\"\n---\nText.\n"), "c");
        assert_eq!(
            title_of("d.md", "---\ntitle: \" \\t\\n \"\n---\nText.\n"),
            "d"
        );
    }

    #[test]
    fn only_the_final_extension_is_dropped_from_a_file_name() {
        assert_eq!(title_of("Chapter.one.md", "Text.\n"), "Chapter.one");
        assert_eq!(title_of("Shout.MD", "Text.\n"), "Shout");
    }

    #[test]
    fn a_title_of_other_blank_looking_characters_is_still_a_title() {
        // Only space, tab, CR and LF are blank; a no-break space is text.
        assert_eq!(
            title_of("e.md", "---\ntitle: \"\\u00a0\"\n---\nText.\n"),
            "\u{a0}"
        );
    }

    #[test]
    fn opening_the_same_file_twice_gives_the_same_document() {
        let folder = tempfile::tempdir().unwrap();
        let path = scene(folder.path(), "a.md", "Text.\n");
        let mut store = DocumentStore::new();
        let first = store.open(&path).unwrap();
        let second = store.open(&folder.path().join(".").join("a.md")).unwrap();
        assert_eq!(first, second);
        assert_eq!(store.ids().len(), 1);
    }

    #[test]
    fn a_damaged_file_does_not_open_and_is_left_untouched() {
        let folder = tempfile::tempdir().unwrap();
        let good = scene(folder.path(), "good.md", "Fine.\n");
        let bad = scene(folder.path(), "bad.md", "---\nid: x\nno closing fence\n");
        let not_text = folder.path().join("odd.md");
        std::fs::write(&not_text, [0x61, 0xff]).unwrap();
        let mut store = DocumentStore::new();
        store.open(&good).unwrap();
        let error = store.open(&bad).unwrap_err();
        assert!(matches!(error, StoreError::Damaged { .. }));
        assert!(error.to_string().contains("bad.md"));
        assert!(store.open(&not_text).is_err());
        assert_eq!(store.ids().len(), 1);
        assert!(store.save_all().is_empty());
        assert_eq!(
            std::fs::read_to_string(&bad).unwrap(),
            "---\nid: x\nno closing fence\n"
        );
        assert_eq!(std::fs::read(&not_text).unwrap(), [0x61, 0xff]);
    }

    #[test]
    fn a_stamp_writes_the_id_and_the_file_name_into_the_frontmatter_once() {
        let folder = tempfile::tempdir().unwrap();
        let plain = scene(folder.path(), "The Lamp.md", "No frontmatter.\n");
        let keyed = scene(
            folder.path(),
            "b.md",
            "---\nid: scn_00000001\npov: Mara # kept\n---\n\nText.\n",
        );
        let titled = scene(
            folder.path(),
            "c.md",
            "---\ntitle: Own Title\n---\n\nText.\n",
        );
        let mut store = DocumentStore::new();
        for (path, id) in [
            (&plain, "scn_0000000a"),
            (&keyed, "scn_0000000b"),
            (&titled, "scn_0000000c"),
        ] {
            let doc = store.open(path).unwrap();
            store.get_mut(doc).unwrap().stamp = Some(id.to_owned());
            store.save(doc).unwrap();
            assert!(store.get(doc).unwrap().stamp.is_none());
        }
        assert_eq!(
            std::fs::read_to_string(&plain).unwrap(),
            "---\nid: scn_0000000a\ntitle: The Lamp\n---\n\nNo frontmatter.\n"
        );
        let keyed = std::fs::read_to_string(&keyed).unwrap();
        assert!(keyed.starts_with("---\nid: scn_0000000b\n"), "{keyed}");
        assert!(keyed.contains("pov: Mara"), "{keyed}");
        assert!(keyed.contains("title: b"), "{keyed}");
        assert!(keyed.ends_with("---\n\nText.\n"), "{keyed}");
        let titled = std::fs::read_to_string(&titled).unwrap();
        assert!(titled.contains("title: Own Title"), "{titled}");
        assert!(titled.contains("id: scn_0000000c"), "{titled}");
    }

    #[test]
    fn saving_writes_the_document_back_to_its_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = scene(folder.path(), "a.md", "---\nid: a\n---\nText.\n");
        let mut store = DocumentStore::new();
        let id = store.open(&path).unwrap();
        store.save(id).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "---\nid: a\n---\n\nText.\n"
        );
    }

    #[test]
    fn a_save_that_did_not_settle_says_so_with_the_file() {
        use estel_core::{Block, BlockId, BlockKind};
        let folder = tempfile::tempdir().unwrap();
        let path = scene(folder.path(), "a.md", "Text.\n");
        let mut store = DocumentStore::new();
        let id = store.open(&path).unwrap();
        // Source text that is read as other blocks than the ones written, and
        // so needs two rounds of writing.
        store.docs.get_mut(&id).unwrap().doc.blocks = vec![Block::created(
            BlockId(1),
            BlockKind::RawPassthrough,
            "[r]: http://x\n    code\na".to_owned(),
            Vec::new(),
        )];
        let settled = store.save(id).unwrap();
        assert!(settled.settled);
        assert_eq!(settled.rounds, 2);
        assert!(settled.note().is_none());
        let written = std::fs::read_to_string(&path).unwrap();

        store.most_rounds = 1;
        let unsettled = store.save(id).unwrap();
        assert!(!unsettled.settled);
        assert_eq!(unsettled.rounds, 1);
        let note = unsettled
            .note()
            .expect("a save that did not settle says so");
        assert!(note.contains("a.md"), "{note}");
        assert!(note.contains("did not settle"), "{note}");
        // The text of the last round is saved all the same, and no character
        // of it is gone.
        let kept = std::fs::read_to_string(&path).unwrap();
        assert_ne!(kept, written);
        assert_eq!(
            kept.split_whitespace().collect::<Vec<_>>(),
            written.split_whitespace().collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_failed_save_is_reported_with_its_document_and_leaves_the_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = scene(folder.path(), "a.md", "Text.\n");
        let mut store = DocumentStore::new();
        let id = store.open(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let failed = store.save_all();
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].0, id);
        assert!(path.is_dir());
    }

    #[test]
    fn every_kind_of_write_is_refused_once_the_project_is_closed() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = DocumentStore::for_project(folder.path());
        store.close();
        let file = folder.path().join("a.md");
        let dir = folder.path().join("Chapter");
        assert!(matches!(
            store.write(&file, "x"),
            Err(StoreError::Closed { .. })
        ));
        assert!(matches!(
            store.write_new(&file, "x"),
            Err(StoreError::Closed { .. })
        ));
        assert!(matches!(
            store.make_folder(&dir),
            Err(StoreError::Closed { .. })
        ));
        assert_eq!(names(folder.path()), Vec::<String>::new());
    }

    #[test]
    fn every_kind_of_write_is_refused_through_a_link() {
        let folder = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let link = folder.path().join("linked");
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.path(), &link).unwrap();
        #[cfg(windows)]
        {
            let native = |path: &std::path::Path| path.to_string_lossy().replace('/', "\\");
            let made = std::process::Command::new("cmd")
                .arg("/c")
                .arg("mklink")
                .arg("/J")
                .arg(native(&link))
                .arg(native(outside.path()))
                .output()
                .unwrap();
            assert!(made.status.success(), "a junction is needed here");
        }
        let store = DocumentStore::for_project(folder.path());
        let file = link.join("a.md");
        assert!(matches!(
            store.write(&file, "x"),
            Err(StoreError::Outside { .. })
        ));
        assert!(matches!(
            store.write_new(&file, "x"),
            Err(StoreError::Outside { .. })
        ));
        assert!(matches!(
            store.make_folder(&link.join("Chapter")),
            Err(StoreError::Outside { .. })
        ));
        assert_eq!(names(outside.path()), Vec::<String>::new());
    }

    #[test]
    fn a_missing_file_is_an_error_that_names_it() {
        let folder = tempfile::tempdir().unwrap();
        let error = DocumentStore::new()
            .open(&folder.path().join("none.md"))
            .unwrap_err();
        assert!(error.to_string().contains("none.md"));
    }

    fn names(folder: &std::path::Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn changed_scene(text: &str) -> (tempfile::TempDir, DocumentStore, super::DocId) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.md"), text).unwrap();
        let mut store = DocumentStore::new();
        let id = store.open(&dir.path().join("a.md")).unwrap();
        store.get_mut(id).unwrap().version += 1;
        (dir, store, id)
    }

    #[test]
    fn a_directory_in_the_place_of_the_file_fails_and_keeps_the_scene_changed() {
        let (dir, mut store, id) = changed_scene("Text.\n");
        let path = dir.path().join("a.md");
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let before = names(dir.path());
        let failed = store.save_dirty();
        assert_eq!(failed.len(), 1);
        assert!(failed[0].1.to_string().contains("a.md"));
        assert!(store.get(id).unwrap().is_dirty());
        assert!(path.is_dir());
        assert_eq!(names(dir.path()), before, "no temporary file is left");
        // The next save tries again, and succeeds once the way is clear.
        assert_eq!(store.save_dirty().len(), 1);
        std::fs::remove_dir(&path).unwrap();
        assert!(store.save_dirty().is_empty());
        assert!(!store.get(id).unwrap().is_dirty());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "Text.\n");
    }

    #[test]
    fn a_read_only_file_fails_leaves_its_bytes_and_no_temporary_file() {
        let (dir, mut store, id) = changed_scene("Text.\n");
        let path = dir.path().join("a.md");
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&path, permissions).unwrap();
        let before = names(dir.path());
        let failed = store.save_dirty();
        // Where the system lets a read-only file be replaced there is nothing to
        // fail; where it does not, the scene must stay changed.
        if failed.is_empty() {
            eprintln!("this system replaces a read-only file; nothing to check");
            return;
        }
        assert!(failed[0].1.to_string().contains("a.md"));
        assert!(store.get(id).unwrap().is_dirty());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "Text.\n");
        assert_eq!(names(dir.path()), before);
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        std::fs::set_permissions(&path, permissions).unwrap();
        assert!(store.save_dirty().is_empty());
        assert!(!store.get(id).unwrap().is_dirty());
    }
}
