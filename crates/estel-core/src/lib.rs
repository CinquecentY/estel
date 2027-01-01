//! The scene model: how a scene file's text becomes blocks and back.
//! No display code lives here.

pub mod diff;
pub mod edit;
pub mod find;
pub mod fuzzy;
mod markdown;
pub use markdown::peek;
pub mod marker;
pub mod paste;
mod scene;
mod text_breaks;

pub use scene::{
    Block, BlockId, BlockKind, Mark, MarkFlags, Marker, SceneDoc, SceneError, Written,
};
pub use text_breaks::{
    break_opportunities, grapheme_after, grapheme_before, grapheme_starts, word_end_after,
    word_range_at, word_start_before,
};
