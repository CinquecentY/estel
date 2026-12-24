//! Heights of the scenes on one page, with the offset of each, in logarithmic
//! time. A Fenwick tree holds the running sums.

/// Heights in pixels. A height is never negative.
#[derive(Debug, Clone, Default)]
pub struct HeightMap {
    heights: Vec<f64>,
    /// 1-based Fenwick tree over `heights`.
    tree: Vec<f64>,
}

fn clean(height: f64) -> f64 {
    if height.is_finite() {
        height.max(0.0)
    } else {
        0.0
    }
}

impl HeightMap {
    pub fn new(heights: impl IntoIterator<Item = f64>) -> Self {
        let heights: Vec<f64> = heights.into_iter().map(clean).collect();
        let count = heights.len();
        let mut tree = vec![0.0; count + 1];
        for (at, height) in heights.iter().enumerate() {
            tree[at + 1] += height;
            let parent = at + 1 + (at + 1).isolate_lowest_one();
            if parent <= count {
                let carried = tree[at + 1];
                tree[parent] += carried;
            }
        }
        Self { heights, tree }
    }

    pub fn len(&self) -> usize {
        self.heights.len()
    }

    pub fn is_empty(&self) -> bool {
        self.heights.is_empty()
    }

    /// The height of `slot`. `slot` must be less than `len()`.
    pub fn height(&self, slot: usize) -> f64 {
        self.heights[slot]
    }

    /// Changes one height. `slot` must be less than `len()`.
    pub fn set_height(&mut self, slot: usize, height: f64) {
        let height = clean(height);
        let change = height - self.heights[slot];
        self.heights[slot] = height;
        let mut at = slot + 1;
        while at < self.tree.len() {
            self.tree[at] += change;
            at += at.isolate_lowest_one();
        }
    }

    /// The distance from the top of the page to the top of `slot`; for
    /// `slot == len()` it is the total height. `slot` must be at most `len()`.
    pub fn offset(&self, slot: usize) -> f64 {
        assert!(slot <= self.len(), "slot {slot} is past the end");
        let mut sum = 0.0;
        let mut at = slot;
        while at > 0 {
            sum += self.tree[at];
            at -= at.isolate_lowest_one();
        }
        sum
    }

    pub fn total(&self) -> f64 {
        self.offset(self.len())
    }

    /// The slot that holds the vertical position `y`. A position above the top
    /// gives the first slot and one at or below the bottom gives the last.
    /// `None` only for an empty map.
    pub fn slot_at(&self, y: f64) -> Option<usize> {
        let count = self.len();
        if count == 0 {
            return None;
        }
        let mut position = 0;
        let mut rest = y;
        let mut step = 1 << count.ilog2();
        while step > 0 {
            let next = position + step;
            if next <= count && self.tree[next] <= rest {
                position = next;
                rest -= self.tree[next];
            }
            step >>= 1;
        }
        Some(position.min(count - 1))
    }
}

#[cfg(test)]
mod tests {
    use super::HeightMap;

    fn plain_offsets(heights: &[f64]) -> Vec<f64> {
        let mut sum = 0.0;
        let mut out = vec![0.0];
        for height in heights {
            sum += height;
            out.push(sum);
        }
        out
    }

    #[test]
    fn offsets_and_total_are_running_sums() {
        let heights = [10.0, 20.0, 30.0, 40.0, 50.0];
        let map = HeightMap::new(heights);
        for (slot, expected) in plain_offsets(&heights).iter().enumerate() {
            assert_eq!(map.offset(slot), *expected);
        }
        assert_eq!(map.total(), 150.0);
    }

    #[test]
    fn a_changed_height_moves_every_later_offset_and_the_total() {
        let mut map = HeightMap::new([10.0, 20.0, 30.0]);
        map.set_height(1, 50.0);
        assert_eq!(map.height(1), 50.0);
        assert_eq!(map.offset(1), 10.0);
        assert_eq!(map.offset(2), 60.0);
        assert_eq!(map.total(), 90.0);
    }

    #[test]
    fn a_position_finds_the_slot_that_holds_it() {
        let map = HeightMap::new([10.0, 20.0, 30.0]);
        assert_eq!(map.slot_at(0.0), Some(0));
        assert_eq!(map.slot_at(9.9), Some(0));
        assert_eq!(map.slot_at(10.0), Some(1));
        assert_eq!(map.slot_at(29.9), Some(1));
        assert_eq!(map.slot_at(30.0), Some(2));
        assert_eq!(map.slot_at(59.9), Some(2));
    }

    #[test]
    fn positions_outside_the_page_give_the_first_and_last_slot() {
        let map = HeightMap::new([10.0, 20.0, 30.0]);
        assert_eq!(map.slot_at(-5.0), Some(0));
        assert_eq!(map.slot_at(60.0), Some(2));
        assert_eq!(map.slot_at(1.0e9), Some(2));
    }

    #[test]
    fn an_empty_map_has_no_slot_and_no_height() {
        let map = HeightMap::new([]);
        assert!(map.is_empty());
        assert_eq!(map.total(), 0.0);
        assert_eq!(map.slot_at(0.0), None);
    }

    #[test]
    fn a_slot_with_no_height_is_never_found_before_one_that_has_height() {
        let map = HeightMap::new([0.0, 10.0, 0.0, 10.0]);
        assert_eq!(map.slot_at(0.0), Some(1));
        assert_eq!(map.slot_at(10.0), Some(3));
    }

    #[test]
    fn a_negative_or_broken_height_counts_as_zero() {
        let mut map = HeightMap::new([-4.0, f64::NAN, 10.0]);
        assert_eq!(map.total(), 10.0);
        map.set_height(2, f64::INFINITY);
        assert_eq!(map.total(), 0.0);
    }

    #[test]
    fn a_page_of_ten_thousand_scenes_matches_a_plain_sum() {
        let heights: Vec<f64> = (0..10_000).map(|n| 20.0 + f64::from(n % 37)).collect();
        let mut map = HeightMap::new(heights.clone());
        let mut expected = heights;
        for (slot, height) in [(0, 5.0), (4_999, 900.0), (9_999, 1.0), (1234, 77.0)] {
            map.set_height(slot, height);
            expected[slot] = height;
        }
        let offsets = plain_offsets(&expected);
        for slot in [0, 1, 17, 1234, 1235, 4_999, 5_000, 9_998, 9_999, 10_000] {
            assert!(
                (map.offset(slot) - offsets[slot]).abs() < 1e-6,
                "slot {slot}"
            );
        }
        for y in [0.0, 3.0, 5.0, 6.0, 123_456.0, 400_000.0, 999_999.0] {
            let found = map.slot_at(y).unwrap();
            let last = expected.len() - 1;
            if y < offsets[expected.len()] {
                assert!(
                    offsets[found] <= y && (found == last || y < offsets[found + 1]),
                    "y {y}"
                );
            }
        }
    }
}
