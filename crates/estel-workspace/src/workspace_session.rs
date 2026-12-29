//! The scenes of one opened project, as the window holds them. How they are
//! laid out on a page belongs to the view that shows them, not to the project.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use estel_core::edit::{Change, Edit};
use estel_core::{BlockKind, SceneDoc};
use estel_io::lock::ProjectLock;
use estel_io::project::OpenError;
use estel_io::project::SessionRead;
use estel_io::session_file::{Caret, LeftDock, Scroll, WorkspaceFile};
use std::collections::HashMap;

use crate::outline::{Outline, Scope};
use crate::tabs::{TabId, Workspace};

use crate::shell::{ShellState, clamp_left_width};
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
        /// Where the edit began, as an offset into the change's text (see
        /// `Change::place_of`), when that is known. Other views move their
        /// places by it.
        place: Option<usize>,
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

/// The documents of a project.
#[derive(Debug, Default)]
pub struct WorkspaceSession {
    store: DocumentStore,
    folder: Option<PathBuf>,
    /// The story's title, as its reading order names it.
    title: Option<String>,
    history: EditHistory,
    /// Held while the project is open; let go of when the window closes.
    lock: Option<ProjectLock>,
    /// What `.story/workspace.json` held when the project was opened.
    restored: WorkspaceFile,
    /// The reading order's levels, numbers and labels.
    outline: Outline,
    /// How many times the outline was made again since the session began.
    outline_stamp: u64,
    /// The document of each scene of the reading order that is open.
    scene_docs: HashMap<String, DocId>,
    /// `.story/workspace.json` could not be read and could not be put aside:
    /// it is left as it is and not written in this run.
    keep_session_file: bool,
    /// The containers folded in the Manuscript tree, written with the
    /// session file.
    folds: Vec<String>,
    /// The reading order as last written, for a session with a project.
    manifest: Option<estel_io::manifest::Manifest>,
    /// Changes whenever the text of a scene changes.
    text_revision: u64,
    /// The words of the reading order's open scenes, with the outline stamp
    /// it was counted for, kept up to date by each edit's count.
    manuscript_total: std::cell::Cell<Option<(u64, usize)>>,
    /// The journal and its writer, for a session with a project.
    journal: recovery::Journal,
}

mod creation;
mod recovery;
pub use creation::{CreateError, Created, Preview};
pub use recovery::{MIRROR_EVERY, RecoveryError, SaveState, damaged_line};

/// Where a page was, in documents of this session: the scene at the top of
/// the view and how far below its top, and the selection in one scene as
/// offsets into its text (see [`estel_io::session_file::Caret`]).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PageState {
    pub scroll: Option<(DocId, f64)>,
    pub caret: Option<(DocId, usize, usize)>,
}

impl EventEmitter<SessionEvent> for WorkspaceSession {}

impl WorkspaceSession {
    /// A session with nothing open.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Opens the project in `folder`: its scenes in reading order, with the
    /// lock held. A scene file that cannot be opened is returned and left as
    /// it is; it keeps its place in the reading order.
    pub fn open_project(folder: &Path) -> Result<(Self, Vec<SkippedFile>), OpenError> {
        Self::open_project_with(folder, None)
    }

    /// [`Self::open_project`], with every scene save held back by
    /// `slow_saves` first: a stand-in for a slow disk.
    pub fn open_project_with(
        folder: &Path,
        slow_saves: Option<std::time::Duration>,
    ) -> Result<(Self, Vec<SkippedFile>), OpenError> {
        let project = estel_io::project::open(folder)?;
        let mut store = DocumentStore::for_project(&project.root);
        let mut skipped = Vec::new();
        let present: Vec<&estel_io::project::ListedScene> = project
            .scenes
            .iter()
            .filter(|scene| !scene.missing)
            .collect();
        let read = read_scenes(&project.root, &present);
        for (scene, read) in present.into_iter().zip(read) {
            match read.map(|read| store.insert_read(&scene.path, read)) {
                Ok(doc) => {
                    let open = store.get_mut(doc).expect("just opened");
                    if open.scene_id.is_some() {
                        // The same file under a second listing.
                        continue;
                    }
                    let own = open
                        .doc
                        .frontmatter
                        .as_ref()
                        .and_then(|frontmatter| frontmatter.meta.id.clone());
                    // The reading order's id goes into the file when the file
                    // has none, or has the id of another scene.
                    let stamp = match own {
                        None => true,
                        Some(own) => own != scene.id && project.scene_ids.contains(&own),
                    };
                    open.stamp = stamp.then(|| scene.id.clone());
                    open.scene_id = Some(scene.id.clone());
                }
                Err(reason) => skipped.push(SkippedFile {
                    path: scene.path.clone(),
                    reason,
                }),
            }
        }
        for file in &skipped {
            estel_io::log::line(&project.root, &file.log_line(&project.root));
        }
        let mut keep_session_file = false;
        let restored = match project.read_session() {
            SessionRead::Read(file) => file,
            SessionRead::Fresh => WorkspaceFile::default(),
            SessionRead::Unreadable(path) => {
                // Put aside, under the lock, as it is; the tabs start fresh.
                let aside = project.corrupt_place("workspace", "json");
                match store.move_aside(&path, &aside) {
                    Ok(()) => eprintln!(
                        "estel: {} could not be read and was moved to {}; the tabs start fresh",
                        path.display(),
                        aside.display()
                    ),
                    Err(error) => {
                        keep_session_file = true;
                        eprintln!(
                            "estel: {} could not be read or moved aside ({error}); the tabs start fresh and the file is left as it is",
                            path.display()
                        );
                    }
                }
                WorkspaceFile::default()
            }
        };
        let scene_docs = store
            .ids()
            .iter()
            .filter_map(|&doc| Some((store.get(doc)?.scene_id.clone()?, doc)))
            .collect();
        // The lock is held: what a stopped program left in the journal is
        // looked at now, before anything else is written.
        let journal = recovery::Journal::open(&project, store.gate(), slow_saves);
        Ok((
            Self {
                store,
                folder: Some(project.root.clone()),
                title: Some(project.manifest.title.clone()),
                history: EditHistory::default(),
                lock: Some(project.lock),
                outline: Outline::of(&project.manifest),
                outline_stamp: 0,
                manifest: Some(project.manifest.clone()),
                scene_docs,
                keep_session_file,
                folds: restored.collapsed.clone(),
                restored,
                text_revision: crate::next_revision(),
                manuscript_total: Default::default(),
                journal,
            },
            skipped,
        ))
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

    /// The story's title, for a session with a project.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// The project's folder, for a session that has one.
    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// The reading order's levels and numbers.
    pub fn outline(&self) -> &Outline {
        &self.outline
    }

    /// Changes each time the outline is made again, so that a page knows its
    /// openings may have changed.
    pub fn outline_stamp(&self) -> u64 {
        self.outline_stamp
    }

    /// Whether the project has what `scope` names: the manuscript; a
    /// container of the reading order; a scene that is open.
    pub fn holds(&self, scope: &Scope) -> bool {
        match scope {
            Scope::Manuscript => true,
            Scope::Container(_) => self.outline.holds(scope),
            Scope::Scene(id) => self.scene_docs.contains_key(id),
        }
    }

    /// The open documents `scope` shows, in reading order. The manuscript is
    /// every open document.
    pub fn docs_of(&self, scope: &Scope) -> Vec<DocId> {
        match scope {
            Scope::Manuscript => self
                .outline
                .scenes()
                .iter()
                .filter_map(|scene| self.scene_docs.get(scene).copied())
                .collect(),
            Scope::Container(id) => self
                .outline
                .container(id)
                .map(|entry| {
                    entry
                        .scenes
                        .iter()
                        .filter_map(|scene| self.scene_docs.get(scene).copied())
                        .collect()
                })
                .unwrap_or_default(),
            Scope::Scene(id) => self.scene_docs.get(id).copied().into_iter().collect(),
        }
    }

    /// The label `scope` is shown by: a scene by its number and its title,
    /// which is the file's name without `.md` when the file names none.
    pub fn label_of(&self, scope: &Scope) -> String {
        let title = match scope {
            Scope::Scene(id) => self
                .scene_docs
                .get(id)
                .and_then(|doc| self.store.get(*doc))
                .map(|open| open.title()),
            _ => None,
        };
        self.outline.label(scope, title.as_deref())
    }

    /// The openings a page of `scope` shows above the scene of `doc`, the
    /// outermost first: display only, never part of a document.
    pub fn openings_above(&self, scope: &Scope, doc: DocId) -> Vec<crate::outline::Opening> {
        let Some(scene) = self
            .store
            .get(doc)
            .and_then(|open| open.scene_id.as_deref())
        else {
            return Vec::new();
        };
        self.outline
            .openings_above(scope, scene, |id| self.scene_docs.contains_key(id))
    }

    /// The label the tree shows for the scene of `doc`: its number and title.
    pub fn scene_label(&self, doc: DocId) -> Option<String> {
        let id = self.store.get(doc)?.scene_id.clone()?;
        Some(self.label_of(&Scope::Scene(id)))
    }

    /// The title of the open scene `id` as the page names it, and its word
    /// count by the app's rule (markers left out).
    pub fn scene_title(&self, id: &str) -> Option<String> {
        Some(self.store.get(*self.scene_docs.get(id)?)?.title())
    }

    pub fn scene_words(&self, id: &str) -> Option<usize> {
        Some(self.store.get(*self.scene_docs.get(id)?)?.words)
    }

    /// The words of every scene of the reading order that is open. Counted
    /// once for each outline, then kept by each edit.
    pub fn manuscript_words(&self) -> usize {
        if let Some((stamp, total)) = self.manuscript_total.get()
            && stamp == self.outline_stamp
        {
            return total;
        }
        let total = self
            .outline
            .scenes()
            .iter()
            .filter_map(|id| self.scene_words(id))
            .sum();
        self.manuscript_total.set(Some((self.outline_stamp, total)));
        total
    }

    /// Changes whenever the text of a scene changes.
    pub fn text_revision(&self) -> u64 {
        self.text_revision
    }

    /// An edit of `doc` took its count from `before` words to what it holds
    /// now: the kept total follows, if `doc` is in it.
    fn follow_words(&mut self, doc: DocId, before: usize) {
        self.text_revision = crate::next_revision();
        let Some(open) = self.store.get(doc) else {
            return;
        };
        let counted = open.scene_id.as_deref().is_some_and(|id| {
            self.scene_docs.get(id) == Some(&doc) && self.outline.scene_number(id).is_some()
        });
        if let Some((stamp, total)) = self.manuscript_total.get()
            && stamp == self.outline_stamp
            && counted
        {
            self.manuscript_total
                .set(Some((stamp, (total + open.words).saturating_sub(before))));
        }
    }

    /// The words of every scene inside the container `id`.
    pub fn container_words(&self, id: &str) -> usize {
        self.outline.container(id).map_or(0, |entry| {
            entry
                .scenes
                .iter()
                .filter_map(|scene| self.scene_words(scene))
                .sum()
        })
    }

    /// The short names of the containers that hold the scene of `doc`, the
    /// outermost first, then the scene's own label: what the breadcrumb
    /// shows. Empty for a document that is no scene of the reading order.
    pub fn breadcrumb(&self, doc: DocId) -> Vec<String> {
        let Some(id) = self.store.get(doc).and_then(|open| open.scene_id.clone()) else {
            return Vec::new();
        };
        let mut parts: Vec<String> = self
            .outline
            .containers_of(&id)
            .iter()
            .filter_map(|container| self.outline.short_name(container))
            .collect();
        parts.push(self.label_of(&Scope::Scene(id)));
        parts
    }

    /// The container that directly holds the scene of `doc`: its short
    /// name and its id. None for a scene directly under the manuscript.
    pub fn holder(&self, doc: DocId) -> Option<(String, String)> {
        let scene = self.store.get(doc)?.scene_id.as_deref()?;
        let id = self.outline.parent_of(scene)?.clone()?;
        Some((self.outline.short_name(&id)?, id))
    }

    /// The day label of the scene of `doc`.
    pub fn chronology(&self, doc: DocId) -> Option<String> {
        self.store.chronology(doc)
    }

    /// The day labels of the scenes near the scene of `doc`: the three
    /// before it, itself and the three after it in reading order, each
    /// label once, in that order.
    pub fn nearby_chronology(&self, doc: DocId) -> Vec<String> {
        const NEAR: usize = 3;
        let Some(id) = self
            .store
            .get(doc)
            .and_then(|open| open.scene_id.as_deref())
        else {
            return self.chronology(doc).into_iter().collect();
        };
        let order = self.outline.scenes();
        let Some(at) = order.iter().position(|scene| scene == id) else {
            return self.chronology(doc).into_iter().collect();
        };
        let mut labels: Vec<String> = Vec::new();
        for scene in &order[at.saturating_sub(NEAR)..(at + NEAR + 1).min(order.len())] {
            let label = self
                .scene_docs
                .get(scene)
                .and_then(|doc| self.store.chronology(*doc));
            if let Some(label) = label
                && !labels.contains(&label)
            {
                labels.push(label);
            }
        }
        labels
    }

    /// Sets the day label of the scene of `doc` in its file (see
    /// [`DocumentStore::set_chronology`]). Not a step of the history.
    pub fn set_chronology(&mut self, doc: DocId, label: Option<&str>) -> Result<bool, StoreError> {
        // A save of the same file still on its way lands first.
        self.journal.wait();
        self.store.set_chronology(doc, label)
    }

    /// The label of `scope`'s row in the Manuscript tree: none for a scene
    /// that is not open.
    pub fn row_label(&self, scope: &Scope) -> Option<String> {
        match scope {
            Scope::Scene(id) if !self.scene_docs.contains_key(id) => None,
            _ => Some(self.label_of(scope)),
        }
    }

    /// The tabs as they were when the project was last closed, with where
    /// each tab's page was, in documents of this session. A tab whose scene
    /// or container is gone is skipped; a place in a scene that is gone is
    /// left out, so that tab opens at its top.
    pub fn restored_tabs(&self) -> (Workspace, HashMap<TabId, PageState>) {
        let (workspace, places) = Workspace::restore(&self.restored, |scope| self.holds(scope));
        let pages = places
            .into_iter()
            .map(|(tab, (scroll, caret))| {
                let page = PageState {
                    scroll: scroll.and_then(|scroll| {
                        Some((*self.scene_docs.get(&scroll.scene)?, scroll.offset))
                    }),
                    caret: caret.and_then(|caret| {
                        Some((
                            *self.scene_docs.get(&caret.scene)?,
                            caret.anchor,
                            caret.head,
                        ))
                    }),
                };
                (tab, page)
            })
            .collect();
        (workspace, pages)
    }

    /// The shell as it was when the project was last closed: the left dock
    /// open or closed at its width, kept inside its limits. A new project
    /// gets the defaults.
    pub fn restored_shell(&self) -> ShellState {
        let mut shell = ShellState::default();
        shell.left.open = self.restored.left_dock.open;
        shell.left.size = clamp_left_width(self.restored.left_dock.width as f32);
        shell.timeline_collapsed = self.restored.timeline_collapsed;
        shell
    }

    /// The containers folded in the Manuscript tree.
    pub fn folds(&self) -> &[String] {
        &self.folds
    }

    /// Notes which containers are folded in the Manuscript tree; they are
    /// written with the session file.
    pub fn set_folds(&mut self, folds: Vec<String>) {
        self.folds = folds;
    }

    /// Writes `.story/workspace.json`: the panes and tabs of `workspace`,
    /// each tab's page as `page_of` gives it, and the left dock and the
    /// timeline of `shell`.
    /// A session without a project writes nothing; one whose project was
    /// closed refuses.
    pub fn write_workspace(
        &self,
        workspace: &Workspace,
        page_of: impl Fn(TabId) -> PageState,
        shell: &ShellState,
    ) -> Result<(), StoreError> {
        let Some(folder) = &self.folder else {
            return Ok(());
        };
        if self.keep_session_file {
            return Ok(());
        }
        let scene = |doc: DocId| self.store.get(doc)?.scene_id.clone();
        let mut file = workspace.to_file(
            |tab| {
                let page = page_of(tab);
                let scroll = page.scroll.and_then(|(doc, offset)| {
                    Some(Scroll {
                        scene: scene(doc)?,
                        offset,
                    })
                });
                let caret = page.caret.and_then(|(doc, anchor, head)| {
                    Some(Caret {
                        scene: scene(doc)?,
                        anchor,
                        head,
                    })
                });
                (scroll, caret)
            },
            LeftDock {
                open: shell.left.open,
                width: f64::from(shell.left.size),
            },
        );
        file.timeline_collapsed = shell.timeline_collapsed;
        // A container no longer in the reading order is not kept.
        file.collapsed = self
            .folds
            .iter()
            .filter(|id| self.outline.holds(&Scope::Container((*id).clone())))
            .cloned()
            .collect();
        let path = folder
            .join(estel_io::project::STORY_DIR)
            .join("workspace.json");
        self.store.write(&path, &file.to_text())
    }

    /// Whether this session's project was closed: its lock is let go of and
    /// nothing may be written to it any more.
    pub fn is_released(&self) -> bool {
        self.store.is_closed()
    }

    /// Lets go of the project's lock and removes its file. Nothing is
    /// written after this.
    pub fn release(&mut self) {
        // The text of every scene still unsaved goes to the journal, and
        // everything queued is written first; then nothing more.
        self.mirror_unsaved();
        self.journal.finish();
        self.store.close();
        self.lock = None;
    }

    /// Lets go of the lock as a crash would, leaving its file. For tests
    /// that stand for a stopped program.
    #[doc(hidden)]
    pub fn abandon(&mut self) {
        self.journal.drop_now();
        self.store.close();
        if let Some(lock) = self.lock.take() {
            lock.abandon();
        }
    }

    /// A session with its own bounds for the history, for tests.
    pub fn with_limits(mut self, limits: HistoryLimits) -> Self {
        self.history = EditHistory::new(limits);
        self
    }

    pub fn history(&self) -> &EditHistory {
        &self.history
    }

    /// Writes every open document to its file, also the unedited ones.
    /// Returns the ones that failed. The program only ever saves changed
    /// scenes; this is for tests that check a scene's bytes survive a write.
    #[doc(hidden)]
    pub fn save_all(&mut self) -> Vec<(DocId, StoreError)> {
        let all = self.store.ids().to_vec();
        self.save_now(&all)
    }

    /// Writes one document to its file in one atomic step, and waits for it.
    pub fn save(&mut self, doc: DocId) -> Result<(), StoreError> {
        match self.save_now(&[doc]).pop() {
            Some((_, error)) => Err(error),
            None => Ok(()),
        }
    }

    /// Writes the documents that changed since they were last written, and
    /// only those, and waits for the writes. Returns the ones that failed;
    /// they stay changed and the next call tries them again.
    pub fn save_dirty(&mut self) -> Vec<(DocId, StoreError)> {
        let dirty: Vec<DocId> = self
            .store
            .ids()
            .iter()
            .copied()
            .filter(|doc| self.is_dirty(*doc))
            .collect();
        self.save_now(&dirty)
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
        let place = edit
            .change
            .place_of(&[before.anchor, before.head, edit.anchor, edit.head]);
        self.apply_edit_placed(doc, edit, intent, before, place, stamp, cx)
    }

    /// [`Self::apply_edit`] of an edit made away from the selection before
    /// it (a menu's action on a marker): other views move their places by
    /// the edit's own range only.
    pub fn apply_edit_away(
        &mut self,
        doc: DocId,
        edit: Edit,
        intent: Intent,
        before: DocSelection,
        stamp: Stamp,
        cx: &mut Context<Self>,
    ) -> Result<DocSelection, EditError> {
        let place = edit.change.place_of(&[edit.anchor, edit.head]);
        self.apply_edit_placed(doc, edit, intent, before, place, stamp, cx)
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_edit_placed(
        &mut self,
        doc: DocId,
        edit: Edit,
        intent: Intent,
        before: DocSelection,
        place: Option<usize>,
        stamp: Stamp,
        cx: &mut Context<Self>,
    ) -> Result<DocSelection, EditError> {
        let after = self.put(doc, &edit, ChangeKind::Edited, stamp.origin, place, cx)?;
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
        // The text of a composition, rewritten as a whole: its place is not
        // known here, and other views find it from the texts.
        self.put(doc, edit, ChangeKind::Rewritten, origin, None, cx)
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
        place: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Result<DocSelection, EditError> {
        let open = self.store.get_mut(doc).ok_or(EditError::NotOpen)?;
        edit.change
            .apply(&mut open.doc.blocks)
            .map_err(|_| EditError::Stale)?;
        open.version += 1;
        let before = open.words;
        count_change(open, &edit.change, false);
        self.follow_words(doc, before);
        self.mark_for_mirror(doc, cx);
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
            place,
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
        let places: Vec<Option<usize>> = target.places.iter().rev().copied().collect();
        if !self.run(doc, &operations, &places, ChangeKind::Undone, origin, cx) {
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
        let places = target.places.clone();
        if !self.run(doc, &operations, &places, ChangeKind::Redone, origin, cx) {
            return None;
        }
        self.history.mark_redone(seq);
        Some(selection)
    }

    /// Applies the operations of one step, or none of them: taken back for
    /// an undo, done again for a redo.
    fn run(
        &mut self,
        doc: DocId,
        operations: &[Change],
        places: &[Option<usize>],
        kind: ChangeKind,
        origin: Option<EntityId>,
        cx: &mut Context<Self>,
    ) -> bool {
        let backwards = kind == ChangeKind::Undone;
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
        let before = open.words;
        for operation in operations {
            count_change(open, operation, backwards);
        }
        self.follow_words(doc, before);
        self.mark_for_mirror(doc, cx);
        for (index, operation) in operations.iter().enumerate() {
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
                place: places.get(index).copied().flatten(),
            });
        }
        cx.notify();
        true
    }
}

/// Keeps the scene's word count right after `change` was applied, or taken
/// back with `backwards`: the count is the sum of its blocks' counts.
fn count_change(open: &mut crate::document_store::OpenDoc, change: &Change, backwards: bool) {
    let (gone, came) = if backwards {
        (&change.inserted, &change.removed)
    } else {
        (&change.removed, &change.inserted)
    };
    let came = estel_core::paste::words_of(came);
    let gone = estel_core::paste::words_of(gone);
    open.words = (open.words + came).saturating_sub(gone);
}

/// Reads and parses `scenes` on a few threads at once. The results are in
/// the order of `scenes`, whatever order the threads finish in; a thread that
/// panics makes this panic too.
fn read_scenes(
    root: &Path,
    scenes: &[&estel_io::project::ListedScene],
) -> Vec<Result<crate::document_store::ReadScene, StoreError>> {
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

/// The place `byte` of block `index` as one offset into the scene's text:
/// the bytes of the blocks before it, with one byte between two blocks.
pub fn offset_in_scene(doc: &SceneDoc, index: usize, byte: usize) -> usize {
    doc.blocks[..index.min(doc.blocks.len())]
        .iter()
        .map(|block| block.text().len() + 1)
        .sum::<usize>()
        + byte
}

/// The block and byte of an offset into the scene's text, as
/// [`offset_in_scene`] counts it. An offset past the end is the end; a byte
/// inside a character or a grapheme moves to the start of it.
pub fn place_in_scene(doc: &SceneDoc, offset: usize) -> Option<(usize, usize)> {
    let last = doc.blocks.len().checked_sub(1)?;
    let mut rest = offset;
    for (index, block) in doc.blocks.iter().enumerate() {
        let text = block.text();
        if rest <= text.len() || index == last {
            let byte = rest.min(text.len());
            let at_boundary = byte == 0
                || byte == text.len()
                || estel_core::grapheme_starts(text).contains(&byte);
            let byte = if at_boundary {
                byte
            } else {
                estel_core::grapheme_before(text, byte)
            };
            return Some((index, byte));
        }
        rest -= text.len() + 1;
    }
    None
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
        estel_io::project::write_plain_project(
            folder.path(),
            "Three",
            &[
                ("a.md", "Text.\n"),
                ("b.md", "Text.\n"),
                ("c.md", "Text.\n"),
            ],
        )
        .unwrap();
        let (session, skipped) = WorkspaceSession::open_project(folder.path()).unwrap();
        assert!(skipped.is_empty());
        assert_eq!(session.store().ids().len(), 3);
        assert_eq!(
            session.folder_name().as_deref(),
            folder.path().file_name().unwrap().to_str()
        );
        assert_eq!(WorkspaceSession::empty().folder_name(), None);
    }

    #[test]
    fn a_place_survives_the_trip_through_one_offset() {
        let doc = SceneDoc::parse("One é.\n\nTwo 👩‍👩‍👧 words.\n\nThree.\n").unwrap();
        for (index, block) in doc.blocks.iter().enumerate() {
            for byte in [0, block.text().len()] {
                let offset = super::offset_in_scene(&doc, index, byte);
                let back = super::place_in_scene(&doc, offset).unwrap();
                // The end of one block and the start of the next are two places.
                assert_eq!(back, (index, byte), "{index} {byte}");
            }
        }
        // Past the end is the end; inside a character is its start.
        let last = doc.blocks.len() - 1;
        let end = doc.blocks[last].text().len();
        assert_eq!(super::place_in_scene(&doc, 10_000), Some((last, end)));
        let inside = super::offset_in_scene(&doc, 0, 5);
        assert_eq!(super::place_in_scene(&doc, inside), Some((0, 4)));
        let family = doc.blocks[1].text().find('👩').unwrap();
        let inside = super::offset_in_scene(&doc, 1, family + 4);
        assert_eq!(super::place_in_scene(&doc, inside), Some((1, family)));
        assert_eq!(super::place_in_scene(&SceneDoc::default(), 3), None);
    }

    #[test]
    fn a_longer_scene_is_estimated_taller() {
        let short = SceneDoc::parse("One line.\n").unwrap();
        let long = SceneDoc::parse(&format!("{}\n\nSecond.\n", "word ".repeat(100))).unwrap();
        assert!(estimate_scene_height(&long) > estimate_scene_height(&short));
        assert_eq!(estimate_scene_height(&SceneDoc::default()), 28.875);
    }
}
