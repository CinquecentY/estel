//! The tabs and panes of a window, as data. At most two panes; each holds its
//! tabs in strip order, the active one, and the order they were last used
//! in; at most one tab of a pane is a preview. Every operation keeps that so.
//! Nothing here draws, and nothing here writes, saves or drops text: a tab
//! only names what it shows.

use std::collections::HashMap;

use estel_io::session_file::{
    Caret, LeftDock, Pane as FilePane, Scroll, Tab as FileTab, WorkspaceFile,
};

use crate::outline::Scope;

/// Where a tab's page was and its caret, as the session file kept them.
pub type SavedPlace = (Option<Scroll>, Option<Caret>);

/// Names one tab for as long as the window is open. Never written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TabId(pub u64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    pub id: TabId,
    pub scope: Scope,
    pub preview: bool,
}

/// A walk through the last-used order with `Ctrl+Tab`: the order as it was
/// when the walk began and the place in it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Walk {
    order: Vec<TabId>,
    at: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pane {
    tabs: Vec<Tab>,
    active: Option<usize>,
    /// The tabs that were ever active, the latest first.
    recent: Vec<TabId>,
    walk: Option<Walk>,
}

impl Pane {
    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    pub fn active(&self) -> Option<usize> {
        self.active
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active?)
    }

    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    fn index_of(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == id)
    }

    /// Every tab, the most recently used first; tabs never active follow in
    /// strip order.
    pub fn last_used(&self) -> Vec<TabId> {
        let mut order: Vec<TabId> = self
            .recent
            .iter()
            .copied()
            .filter(|id| self.index_of(*id).is_some())
            .collect();
        for tab in &self.tabs {
            if !order.contains(&tab.id) {
                order.push(tab.id);
            }
        }
        order
    }

    fn set_active(&mut self, index: usize) {
        self.active = Some(index);
        let id = self.tabs[index].id;
        self.recent.retain(|other| *other != id);
        self.recent.insert(0, id);
        self.walk = None;
    }

    /// The tab showing `scope`, the most recently used of them when there
    /// are several.
    fn showing(&self, scope: &Scope) -> Option<usize> {
        self.last_used()
            .into_iter()
            .filter_map(|id| self.index_of(id))
            .find(|&index| self.tabs[index].scope == *scope)
    }

    /// Takes the tab at `index` out; the active one is then its right
    /// neighbour, else its left one.
    fn take(&mut self, index: usize) -> Tab {
        let tab = self.tabs.remove(index);
        self.recent.retain(|id| *id != tab.id);
        self.walk = None;
        self.active = match self.active {
            _ if self.tabs.is_empty() => None,
            Some(active) if active == index => {
                let next = index.min(self.tabs.len() - 1);
                self.set_active(next);
                Some(next)
            }
            Some(active) if active > index => Some(active - 1),
            other => other,
        };
        tab
    }
}

/// How a scope is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    /// In the pane's preview slot.
    Preview,
    Permanent,
}

/// What happened to a tab that left its pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moved {
    /// The tab itself went to the other pane.
    Moved(TabId),
    /// The other pane showed its scope already: that tab was focused and
    /// this one closed.
    Closed(TabId),
}

/// The panes of a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    panes: Vec<Pane>,
    active_pane: usize,
    next_id: u64,
}

impl Default for Workspace {
    /// One pane with the manuscript, as a new project and a session that
    /// cannot be read open.
    fn default() -> Self {
        let mut workspace = Self::empty();
        workspace.open(0, Scope::Manuscript, Opening::Permanent);
        workspace
    }
}

impl Workspace {
    /// One empty pane.
    pub fn empty() -> Self {
        Self {
            panes: vec![Pane::default()],
            active_pane: 0,
            next_id: 0,
        }
    }

    pub fn panes(&self) -> &[Pane] {
        &self.panes
    }

    pub fn active_pane(&self) -> usize {
        self.active_pane
    }

    /// The active tab of the active pane.
    pub fn active_tab(&self) -> Option<&Tab> {
        self.panes[self.active_pane].active_tab()
    }

    /// The pane and place of a tab.
    pub fn find(&self, id: TabId) -> Option<(usize, usize)> {
        self.panes
            .iter()
            .enumerate()
            .find_map(|(pane, p)| Some((pane, p.index_of(id)?)))
    }

    /// Every tab of every pane.
    pub fn tab_ids(&self) -> Vec<TabId> {
        self.panes
            .iter()
            .flat_map(|pane| pane.tabs.iter().map(|tab| tab.id))
            .collect()
    }

    fn fresh_id(&mut self) -> TabId {
        let id = TabId(self.next_id);
        self.next_id += 1;
        id
    }

    fn end_walks(&mut self) {
        for pane in &mut self.panes {
            pane.walk = None;
        }
    }

    /// Makes the tab at `index` of `pane` the active tab and that pane the
    /// active pane.
    pub fn activate(&mut self, pane: usize, index: usize) {
        if pane < self.panes.len() && index < self.panes[pane].tabs.len() {
            self.end_walks();
            self.panes[pane].set_active(index);
            self.active_pane = pane;
        }
    }

    /// Opens `scope` in `pane`. The tab there that shows it already is
    /// focused instead (and kept open when the opening is permanent). A
    /// preview replaces the pane's preview tab in its place; a new tab goes
    /// right after the active one. Returns the tab that shows the scope.
    pub fn open(&mut self, pane: usize, scope: Scope, opening: Opening) -> TabId {
        let pane = pane.min(self.panes.len() - 1);
        if let Some(index) = self.panes[pane].showing(&scope) {
            if opening == Opening::Permanent {
                self.panes[pane].tabs[index].preview = false;
            }
            self.activate(pane, index);
            return self.panes[pane].tabs[index].id;
        }
        let id = self.fresh_id();
        let tab = Tab {
            id,
            scope,
            preview: opening == Opening::Preview,
        };
        let slot = (opening == Opening::Preview)
            .then(|| self.panes[pane].tabs.iter().position(|tab| tab.preview))
            .flatten();
        let index = match slot {
            Some(slot) => {
                let old = std::mem::replace(&mut self.panes[pane].tabs[slot], tab);
                self.panes[pane].recent.retain(|other| *other != old.id);
                slot
            }
            None => {
                let at = self.panes[pane]
                    .active
                    .map_or(self.panes[pane].tabs.len(), |a| a + 1);
                self.panes[pane].tabs.insert(at, tab);
                if let Some(active) = self.panes[pane].active
                    && active >= at
                {
                    self.panes[pane].active = Some(active + 1);
                }
                at
            }
        };
        self.activate(pane, index);
        id
    }

    /// Opens `scope` as a permanent tab of `pane` right after its active
    /// tab, leaving the active tab as it is; a tab that already shows it is
    /// made permanent.
    pub fn open_behind(&mut self, pane: usize, scope: Scope) -> TabId {
        let pane = pane.min(self.panes.len() - 1);
        if let Some(index) = self.panes[pane].showing(&scope) {
            self.panes[pane].tabs[index].preview = false;
            return self.panes[pane].tabs[index].id;
        }
        let id = self.fresh_id();
        let at = self.panes[pane]
            .active
            .map_or(self.panes[pane].tabs.len(), |a| a + 1);
        self.panes[pane].tabs.insert(
            at,
            Tab {
                id,
                scope,
                preview: false,
            },
        );
        if self.panes[pane].active.is_none() {
            self.activate(pane, at);
        }
        id
    }

    /// The index of the other pane, made when there is one pane.
    fn other_pane(&mut self, pane: usize) -> usize {
        if self.panes.len() == 1 {
            self.panes.push(Pane::default());
        }
        1 - pane.min(1)
    }

    /// Shows `scope` as a permanent tab at the end of pane `target`, or
    /// focuses the tab there that shows it already.
    fn show_at_end(&mut self, target: usize, scope: Scope) -> TabId {
        if let Some(index) = self.panes[target].showing(&scope) {
            self.panes[target].tabs[index].preview = false;
            self.activate(target, index);
            return self.panes[target].tabs[index].id;
        }
        let id = self.fresh_id();
        self.panes[target].tabs.push(Tab {
            id,
            scope,
            preview: false,
        });
        let index = self.panes[target].tabs.len() - 1;
        self.activate(target, index);
        id
    }

    /// `Split Pane`: the scope of the active tab, permanent, in the other
    /// pane (made when there is one). Nothing without an active tab.
    pub fn split(&mut self) -> Option<TabId> {
        let pane = self.active_pane;
        let index = self.panes[pane].active?;
        self.open_in_other(pane, index)
    }

    /// `Open in Other Pane`.
    pub fn open_in_other(&mut self, pane: usize, index: usize) -> Option<TabId> {
        let scope = self.panes.get(pane)?.tabs.get(index)?.scope.clone();
        let target = self.other_pane(pane);
        Some(self.show_at_end(target, scope))
    }

    /// `Move to Other Pane`. The tab keeps its id, so its view keeps its
    /// place and caret.
    pub fn move_to_other(&mut self, pane: usize, index: usize) -> Option<Moved> {
        let tab = self.panes.get(pane)?.tabs.get(index)?.clone();
        self.end_walks();
        let target = self.other_pane(pane);
        let (result, shown) = if let Some(there) = self.panes[target].showing(&tab.scope) {
            self.panes[target].tabs[there].preview = false;
            let shown = self.panes[target].tabs[there].id;
            self.panes[pane].take(index);
            (Moved::Closed(tab.id), shown)
        } else {
            let mut moved = self.panes[pane].take(index);
            moved.preview = false;
            self.panes[target].tabs.push(moved);
            (Moved::Moved(tab.id), tab.id)
        };
        // Pane 2 left without tabs closes; what it held is now in pane 1.
        self.drop_empty_second();
        let (pane, index) = self.find(shown).expect("the tab that shows the scope");
        self.activate(pane, index);
        Some(result)
    }

    fn drop_empty_second(&mut self) {
        if self.panes.len() == 2 && self.panes[1].tabs.is_empty() {
            self.panes.pop();
            self.active_pane = 0;
        }
    }

    /// Closes the tab at `index` of `pane`. Pane 2 left without tabs closes;
    /// pane 1 may be left empty. Returns the closed tab.
    pub fn close(&mut self, pane: usize, index: usize) -> Option<TabId> {
        if index >= self.panes.get(pane)?.tabs.len() {
            return None;
        }
        self.end_walks();
        let tab = self.panes[pane].take(index);
        self.drop_empty_second();
        Some(tab.id)
    }

    /// `Close Others`: every other tab of the pane. The kept one is active.
    pub fn close_others(&mut self, pane: usize, index: usize) -> Vec<TabId> {
        let Some(keep) = self
            .panes
            .get(pane)
            .and_then(|p| p.tabs.get(index))
            .map(|t| t.id)
        else {
            return Vec::new();
        };
        self.close_where(pane, keep, |at, kept| at != kept)
    }

    /// `Close to the Right`: the tabs right of the one at `index`.
    pub fn close_to_the_right(&mut self, pane: usize, index: usize) -> Vec<TabId> {
        let Some(keep) = self
            .panes
            .get(pane)
            .and_then(|p| p.tabs.get(index))
            .map(|t| t.id)
        else {
            return Vec::new();
        };
        self.close_where(pane, keep, |at, kept| at > kept)
    }

    fn close_where(
        &mut self,
        pane: usize,
        keep: TabId,
        closes: impl Fn(usize, usize) -> bool,
    ) -> Vec<TabId> {
        self.end_walks();
        let kept = self.panes[pane].index_of(keep).expect("kept tab");
        let ids: Vec<TabId> = self.panes[pane]
            .tabs
            .iter()
            .enumerate()
            .filter(|(at, _)| closes(*at, kept))
            .map(|(_, tab)| tab.id)
            .collect();
        let active = self.panes[pane].active_tab().map(|tab| tab.id);
        self.panes[pane].tabs.retain(|tab| !ids.contains(&tab.id));
        self.panes[pane].recent.retain(|id| !ids.contains(id));
        let kept = self.panes[pane].index_of(keep).expect("kept tab");
        match active {
            Some(active) if !ids.contains(&active) => {
                self.panes[pane].active = self.panes[pane].index_of(active);
            }
            _ => self.panes[pane].set_active(kept),
        }
        ids
    }

    /// How many tabs `Close Others` and `Close to the Right` would close.
    pub fn closable(&self, pane: usize, index: usize) -> (usize, usize) {
        let count = self.panes.get(pane).map_or(0, |p| p.tabs.len());
        if index >= count {
            return (0, 0);
        }
        (count - 1, count - index - 1)
    }

    /// `Keep Open`, or a double-click on the tab, or an edit through it.
    pub fn keep_open(&mut self, id: TabId) {
        if let Some((pane, index)) = self.find(id) {
            self.panes[pane].tabs[index].preview = false;
        }
    }

    /// `Ctrl+1` / `Ctrl+2`: whether there is such a pane.
    pub fn focus_pane(&mut self, pane: usize) -> bool {
        if pane < self.panes.len() {
            self.end_walks();
            self.active_pane = pane;
            true
        } else {
            false
        }
    }

    /// One press of `Ctrl+Tab` (or with `back`, `Ctrl+Shift+Tab`): the next
    /// tab in the last-used order of the active pane, as it was when the walk
    /// began. The order itself changes only when the walk ends.
    pub fn walk(&mut self, back: bool) -> Option<TabId> {
        let pane = &mut self.panes[self.active_pane];
        if pane.tabs.is_empty() {
            return None;
        }
        let mut walk = pane.walk.take().unwrap_or_else(|| Walk {
            order: pane.last_used(),
            at: 0,
        });
        let count = walk.order.len();
        walk.at = if back {
            (walk.at + count - 1) % count
        } else {
            (walk.at + 1) % count
        };
        let id = walk.order[walk.at];
        pane.active = pane.index_of(id);
        pane.walk = Some(walk);
        Some(id)
    }

    /// The walk ends: the tab it ended on is the most recently used.
    pub fn end_walk(&mut self) {
        let pane = &mut self.panes[self.active_pane];
        if pane.walk.take().is_some()
            && let Some(active) = pane.active
        {
            pane.set_active(active);
        }
    }

    /// Whether a `Ctrl+Tab` walk is going on.
    pub fn walking(&self) -> bool {
        self.panes.iter().any(|pane| pane.walk.is_some())
    }

    /// `Ctrl+PageDown` (`forward`) or `Ctrl+PageUp`: the next tab in strip
    /// order, round the end.
    pub fn step(&mut self, forward: bool) -> Option<TabId> {
        let pane = self.active_pane;
        let count = self.panes[pane].tabs.len();
        let active = self.panes[pane].active?;
        let next = if forward {
            (active + 1) % count
        } else {
            (active + count - 1) % count
        };
        self.activate(pane, next);
        Some(self.panes[pane].tabs[next].id)
    }

    /// Whether the rules hold: one or two panes, pane 2 never empty, at most
    /// one preview per pane, the active tab inside its pane, the last-used
    /// order without strangers or repeats. For tests.
    pub fn check(&self) -> Result<(), String> {
        if self.panes.is_empty() || self.panes.len() > 2 {
            return Err(format!("{} panes", self.panes.len()));
        }
        if self.panes.len() == 2 && self.panes[1].tabs.is_empty() {
            return Err("pane 2 is empty".into());
        }
        if self.active_pane >= self.panes.len() {
            return Err("active pane out of range".into());
        }
        for (n, pane) in self.panes.iter().enumerate() {
            if pane.tabs.iter().filter(|tab| tab.preview).count() > 1 {
                return Err(format!("two previews in pane {n}"));
            }
            match pane.active {
                None if !pane.tabs.is_empty() => return Err(format!("pane {n} has no active tab")),
                Some(a) if a >= pane.tabs.len() => {
                    return Err(format!("pane {n} active out of range"));
                }
                _ => {}
            }
            let mut seen = Vec::new();
            for id in &pane.recent {
                if seen.contains(id) || pane.index_of(*id).is_none() {
                    return Err(format!("pane {n} recent order is wrong"));
                }
                seen.push(*id);
            }
        }
        let ids = self.tab_ids();
        let mut sorted = ids.clone();
        sorted.sort();
        sorted.dedup();
        if sorted.len() != ids.len() {
            return Err("a tab id twice".into());
        }
        Ok(())
    }

    /// The panes of `file`, keeping only tabs whose scope `holds` says the
    /// project has; with each restored tab, the place and caret the file kept
    /// for it. Lenient: a third pane is dropped, a second pane left without
    /// tabs is dropped (an empty first pane beside a second with tabs stays),
    /// indexes are kept inside their pane, a second preview of a
    /// pane is made permanent; with nothing left, the default.
    pub fn restore(
        file: &WorkspaceFile,
        holds: impl Fn(&Scope) -> bool,
    ) -> (Self, HashMap<TabId, SavedPlace>) {
        let mut workspace = Self {
            panes: Vec::new(),
            active_pane: 0,
            next_id: 0,
        };
        let mut places = HashMap::new();
        let mut active_pane = 0;
        for (n, saved) in file.panes.iter().take(2).enumerate() {
            let mut pane = Pane::default();
            // The file's index of each tab that was kept, and its new place.
            let mut kept: HashMap<usize, usize> = HashMap::new();
            for (at, tab) in saved.tabs.iter().enumerate() {
                let Some(scope) = scope_of(tab) else { continue };
                if !holds(&scope) {
                    continue;
                }
                let id = workspace.fresh_id();
                let preview = tab.preview && !pane.tabs.iter().any(|t: &Tab| t.preview);
                kept.insert(at, pane.tabs.len());
                pane.tabs.push(Tab { id, scope, preview });
                places.insert(id, (tab.scroll.clone(), tab.caret.clone()));
            }
            if n == file.active_pane {
                active_pane = workspace.panes.len();
            }
            if pane.tabs.is_empty() {
                workspace.panes.push(pane);
                continue;
            }
            for at in &saved.recent {
                if let Some(&index) = kept.get(at) {
                    let id = pane.tabs[index].id;
                    if !pane.recent.contains(&id) {
                        pane.recent.push(id);
                    }
                }
            }
            let active = kept
                .get(&saved.active)
                .copied()
                .or_else(|| pane.recent.first().and_then(|id| pane.index_of(*id)))
                .unwrap_or(0);
            pane.active = Some(active);
            let id = pane.tabs[active].id;
            pane.recent.retain(|other| *other != id);
            pane.recent.insert(0, id);
            workspace.panes.push(pane);
        }
        // A second pane left without tabs goes; an empty first pane stays
        // beside a second one that has tabs, as it was left.
        if workspace.panes.len() == 2 && workspace.panes[1].is_empty() {
            workspace.panes.pop();
        }
        if workspace.panes.iter().all(Pane::is_empty) {
            return (Self::default(), HashMap::new());
        }
        workspace.active_pane = active_pane.min(workspace.panes.len() - 1);
        (workspace, places)
    }

    /// The session file of these panes, with each tab's place and caret as
    /// `page_of` gives them.
    pub fn to_file(
        &self,
        page_of: impl Fn(TabId) -> (Option<Scroll>, Option<Caret>),
        left_dock: LeftDock,
    ) -> WorkspaceFile {
        let panes = self
            .panes
            .iter()
            .map(|pane| {
                let tabs = pane
                    .tabs
                    .iter()
                    .map(|tab| {
                        let (kind, id) = match &tab.scope {
                            Scope::Manuscript => (estel_io::session_file::MANUSCRIPT, None),
                            Scope::Container(id) => (CONTAINER, Some(id.clone())),
                            Scope::Scene(id) => (SCENE, Some(id.clone())),
                        };
                        let (scroll, caret) = page_of(tab.id);
                        FileTab {
                            kind: kind.to_owned(),
                            id,
                            preview: tab.preview,
                            scroll,
                            caret,
                        }
                    })
                    .collect();
                let recent = pane
                    .last_used()
                    .into_iter()
                    .filter_map(|id| pane.index_of(id))
                    .collect();
                FilePane {
                    tabs,
                    active: pane.active.unwrap_or(0),
                    recent,
                }
            })
            .collect();
        WorkspaceFile {
            panes,
            active_pane: self.active_pane,
            left_dock,
            collapsed: Vec::new(),
            timeline_collapsed: false,
        }
    }
}

const SCENE: &str = "scene";
const CONTAINER: &str = "container";

fn scope_of(tab: &FileTab) -> Option<Scope> {
    match tab.kind.as_str() {
        estel_io::session_file::MANUSCRIPT => Some(Scope::Manuscript),
        SCENE => Some(Scope::Scene(tab.id.clone()?)),
        CONTAINER => Some(Scope::Container(tab.id.clone()?)),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
