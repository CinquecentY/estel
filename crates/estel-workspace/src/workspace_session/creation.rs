//! Making a new scene, chapter or arc in the open project.
//!
//! The writes of a creation go through the store's one write gate, in the
//! order `estel_io::creation` gives them: the folder or the scene file
//! first, the manifest last. The first write that fails ends the creation:
//! the reading order stays as it was and nothing already made is deleted. A
//! creation is no step of the text's history and touches no open scene.

use std::collections::HashSet;
use std::path::Path;

use estel_io::creation::{self, Creation, Kind, Origin, PlanError, Write};
use estel_io::fs::already_there;

use super::WorkspaceSession;
use crate::document_store::{DocId, StoreError, log_path};
use crate::outline::{Outline, UNTITLED_SCENE};

/// The reading order as it will be with a new node, while it is named.
#[derive(Debug, Clone)]
pub struct Preview {
    pub outline: Outline,
    /// The id the new node goes by while it is named.
    pub id: String,
}

/// What a creation made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Created {
    pub id: String,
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
    #[error("the new scene was made and listed, but could not be opened: {0}")]
    Unopened(StoreError),
}

impl CreateError {
    /// The line the log keeps for a new `kind` this stopped: a fixed reason
    /// and the path concerned inside `root`, never a typed name.
    pub fn log_line(&self, kind: Kind, root: &Path) -> String {
        let kind = match kind {
            Kind::Scene => "scene",
            Kind::Chapter => "chapter",
            Kind::Arc => "arc",
        };
        let store = |error: &StoreError| {
            let (reason, path) = error.logged();
            match path {
                Some(path) => format!("{} {reason}", log_path(root, path)),
                None => reason.to_owned(),
            }
        };
        match self {
            Self::NoPlace => format!("a new {kind} was not made: it had no place"),
            Self::Outside(path) => format!(
                "a new {kind} was not made: {} is reached through a link",
                log_path(root, Path::new(path))
            ),
            Self::Manifest(_) => {
                format!("a new {kind} was not made: the reading order could not be written as text")
            }
            Self::Store(error) => format!("a new {kind} was not made: {}", store(error)),
            Self::Unopened(error) => format!(
                "a new {kind} was made and listed, but could not be opened: {}",
                store(error)
            ),
        }
    }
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

    /// Whether a new `kind` has a place for `origin`.
    pub fn placeable(&self, kind: Kind, origin: &Origin) -> bool {
        self.manifest
            .as_ref()
            .is_some_and(|manifest| creation::place(manifest, kind, origin).is_some())
    }

    /// The reading order with a new `kind` at the place `origin` gives,
    /// before anything is written; `None` when there is no such place.
    pub fn preview(&self, kind: Kind, origin: &Origin) -> Option<Preview> {
        let made = self.plan(kind, origin, None).ok()?;
        Some(Preview {
            outline: Outline::of(&made.manifest),
            id: made.id,
        })
    }

    /// Works out a new `kind` at the place `origin` gives, named from
    /// `typed` (see [`Self::title_for`]): its writes in order, and the
    /// reading order once they are done. Nothing is written.
    fn plan(
        &self,
        kind: Kind,
        origin: &Origin,
        typed: Option<&str>,
    ) -> Result<Creation, CreateError> {
        let manifest = self.manifest.as_ref().ok_or(CreateError::NoPlace)?;
        let root = self.folder.as_deref().ok_or(CreateError::NoPlace)?;
        let placement = creation::place(manifest, kind, origin).ok_or(CreateError::NoPlace)?;
        let title = Self::title_for(kind, typed);
        Ok(creation::plan(
            root,
            manifest,
            &placement,
            kind,
            &title,
            &self.ids_in_files(),
        )?)
    }

    /// Makes one write of a creation through the store's write gate.
    fn write_one(&self, write: &Write) -> Result<(), StoreError> {
        match write {
            Write::Folder(path) => self.store.make_folder(path),
            Write::NewFile(path, text) => self.store.write_new(path, text),
            Write::Replace(path, text) => self.store.write(path, text),
        }
    }

    /// Takes a creation whose writes are all made into the session. The
    /// reading order in memory always becomes what the disk now has. A new
    /// scene's document is opened first; when its file cannot be opened the
    /// scene stays listed without a document, as an unreadable scene is
    /// (no row, kept in the reading order), and the error is returned.
    fn take_in(&mut self, made: Creation) -> Result<Created, CreateError> {
        let doc = match &made.scene_file {
            Some(file) => match self.store.open(file) {
                Ok(doc) => {
                    if let Some(open) = self.store.get_mut(doc) {
                        open.scene_id = Some(made.id.clone());
                    }
                    self.scene_docs.insert(made.id.clone(), doc);
                    Ok(Some(doc))
                }
                Err(error) => Err(CreateError::Unopened(error)),
            },
            None => Ok(None),
        };
        self.outline = Outline::of(&made.manifest);
        self.outline_stamp += 1;
        self.manifest = Some(made.manifest);
        Ok(Created {
            id: made.id,
            doc: doc?,
        })
    }

    /// Makes a new `kind` at the place `origin` gives, named from `typed`
    /// (see [`Self::title_for`]): plans it, makes its writes in order and
    /// stops at the first that fails, then takes it in. A name taken on disk
    /// between planning and writing is planned again.
    /// What stops it goes into the log as well.
    pub fn create(
        &mut self,
        kind: Kind,
        origin: &Origin,
        typed: Option<&str>,
    ) -> Result<Created, CreateError> {
        let made = self.create_unlogged(kind, origin, typed);
        if let (Err(error), Some(root)) = (&made, self.folder.as_deref()) {
            estel_io::log::line(root, &error.log_line(kind, root));
        }
        made
    }

    fn create_unlogged(
        &mut self,
        kind: Kind,
        origin: &Origin,
        typed: Option<&str>,
    ) -> Result<Created, CreateError> {
        let mut tries = 0;
        let made = loop {
            let made = self.plan(kind, origin, typed)?;
            match made
                .writes
                .iter()
                .try_for_each(|write| self.write_one(write))
            {
                Ok(()) => break made,
                Err(StoreError::File(error)) if already_there(&error) && tries + 1 < TRIES => {
                    tries += 1;
                }
                Err(error) => return Err(error.into()),
            }
        };
        self.take_in(made)
    }

    /// The steps of [`Self::create`] one by one, for tests that stop or
    /// break a creation between them.
    #[cfg(feature = "driver")]
    #[doc(hidden)]
    pub fn plan_creation(
        &self,
        kind: Kind,
        origin: &Origin,
        typed: Option<&str>,
    ) -> Result<Creation, CreateError> {
        self.plan(kind, origin, typed)
    }

    #[cfg(feature = "driver")]
    #[doc(hidden)]
    pub fn write_step(&self, write: &Write) -> Result<(), StoreError> {
        self.write_one(write)
    }

    #[cfg(feature = "driver")]
    #[doc(hidden)]
    pub fn finish_creation(&mut self, made: Creation) -> Result<Created, CreateError> {
        self.take_in(made)
    }
}
