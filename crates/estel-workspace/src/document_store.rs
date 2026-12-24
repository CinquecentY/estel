//! The open scenes: one shared document per file.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use estel_core::{SceneDoc, SceneError};
use estel_io::fs::{FileError, read_text, write_atomic};
use thiserror::Error;

/// Names one open document for the length of a session. It is never written
/// to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DocId(u64);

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
}

/// One open scene.
#[derive(Debug)]
pub struct OpenDoc {
    pub path: PathBuf,
    pub doc: SceneDoc,
}

/// A file of a folder that was not opened, and why.
#[derive(Debug)]
pub struct SkippedFile {
    pub path: PathBuf,
    pub reason: StoreError,
}

/// The result of opening a folder.
#[derive(Debug, Default)]
pub struct FolderOpen {
    /// The documents of the folder's `.md` files, in name order.
    pub opened: Vec<DocId>,
    pub skipped: Vec<SkippedFile>,
}

#[derive(Debug, Default)]
pub struct DocumentStore {
    docs: HashMap<DocId, OpenDoc>,
    by_file: HashMap<PathBuf, DocId>,
    /// The order the documents were opened in.
    order: Vec<DocId>,
    next_id: u64,
}

impl DocumentStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Opens a scene file, or returns the document that already holds it.
    pub fn open(&mut self, path: &Path) -> Result<DocId, StoreError> {
        let file = std::fs::canonicalize(path).map_err(|source| FileError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        if let Some(id) = self.by_file.get(&file) {
            return Ok(*id);
        }
        let doc = SceneDoc::parse(&read_text(path)?).map_err(|source| StoreError::Damaged {
            path: path.to_path_buf(),
            source,
        })?;
        let id = DocId(self.next_id);
        self.next_id += 1;
        self.docs.insert(
            id,
            OpenDoc {
                path: path.to_path_buf(),
                doc,
            },
        );
        self.by_file.insert(file, id);
        self.order.push(id);
        Ok(id)
    }

    /// Opens the `.md` files of one folder (not the folders inside it, and
    /// nothing else) in plain name order. A file that cannot be opened is
    /// skipped, named in the result and left as it is.
    pub fn open_folder(&mut self, folder: &Path) -> Result<FolderOpen, StoreError> {
        let read_error = |source| FileError::Read {
            path: folder.to_path_buf(),
            source,
        };
        let mut files: Vec<PathBuf> = Vec::new();
        for entry in std::fs::read_dir(folder).map_err(read_error)? {
            let entry = entry.map_err(read_error)?;
            let is_file = entry.file_type().map_err(read_error)?.is_file();
            let path = entry.path();
            let is_markdown = path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("md"));
            if is_file && is_markdown {
                files.push(path);
            }
        }
        files.sort_by_cached_key(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            (name.to_lowercase(), name.into_owned())
        });

        let mut result = FolderOpen::default();
        for path in files {
            match self.open(&path) {
                Ok(id) => result.opened.push(id),
                Err(reason) => result.skipped.push(SkippedFile { path, reason }),
            }
        }
        Ok(result)
    }

    pub fn get(&self, id: DocId) -> Option<&OpenDoc> {
        self.docs.get(&id)
    }

    pub fn get_mut(&mut self, id: DocId) -> Option<&mut OpenDoc> {
        self.docs.get_mut(&id)
    }

    /// The documents in the order they were opened.
    pub fn ids(&self) -> &[DocId] {
        &self.order
    }

    /// Writes one document to its file in one atomic step.
    pub fn save(&self, id: DocId) -> Result<(), StoreError> {
        let open = self.docs.get(&id).ok_or(StoreError::NotOpen(id))?;
        let text = open
            .doc
            .to_markdown()
            .map_err(|source| StoreError::Unwritable {
                path: open.path.clone(),
                source,
            })?;
        write_atomic(&open.path, &text)?;
        Ok(())
    }

    /// Saves every document and returns the ones that failed, each with its
    /// error. An empty list means all were written.
    pub fn save_all(&self) -> Vec<(DocId, StoreError)> {
        self.order
            .iter()
            .filter_map(|id| self.save(*id).err().map(|error| (*id, error)))
            .collect()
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
    fn a_folder_opens_its_markdown_files_in_name_order() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["b.md", "10.md", "A.MD", "2.md", "notes.txt", "image.png"] {
            scene(folder.path(), name, "Text.\n");
        }
        std::fs::create_dir(folder.path().join("inner.md")).unwrap();
        scene(&folder.path().join("inner.md"), "deep.md", "Text.\n");
        let mut store = DocumentStore::new();
        let opened = store.open_folder(folder.path()).unwrap();
        let names: Vec<String> = opened
            .opened
            .iter()
            .map(|id| {
                let file = store.get(*id).unwrap().path.file_name().unwrap();
                file.to_string_lossy().into_owned()
            })
            .collect();
        assert_eq!(names, ["10.md", "2.md", "A.MD", "b.md"]);
        assert!(opened.skipped.is_empty());
    }

    #[test]
    fn a_damaged_file_is_skipped_named_and_left_untouched() {
        let folder = tempfile::tempdir().unwrap();
        scene(folder.path(), "good.md", "Fine.\n");
        let bad = scene(folder.path(), "bad.md", "---\nid: x\nno closing fence\n");
        let not_text = folder.path().join("odd.md");
        std::fs::write(&not_text, [0x61, 0xff]).unwrap();
        let mut store = DocumentStore::new();
        let opened = store.open_folder(folder.path()).unwrap();
        assert_eq!(opened.opened.len(), 1);
        let skipped: Vec<_> = opened
            .skipped
            .iter()
            .map(|file| {
                file.path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(skipped, ["bad.md", "odd.md"]);
        assert!(matches!(
            opened.skipped[0].reason,
            StoreError::Damaged { .. }
        ));
        assert!(opened.skipped[0].reason.to_string().contains("bad.md"));
        assert!(store.save_all().is_empty());
        assert_eq!(
            std::fs::read_to_string(&bad).unwrap(),
            "---\nid: x\nno closing fence\n"
        );
        assert_eq!(std::fs::read(&not_text).unwrap(), [0x61, 0xff]);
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
    fn a_missing_file_is_an_error_that_names_it() {
        let folder = tempfile::tempdir().unwrap();
        let error = DocumentStore::new()
            .open(&folder.path().join("none.md"))
            .unwrap_err();
        assert!(error.to_string().contains("none.md"));
    }
}
