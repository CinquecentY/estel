//! The scenes of one opened folder, as the window holds them. How they are
//! laid out on a page belongs to the view that shows them, not to the folder.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use estel_core::edit::{Change, Edit};
use estel_core::{BlockKind, SceneDoc};
use estel_io::fs::{new_temp_folder, write_atomic};
use estel_io::text::normalize;
use gpui_kit::{Context, EntityId, EventEmitter};

use crate::document_store::{DocId, DocumentStore, SkippedFile, StoreError};
use crate::history::{
    DocSelection, EditHistory, HistoryLimits, Intent, Step, typed_space_after_word,
};

/// What happened to a scene's blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Edited,
    Undone,
    Redone,
    /// The text of a composition was rewritten; no step of the history.
    Rewritten,
}

/// Told to everything that watches the session, after a scene changed.
#[derive(Debug, Clone)]
pub enum SessionEvent {
    Changed {
        doc: DocId,
        /// What happened, as a change that was applied: `removed` is what was
        /// there, `inserted` is what is there now (also for an undo).
        change: Rc<Change>,
        /// The view that made the change, which already knows where its caret
        /// goes.
        origin: Option<EntityId>,
        kind: ChangeKind,
    },
}

/// Who made a change and when.
#[derive(Debug, Clone, Copy)]
pub struct Stamp {
    /// The view that made it, which already knows where its caret goes.
    pub origin: Option<EntityId>,
    pub now: Instant,
}

/// An edit that could not be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditError {
    NotOpen,
    /// The scene is not the one the edit was made from. Nothing changed.
    Stale,
}

/// The documents of a folder.
#[derive(Debug, Default)]
pub struct WorkspaceSession {
    store: DocumentStore,
    folder: Option<PathBuf>,
    history: EditHistory,
}

impl EventEmitter<SessionEvent> for WorkspaceSession {}

impl WorkspaceSession {
    /// A session with nothing open.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Opens the `.md` files of `folder` in name order. Files that cannot be
    /// opened are returned and left as they are.
    pub fn open_folder(folder: &Path) -> Result<(Self, Vec<SkippedFile>), StoreError> {
        let mut store = DocumentStore::new();
        let opened = store.open_folder(folder)?;
        Ok((
            Self {
                store,
                folder: Some(folder.to_path_buf()),
                history: EditHistory::default(),
            },
            opened.skipped,
        ))
    }

    /// Copies the bundled sample scenes into a new folder under the system's
    /// temporary folder and opens that folder. Returns the folder too.
    pub fn open_sample() -> Result<(Self, PathBuf, Vec<SkippedFile>), StoreError> {
        let folder = new_temp_folder("estel-sample-")?;
        for (name, text) in estel_assets::SAMPLE_SCENES {
            write_atomic(&folder.join(name), &normalize(text))?;
        }
        let (session, skipped) = Self::open_folder(&folder)?;
        Ok((session, folder, skipped))
    }

    pub fn store(&self) -> &DocumentStore {
        &self.store
    }

    /// The name of the opened folder: its last path component. `None` for a
    /// session with nothing open.
    pub fn folder_name(&self) -> Option<String> {
        let folder = self.folder.as_ref()?;
        let name = folder.file_name().unwrap_or(folder.as_os_str());
        Some(name.to_string_lossy().into_owned())
    }

    /// A session with its own bounds for the history, for tests.
    pub fn with_limits(mut self, limits: HistoryLimits) -> Self {
        self.history = EditHistory::new(limits);
        self
    }

    pub fn history(&self) -> &EditHistory {
        &self.history
    }

    /// Writes every open document to its file. Returns the ones that failed.
    pub fn save_all(&mut self) -> Vec<(DocId, StoreError)> {
        self.store.save_all()
    }

    /// Writes the documents that changed since they were last written, and
    /// only those. Returns the ones that failed; they stay changed and the
    /// next call tries them again.
    pub fn save_dirty(&mut self) -> Vec<(DocId, StoreError)> {
        self.store.save_dirty()
    }

    /// Whether a scene has changes that are not in its file.
    pub fn is_dirty(&self, doc: DocId) -> bool {
        self.store.get(doc).is_some_and(|open| open.is_dirty())
    }

    /// Whether any scene has changes that are not in its file.
    pub fn any_dirty(&self) -> bool {
        self.store.ids().iter().any(|doc| self.is_dirty(*doc))
    }

    /// Ends the step of the history that typing may still join: a caret move,
    /// a click.
    pub fn close_group(&mut self) {
        self.history.close_group();
    }

    /// Puts the blocks of an edit in the scene, as one step of the history.
    /// Returns the selection after it. Other views hear of the change.
    pub fn apply_edit(
        &mut self,
        doc: DocId,
        edit: Edit,
        intent: Intent,
        before: DocSelection,
        stamp: Stamp,
        cx: &mut Context<Self>,
    ) -> Result<DocSelection, EditError> {
        let after = self.put(doc, &edit, ChangeKind::Edited, stamp.origin, cx)?;
        let closes = intent == Intent::Typing && typed_space_after_word(&edit.change, &after);
        let live = self.store.ids().to_vec();
        self.history.record(
            Step {
                doc,
                change: edit.change,
                intent,
                before,
                after,
                closes,
            },
            stamp.now,
            &live,
        );
        Ok(after)
    }

    /// Puts the blocks of an edit in the scene without a step of the history:
    /// the text of a composition, which is not final until it is committed.
    pub fn apply_untracked(
        &mut self,
        doc: DocId,
        edit: &Edit,
        origin: Option<EntityId>,
        cx: &mut Context<Self>,
    ) -> Result<DocSelection, EditError> {
        self.put(doc, edit, ChangeKind::Rewritten, origin, cx)
    }

    /// Puts a change in the history that is in the scene already: the commit
    /// of a composition. It closes the step.
    pub fn record_applied(
        &mut self,
        doc: DocId,
        change: Change,
        intent: Intent,
        before: DocSelection,
        after: DocSelection,
        now: Instant,
    ) {
        let live = self.store.ids().to_vec();
        self.history.record(
            Step {
                doc,
                change,
                intent,
                before,
                after,
                closes: true,
            },
            now,
            &live,
        );
    }

    fn put(
        &mut self,
        doc: DocId,
        edit: &Edit,
        kind: ChangeKind,
        origin: Option<EntityId>,
        cx: &mut Context<Self>,
    ) -> Result<DocSelection, EditError> {
        let open = self.store.get_mut(doc).ok_or(EditError::NotOpen)?;
        edit.change
            .apply(&mut open.doc.blocks)
            .map_err(|_| EditError::Stale)?;
        open.version += 1;
        let after = DocSelection {
            doc,
            anchor: edit.anchor,
            head: edit.head,
        };
        cx.emit(SessionEvent::Changed {
            doc,
            change: Rc::new(edit.change.clone()),
            origin,
            kind,
        });
        cx.notify();
        Ok(after)
    }

    /// Where an undo would put the caret, if there is anything to undo in the
    /// scenes `visible`.
    pub fn peek_undo(&self, visible: &[DocId]) -> Option<DocSelection> {
        self.history
            .undo_target(visible)
            .map(|step| step.selection_before)
    }

    /// Where a redo would put the caret, if there is anything to redo.
    pub fn peek_redo(&self, visible: &[DocId]) -> Option<DocSelection> {
        self.history
            .redo_target(visible)
            .map(|step| step.selection_after)
    }

    /// Takes back the newest step of the scenes `visible`. Returns where the
    /// caret goes, or `None` when there was nothing to undo or the history of
    /// the scene did not fit its text (it is then cleared, nothing changes and
    /// the scene is named on standard error).
    pub fn undo(
        &mut self,
        visible: &[DocId],
        origin: Option<EntityId>,
        cx: &mut Context<Self>,
    ) -> Option<DocSelection> {
        let target = self.history.undo_target(visible)?;
        let (seq, doc, selection) = (target.seq, target.doc, target.selection_before);
        // The newest operation comes out first.
        let operations: Vec<Change> = target.ops.iter().rev().cloned().collect();
        if !self.run(doc, &operations, true, ChangeKind::Undone, origin, cx) {
            return None;
        }
        self.history.mark_undone(seq);
        Some(selection)
    }

    /// Does the oldest undone step of the scenes `visible` again.
    pub fn redo(
        &mut self,
        visible: &[DocId],
        origin: Option<EntityId>,
        cx: &mut Context<Self>,
    ) -> Option<DocSelection> {
        let target = self.history.redo_target(visible)?;
        let (seq, doc, selection) = (target.seq, target.doc, target.selection_after);
        let operations: Vec<Change> = target.ops.clone();
        if !self.run(doc, &operations, false, ChangeKind::Redone, origin, cx) {
            return None;
        }
        self.history.mark_redone(seq);
        Some(selection)
    }

    /// Applies the operations of one step, or none of them.
    fn run(
        &mut self,
        doc: DocId,
        operations: &[Change],
        backwards: bool,
        kind: ChangeKind,
        origin: Option<EntityId>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(open) = self.store.get_mut(doc) else {
            self.history.clear_doc(doc);
            return false;
        };
        let mut done = 0;
        for operation in operations {
            let result = if backwards {
                operation.unapply(&mut open.doc.blocks)
            } else {
                operation.apply(&mut open.doc.blocks)
            };
            if result.is_err() {
                break;
            }
            done += 1;
        }
        if done < operations.len() {
            // Put back what was changed, forget the scene's history.
            for operation in operations[..done].iter().rev() {
                let _ = if backwards {
                    operation.apply(&mut open.doc.blocks)
                } else {
                    operation.unapply(&mut open.doc.blocks)
                };
            }
            eprintln!(
                "estel: the history of {} did not fit its text and was cleared; nothing was changed",
                open.path.display()
            );
            self.history.clear_doc(doc);
            return false;
        }
        open.version += 1;
        for operation in operations {
            // Told as a change that was applied.
            let change = if backwards {
                Change {
                    at: operation.at,
                    removed: operation.inserted.clone(),
                    inserted: operation.removed.clone(),
                }
            } else {
                operation.clone()
            };
            cx.emit(SessionEvent::Changed {
                doc,
                change: Rc::new(change),
                origin,
                kind,
            });
        }
        cx.notify();
        true
    }
}

/// A first guess at how tall a scene is, until the page measures it: rows of
/// 66 characters at 28.875 px (16.5 px text at a line height of 1.75), with
/// the gap between paragraphs.
pub fn estimate_scene_height(doc: &SceneDoc) -> f64 {
    const ROW_PX: f64 = 28.875;
    const GAP_PX: f64 = 14.025;
    const CHARACTERS_PER_ROW: usize = 66;
    let rows: usize = doc
        .blocks
        .iter()
        .map(|block| match block.kind() {
            BlockKind::SceneDivider => 1,
            _ => block
                .text()
                .split('\n')
                .map(|line| line.chars().count().div_ceil(CHARACTERS_PER_ROW).max(1))
                .sum(),
        })
        .sum();
    let gaps = doc.blocks.len().saturating_sub(1);
    ROW_PX * rows.max(1) as f64 + GAP_PX * gaps as f64
}

#[cfg(test)]
mod tests {
    use super::{WorkspaceSession, estimate_scene_height};
    use estel_core::SceneDoc;

    #[test]
    fn a_session_of_three_files_has_three_scenes_and_the_folders_name() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["a.md", "b.md", "c.md"] {
            std::fs::write(folder.path().join(name), "Text.\n").unwrap();
        }
        let (session, skipped) = WorkspaceSession::open_folder(folder.path()).unwrap();
        assert!(skipped.is_empty());
        assert_eq!(session.store().ids().len(), 3);
        assert_eq!(
            session.folder_name().as_deref(),
            folder.path().file_name().unwrap().to_str()
        );
        assert_eq!(WorkspaceSession::empty().folder_name(), None);
    }

    #[test]
    fn a_longer_scene_is_estimated_taller() {
        let short = SceneDoc::parse("One line.\n").unwrap();
        let long = SceneDoc::parse(&format!("{}\n\nSecond.\n", "word ".repeat(100))).unwrap();
        assert!(estimate_scene_height(&long) > estimate_scene_height(&short));
        assert_eq!(estimate_scene_height(&SceneDoc::default()), 28.875);
    }
}
