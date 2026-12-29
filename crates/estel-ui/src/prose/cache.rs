//! Laid-out blocks, kept while they are on or near the screen.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use estel_core::BlockId;
use estel_workspace::DocId;

use super::layout::BlockLayout;
use super::opening::{OpeningsKey, OpeningsLayout, SharedOpenings};

/// What a laid-out block depends on. Two blocks with the same key look the
/// same: the revision names the content, the width is the column, and the
/// typography hash stands for the typography table, the paragraph style and
/// the theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LayoutKey {
    /// Block ids are only unique inside one scene, so the scene is part of
    /// the key.
    pub doc: DocId,
    pub block: BlockId,
    pub rev: u64,
    /// The column width as the bits of the number.
    pub width: u32,
    pub typography_hash: u64,
    /// Whether the block's rows are laid out lifted, for the notes of its
    /// pins: true only for a block that holds a pin, and only while the page
    /// lifts its rows. Every other block keeps one entry whatever the page does.
    pub markers_expanded: bool,
    /// The byte of the block's text where the marker that is being edited
    /// starts, when one is: the block shows its source and not a pin.
    pub editing: Option<usize>,
}

/// All of the lift of a lifted row.
pub(super) const WHOLE_LIFT: f32 = 1.0;

/// Laid-out blocks by key. After every frame it keeps only what that frame
/// used, so what it holds follows the window and not the length of the
/// story.
pub struct LayoutCache {
    entries: HashMap<LayoutKey, Rc<BlockLayout>>,
    used: HashSet<LayoutKey>,
    /// Laid-out openings, kept the same way.
    openings: HashMap<OpeningsKey, SharedOpenings>,
    openings_used: HashSet<OpeningsKey>,
    made: usize,
    /// How much of its lift a lifted row has while the lift slides, from 0
    /// to 1. The layouts kept are the fully lifted ones; the places of the
    /// rows are taken from them at this scale.
    lift_scale: f32,
}

impl Default for LayoutCache {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            used: HashSet::new(),
            openings: HashMap::new(),
            openings_used: HashSet::new(),
            made: 0,
            lift_scale: WHOLE_LIFT,
        }
    }
}

impl LayoutCache {
    /// Sets how much of their lift the lifted rows have.
    pub fn set_lift_scale(&mut self, scale: f32) {
        self.lift_scale = scale;
    }

    /// How much of their lift the lifted rows have.
    pub fn lift_scale(&self) -> f32 {
        self.lift_scale
    }

    /// The layout for `key`, made by `make` the first time it is asked for.
    pub fn get_or_layout(
        &mut self,
        key: LayoutKey,
        make: impl FnOnce() -> BlockLayout,
    ) -> Rc<BlockLayout> {
        self.used.insert(key);
        if let Some(found) = self.entries.get(&key) {
            return found.clone();
        }
        self.made += 1;
        let laid = Rc::new(make());
        self.entries.insert(key, laid.clone());
        laid
    }

    /// The openings for `key`, laid out by `make` the first time.
    pub fn get_or_lay_out_openings(
        &mut self,
        key: OpeningsKey,
        make: impl FnOnce() -> OpeningsLayout,
    ) -> SharedOpenings {
        if let Some(found) = self.openings.get(&key) {
            let found = found.clone();
            self.openings_used.insert(key);
            return found;
        }
        let laid = Rc::new(make());
        self.openings.insert(key.clone(), laid.clone());
        self.openings_used.insert(key);
        laid
    }

    /// How many layouts were made since the cache began, whether or not they
    /// are still kept.
    pub fn made(&self) -> usize {
        self.made
    }

    /// Drops every layout the frame that just ended did not ask for.
    pub fn finish_frame(&mut self) {
        let used = std::mem::take(&mut self.used);
        self.entries.retain(|key, _| used.contains(key));
        let used = std::mem::take(&mut self.openings_used);
        self.openings.retain(|key, _| used.contains(key));
    }

    /// The layouts held, in no order.
    pub fn layouts(&self) -> Vec<Rc<BlockLayout>> {
        self.entries.values().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use estel_core::BlockId;
    use estel_workspace::DocumentStore;

    use super::{LayoutCache, LayoutKey};
    use crate::prose::layout::{BlockLayout, RowKind};

    fn empty_layout() -> BlockLayout {
        BlockLayout {
            kind: RowKind::Paragraph,
            rows: Vec::new(),
            content_height: 0.0,
            margin_top: 0.0,
            margin_bottom: 0.0,
            marker: None,
            rule: false,
        }
    }

    fn key() -> LayoutKey {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.md");
        std::fs::write(&path, "Text.\n").unwrap();
        let doc = DocumentStore::new().open(&path).unwrap();
        LayoutKey {
            doc,
            block: BlockId(0),
            rev: 0,
            width: 700.0_f32.to_bits(),
            typography_hash: 1,
            markers_expanded: false,
            editing: None,
        }
    }

    fn ask(cache: &mut LayoutCache, key: LayoutKey) -> bool {
        let made = Cell::new(false);
        cache.get_or_layout(key, || {
            made.set(true);
            empty_layout()
        });
        made.get()
    }

    #[test]
    fn the_same_key_is_made_once() {
        let mut cache = LayoutCache::default();
        let key = key();
        assert!(ask(&mut cache, key));
        assert!(!ask(&mut cache, key));
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn a_changed_revision_width_hash_or_flag_is_a_new_entry() {
        let mut cache = LayoutCache::default();
        let base = key();
        assert!(ask(&mut cache, base));
        for changed in [
            LayoutKey { rev: 1, ..base },
            LayoutKey {
                width: 701.0_f32.to_bits(),
                ..base
            },
            LayoutKey {
                typography_hash: 2,
                ..base
            },
            LayoutKey {
                markers_expanded: true,
                ..base
            },
            LayoutKey {
                editing: Some(3),
                ..base
            },
            LayoutKey {
                block: BlockId(1),
                ..base
            },
        ] {
            assert!(ask(&mut cache, changed), "{changed:?}");
        }
        assert_eq!(cache.len(), 7);
    }

    #[test]
    fn a_frame_keeps_only_what_it_asked_for() {
        let mut cache = LayoutCache::default();
        let (one, two) = (key(), LayoutKey { rev: 5, ..key() });
        ask(&mut cache, one);
        ask(&mut cache, two);
        cache.finish_frame();
        assert_eq!(cache.len(), 2);
        // The next frame needs only the second.
        ask(&mut cache, two);
        cache.finish_frame();
        assert_eq!(cache.len(), 1);
        assert!(!ask(&mut cache, two));
        assert!(ask(&mut cache, one), "the dropped one is made again");
    }
}
