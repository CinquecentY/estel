//! The scene model: how a scene file's text becomes blocks and back.
//! No display code lives here.

mod markdown;
mod scene;
mod text_breaks;

pub use scene::{Block, BlockId, BlockKind, Mark, MarkFlags, SceneDoc, SceneError};
pub use text_breaks::{break_opportunities, grapheme_starts};
