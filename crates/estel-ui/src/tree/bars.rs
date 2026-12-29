//! The bar in a scene row's slot: the scene's length against the longest
//! scene standing directly in the same container. Each scene's word count is
//! kept as its text changes, whether or not the scene has a row, and the
//! rows are built again only when a bar's height changes.

use estel_workspace::outline::Scope;
use estel_workspace::tree::{Row, bars, group_bars};
use gpui_kit::App;

use crate::MainWindow;

impl MainWindow {
    /// The bars of `rows`, from the kept word counts; a scene not yet
    /// counted is counted now.
    pub(super) fn rebuild_bars(&mut self, rows: &[Row], cx: &App) {
        let session = self.session.read(cx);
        let outline = match &self.tree.naming {
            Some(naming) => &naming.preview.outline,
            None => session.outline(),
        };
        let words = &mut self.tree.words;
        self.tree.bars = bars(
            rows,
            outline,
            |id| {
                *words
                    .entry(id.to_owned())
                    .or_insert_with(|| session.scene_words(id).unwrap_or(0))
            },
            self.tree.scale,
        );
    }

    /// A scene changed: its kept word count follows its text. When its row
    /// no longer shows its label, or a bar of its container no longer has
    /// its height, the rows are built again. Typing changes neither on most
    /// keys.
    pub(crate) fn tree_scene_changed(&mut self, doc: estel_workspace::DocId, cx: &App) {
        let session = self.session.read(cx);
        let Some(id) = session
            .store()
            .get(doc)
            .and_then(|open| open.scene_id.clone())
        else {
            return;
        };
        let words = session.scene_words(&id).unwrap_or(0);
        let changed = self.tree.words.insert(id.clone(), words) != Some(words);
        // A scene without a row (folded away, filtered out) has nothing
        // drawn; its rows are built from the kept counts when they show.
        let Some(&at) = self.tree.scene_rows.get(&id) else {
            return;
        };
        let label = session.row_label(&Scope::Scene(id.clone()));
        if self.tree.naming.is_none()
            && self.tree.rows.get(at).map(|row| &row.label) != label.as_ref()
        {
            self.tree_changed();
        }
        if !changed {
            return;
        }
        let kept = &self.tree.words;
        let moved = group_bars(
            session.outline().group_of(&id),
            &mut |scene| {
                kept.get(scene)
                    .copied()
                    .unwrap_or_else(|| session.scene_words(scene).unwrap_or(0))
            },
            self.tree.scale,
        )
        .into_iter()
        .any(|(scene, bar)| self.tree.bars.get(&scene).copied() != bar);
        if moved {
            self.tree_changed();
        }
    }
}
