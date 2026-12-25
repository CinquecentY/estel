//! Putting text on the system clipboard.
//!
//! The program writes through the small [`Clipboard`] trait, so what it puts
//! on the clipboard can grow (a second flavour of the same selection) without
//! the code that asks for a copy changing. [`SystemClipboard`] is the real
//! one. [`MemoryClipboard`] keeps what it was given in memory, for tests that
//! must never touch the clipboard of the machine they run on.

use std::sync::Mutex;

use clipboard_rs::{Clipboard as _, ClipboardContext};
use thiserror::Error;

/// What is put on the clipboard. Plain text for now; the type is open to more
/// flavours of the same content, so callers build it with [`Self::plain`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ClipboardContent {
    /// The text as plain text.
    pub text: String,
}

impl ClipboardContent {
    /// Content that is plain text only.
    pub fn plain(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }
}

/// The clipboard could not be reached or written to.
#[derive(Debug, Error)]
pub enum ClipboardError {
    #[error("the system clipboard is not available: {0}")]
    Unavailable(String),
    #[error("the system clipboard could not be written to: {0}")]
    Write(String),
}

/// Somewhere to put copied content.
pub trait Clipboard {
    /// Replaces what the clipboard holds with `content`.
    fn write(&self, content: &ClipboardContent) -> Result<(), ClipboardError>;
}

/// The clipboard of the operating system.
pub struct SystemClipboard {
    /// Kept for as long as the program runs: on some systems the program that
    /// copied has to stay around to hand the text over.
    context: ClipboardContext,
}

impl SystemClipboard {
    /// Connects to the system clipboard.
    pub fn new() -> Result<Self, ClipboardError> {
        ClipboardContext::new()
            .map(|context| Self { context })
            .map_err(|error| ClipboardError::Unavailable(error.to_string()))
    }
}

impl Clipboard for SystemClipboard {
    fn write(&self, content: &ClipboardContent) -> Result<(), ClipboardError> {
        self.context
            .set_text(content.text.clone())
            .map_err(|error| ClipboardError::Write(error.to_string()))
    }
}

/// A clipboard that holds what it was last given in memory.
#[derive(Debug, Default)]
pub struct MemoryClipboard {
    last: Mutex<Option<ClipboardContent>>,
}

impl MemoryClipboard {
    pub fn new() -> Self {
        Self::default()
    }

    /// What was written last, or none if nothing was.
    pub fn last(&self) -> Option<ClipboardContent> {
        self.last
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl Clipboard for MemoryClipboard {
    fn write(&self, content: &ClipboardContent) -> Result<(), ClipboardError> {
        *self
            .last
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(content.clone());
        Ok(())
    }
}
