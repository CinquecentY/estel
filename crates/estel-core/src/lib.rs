//! The scene model: how a scene file's text becomes blocks and back.
//! No display code lives here.

mod markdown;
mod scene;

pub use scene::{Block, BlockId, BlockKind, Mark, MarkFlags, SceneDoc, SceneError};
