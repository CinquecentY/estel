//! Making a new project: its folder, the empty folders of a story, and the
//! two files of `.story/` a story starts with.
//!
//! Nothing is ever written into a folder that exists and holds anything. A
//! folder is made only where none is, a file only where none is. The
//! manifest, which makes a folder a project, is written last; when a step
//! fails, what this creation made is taken away again, and only that.

use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::fs::{FileError, Reach, reach, write_new};
use crate::manifest::Manifest;
use crate::project::{MANUSCRIPT_DIR, STORY_DIR};
use crate::templates::{starter_templates, to_yaml};

/// What is at the place a new project would go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderState {
    /// Nothing is there.
    Free,
    /// A real folder with no entry at all.
    Empty,
    /// A file, a link, a folder with any entry (hidden ones too), or
    /// something that cannot be looked at.
    Taken,
}

/// What is at `path`. Only the folder's listing is looked at.
pub fn folder_state(path: &Path) -> FolderState {
    match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => FolderState::Free,
        Err(_) => FolderState::Taken,
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => FolderState::Taken,
        Ok(_) => match std::fs::read_dir(path).map(|mut entries| entries.next().is_none()) {
            Ok(true) => FolderState::Empty,
            _ => FolderState::Taken,
        },
    }
}

/// One step of a creation, in the order they are taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    ProjectFolder,
    Folder(&'static str),
    StoryFolder,
    Templates,
    Manifest,
}

/// The empty folders every new story has, in the order they are made.
pub const STORY_FOLDERS: [&str; 6] = [
    MANUSCRIPT_DIR,
    "canon",
    "notes",
    "archive",
    "assets",
    "assets/canon",
];

/// Every step, in order.
pub fn steps() -> Vec<Step> {
    let mut steps = vec![Step::ProjectFolder];
    steps.extend(STORY_FOLDERS.iter().map(|folder| Step::Folder(folder)));
    steps.extend([Step::StoryFolder, Step::Templates, Step::Manifest]);
    steps
}

/// Why a project was not made. Whatever this creation made was taken away.
#[derive(Debug, Error)]
pub enum CreateError {
    #[error("{} is already there and is not an empty folder", path.display())]
    Taken { path: PathBuf },
    #[error(transparent)]
    File(#[from] FileError),
}

/// What one creation made, so that a failure can take it away again.
enum Made {
    Folder(PathBuf),
    File(PathBuf, String),
}

/// Makes the project `title` as the folder `name` under `parent` and
/// returns the project's folder.
pub fn create_project(parent: &Path, name: &str, title: &str) -> Result<PathBuf, CreateError> {
    create_project_stopping(parent, name, title, |_| Ok(()))
}

/// [`create_project`], with `stop` asked before each step; an error from it
/// fails that step as a failing disk would.
pub fn create_project_stopping(
    parent: &Path,
    name: &str,
    title: &str,
    mut stop: impl FnMut(Step) -> std::io::Result<()>,
) -> Result<PathBuf, CreateError> {
    let root = parent.join(name);
    let mut made = Vec::new();
    let result = build(&root, title, &mut made, &mut stop);
    if result.is_err() {
        undo(made);
    }
    result.map(|()| root)
}

fn build(
    root: &Path,
    title: &str,
    made: &mut Vec<Made>,
    stop: &mut impl FnMut(Step) -> std::io::Result<()>,
) -> Result<(), CreateError> {
    let failed = |path: &Path| {
        let path = path.to_path_buf();
        move |source| CreateError::File(FileError::Write { path, source })
    };
    stop(Step::ProjectFolder).map_err(failed(root))?;
    match folder_state(root) {
        FolderState::Free => {
            // Only the project's own folder is made: a place that is gone
            // is not made again.
            std::fs::create_dir(root).map_err(failed(root))?;
            made.push(Made::Folder(root.to_path_buf()));
        }
        FolderState::Empty => {}
        FolderState::Taken => {
            return Err(CreateError::Taken {
                path: root.to_path_buf(),
            });
        }
    }
    let folder = |path: &Path, made: &mut Vec<Made>| -> Result<(), CreateError> {
        if reach(root, path) != Reach::Missing {
            return Err(CreateError::Taken {
                path: path.to_path_buf(),
            });
        }
        std::fs::create_dir(path).map_err(failed(path))?;
        made.push(Made::Folder(path.to_path_buf()));
        Ok(())
    };
    for name in STORY_FOLDERS {
        let path = root.join(name);
        stop(Step::Folder(name)).map_err(failed(&path))?;
        folder(&path, made)?;
    }
    let story = root.join(STORY_DIR);
    stop(Step::StoryFolder).map_err(failed(&story))?;
    folder(&story, made)?;
    let file = |path: PathBuf, text: String, made: &mut Vec<Made>| -> Result<(), CreateError> {
        if reach(root, &path) != Reach::Missing {
            return Err(CreateError::Taken { path });
        }
        write_new(&path, &text)?;
        made.push(Made::File(path, text));
        Ok(())
    };
    let templates = story.join("templates.yaml");
    stop(Step::Templates).map_err(failed(&templates))?;
    let text = to_yaml(&starter_templates())
        .map_err(|reason| failed(&templates)(std::io::Error::other(reason)))?;
    file(templates, text, made)?;
    let manifest = story.join("manifest.yaml");
    stop(Step::Manifest).map_err(failed(&manifest))?;
    // Something else put into the folder meanwhile: it is not made a project.
    if !holds_only_ours(root) {
        return Err(CreateError::Taken {
            path: root.to_path_buf(),
        });
    }
    let text = new_manifest(title)
        .to_yaml()
        .map_err(|error| failed(&manifest)(std::io::Error::other(error.to_string())))?;
    file(manifest, text, made)
}

/// Whether the project folder holds only what a creation makes there.
fn holds_only_ours(root: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(root) else {
        return false;
    };
    entries.into_iter().all(|entry| {
        entry.is_ok_and(|entry| {
            let name = entry.file_name();
            name == STORY_DIR || STORY_FOLDERS.iter().any(|folder| name == *folder)
        })
    })
}

/// The manifest of a story with nothing in it yet.
pub fn new_manifest(title: &str) -> Manifest {
    Manifest {
        title: title.to_owned(),
        manuscript: Vec::new(),
        chronology_order: Vec::new(),
        extra: Default::default(),
    }
}

/// Takes away what one creation made, newest first: a file only while it
/// holds what was written, a folder only while it is empty.
fn undo(made: Vec<Made>) {
    for thing in made.into_iter().rev() {
        match thing {
            Made::File(path, text) => {
                if std::fs::read(&path).is_ok_and(|bytes| bytes == text.as_bytes()) {
                    let _ = std::fs::remove_file(&path);
                }
            }
            Made::Folder(path) => {
                let _ = std::fs::remove_dir(&path);
            }
        }
    }
}
