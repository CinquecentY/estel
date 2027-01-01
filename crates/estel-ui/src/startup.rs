//! How a project folder is opened, and what happens before the first
//! window: the project is read on a thread of its own while the toolkit
//! starts.

use std::thread::JoinHandle;

use estel_workspace::WorkspaceSession;

use crate::Notice;
use crate::options::Options;

/// The project being opened, when the command line names one.
pub(crate) struct Opening(Option<JoinHandle<Result<WorkspaceSession, Notice>>>);

impl Opening {
    /// Starts opening the project `options` names.
    pub(crate) fn begin(options: &Options) -> Self {
        Self(
            options
                .folder
                .clone()
                .map(|folder| std::thread::spawn(move || open_project_folder(&folder))),
        )
    }

    /// The opened project, once it is; `None` when no folder was named.
    /// A panic while opening is the program's, as it would have been on
    /// this thread.
    pub(crate) fn finish(self) -> Option<Result<WorkspaceSession, Notice>> {
        self.0.map(|thread| {
            thread
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        })
    }
}

/// How long every scene save is held back in a driver build, from
/// `ESTEL_SLOW_WRITES_MS`: a stand-in for a slow disk. Never in the
/// program people use.
#[cfg(feature = "driver")]
fn slow_writes() -> Option<std::time::Duration> {
    let millis: u64 = std::env::var("ESTEL_SLOW_WRITES_MS").ok()?.parse().ok()?;
    Some(std::time::Duration::from_millis(millis))
}

/// Opens the project in `folder`, or says why it does not open. Nothing in
/// a folder that does not open is changed.
pub(crate) fn open_project_folder(folder: &std::path::Path) -> Result<WorkspaceSession, Notice> {
    match WorkspaceSession::open_project(folder) {
        Ok((session, skipped)) => {
            #[cfg(feature = "driver")]
            session.slow_saves(slow_writes());
            for file in skipped {
                eprintln!("estel: {}", file.reason);
            }
            Ok(session)
        }
        Err(error) => {
            eprintln!("estel: {error}");
            Err(Notice::of(&error))
        }
    }
}
