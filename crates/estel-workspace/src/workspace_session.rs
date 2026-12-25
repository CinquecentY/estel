//! The scenes of one opened folder, as the window holds them. How they are
//! laid out on a page belongs to the view that shows them, not to the folder.

use std::path::{Path, PathBuf};

use estel_core::{BlockKind, SceneDoc};
use estel_io::fs::{new_temp_folder, write_atomic};
use estel_io::text::normalize;

use crate::document_store::{DocId, DocumentStore, SkippedFile, StoreError};

/// The documents of a folder.
#[derive(Debug, Default)]
pub struct WorkspaceSession {
    store: DocumentStore,
    folder: Option<PathBuf>,
}

impl WorkspaceSession {
    /// A session with nothing open.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Opens the `.md` files of `folder` in name order. Files that cannot be
    /// opened are returned and left as they are.
    pub fn open_folder(folder: &Path) -> Result<(Self, Vec<SkippedFile>), StoreError> {
        let mut store = DocumentStore::new();
        let opened = store.open_folder(folder)?;
        Ok((
            Self {
                store,
                folder: Some(folder.to_path_buf()),
            },
            opened.skipped,
        ))
    }

    /// Copies the bundled sample scenes into a new folder under the system's
    /// temporary folder and opens that folder. Returns the folder too.
    pub fn open_sample() -> Result<(Self, PathBuf, Vec<SkippedFile>), StoreError> {
        let folder = new_temp_folder("estel-sample-")?;
        for (name, text) in estel_assets::SAMPLE_SCENES {
            write_atomic(&folder.join(name), &normalize(text))?;
        }
        let (session, skipped) = Self::open_folder(&folder)?;
        Ok((session, folder, skipped))
    }

    pub fn store(&self) -> &DocumentStore {
        &self.store
    }

    /// The name of the opened folder: its last path component. `None` for a
    /// session with nothing open.
    pub fn folder_name(&self) -> Option<String> {
        let folder = self.folder.as_ref()?;
        let name = folder.file_name().unwrap_or(folder.as_os_str());
        Some(name.to_string_lossy().into_owned())
    }

    /// Writes every open document to its file. Returns the ones that failed.
    pub fn save_all(&self) -> Vec<(DocId, StoreError)> {
        self.store.save_all()
    }
}

/// A first guess at how tall a scene is, until the page measures it: rows of
/// 66 characters at 28.875 px (16.5 px text at a line height of 1.75), with
/// the gap between paragraphs.
pub fn estimate_scene_height(doc: &SceneDoc) -> f64 {
    const ROW_PX: f64 = 28.875;
    const GAP_PX: f64 = 14.025;
    const CHARACTERS_PER_ROW: usize = 66;
    let rows: usize = doc
        .blocks
        .iter()
        .map(|block| match block.kind() {
            BlockKind::SceneDivider => 1,
            _ => block
                .text()
                .split('\n')
                .map(|line| line.chars().count().div_ceil(CHARACTERS_PER_ROW).max(1))
                .sum(),
        })
        .sum();
    let gaps = doc.blocks.len().saturating_sub(1);
    ROW_PX * rows.max(1) as f64 + GAP_PX * gaps as f64
}

#[cfg(test)]
mod tests {
    use super::{WorkspaceSession, estimate_scene_height};
    use estel_core::SceneDoc;

    #[test]
    fn a_session_of_three_files_has_three_scenes_and_the_folders_name() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["a.md", "b.md", "c.md"] {
            std::fs::write(folder.path().join(name), "Text.\n").unwrap();
        }
        let (session, skipped) = WorkspaceSession::open_folder(folder.path()).unwrap();
        assert!(skipped.is_empty());
        assert_eq!(session.store().ids().len(), 3);
        assert_eq!(
            session.folder_name().as_deref(),
            folder.path().file_name().unwrap().to_str()
        );
        assert_eq!(WorkspaceSession::empty().folder_name(), None);
    }

    #[test]
    fn a_longer_scene_is_estimated_taller() {
        let short = SceneDoc::parse("One line.\n").unwrap();
        let long = SceneDoc::parse(&format!("{}\n\nSecond.\n", "word ".repeat(100))).unwrap();
        assert!(estimate_scene_height(&long) > estimate_scene_height(&short));
        assert_eq!(estimate_scene_height(&SceneDoc::default()), 28.875);
    }
}
