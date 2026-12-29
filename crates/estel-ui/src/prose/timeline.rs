//! The story timeline: a 16 px rail at the right edge of a page with a tick
//! where each scene starts, a pip for each marker in its kind's colour, and a
//! thumb for what the page shows. A click jumps there, the thumb drags and
//! the wheel scrolls the page. Hidden, it gives way to a thin scrollbar.
//!
//! The rail is drawn from the page's height map and from each scene's
//! markers, which are found once per version of the scene.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use estel_core::marker::markers_in;
use estel_workspace::{DocId, WorkspaceSession};
use gpui_kit::base::ScrollbarHandle;
use gpui_kit::{Bounds, Pixels, Point, Size, point, px, size};

use super::view::ProseView;

/// The rail's width.
pub const TIMELINE: f32 = 16.0;
/// The thumb: its least height, the room on each side of it and how much of
/// the muted ink it takes.
pub const THUMB_MIN: f32 = 24.0;
pub const THUMB_INSET: f32 = 1.0;
pub const THUMB_ALPHA: f32 = 0.22;
/// A tick is long where a chapter starts.
pub const TICK_LONG: f32 = 10.0;
pub const TICK_SHORT: f32 = 6.0;
/// A pip.
pub const PIP_WIDTH: f32 = 8.0;
pub const PIP_HEIGHT: f32 = 3.0;
/// The whole of the thumb's travel, and one pixel row of the rail.
const WHOLE: f64 = 1.0;
const ROW: f32 = 1.0;

/// Where the thumb stands on a rail `rail` high, from its top, and how high
/// it is, for a page `total` high whose view, `view` high, begins `top`
/// below the page's top. A page that fits its view has a thumb as high as
/// the rail.
pub fn thumb(total: f64, view: f64, top: f64, rail: f32) -> (f32, f32) {
    if total <= view || total <= 0.0 {
        return (0.0, rail);
    }
    let height = ((view / total) as f32 * rail).max(THUMB_MIN).min(rail);
    let travel = rail - height;
    let share = (top / (total - view)).clamp(0.0, WHOLE) as f32;
    (share * travel, height)
}

/// Where the view's top goes for the thumb's top at `thumb_top`: the
/// inverse of [`thumb`].
pub fn top_for(thumb_top: f32, total: f64, view: f64, rail: f32) -> f64 {
    let (_, height) = thumb(total, view, 0.0, rail);
    let travel = rail - height;
    if travel <= 0.0 || total <= view {
        return 0.0;
    }
    let share = f64::from(thumb_top / travel).clamp(0.0, WHOLE);
    share * (total - view)
}

/// What the rail shows besides its thumb, each mark on a whole pixel row.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Marks {
    /// The row of each tick and whether a chapter starts there.
    pub ticks: Vec<(f32, bool)>,
    /// The row of each pip and its marker's kind.
    pub pips: Vec<(f32, usize)>,
}

/// One scene of the page as the rail needs it: where it starts on the
/// page, how high it is, whether a chapter starts with it, and where its
/// markers are, as shares of its text.
pub struct SceneMarks<'a> {
    pub offset: f64,
    pub height: f64,
    pub chapter: bool,
    pub markers: &'a [(f32, usize)],
}

/// The marks of `scenes` on a rail `rail` high for a page `total` high.
/// Marks that fall on one pixel row are drawn once.
pub fn marks(scenes: &[SceneMarks], total: f64, rail: f32) -> Marks {
    let mut out = Marks::default();
    if total <= 0.0 || rail <= 0.0 {
        return out;
    }
    let row = |y: f64| {
        ((y / total) as f32 * rail)
            .floor()
            .clamp(0.0, (rail - ROW).max(0.0))
    };
    for scene in scenes {
        let at = row(scene.offset);
        match out.ticks.last_mut() {
            Some((last, long)) if *last == at => *long |= scene.chapter,
            _ => out.ticks.push((at, scene.chapter)),
        }
        for &(share, kind) in scene.markers {
            let at = row(scene.offset + f64::from(share) * scene.height);
            if !out.pips.contains(&(at, kind)) {
                out.pips.push((at, kind));
            }
        }
    }
    out
}

/// Where the markers of a scene are, as shares of its text, with their
/// kinds. Escaped markers are plain text and have none.
pub fn marker_shares(doc: &estel_core::SceneDoc) -> Vec<(f32, usize)> {
    let total: usize = doc.blocks.iter().map(|block| block.text().len() + 1).sum();
    if total == 0 {
        return Vec::new();
    }
    let mut shares = Vec::new();
    let mut before = 0;
    for block in &doc.blocks {
        let text = block.text();
        if text.contains('[') {
            for marker in markers_in(text) {
                if !block.escaped().contains(&marker.range.start) {
                    shares.push((
                        (before + marker.range.start) as f32 / total as f32,
                        marker.kind,
                    ));
                }
            }
        }
        before += text.len() + 1;
    }
    shares
}

/// The markers of one scene, as [`marker_shares`] gives them.
type Shares = Rc<Vec<(f32, usize)>>;

/// What a page's rail keeps between frames: each scene's markers by its
/// version, and the marks of the last frame with what they were made from.
#[derive(Default)]
pub struct TimelineCache {
    docs: HashMap<DocId, (u64, Shares)>,
    made: Option<(u64, Rc<Marks>)>,
}

impl TimelineCache {
    /// The marks of `page` on a rail `rail` high.
    pub fn marks(&mut self, page: &ProseView, session: &WorkspaceSession, rail: f32) -> Rc<Marks> {
        let state = page.page();
        let store = session.store();
        let mut hasher = std::hash::DefaultHasher::new();
        state.slots().len().hash(&mut hasher);
        state.total_height().to_bits().hash(&mut hasher);
        rail.to_bits().hash(&mut hasher);
        session.outline_stamp().hash(&mut hasher);
        for slot in state.slots() {
            slot.doc.hash(&mut hasher);
            store
                .get(slot.doc)
                .map_or(0, |open| open.version)
                .hash(&mut hasher);
        }
        let key = hasher.finish();
        if let Some((made, marks)) = &self.made
            && *made == key
        {
            return marks.clone();
        }
        let outline = session.outline();
        let mut held_by = None;
        let mut shares = Vec::with_capacity(state.slots().len());
        for (index, slot) in state.slots().iter().enumerate() {
            let Some(open) = store.get(slot.doc) else {
                continue;
            };
            let markers = match self.docs.get(&slot.doc) {
                Some((version, markers)) if *version == open.version => markers.clone(),
                _ => {
                    let markers = Rc::new(marker_shares(&open.doc));
                    self.docs.insert(slot.doc, (open.version, markers.clone()));
                    markers
                }
            };
            let parent = open
                .scene_id
                .as_deref()
                .and_then(|id| outline.parent_of(id))
                .cloned()
                .flatten();
            let chapter = parent.is_some() && (index == 0 || held_by != parent);
            held_by = parent;
            shares.push((state.offset(index), state.height(index), chapter, markers));
        }
        let scenes: Vec<SceneMarks> = shares
            .iter()
            .map(|(offset, height, chapter, markers)| SceneMarks {
                offset: *offset,
                height: *height,
                chapter: *chapter,
                markers: markers.as_slice(),
            })
            .collect();
        let marks = Rc::new(marks(&scenes, state.total_height(), rail));
        self.made = Some((key, marks.clone()));
        marks
    }
}

/// The scroll of a page as the thin scrollbar reads and sets it. The window
/// fills it in from the page every frame and hands a new place back to the
/// page.
#[derive(Clone, Default)]
pub struct PageScroll(Rc<RefCell<Shared>>);

#[derive(Default)]
struct Shared {
    bounds: Bounds<Pixels>,
    top: f64,
    total: f64,
    wanted: Option<f64>,
}

impl PageScroll {
    /// What the page shows now, in the window at `bounds`.
    pub fn sync(&self, bounds: Bounds<Pixels>, top: f64, total: f64) {
        let mut shared = self.0.borrow_mut();
        shared.bounds = bounds;
        shared.top = top;
        shared.total = total;
    }

    /// The place the scrollbar moved the page to since the last frame.
    pub fn take_wanted(&self) -> Option<f64> {
        self.0.borrow_mut().wanted.take()
    }
}

impl ScrollbarHandle for PageScroll {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.0.borrow().bounds
    }

    fn offset(&self) -> Point<Pixels> {
        point(Pixels::ZERO, -px(self.0.borrow().top as f32))
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        let mut shared = self.0.borrow_mut();
        let top = f64::from(-f32::from(offset.y)).max(0.0);
        shared.top = top;
        shared.wanted = Some(top);
    }

    fn content_size(&self) -> Size<Pixels> {
        let shared = self.0.borrow();
        size(shared.bounds.size.width, px(shared.total as f32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumb_shows_the_view_and_never_gets_smaller_than_its_least() {
        assert_eq!(thumb(1000.0, 250.0, 0.0, 400.0), (0.0, 100.0));
        assert_eq!(thumb(1000.0, 250.0, 750.0, 400.0), (300.0, 100.0));
        assert_eq!(thumb(1000.0, 250.0, 375.0, 400.0), (150.0, 100.0));
        // A long story: the thumb keeps its least height.
        assert_eq!(thumb(5_000_000.0, 800.0, 0.0, 800.0).1, THUMB_MIN);
        // A short page: one thumb the rail's height.
        assert_eq!(thumb(200.0, 800.0, 0.0, 800.0), (0.0, 800.0));
    }

    #[test]
    fn a_thumb_place_gives_back_the_view_it_shows() {
        for top in [0.0, 120.0, 375.0, 750.0] {
            let (at, _) = thumb(1000.0, 250.0, top, 400.0);
            assert!(
                (top_for(at, 1000.0, 250.0, 400.0) - top).abs() < 1e-3,
                "{top}"
            );
        }
        assert_eq!(top_for(-20.0, 1000.0, 250.0, 400.0), 0.0);
        assert_eq!(top_for(900.0, 1000.0, 250.0, 400.0), 750.0);
        assert_eq!(top_for(50.0, 200.0, 800.0, 400.0), 0.0);
    }

    #[test]
    fn marks_on_one_pixel_row_are_drawn_once() {
        let none: [(f32, usize); 0] = [];
        let some = [(0.5, 0), (0.5, 0), (0.5, 1)];
        let scenes = [
            SceneMarks {
                offset: 0.0,
                height: 100.0,
                chapter: true,
                markers: &some,
            },
            SceneMarks {
                offset: 100.0,
                height: 0.1,
                chapter: false,
                markers: &none,
            },
            SceneMarks {
                offset: 100.1,
                height: 99.9,
                chapter: true,
                markers: &none,
            },
        ];
        let marks = marks(&scenes, 200.0, 100.0);
        assert_eq!(marks.ticks, vec![(0.0, true), (50.0, true)]);
        assert_eq!(marks.pips, vec![(25.0, 0), (25.0, 1)]);
    }

    #[test]
    fn a_marker_stands_at_its_share_of_the_scene_and_an_escaped_one_not_at_all() {
        let doc =
            estel_core::SceneDoc::parse("One [TODO] two.\n\n\\[TODO] three [RETCON: x]\n").unwrap();
        let shares = marker_shares(&doc);
        assert_eq!(shares.len(), 2);
        assert_eq!(shares[0].1, 0);
        assert_eq!(shares[1].1, 1);
        assert!(shares[0].0 > 0.0 && shares[0].0 < shares[1].0 && shares[1].0 < 1.0);
    }
}
