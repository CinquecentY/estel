//! What happens before the first window: the project is read on a thread of
//! its own while the toolkit starts.

use std::thread::JoinHandle;

use estel_workspace::WorkspaceSession;

use crate::Notice;
use crate::options::Options;

/// The project being opened.
pub(crate) struct Opening(JoinHandle<Result<WorkspaceSession, Notice>>);

impl Opening {
    /// Starts opening the project `options` names.
    pub(crate) fn begin(options: &Options) -> Self {
        let options = options.clone();
        Self(std::thread::spawn(move || crate::open_project(&options)))
    }

    /// The opened project, once it is. A panic while opening is the
    /// program's, as it would have been on this thread.
    pub(crate) fn finish(self) -> Result<WorkspaceSession, Notice> {
        self.0
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    }
}
