//! Reading the scene files of a project as it opens.

use std::path::Path;

use crate::document_store::{DocumentStore, ReadScene, StoreError};

/// Reads and parses `scenes` on a few threads at once. The results are in
/// the order of `scenes`, whatever order the threads finish in; a thread that
/// panics makes this panic too.
pub(super) fn read_scenes(
    root: &Path,
    scenes: &[&estel_io::project::ListedScene],
) -> Vec<Result<ReadScene, StoreError>> {
    const MOST_THREADS: usize = 8;
    let threads = std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .clamp(1, MOST_THREADS);
    let per_thread = scenes.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let workers: Vec<_> = scenes
            .chunks(per_thread)
            .map(|chunk| {
                scope.spawn(move || {
                    chunk
                        .iter()
                        .map(|scene| {
                            DocumentStore::read_scene(
                                Some(root),
                                &scene.path,
                                scene.walked.as_ref(),
                            )
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    })
}
