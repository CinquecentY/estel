//! The strip as it is laid out: where it stands, what it moves, and where
//! the focus rings of its controls stand.

use estel_ui::kit::ring::{self, Reach};
use estel_ui::page_bars::find_strip::{STOP_RING, TOGGLE_RING};
use estel_ui::settings_window::form::SEGMENT_RING;
use gpui_kit::TestAppContext;

use super::*;

type Rect = (f32, f32, f32, f32);

fn bounds(cx: &mut TestAppContext, win: &Win, id: impl Into<gpui_kit::ElementId>) -> Rect {
    let id = id.into();
    with(cx, win, |window, _| {
        let b = window.find(id).bounds();
        (
            f32::from(b.origin.x),
            f32::from(b.origin.y),
            f32::from(b.size.width),
            f32::from(b.size.height),
        )
    })
}

/// Whether two rectangles share any area.
fn meet(a: Rect, b: Rect) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// Whether `inner` lies wholly inside `outer`.
fn inside(inner: Rect, outer: Rect) -> bool {
    inner.0 >= outer.0
        && inner.1 >= outer.1
        && inner.0 + inner.2 <= outer.0 + outer.2
        && inner.1 + inner.3 <= outer.1 + outer.3
}

/// What is wrong with the ring of the part `at` of `parts` standing as
/// `reach` says: it must meet no other part and stay inside `room`.
fn ring_faults(
    name: &str,
    parts: &[(String, Rect)],
    at: usize,
    reach: Reach,
    room: Rect,
) -> Vec<String> {
    let (id, part) = &parts[at];
    let ring = ring::bounds(reach, *part);
    let mut faults = Vec::new();
    for (other, rect) in parts.iter().enumerate() {
        if other != at && meet(ring, rect.1) {
            faults.push(format!("{name}: the ring of {id} lies on {}", rect.0));
        }
    }
    if !inside(ring, room) {
        faults.push(format!("{name}: the ring of {id} {ring:?} leaves {room:?}"));
    }
    faults
}

#[gpui_kit::test]
async fn the_strip_stands_under_the_bar_and_the_page_moves_down_by_its_height_and_back(
    cx: &mut TestAppContext,
) {
    let win = open(cx, MANUSCRIPT_THEN_SCENE).await;
    focus_page(cx, &win);
    let body = bounds(cx, &win, "prose-editor");
    let place = page(cx, &win).read_with(cx, |page, cx| page.page_state(cx));
    press(cx, &win, "ctrl-f");
    let strip = bounds(cx, &win, "find-strip");
    let pane = bounds(cx, &win, "pane");
    // Tab strip 34, breadcrumb 26, bar 30.
    assert_eq!(strip.1 - pane.1, 90.0);
    assert_eq!(strip.3, 32.0);
    assert_eq!(bounds(cx, &win, "find-field").2, 380.0);
    let moved = bounds(cx, &win, "prose-editor");
    assert_eq!(moved.1 - body.1, 32.0, "the page moves down by the strip");
    let during = page(cx, &win).read_with(cx, |page, cx| page.page_state(cx));
    assert_eq!(during, place, "the page keeps its place");
    press(cx, &win, "escape");
    assert_eq!(bounds(cx, &win, "prose-editor"), body, "and comes back");
    let after = page(cx, &win).read_with(cx, |page, cx| page.page_state(cx));
    assert_eq!(after, place);
}

/// The strip's own controls stand at least 4 px apart, so each ring outside
/// ends clear of the next one and inside the strip.
#[gpui_kit::test]
async fn each_ring_of_the_strip_s_separate_controls_keeps_clear_of_its_neighbours(
    cx: &mut TestAppContext,
) {
    let win = open(cx, MANUSCRIPT_THEN_SCENE).await;
    focus_page(cx, &win);
    press(cx, &win, "ctrl-f");
    type_in(cx, &win, "alpha");
    settle(cx, &win);
    let ids = [
        "find-field",
        "find-previous",
        "find-next",
        "find-matchcase",
        "find-wholeword",
        "find-regex",
        "find-sceneonly",
        "find-close",
    ];
    let parts: Vec<(String, Rect)> = ids
        .iter()
        .map(|id| (id.to_string(), bounds(cx, &win, *id)))
        .collect();
    let strip = bounds(cx, &win, "find-strip");
    let mut faults = Vec::new();
    for at in [1, 2, 6, 7] {
        faults.extend(ring_faults("strip", &parts, at, STOP_RING, strip));
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
    let reach = ring::WIDTH + ring::GAP;
    assert_eq!(reach, 3.0);
    for pair in [(0, 1), (1, 2), (2, 3), (5, 6), (6, 7)] {
        let (a, b) = (parts[pair.0].1, parts[pair.1].1);
        assert!(
            b.0 - (a.0 + a.2) > reach,
            "{} to {}",
            parts[pair.0].0,
            parts[pair.1].0
        );
    }
}

/// In every group of parts joined in one frame, the focused part's ring
/// lies inside that part: on no neighbour and inside the frame, whichever
/// part is chosen.
#[gpui_kit::test]
async fn the_ring_of_a_joined_part_stays_inside_it_whichever_part_is_chosen(
    cx: &mut TestAppContext,
) {
    let win = open(cx, MANUSCRIPT_THEN_SCENE).await;
    focus_page(cx, &win);
    press(cx, &win, "ctrl-f");
    let mut faults = Vec::new();
    let toggles = ["find-matchcase", "find-wholeword", "find-regex"];
    for chosen in toggles {
        click(cx, &win, chosen);
        let parts: Vec<(String, Rect)> = toggles
            .iter()
            .map(|id| (id.to_string(), bounds(cx, &win, *id)))
            .collect();
        for at in 0..parts.len() {
            let own = parts[at].1;
            faults.extend(ring_faults(
                &format!("toggles, {chosen} on"),
                &parts,
                at,
                TOGGLE_RING,
                own,
            ));
        }
        click(cx, &win, chosen);
    }
    press(cx, &win, "escape");
    press(cx, &win, "ctrl-,");
    let groups: [(&str, &[&str], Option<&str>); 2] = [
        (
            "settings-scope",
            &["settings-scope-global", "settings-scope-story"],
            None,
        ),
        (
            "settings-toolbar",
            &[
                "settings-toolbar-bar",
                "settings-toolbar-bubble",
                "settings-toolbar-off",
            ],
            Some("settings-category-editor"),
        ),
    ];
    for (frame, ids, category) in groups {
        if let Some(category) = category {
            click(cx, &win, category);
        }
        for chosen in ids {
            click(cx, &win, *chosen);
            let parts: Vec<(String, Rect)> = ids
                .iter()
                .map(|id| (id.to_string(), bounds(cx, &win, *id)))
                .collect();
            // The frame's 1 px border is no room for a ring either.
            let outer = bounds(cx, &win, frame);
            let room = (outer.0 + 1.0, outer.1 + 1.0, outer.2 - 2.0, outer.3 - 2.0);
            for at in 0..parts.len() {
                let own = parts[at].1;
                let name = format!("{frame}, {chosen} chosen");
                faults.extend(ring_faults(&name, &parts, at, SEGMENT_RING, own));
                faults.extend(ring_faults(&name, &parts, at, SEGMENT_RING, room));
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}
