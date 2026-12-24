//! State that belongs to one opened story: the open scenes and the page they
//! make together. It draws nothing.

mod document_store;
mod height_map;
mod multibuffer;
mod workspace_session;

pub use document_store::{DocId, DocumentStore, FolderOpen, OpenDoc, SkippedFile, StoreError};
pub use height_map::HeightMap;
pub use multibuffer::{MultibufferState, OVERSCAN_PX, SceneSlot};
pub use workspace_session::{WorkspaceSession, estimate_scene_height};
