//! Find on a page: the matches of the query in the scenes the page shows,
//! the current one, and stepping through them.
//!
//! A new query, a toggle or a new set of scenes searches the whole page off
//! the main thread, on a copy of the blocks' text; an edit searches its own
//! scene again at once. While a search runs the count and the highlights
//! stay as they were.
//!
//! One rule for the selection: while the strip is open, a search the writer
//! started from the strip, or a step, makes the current match the selection
//! and brings it into view; when there is no match the selection is the one
//! the strip opened with.

use std::collections::HashMap;
use std::ops::Range;

use estel_core::find::{Finder as Regex, Invalid, Query, finder, matches};
use estel_core::{Block, BlockKind};
use estel_workspace::{DocId, WorkspaceSession};
use gpui_kit::{App, Context, Task};

use super::caret::pos_of;
use super::nav::Pos;
use super::place::{Affinity, Place, Selection};
use super::view::ProseView;

/// A match: the block of its scene by place, and its bytes.
type Hit = (u32, u32, u32);

/// What the strip shows of the search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindStatus {
    /// Nothing to search for.
    Empty,
    /// The pattern does not compile.
    Invalid,
    /// The first search of this query is still running.
    Searching,
    /// `current` (from 1) of `total`; no current one when there is none.
    Counted {
        current: Option<usize>,
        total: usize,
    },
}

/// The find state of one page.
#[derive(Default)]
pub struct PageFind {
    /// The strip is open on this page.
    open: bool,
    finder: Option<Regex>,
    invalid: bool,
    /// The one scene searched while Scene only is on.
    only: Option<DocId>,
    /// The matches of each scene, with the version of the document they were
    /// found in.
    found: HashMap<DocId, (u64, Vec<Hit>)>,
    /// A result is in for the current query.
    counted: bool,
    current: Option<(DocId, Hit)>,
    /// The selection and the place of the view when the strip opened, and
    /// the selection Find made since, while it is still the page's.
    before: Option<Selection<Place>>,
    before_top: Option<(usize, f64)>,
    made: Option<Selection<Place>>,
    /// Counts the searches; a result of an older one is dropped.
    search: u64,
    task: Option<Task<()>>,
}

/// The blocks of one scene as a search needs them: kind, text, escapes.
type Snapshot = Vec<(DocId, u64, Vec<(BlockKind, String, Vec<usize>)>)>;

fn hits_in(finder: &Regex, blocks: impl Iterator<Item = Block>) -> Vec<Hit> {
    let mut hits = Vec::new();
    for (index, block) in blocks.enumerate() {
        for range in matches(finder, &block) {
            hits.push((index as u32, range.start as u32, range.end as u32));
        }
    }
    hits
}

fn hits_of_doc(session: &WorkspaceSession, finder: &Regex, doc: DocId) -> (u64, Vec<Hit>) {
    match session.store().get(doc) {
        Some(open) => (
            open.version,
            hits_in(finder, open.doc.blocks.iter().cloned()),
        ),
        None => (0, Vec::new()),
    }
}

impl ProseView {
    /// Whether the Find strip is open on this page.
    pub fn find_open(&self) -> bool {
        self.find.open
    }

    /// The text `Ctrl+F` puts into the field: the selection, when it lies
    /// in one block and holds no line break.
    pub fn find_prefill(&self, cx: &App) -> Option<String> {
        let selection = self.caret.selection.filter(|s| !s.is_empty())?;
        let (anchor, head) = (selection.anchor, selection.head);
        if anchor.doc != head.doc || anchor.block != head.block {
            return None;
        }
        let open = self.session.read(cx).store().get(anchor.doc)?;
        let block = open
            .doc
            .blocks
            .iter()
            .find(|block| block.id == anchor.block)?;
        let (from, to) = (anchor.byte.min(head.byte), anchor.byte.max(head.byte));
        let text = block.text().get(from..to)?;
        (!text.contains('\n')).then(|| text.to_owned())
    }

    /// The scenes of the page, in order.
    pub fn scene_docs(&self) -> Vec<DocId> {
        self.page.slots().iter().map(|slot| slot.doc).collect()
    }

    /// The place of the scene at the top of the page.
    pub fn top_slot(&self) -> usize {
        self.page.anchor().map_or(0, |(slot, _)| slot)
    }

    /// What the strip shows of the search.
    pub fn find_status(&self) -> FindStatus {
        if self.find.invalid {
            return FindStatus::Invalid;
        }
        if self.find.finder.is_none() {
            return FindStatus::Empty;
        }
        if !self.find.counted {
            return FindStatus::Searching;
        }
        let ordered = self.find_order();
        let total = ordered.iter().map(|(_, hits)| hits.len()).sum();
        let current = self.find.current.and_then(|(doc, hit)| {
            let mut before = 0;
            for (at, hits) in &ordered {
                if *at == doc {
                    return hits.iter().position(|h| *h == hit).map(|n| before + n + 1);
                }
                before += hits.len();
            }
            None
        });
        FindStatus::Counted { current, total }
    }

    /// Opens the strip on this page with `query`, or searches again for a
    /// new one; `None` closes it. `select` makes the result the selection, for
    /// a search the writer started from the strip.
    pub fn set_find(
        &mut self,
        query: Option<&Query>,
        scene_only: bool,
        select: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(query) = query else {
            self.close_find(cx);
            return;
        };
        if !self.find.open {
            self.find.open = true;
            self.find.before = self.caret.selection;
            self.find.before_top = self.page.anchor();
            self.find.made = None;
        }
        self.find.search += 1;
        self.find.task = None;
        let compiled = finder(query);
        self.find.invalid = matches!(compiled, Err(Invalid));
        self.find.finder = compiled.ok().flatten();
        self.find.only = scene_only.then(|| self.scene_of_caret()).flatten();
        let Some(regex) = self.find.finder.clone() else {
            self.find.counted = false;
            self.find.found.clear();
            self.find.current = None;
            self.restore_before(cx);
            cx.notify();
            return;
        };
        let session = self.session.read(cx);
        let snapshot: Snapshot = self
            .find_docs()
            .into_iter()
            .filter_map(|doc| {
                let open = session.store().get(doc)?;
                let blocks = open
                    .doc
                    .blocks
                    .iter()
                    .map(|b| (b.kind(), b.text().to_owned(), b.escaped().to_vec()))
                    .collect();
                Some((doc, open.version, blocks))
            })
            .collect();
        let search = self.find.search;
        let work = cx.background_executor().spawn(async move {
            snapshot
                .into_iter()
                .map(|(doc, version, blocks)| {
                    let blocks = blocks.into_iter().map(|(kind, text, escaped)| {
                        Block::new(estel_core::BlockId(0), kind, text).with_escaped(escaped)
                    });
                    (doc, (version, hits_in(&regex, blocks)))
                })
                .collect::<HashMap<_, _>>()
        });
        self.find.task = Some(cx.spawn(async move |this, cx| {
            let found = work.await;
            let _ = this.update(cx, |page, cx| page.take_result(search, found, select, cx));
        }));
        cx.notify();
    }

    /// Closes the strip on this page: the selection is the current match,
    /// or the one the strip opened with when there is none.
    pub fn close_find(&mut self, cx: &mut Context<Self>) {
        if !self.find.open {
            return;
        }
        if self.find.current.is_none() {
            self.restore_before(cx);
        }
        self.find = PageFind::default();
        cx.notify();
    }

    /// Goes to the next match, or the previous one, wrapping; it becomes the
    /// selection.
    pub fn find_step(&mut self, back: bool, cx: &mut Context<Self>) {
        let order: Vec<(DocId, Hit)> = self
            .find_order()
            .into_iter()
            .flat_map(|(doc, hits)| hits.into_iter().map(move |hit| (doc, hit)))
            .collect();
        if order.is_empty() {
            return;
        }
        let at = self
            .find
            .current
            .and_then(|current| order.iter().position(|item| *item == current));
        let next = match (at, back) {
            (Some(at), false) => (at + 1) % order.len(),
            (Some(at), true) => (at + order.len() - 1) % order.len(),
            (None, false) => 0,
            (None, true) => order.len() - 1,
        };
        self.find.current = Some(order[next]);
        self.select_current(cx);
    }

    /// The scene `doc` changed: its matches are found again at once.
    pub(super) fn find_changed(&mut self, doc: DocId, cx: &mut Context<Self>) {
        let Some(regex) = self.find.finder.clone() else {
            return;
        };
        if !self.find.counted || !self.find_docs().contains(&doc) {
            return;
        }
        let hits = hits_of_doc(self.session.read(cx), &regex, doc);
        self.find.found.insert(doc, hits);
        self.find.current = self.nearest(self.find.current);
        cx.emit(super::pin_menu::PageEvent::FindCounted);
    }

    /// The matches of the scenes at places `slots`, for the frame: scene
    /// place, block, bytes, and whether it is the current match. None in
    /// Zen Mode, where the Find strip is hidden.
    pub fn found_in(&self, slots: &[usize]) -> Vec<(usize, usize, Range<usize>, bool)> {
        if self.tools.zen {
            return Vec::new();
        }
        let page = self.page.slots();
        let mut marks = Vec::new();
        for slot in slots {
            let Some(doc) = page.get(*slot).map(|s| s.doc) else {
                continue;
            };
            let Some((_, hits)) = self.find.found.get(&doc) else {
                continue;
            };
            for hit in hits {
                let current = self.find.current == Some((doc, *hit));
                marks.push((
                    *slot,
                    hit.0 as usize,
                    hit.1 as usize..hit.2 as usize,
                    current,
                ));
            }
        }
        marks
    }

    fn take_result(
        &mut self,
        search: u64,
        found: HashMap<DocId, (u64, Vec<Hit>)>,
        select: bool,
        cx: &mut Context<Self>,
    ) {
        if search != self.find.search {
            return;
        }
        let Some(regex) = self.find.finder.clone() else {
            return;
        };
        let session = self.session.read(cx);
        let mut fresh_found = HashMap::new();
        for doc in self.find_docs() {
            let fresh = match found.get(&doc) {
                Some((version, hits))
                    if session.store().get(doc).map(|o| o.version) == Some(*version) =>
                {
                    (*version, hits.clone())
                }
                // Changed while the search ran: searched again here.
                _ => hits_of_doc(session, &regex, doc),
            };
            fresh_found.insert(doc, fresh);
        }
        self.find.found = fresh_found;
        self.find.counted = true;
        // A search the writer started goes from where the strip opened; one
        // of a new page keeps to the current match while it is there.
        let from = if select {
            self.start_of_before(cx)
        } else {
            self.find.current.or_else(|| self.start_of_before(cx))
        };
        self.find.current = self.nearest(from);
        if select {
            self.select_current(cx);
        }
        cx.emit(super::pin_menu::PageEvent::FindCounted);
        cx.notify();
    }

    /// The match at or after `from`, wrapping; the first one with none.
    fn nearest(&self, from: Option<(DocId, Hit)>) -> Option<(DocId, Hit)> {
        let order = self.find_order();
        let all = || {
            order
                .iter()
                .flat_map(|(doc, hits)| hits.iter().map(move |hit| (*doc, *hit)))
        };
        let Some((doc, hit)) = from else {
            return all().next();
        };
        let rank: HashMap<DocId, usize> = order
            .iter()
            .enumerate()
            .map(|(n, (d, _))| (*d, n))
            .collect();
        let key = |(d, h): &(DocId, Hit)| (rank.get(d).copied(), h.0, h.1);
        let target = key(&(doc, hit));
        all()
            .find(|item| key(item) >= target)
            .or_else(|| all().next())
    }

    /// The first match position of the selection the strip opened with.
    fn start_of_before(&self, cx: &App) -> Option<(DocId, Hit)> {
        let before = self.find.before?;
        let session = self.session.read(cx);
        let slots = self.page.slots();
        let ends = [before.anchor, before.head].map(|place| pos_of(session, slots, &place));
        let start = ends.into_iter().flatten().min_by_key(Pos::order)?;
        let doc = slots.get(start.scene)?.doc;
        Some((
            doc,
            (start.block as u32, start.byte as u32, start.byte as u32),
        ))
    }

    /// The scenes searched, in the page's order, with their matches.
    fn find_order(&self) -> Vec<(DocId, Vec<Hit>)> {
        self.find_docs()
            .into_iter()
            .map(|doc| {
                let hits = self
                    .find
                    .found
                    .get(&doc)
                    .map(|(_, hits)| hits.clone())
                    .unwrap_or_default();
                (doc, hits)
            })
            .collect()
    }

    fn find_docs(&self) -> Vec<DocId> {
        match self.find.only {
            Some(doc) => vec![doc],
            None => self.page.slots().iter().map(|slot| slot.doc).collect(),
        }
    }

    /// The scene of the caret, or the first scene in view without one.
    fn scene_of_caret(&self) -> Option<DocId> {
        let page = self.page.slots();
        self.caret
            .selection
            .map(|selection| selection.head.doc)
            .filter(|doc| page.iter().any(|slot| slot.doc == *doc))
            .or_else(|| {
                let (slot, _) = self.page.anchor()?;
                page.get(slot).map(|slot| slot.doc)
            })
    }

    fn select_current(&mut self, cx: &mut Context<Self>) {
        let Some((doc, (block, start, end))) = self.find.current else {
            self.restore_before(cx);
            return;
        };
        let Some(id) = self
            .session
            .read(cx)
            .store()
            .get(doc)
            .and_then(|open| open.doc.blocks.get(block as usize))
            .map(|block| block.id)
        else {
            return;
        };
        let place = |byte: u32| Place {
            doc,
            block: id,
            byte: byte as usize,
            affinity: Affinity::Downstream,
        };
        self.caret.selection = Some(Selection {
            anchor: place(start),
            head: place(end),
        });
        self.find.made = self.caret.selection;
        self.caret.goal_x = None;
        self.caret_moved(cx);
        self.show_head(cx);
        self.touch_caret(cx);
        cx.notify();
    }

    /// Gives back the selection and the view from before `Ctrl+F`, if Find
    /// moved them and the writer has not moved the caret or typed since.
    fn restore_before(&mut self, cx: &mut Context<Self>) {
        let made = self.find.made.take();
        if made.is_none() || made != self.caret.selection {
            return;
        }
        self.caret.selection = self.find.before;
        self.caret.goal_x = None;
        self.caret_moved(cx);
        match self.find.before_top {
            Some((slot, distance)) => self.page.restore_anchor(slot, distance),
            None => self.show_head(cx),
        }
        self.touch_caret(cx);
    }
}
