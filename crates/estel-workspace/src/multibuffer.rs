//! The scenes of one continuous page: where each one sits, and which of them
//! need to be ready for what is on screen.

use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::document_store::DocId;
use crate::height_map::HeightMap;

/// How far above and below the window scenes are made ready, in pixels.
pub const OVERSCAN_PX: f64 = 700.0;

/// A number no earlier call gave, in this run of the program: what a
/// changed page or text is known by.
pub fn next_revision() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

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
    /// Empty space above the first scene and below the last one.
    padding_top: f64,
    padding_bottom: f64,
    /// The part of the top padding the window adds for a while, as Zen
    /// Mode does when the page grows above its usual top. Where the page
    /// stands, as [`Self::anchor`] says it, does not count it.
    room_above: f64,
    /// Changes whenever a scene's place or height may have changed.
    revision: u64,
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
            padding_top: 0.0,
            padding_bottom: 0.0,
            room_above: 0.0,
            revision: next_revision(),
        }
    }

    /// Changes whenever a scene's place or height may have changed; scrolling
    /// leaves it as it is.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Puts empty space above the first scene and below the last one. Scene
    /// positions and the scroll range count it, so the page can be scrolled
    /// until the space after the last scene shows.
    pub fn set_padding(&mut self, top: f64, bottom: f64) {
        self.padding_top = top.max(0.0);
        self.padding_bottom = bottom.max(0.0);
        self.revision = next_revision();
        self.scroll_top = self.clamp(self.scroll_top);
    }

    /// Sets every scene back to the height it is estimated at and marks it as
    /// not measured, for when the width changed and every measurement is
    /// stale. `estimates` has one height per scene, in page order. The scroll
    /// position stays inside the new page; the caller restores what the writer
    /// was looking at.
    pub fn reset_to_estimates(&mut self, estimates: impl IntoIterator<Item = f64>) {
        let heights = HeightMap::new(estimates);
        assert_eq!(
            heights.len(),
            self.slots.len(),
            "one estimate for every scene"
        );
        self.heights = heights;
        self.revision = next_revision();
        for slot in &mut self.slots {
            slot.measured = false;
        }
        self.scroll_top = self.clamp(self.scroll_top);
    }

    pub fn slots(&self) -> &[SceneSlot] {
        &self.slots
    }

    /// Takes the padding of `other`, the room the window added above
    /// included, for a page that replaces it.
    pub fn take_padding_of(&mut self, other: &Self) {
        self.set_padding(other.padding_top, other.padding_bottom);
        self.room_above = other.room_above;
    }

    /// The empty space above the first scene and below the last one.
    pub fn padding(&self) -> (f64, f64) {
        (self.padding_top, self.padding_bottom)
    }

    /// Sets the padding and the height of the window onto the page in one
    /// step: the scroll position is kept inside the page only once both
    /// are in place, so a change of both that keeps it valid never moves it.
    /// `room_above` of the top padding is room the window adds for a while.
    pub fn set_padding_and_viewport(
        &mut self,
        top: f64,
        bottom: f64,
        viewport_height: f64,
        room_above: f64,
    ) {
        self.padding_top = top.max(0.0);
        self.room_above = room_above.clamp(0.0, self.padding_top);
        self.padding_bottom = bottom.max(0.0);
        self.viewport_height = viewport_height.max(0.0);
        self.revision = next_revision();
        self.scroll_top = self.clamp(self.scroll_top);
    }

    /// The height of the whole page, padding included.
    pub fn total_height(&self) -> f64 {
        self.padding_top + self.heights.total() + self.padding_bottom
    }

    /// The distance from the top of the page to the top of `slot`.
    pub fn offset(&self, slot: usize) -> f64 {
        self.padding_top + self.heights.offset(slot)
    }

    /// The height of `slot`, estimated or measured.
    pub fn height(&self, slot: usize) -> f64 {
        self.heights.height(slot)
    }

    pub fn scroll_top(&self) -> f64 {
        self.scroll_top
    }

    /// How tall the window onto the page is.
    pub fn viewport_height(&self) -> f64 {
        self.viewport_height
    }

    /// Puts the top of the window at `scroll_top`, staying inside the page.
    pub fn scroll_to(&mut self, scroll_top: f64) {
        self.scroll_top = self.clamp(scroll_top);
    }

    /// Sets what is on screen. The scroll position stays inside the page.
    pub fn set_viewport(&mut self, scroll_top: f64, viewport_height: f64) {
        self.viewport_height = viewport_height.max(0.0);
        self.scroll_top = self.clamp(scroll_top);
    }

    /// What the writer is looking at, for keeping it through a change of
    /// width: the first scene that is on screen and how far the top of the
    /// window is below that scene's top (negative while the window still
    /// shows the space above the first scene). `None` for an empty page.
    /// Room the window has added above the page counts as part of the
    /// window, so the answer is the same with it or without it.
    pub fn anchor(&self) -> Option<(usize, f64)> {
        let top = self.scroll_top + self.room_above;
        let slot = self.heights.slot_at((top - self.padding_top).max(0.0))?;
        Some((slot, top - self.offset(slot)))
    }

    /// Puts the window back at `distance` below the top of `slot`, as
    /// [`Self::anchor`] gave them, wherever that scene is now.
    pub fn restore_anchor(&mut self, slot: usize, distance: f64) {
        self.put_slot_at(slot, distance - self.room_above);
    }

    /// [`Self::anchor`] as [`Self::put_slot_at`] takes it: the room the
    /// window has added above the page left out.
    pub fn top_place(&self) -> Option<(usize, f64)> {
        self.anchor()
            .map(|(slot, distance)| (slot, distance - self.room_above))
    }

    /// Scrolls so that the page's own top, without the room the window
    /// has added above it, is `distance` below the top of `slot`: for
    /// keeping a row where it is drawn while the page is laid out again.
    pub fn put_slot_at(&mut self, slot: usize, distance: f64) {
        if slot < self.slots.len() {
            self.scroll_top = self.clamp(self.offset(slot) + distance);
        }
    }

    /// Moves the page by `delta` pixels (down for a positive one), staying
    /// inside the page.
    pub fn scroll_by(&mut self, delta: f64) {
        self.scroll_top = self.clamp(self.scroll_top + delta);
    }

    fn clamp(&self, scroll_top: f64) -> f64 {
        let furthest = (self.total_height() - self.viewport_height).max(0.0);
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
        // The heights start below the top padding.
        let (top, bottom) = (top - self.padding_top, bottom - self.padding_top);
        if bottom <= 0.0 {
            return 0..0;
        }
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
        let first_visible = self
            .heights
            .slot_at((self.scroll_top - self.padding_top).max(0.0));
        let before = self.heights.height(slot);
        self.heights.set_height(slot, height);
        let change = self.heights.height(slot) - before;
        if change != 0.0 || !self.slots[slot].measured {
            self.revision = next_revision();
        }
        self.slots[slot].measured = true;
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
    /// Where the page stands is the same whether the window has added room
    /// above it or not, and putting it back there moves nothing: outside
    /// Zen Mode, in Zen Mode before the page grows, grown with 126 px more
    /// room above and a window as much taller, and grown with room below
    /// for centring too. At the very top, in the middle, at the very end,
    /// and on an empty page.
    #[test]
    fn the_room_the_window_adds_above_is_not_part_of_where_the_page_stands() {
        use super::*;
        // (top padding, bottom padding, viewport, room above)
        let looks: [(&str, f64, f64, f64, f64); 4] = [
            ("outside Zen Mode", 40.0, 40.0, 750.0, 0.0),
            ("in Zen Mode before growing", 40.0, 40.0, 750.0, 0.0),
            ("in Zen Mode grown", 166.0, 40.0, 876.0, 126.0),
            ("grown, with room below", 166.0, 478.0, 876.0, 126.0),
        ];
        let places = [
            ("an empty page", 0, 0.0),
            ("the very top", 3, 0.0),
            ("the middle", 3, 2500.0),
            ("the very end", 3, f64::MAX),
        ];
        for (place, scenes, scroll) in places {
            let docs = (0..scenes).map(|doc| (DocId(doc), 2000.0));
            let mut page = MultibufferState::new(docs);
            page.set_padding_and_viewport(40.0, 40.0, 750.0, 0.0);
            page.scroll_to(scroll);
            let outside = page.anchor();
            assert_eq!(outside.is_none(), scenes == 0, "{place}");
            for (look, top, bottom, viewport, above) in looks {
                page.set_padding_and_viewport(top, bottom, viewport, above);
                assert_eq!(page.anchor(), outside, "{place}, {look}");
                let scroll = page.scroll_top();
                if let Some((slot, distance)) = page.anchor() {
                    page.restore_anchor(slot, distance);
                }
                assert_eq!(page.scroll_top(), scroll, "{place}, {look}: put back");
            }
        }
    }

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
    fn the_revision_changes_with_a_height_and_never_with_a_scroll() {
        let mut page = page();
        let first = page.revision();
        page.set_viewport(700.0, 400.0);
        page.scroll_by(120.0);
        page.scroll_to(30.0);
        assert_eq!(page.revision(), first);
        page.set_measured_height(2, 640.0);
        let measured = page.revision();
        assert_ne!(measured, first);
        // The same height measured again changes nothing.
        page.set_measured_height(2, 640.0);
        assert_eq!(page.revision(), measured);
        page.set_padding(40.0, 300.0);
        assert_ne!(page.revision(), measured);
        // Another page never shares a revision.
        assert_ne!(MultibufferState::new([]).revision(), first);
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

    #[test]
    fn scrolling_by_a_distance_moves_the_page_and_stops_at_both_ends() {
        let mut page = page();
        page.set_viewport(100.0, 600.0);
        page.scroll_by(250.0);
        assert_eq!(page.scroll_top(), 350.0);
        page.scroll_by(-1000.0);
        assert_eq!(page.scroll_top(), 0.0);
        page.scroll_by(1.0e9);
        assert_eq!(page.scroll_top(), 4400.0);
    }

    #[test]
    fn the_anchor_is_the_first_scene_on_screen_and_the_distance_into_it() {
        let mut page = page();
        page.set_padding(40.0, 40.0);
        page.set_viewport(0.0, 600.0);
        assert_eq!(page.anchor(), Some((0, -40.0)));
        page.set_viewport(1640.0, 600.0);
        assert_eq!(page.anchor(), Some((3, 100.0)));
        assert_eq!(MultibufferState::new([]).anchor(), None);
    }

    #[test]
    fn restoring_the_anchor_after_the_scenes_changed_height_keeps_the_same_place() {
        let mut page = page();
        page.set_padding(40.0, 40.0);
        page.set_viewport(1640.0, 600.0);
        let (slot, distance) = page.anchor().unwrap();
        page.reset_to_estimates(std::iter::repeat_n(300.0, 10));
        page.restore_anchor(slot, distance);
        assert_eq!(page.scroll_top(), 40.0 + 3.0 * 300.0 + 100.0);
        assert_eq!(page.anchor(), Some((3, 100.0)));
    }

    #[test]
    fn padding_moves_every_scene_down_and_makes_the_page_taller() {
        let mut page = page();
        page.set_padding(40.0, 40.0);
        assert_eq!(page.total_height(), 5080.0);
        assert_eq!(page.offset(0), 40.0);
        assert_eq!(page.offset(3), 1540.0);
        assert_eq!(page.height(3), 500.0);
    }

    #[test]
    fn with_padding_the_page_scrolls_until_the_space_after_the_last_scene_shows() {
        let mut page = page();
        page.set_padding(40.0, 40.0);
        page.set_viewport(99_999.0, 600.0);
        assert_eq!(page.scroll_top(), 5080.0 - 600.0);
        page.set_viewport(-50.0, 600.0);
        assert_eq!(page.scroll_top(), 0.0);
    }

    #[test]
    fn with_padding_the_ranges_are_found_below_the_top_space() {
        let mut page = page();
        page.set_padding(40.0, 40.0);
        page.set_viewport(0.0, 600.0);
        // Scene 0 spans 40 to 540, scene 1 540 to 1040: both touch 0 to 600.
        assert_eq!(page.visible_range(), 0..2);
        // The first scene starts 40 px down, so 540 is still in it.
        page.set_viewport(0.0, 500.0);
        assert_eq!(page.visible_range(), 0..1);
        page.set_viewport(540.0, 100.0);
        assert_eq!(page.visible_range(), 1..2);
        // Scene 9 spans 4540 to 5040; the last 40 px are padding.
        page.set_viewport(99_999.0, 600.0);
        assert_eq!(page.visible_range(), 8..10);
        assert_eq!(page.materialize_range(), 7..10);
    }

    #[test]
    fn a_viewport_that_only_shows_the_top_space_shows_no_scene() {
        let mut page = page();
        page.set_padding(40.0, 40.0);
        page.set_viewport(0.0, 30.0);
        assert_eq!(page.visible_range(), 0..0);
    }

    #[test]
    fn with_padding_a_measurement_above_the_viewport_still_keeps_what_is_seen() {
        let mut page = page();
        page.set_padding(40.0, 40.0);
        page.set_viewport(2140.0, 600.0);
        let seen = page.offset(4) - page.scroll_top();
        let scroll = page.set_measured_height(1, 650.0);
        assert_eq!(page.offset(4) - scroll, seen);
        // A change inside the first visible scene leaves the position.
        let first = page.visible_range().start;
        let scroll_before = page.scroll_top();
        assert_eq!(page.set_measured_height(first, 700.0), scroll_before);
    }

    #[test]
    fn resetting_goes_back_to_the_estimates_and_forgets_every_measurement() {
        let mut page = page();
        page.set_padding(40.0, 40.0);
        page.set_viewport(2140.0, 600.0);
        page.set_measured_height(1, 650.0);
        page.set_measured_height(4, 100.0);
        assert!(page.slots()[1].measured && page.slots()[4].measured);
        page.reset_to_estimates(std::iter::repeat_n(100.0, 10));
        assert!(page.slots().iter().all(|slot| !slot.measured));
        assert_eq!(page.total_height(), 1080.0);
        assert_eq!(page.height(1), 100.0);
        // The old position is past the shorter page, so it is brought back.
        assert_eq!(page.scroll_top(), 1080.0 - 600.0);
    }

    #[test]
    #[should_panic(expected = "one estimate for every scene")]
    fn resetting_needs_an_estimate_for_every_scene() {
        let mut page = page();
        page.reset_to_estimates([300.0]);
    }
}
