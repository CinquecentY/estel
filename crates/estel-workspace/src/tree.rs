//! The Manuscript tree as data: which rows show, in what order and depth,
//! which containers are folded, where the keyboard's focus row is, and the
//! filter. The view only draws what these functions give it.
//!
//! The first row is the whole manuscript, pinned while the story has a
//! scene; containers show also before the first scene. Then the reading order: a container's rows follow it, one level
//! deeper, unless it is folded. A scene that is not open (its file is
//! missing or cannot be read) has no row; the others keep the numbers the
//! reading order gives them.
//!
//! The filter keeps the rows whose label holds what the writer typed,
//! without regard to case, and the containers above them, which open for
//! the time being. A container whose own label matches shows its rows as
//! its folds have them. Clearing the filter puts the folds back as they
//! were before it started.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::outline::{Item, Outline, Scope};

/// One row of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub scope: Scope,
    /// How many containers it stands inside; the pinned row is at 0.
    pub depth: usize,
    pub label: String,
    /// For a container: whether its rows show under it.
    pub open: Option<bool>,
}

impl Row {
    pub fn is_pinned(&self) -> bool {
        self.scope == Scope::Manuscript
    }
}

/// The filter while it is open.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Filter {
    query: String,
    /// The folds from before the filter started.
    before: BTreeSet<String>,
    /// The containers that held a matching row when last looked at.
    holders: BTreeSet<String>,
}

/// The state of the tree: folds, focus row and filter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManuscriptTree {
    /// The containers folded now; during a filter, for the time being.
    collapsed: BTreeSet<String>,
    focus: Option<Scope>,
    filter: Option<Filter>,
}

/// What a key did to the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moved {
    /// The focus row changed.
    Focus,
    /// A container was folded or opened.
    Fold,
    Nothing,
}

/// The tallest a scene's bar is, and the least for a scene with words.
pub const BAR_MOST: f32 = 14.0;
pub const BAR_LEAST: f32 = 3.0;

/// The height of the bar in a scene row's slot: the scene's length against
/// the longest scene standing directly in the same container. `words` is
/// the scene's count, `most` the longest one's, `scale` the device pixels
/// to a pixel. The height falls on whole device pixels, is never over
/// [`BAR_MOST`] (where 14 px is not a whole number of device pixels, the
/// tallest bar is the whole number below) and never under [`BAR_LEAST`]; a
/// scene without words has no bar.
pub fn scene_bar(words: usize, most: usize, scale: f32) -> Option<f32> {
    if words == 0 {
        return None;
    }
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let most = most.max(words) as f32;
    // Whole device pixels, never over the tallest's, never under the least.
    let tallest = (BAR_MOST * scale).floor();
    // Rounded up, so that the least bar is never under 3 px.
    let least = (BAR_LEAST * scale - 1e-3).ceil();
    let device = (BAR_MOST * scale * words as f32 / most)
        .round()
        .min(tallest)
        .max(least);
    Some(device / scale)
}

/// The bar of each scene of `group`, by `words`, the word count of a
/// scene: its length against the longest of the group.
pub fn group_bars(
    group: &[String],
    words: &mut impl FnMut(&str) -> usize,
    scale: f32,
) -> Vec<(String, Option<f32>)> {
    let counts: Vec<(&String, usize)> = group.iter().map(|id| (id, words(id))).collect();
    let most = counts.iter().map(|(_, count)| *count).max().unwrap_or(0);
    counts
        .into_iter()
        .map(|(id, count)| (id.clone(), scene_bar(count, most, scale)))
        .collect()
}

/// The bars of the scene rows among `rows`, worked out once for each
/// container that holds one, so each scene is counted once.
pub fn bars(
    rows: &[Row],
    outline: &Outline,
    mut words: impl FnMut(&str) -> usize,
    scale: f32,
) -> HashMap<String, f32> {
    let mut seen = HashSet::new();
    let mut bars = HashMap::new();
    for row in rows {
        let Scope::Scene(id) = &row.scope else {
            continue;
        };
        let Some(parent) = outline.parent_of(id) else {
            continue;
        };
        if !seen.insert(parent.clone()) {
            continue;
        }
        for (scene, bar) in group_bars(outline.group(parent), &mut words, scale) {
            if let Some(bar) = bar {
                bars.insert(scene, bar);
            }
        }
    }
    bars
}

impl ManuscriptTree {
    /// A tree with `collapsed` folded and every other container open.
    pub fn new(collapsed: impl IntoIterator<Item = String>) -> Self {
        Self {
            collapsed: collapsed.into_iter().collect(),
            focus: None,
            filter: None,
        }
    }

    /// The folds the writer chose, to keep with the session: the ones from
    /// before the filter while it is open.
    pub fn folds(&self) -> Vec<String> {
        match &self.filter {
            Some(filter) => filter.before.iter().cloned().collect(),
            None => self.collapsed.iter().cloned().collect(),
        }
    }

    pub fn is_open(&self, container: &str) -> bool {
        !self.collapsed.contains(container)
    }

    pub fn focus(&self) -> Option<&Scope> {
        self.focus.as_ref()
    }

    pub fn set_focus(&mut self, scope: Option<Scope>) {
        self.focus = scope;
    }

    /// Whether the filter is open.
    pub fn filtering(&self) -> bool {
        self.filter.is_some()
    }

    /// What the filter holds, when it is open.
    pub fn query(&self) -> Option<&str> {
        self.filter.as_ref().map(|filter| filter.query.as_str())
    }

    /// The rows of `items`, labelled by `label`, which gives no label for a
    /// scene that has no row.
    pub fn rows(&self, items: &[Item], label: impl Fn(&Scope) -> Option<String>) -> Vec<Row> {
        let mut rows = Vec::new();
        // The whole manuscript waits for the first scene; containers show
        // without one.
        if has_scene(items, &label) {
            rows.push(Row {
                scope: Scope::Manuscript,
                depth: 0,
                label: label(&Scope::Manuscript).unwrap_or_default(),
                open: None,
            });
        }
        let query = self
            .filter
            .as_ref()
            .map(|filter| fold_case(&filter.query))
            .filter(|query| !query.is_empty());
        self.walk(items, 0, query.as_deref(), &label, &mut rows);
        rows
    }

    /// Adds the rows of `items` at `depth` to `rows`; with `query`, only the
    /// matching ones and those above them. True when one matched.
    fn walk(
        &self,
        items: &[Item],
        depth: usize,
        query: Option<&str>,
        label: &impl Fn(&Scope) -> Option<String>,
        rows: &mut Vec<Row>,
    ) -> bool {
        let mut matched = false;
        for item in items {
            match item {
                Item::Scene(id) => {
                    let scope = Scope::Scene(id.clone());
                    let Some(text) = label(&scope) else { continue };
                    if query.is_some_and(|query| !fold_case(&text).contains(query)) {
                        continue;
                    }
                    matched = true;
                    rows.push(Row {
                        scope,
                        depth,
                        label: text,
                        open: None,
                    });
                }
                Item::Container { id, children } => {
                    let scope = Scope::Container(id.clone());
                    let text = label(&scope).unwrap_or_default();
                    let open = self.is_open(id);
                    let own = query.is_some_and(|query| fold_case(&text).contains(query));
                    let at = rows.len();
                    rows.push(Row {
                        scope,
                        depth,
                        label: text,
                        open: Some(open),
                    });
                    let mut below = Vec::new();
                    // A container matching by its own label shows its rows
                    // as its folds have them.
                    let inner = if own { None } else { query };
                    let child_match = self.walk(children, depth + 1, inner, label, &mut below);
                    if query.is_some() && !own && !child_match {
                        rows.truncate(at);
                        continue;
                    }
                    matched = true;
                    if open {
                        rows.extend(below);
                    }
                }
            }
        }
        matched
    }

    /// Whether the filter is open with something typed and nothing but the
    /// pinned row is left.
    pub fn no_matches(&self, rows: &[Row]) -> bool {
        self.query().is_some_and(|query| !query.trim().is_empty())
            && rows.iter().all(Row::is_pinned)
    }

    /// Folds or opens `container`.
    pub fn toggle(&mut self, container: &str) {
        if !self.collapsed.remove(container) {
            self.collapsed.insert(container.to_owned());
        }
    }

    /// The index of the focus row in `rows`.
    pub fn focus_index(&self, rows: &[Row]) -> Option<usize> {
        let focus = self.focus.as_ref()?;
        rows.iter().position(|row| &row.scope == focus)
    }

    fn focus_at(&mut self, rows: &[Row], index: usize) -> Moved {
        match rows.get(index) {
            Some(row) if self.focus.as_ref() != Some(&row.scope) => {
                self.focus = Some(row.scope.clone());
                Moved::Focus
            }
            _ => Moved::Nothing,
        }
    }

    /// Up and Down: `step` rows on, kept inside the list. With no focus row
    /// the first row takes it.
    pub fn step(&mut self, rows: &[Row], step: isize) -> Moved {
        if rows.is_empty() {
            return Moved::Nothing;
        }
        let index = match self.focus_index(rows) {
            Some(at) => (at as isize + step).clamp(0, rows.len() as isize - 1) as usize,
            None => 0,
        };
        self.focus_at(rows, index)
    }

    /// Home and End.
    pub fn to_end(&mut self, rows: &[Row], last: bool) -> Moved {
        if rows.is_empty() {
            return Moved::Nothing;
        }
        self.focus_at(rows, if last { rows.len() - 1 } else { 0 })
    }

    /// Right: opens a folded container, or steps to the first row inside an
    /// open one.
    pub fn right(&mut self, rows: &[Row]) -> Moved {
        let Some(at) = self.focus_index(rows) else {
            return self.step(rows, 0);
        };
        match (&rows[at].scope, rows[at].open) {
            (Scope::Container(id), Some(false)) => {
                let id = id.clone();
                self.toggle(&id);
                Moved::Fold
            }
            (Scope::Container(_), Some(true))
                if rows
                    .get(at + 1)
                    .is_some_and(|next| next.depth > rows[at].depth) =>
            {
                self.focus_at(rows, at + 1)
            }
            _ => Moved::Nothing,
        }
    }

    /// Left: folds an open container, or steps to the container a row
    /// stands in.
    pub fn left(&mut self, rows: &[Row]) -> Moved {
        let Some(at) = self.focus_index(rows) else {
            return self.step(rows, 0);
        };
        if let (Scope::Container(id), Some(true)) = (&rows[at].scope, rows[at].open) {
            let id = id.clone();
            self.toggle(&id);
            return Moved::Fold;
        }
        let depth = rows[at].depth;
        if depth == 0 {
            return Moved::Nothing;
        }
        match rows[..at].iter().rposition(|row| row.depth < depth) {
            Some(parent) => self.focus_at(rows, parent),
            None => Moved::Nothing,
        }
    }

    /// After the rows changed from `before` to `after`: a focus row that is
    /// gone moves to the nearest row above it that still shows.
    pub fn keep_focus(&mut self, before: &[Row], after: &[Row]) {
        let Some(focus) = self.focus.clone() else {
            return;
        };
        if after.iter().any(|row| row.scope == focus) {
            return;
        }
        let at = before.iter().position(|row| row.scope == focus);
        self.focus = at
            .and_then(|at| {
                before[..at]
                    .iter()
                    .rev()
                    .find(|row| after.iter().any(|other| other.scope == row.scope))
            })
            .or_else(|| after.first())
            .map(|row| row.scope.clone());
    }

    /// Opens the filter, keeping the folds. Nothing when it is open.
    pub fn start_filter(&mut self) {
        if self.filter.is_none() {
            self.filter = Some(Filter {
                query: String::new(),
                before: self.collapsed.clone(),
                holders: BTreeSet::new(),
            });
        }
    }

    /// The filter now holds `query`: the folds are the ones from before it,
    /// with every container that holds a matching row opened.
    pub fn set_query(
        &mut self,
        items: &[Item],
        query: &str,
        label: impl Fn(&Scope) -> Option<String>,
    ) {
        let Some(filter) = self.filter.as_mut() else {
            return;
        };
        filter.query = query.to_owned();
        let mut collapsed = filter.before.clone();
        filter.holders = holders_of(items, &filter.query, &label);
        for id in &filter.holders {
            collapsed.remove(id);
        }
        self.collapsed = collapsed;
    }

    /// The labels may have changed while the filter is open: a container
    /// that holds a matching row only now is opened; the folds of the
    /// others stay as they are.
    pub fn labels_changed(&mut self, items: &[Item], label: impl Fn(&Scope) -> Option<String>) {
        let Some(filter) = self.filter.as_mut() else {
            return;
        };
        let holders = holders_of(items, &filter.query, &label);
        for id in holders.difference(&filter.holders) {
            self.collapsed.remove(id);
        }
        filter.holders = holders;
    }

    /// Closes the filter and puts the folds back as they were before it.
    pub fn clear_filter(&mut self) {
        if let Some(filter) = self.filter.take() {
            self.collapsed = filter.before;
        }
    }
}

/// Text as the filter compares it.
fn fold_case(text: &str) -> String {
    text.trim().to_lowercase()
}

/// Whether `items` hold a scene that has a row.
fn has_scene(items: &[Item], label: &impl Fn(&Scope) -> Option<String>) -> bool {
    items.iter().any(|item| match item {
        Item::Scene(id) => label(&Scope::Scene(id.clone())).is_some(),
        Item::Container { children, .. } => has_scene(children, label),
    })
}

/// The containers holding a row whose label holds `query`; none for an
/// empty one.
fn holders_of(
    items: &[Item],
    query: &str,
    label: &impl Fn(&Scope) -> Option<String>,
) -> BTreeSet<String> {
    let query = fold_case(query);
    let mut holders = Vec::new();
    if !query.is_empty() {
        holding(items, &query, label, &mut holders);
    }
    holders.into_iter().collect()
}

/// Adds to `holders` every container among `items` that holds a row
/// matching `query` below it; true when one of `items` matches or holds one.
fn holding(
    items: &[Item],
    query: &str,
    label: &impl Fn(&Scope) -> Option<String>,
    holders: &mut Vec<String>,
) -> bool {
    let mut any = false;
    for item in items {
        match item {
            Item::Scene(id) => {
                if label(&Scope::Scene(id.clone()))
                    .is_some_and(|text| fold_case(&text).contains(query))
                {
                    any = true;
                }
            }
            Item::Container { id, children } => {
                let inner = holding(children, query, label, holders);
                if inner {
                    holders.push(id.clone());
                }
                let own = label(&Scope::Container(id.clone()))
                    .is_some_and(|text| fold_case(&text).contains(query));
                any |= inner || own;
            }
        }
    }
    any
}

#[cfg(test)]
mod tests;
