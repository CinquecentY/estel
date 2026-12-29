//! Making a new scene, chapter or arc in the open project.
//!
//! The writes of a creation go through the store's one write gate, in the
//! order `estel_io::creation` gives them: the folder or the scene file
//! first, the manifest last. The first write that fails ends the creation:
//! the reading order stays as it was and nothing already made is deleted. A
//! creation is no step of the text's history and touches no open scene.

use std::collections::HashSet;

use estel_io::creation::{self, Kind, Origin, PlanError, Write};
use estel_io::fs::already_there;

use super::WorkspaceSession;
use crate::document_store::{DocId, StoreError};
use crate::outline::{Outline, UNTITLED_SCENE};

/// The reading order as it will be with a new node, while it is named.
#[derive(Debug, Clone)]
pub struct Preview {
    pub outline: Outline,
    /// The id the new node goes by while it is named.
    pub id: String,
    /// The chapter made around a new scene in a project without containers.
    pub wrapper: Option<String>,
}

/// What a creation made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Created {
    pub id: String,
    pub wrapper: Option<String>,
    /// The document of a new scene.
    pub doc: Option<DocId>,
}

/// Why nothing was made.
#[derive(Debug, thiserror::Error)]
pub enum CreateError {
    #[error("there is no project or no such place in its reading order")]
    NoPlace,
    #[error("{0} is reached through a link")]
    Outside(String),
    #[error("the reading order could not be written as text: {0}")]
    Manifest(String),
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<PlanError> for CreateError {
    fn from(error: PlanError) -> Self {
        match error {
            PlanError::NoPlace => Self::NoPlace,
            PlanError::Outside(path) => Self::Outside(path.display().to_string()),
            PlanError::Manifest(reason) => Self::Manifest(reason),
        }
    }
}

/// How often names are worked out again when a name was taken on disk
/// between planning and writing.
const TRIES: usize = 3;

impl WorkspaceSession {
    /// Every id in use that the reading order does not list: the ids in the
    /// frontmatter of the open scenes.
    fn ids_in_files(&self) -> HashSet<String> {
        self.store
            .ids()
            .iter()
            .filter_map(|doc| self.store.get(*doc)?.doc.id().map(str::to_owned))
            .collect()
    }

    /// The title a new node takes from what was typed: the name made one
    /// line and trimmed; nothing left (or `None`) is the default, "Untitled
    /// Scene" for a scene and no title for a container.
    pub fn title_for(kind: Kind, typed: Option<&str>) -> String {
        match typed.and_then(creation::settled_name) {
            Some(name) => name,
            None if kind == Kind::Scene => UNTITLED_SCENE.to_owned(),
            None => String::new(),
        }
    }

    /// The kinds the menu of the container row `row` offers.
    pub fn offered(&self, row: &str) -> Vec<Kind> {
        self.manifest
            .as_ref()
            .map(|manifest| creation::offered(manifest, row))
            .unwrap_or_default()
    }

    /// The reading order with a new `kind` at the place `origin` gives,
    /// before anything is written; `None` when there is no such place.
    pub fn preview(&self, kind: Kind, origin: &Origin) -> Option<Preview> {
        let manifest = self.manifest.as_ref()?;
        let root = self.folder.as_deref()?;
        let placement = creation::place(manifest, kind, origin)?;
        let title = Self::title_for(kind, None);
        let made = creation::plan(
            root,
            manifest,
            &placement,
            kind,
            &title,
            &self.ids_in_files(),
        )
        .ok()?;
        Some(Preview {
            outline: Outline::of(&made.manifest),
            id: made.id,
            wrapper: made.wrapper,
        })
    }

    /// Makes a new `kind` at the place `origin` gives, named from `typed`
    /// (see [`Self::title_for`]).
    pub fn create(
        &mut self,
        kind: Kind,
        origin: &Origin,
        typed: Option<&str>,
    ) -> Result<Created, CreateError> {
        self.create_writing(kind, origin, typed, usize::MAX)
    }

    /// As [`Self::create`], but only the first `writes` writes are made and
    /// nothing else changes: for tests that stand for a program stopped
    /// between two writes.
    #[doc(hidden)]
    pub fn create_stopping_after(
        &mut self,
        kind: Kind,
        origin: &Origin,
        typed: Option<&str>,
        writes: usize,
    ) -> Result<Created, CreateError> {
        self.create_writing(kind, origin, typed, writes)
    }

    fn create_writing(
        &mut self,
        kind: Kind,
        origin: &Origin,
        typed: Option<&str>,
        most_writes: usize,
    ) -> Result<Created, CreateError> {
        let manifest = self.manifest.as_ref().ok_or(CreateError::NoPlace)?;
        let root = self.folder.clone().ok_or(CreateError::NoPlace)?;
        let placement = creation::place(manifest, kind, origin).ok_or(CreateError::NoPlace)?;
        let title = Self::title_for(kind, typed);
        let used = self.ids_in_files();
        let mut tries = 0;
        let made = loop {
            let manifest = self.manifest.as_ref().ok_or(CreateError::NoPlace)?;
            let made = creation::plan(&root, manifest, &placement, kind, &title, &used)?;
            match self.carry_out(&made.writes, most_writes) {
                Ok(true) => break made,
                Ok(false) => {
                    return Ok(Created {
                        id: made.id,
                        wrapper: made.wrapper,
                        doc: None,
                    });
                }
                Err(StoreError::File(error)) if already_there(&error) && tries + 1 < TRIES => {
                    tries += 1;
                }
                Err(error) => return Err(error.into()),
            }
        };
        self.outline = Outline::of(&made.manifest);
        self.manifest = Some(made.manifest);
        let doc = match &made.scene_file {
            Some(file) => {
                let doc = self.store.open(file)?;
                if let Some(open) = self.store.get_mut(doc) {
                    open.scene_id = Some(made.id.clone());
                }
                self.scene_docs.insert(made.id.clone(), doc);
                Some(doc)
            }
            None => None,
        };
        Ok(Created {
            id: made.id,
            wrapper: made.wrapper,
            doc,
        })
    }

    /// Makes `writes` in order through the store, at most `most` of them.
    /// True when all were made.
    fn carry_out(&self, writes: &[Write], most: usize) -> Result<bool, StoreError> {
        for (done, write) in writes.iter().enumerate() {
            if done == most {
                return Ok(false);
            }
            match write {
                Write::Folder(path) => self.store.make_folder(path)?,
                Write::NewFile(path, text) => self.store.write_new(path, text)?,
                Write::Replace(path, text) => self.store.write(path, text)?,
            }
        }
        Ok(true)
    }
}
