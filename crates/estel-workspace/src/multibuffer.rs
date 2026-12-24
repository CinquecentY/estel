//! The scenes of one continuous page: where each one sits, and which of them
//! need to be ready for what is on screen.

use std::ops::Range;

use crate::document_store::DocId;
use crate::height_map::HeightMap;

/// How far above and below the window scenes are made ready, in pixels.
pub const OVERSCAN_PX: f64 = 700.0;

/// One scene on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneSlot {
    pub doc: DocId,
    /// Whether the height is a measured one and not an estimate.
    pub measured: bool,
}

#[derive(Debug, Default)]
pub struct MultibufferState {
    slots: Vec<SceneSlot>,
    heights: HeightMap,
    scroll_top: f64,
    viewport_height: f64,
}

impl MultibufferState {
    /// A page of scenes in reading order, each with an estimated height.
    pub fn new(scenes: impl IntoIterator<Item = (DocId, f64)>) -> Self {
        let (slots, heights): (Vec<_>, Vec<_>) = scenes
            .into_iter()
            .map(|(doc, height)| {
                (
                    SceneSlot {
                        doc,
                        measured: false,
                    },
                    height,
                )
            })
            .unzip();
        Self {
            slots,
            heights: HeightMap::new(heights),
            scroll_top: 0.0,
            viewport_height: 0.0,
        }
    }

    pub fn slots(&self) -> &[SceneSlot] {
        &self.slots
    }

    pub fn total_height(&self) -> f64 {
        self.heights.total()
    }

    /// The distance from the top of the page to the top of `slot`.
    pub fn offset(&self, slot: usize) -> f64 {
        self.heights.offset(slot)
    }

    pub fn scroll_top(&self) -> f64 {
        self.scroll_top
    }

    /// Sets what is on screen. The scroll position stays inside the page.
    pub fn set_viewport(&mut self, scroll_top: f64, viewport_height: f64) {
        self.viewport_height = viewport_height.max(0.0);
        self.scroll_top = self.clamp(scroll_top);
    }

    fn clamp(&self, scroll_top: f64) -> f64 {
        let furthest = (self.heights.total() - self.viewport_height).max(0.0);
        scroll_top.clamp(0.0, furthest)
    }

    /// The scenes that touch the viewport.
    pub fn visible_range(&self) -> Range<usize> {
        self.slots_between(self.scroll_top, self.scroll_top + self.viewport_height)
    }

    /// The scenes to have ready: those within [`OVERSCAN_PX`] of the viewport.
    pub fn materialize_range(&self) -> Range<usize> {
        self.slots_between(
            self.scroll_top - OVERSCAN_PX,
            self.scroll_top + self.viewport_height + OVERSCAN_PX,
        )
    }

    /// The scenes that touch the vertical span from `top` to `bottom`.
    fn slots_between(&self, top: f64, bottom: f64) -> Range<usize> {
        let Some(first) = self.heights.slot_at(top.max(0.0)) else {
            return 0..0;
        };
        let end = if bottom >= self.heights.total() {
            self.slots.len()
        } else {
            let last = self.heights.slot_at(bottom).unwrap_or(first);
            if self.heights.offset(last) < bottom {
                last + 1
            } else {
                last
            }
        };
        first..end.max(first)
    }

    /// Replaces the estimate of `slot` with its measured height and returns
    /// the scroll position that keeps what the writer sees where it is: a
    /// change above the first visible scene moves the position by the same
    /// amount; a change in or below it does not move it.
    pub fn set_measured_height(&mut self, slot: usize, height: f64) -> f64 {
        let first_visible = self.heights.slot_at(self.scroll_top);
        let before = self.heights.height(slot);
        self.heights.set_height(slot, height);
        self.slots[slot].measured = true;
        let change = self.heights.height(slot) - before;
        if first_visible.is_some_and(|first| slot < first) {
            self.scroll_top = self.clamp(self.scroll_top + change);
        } else {
            self.scroll_top = self.clamp(self.scroll_top);
        }
        self.scroll_top
    }
}

#[cfg(test)]
mod tests {
    use super::{MultibufferState, OVERSCAN_PX};
    use crate::document_store::{DocId, DocumentStore};

    /// Ten scenes of 500 px each.
    fn page() -> MultibufferState {
        let folder = tempfile::tempdir().unwrap();
        let mut store = DocumentStore::new();
        let ids: Vec<DocId> = (0..10)
            .map(|n| {
                let path = folder.path().join(format!("{n}.md"));
                std::fs::write(&path, "Text.\n").unwrap();
                store.open(&path).unwrap()
            })
            .collect();
        MultibufferState::new(ids.into_iter().map(|id| (id, 500.0)))
    }

    #[test]
    fn the_page_is_as_tall_as_its_scenes() {
        let page = page();
        assert_eq!(page.total_height(), 5000.0);
        assert_eq!(page.offset(3), 1500.0);
        assert_eq!(page.slots().len(), 10);
        assert!(page.slots().iter().all(|slot| !slot.measured));
    }

    #[test]
    fn the_visible_scenes_are_those_that_touch_the_viewport() {
        let mut page = page();
        page.set_viewport(600.0, 400.0);
        assert_eq!(page.visible_range(), 1..2);
        page.set_viewport(900.0, 600.0);
        assert_eq!(page.visible_range(), 1..3);
        page.set_viewport(1000.0, 500.0);
        assert_eq!(page.visible_range(), 2..3);
    }

    #[test]
    fn scenes_within_700_px_of_the_viewport_are_made_ready() {
        let mut page = page();
        page.set_viewport(2000.0, 600.0);
        assert_eq!(OVERSCAN_PX, 700.0);
        // 1300 to 3300 px: scenes 2 to 6.
        assert_eq!(page.materialize_range(), 2..7);
        page.set_viewport(0.0, 600.0);
        assert_eq!(page.materialize_range(), 0..3);
    }

    #[test]
    fn the_scroll_position_stays_inside_the_page() {
        let mut page = page();
        page.set_viewport(99_999.0, 600.0);
        assert_eq!(page.scroll_top(), 4400.0);
        assert_eq!(page.visible_range(), 8..10);
        page.set_viewport(-50.0, 600.0);
        assert_eq!(page.scroll_top(), 0.0);
    }

    #[test]
    fn a_measured_height_above_the_viewport_does_not_move_what_is_seen() {
        let mut page = page();
        page.set_viewport(2100.0, 600.0);
        let seen = page.offset(4) - page.scroll_top();
        let scroll = page.set_measured_height(1, 650.0);
        assert_eq!(scroll, 2250.0);
        assert_eq!(page.offset(4) - scroll, seen);
        assert!(page.slots()[1].measured);
        let scroll = page.set_measured_height(0, 300.0);
        assert_eq!(scroll, 2050.0);
        assert_eq!(page.offset(4) - scroll, seen);
    }

    #[test]
    fn a_measured_height_in_or_below_the_first_visible_scene_leaves_the_position() {
        let mut page = page();
        page.set_viewport(2100.0, 600.0);
        assert_eq!(page.set_measured_height(4, 800.0), 2100.0);
        assert_eq!(page.set_measured_height(8, 100.0), 2100.0);
        assert_eq!(page.total_height(), 5000.0 + 300.0 - 400.0);
    }

    #[test]
    fn an_empty_page_has_nothing_to_show() {
        let mut page = MultibufferState::new([]);
        page.set_viewport(0.0, 600.0);
        assert_eq!(page.visible_range(), 0..0);
        assert_eq!(page.materialize_range(), 0..0);
        assert_eq!(page.total_height(), 0.0);
    }
}
