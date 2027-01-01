//! State that belongs to one opened story: the open scenes and the page they
//! make together. It draws nothing.

mod autosave;
pub mod backdrop;
mod document_store;
mod height_map;
mod history;
mod lag;
mod multibuffer;
pub mod outline;
pub mod overlay;
pub mod reply;
pub mod shell;
pub mod tabs;
pub mod tree;
mod workspace_session;
pub mod writer;

pub use autosave::{AUTOSAVE_DELAY, Autosave};
pub use document_store::{
    DocId, DocumentStore, OpenDoc, ReadScene, Saved, SkippedFile, StoreError,
};
pub use height_map::HeightMap;
pub use history::{
    DocSelection, EditHistory, EditTransaction, GROUP_WINDOW, HistoryLimits, Intent, Status, Step,
    typed_space_after_word,
};
pub use lag::{BEHIND_LIMIT, recovery_off};
pub use multibuffer::{MultibufferState, OVERSCAN_PX, SceneSlot, next_revision};
pub use workspace_session::{
    ChangeKind, CreateError, Created, EditError, JOURNAL_CHECK_EVERY, MIRROR_EVERY, PageState,
    Preview, RETRY_EVERY, RecoveryError, SAVE_LOOK_EVERY, SaveState, SessionEvent, Stamp,
    StorySettings, StoryWriteError, WorkspaceSession, damaged_line, estimate_scene_height,
    offset_in_scene, place_in_scene,
};
