//! The strip as it is laid out: where it stands, what it moves, and where
//! the focus rings of its controls are drawn.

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

/// The ring as drawn, if a control shows one.
fn drawn_ring(cx: &mut TestAppContext, win: &Win) -> Option<Rect> {
    with(cx, win, |window, _| {
        let b = window.try_find("focus-ring-edge")?.bounds();
        Some((
            f32::from(b.origin.x),
            f32::from(b.origin.y),
            f32::from(b.size.width),
            f32::from(b.size.height),
        ))
    })
}

/// What one Tab stop showed: its ring as drawn, and the parts and the
/// room round them where they stood then (a panel may scroll to the stop).
struct Seen {
    ring: Option<Rect>,
    parts: Vec<(String, Rect)>,
    room: Rect,
}

/// Presses Tab `presses` times and keeps, for each part of `ids`, what
/// showed while the focus was on it; `room` is the room its ring has.
fn rings_by_tab(
    cx: &mut TestAppContext,
    win: &Win,
    ids: &[&'static str],
    room: &dyn Fn(&mut TestAppContext, &Win, Rect) -> Rect,
    presses: usize,
) -> Vec<Seen> {
    let mut seen: Vec<Seen> = (0..ids.len())
        .map(|_| Seen {
            ring: None,
            parts: Vec::new(),
            room: (0.0, 0.0, 0.0, 0.0),
        })
        .collect();
    for _ in 0..presses {
        press(cx, win, "tab");
        let Some(ring) = drawn_ring(cx, win) else {
            continue;
        };
        let parts = parts_of(cx, win, ids);
        let middle = (ring.0 + ring.2 / 2.0, ring.1 + ring.3 / 2.0, 0.0, 0.0);
        if let Some(at) = parts.iter().position(|(_, r)| inside(middle, *r)) {
            let room = room(cx, win, parts[at].1);
            seen[at] = Seen {
                ring: Some(ring),
                parts,
                room,
            };
        }
    }
    seen
}

/// What is wrong with `ring`, drawn round the part `at` of `parts`: it must
/// meet no other part and stay inside `room`.
fn ring_faults(name: &str, ids: &[&str], at: usize, seen: &Seen) -> Vec<String> {
    let id = ids[at];
    let Some(ring) = seen.ring else {
        return vec![format!("{name}: no ring was drawn round {id}")];
    };
    let (parts, room) = (&seen.parts, seen.room);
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

fn parts_of(cx: &mut TestAppContext, win: &Win, ids: &[&'static str]) -> Vec<(String, Rect)> {
    ids.iter()
        .map(|id| (id.to_string(), bounds(cx, win, *id)))
        .collect()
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

/// Each separate stop, focused by Tab, draws its ring clear of every
/// neighbour and inside its strip: the strip's steps, Scene only and ×, and
/// Close Peek.
#[gpui_kit::test]
async fn each_ring_of_a_separate_stop_as_drawn_keeps_clear_of_its_neighbours(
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
    let strip = |cx: &mut TestAppContext, win: &Win, _| bounds(cx, win, "find-strip");
    let seen = rings_by_tab(cx, &win, &ids, &strip, 7);
    let mut faults = Vec::new();
    for at in [1, 2, 6, 7] {
        faults.extend(ring_faults("strip", &ids, at, &seen[at]));
    }
    press(cx, &win, "escape");
    press(cx, &win, "ctrl-shift-p");
    type_in(cx, &win, "Raw Markdown Peek");
    press(cx, &win, "enter");
    settle(cx, &win);
    let peek_strip = |cx: &mut TestAppContext, win: &Win, _| bounds(cx, win, "peek-strip");
    let seen = rings_by_tab(cx, &win, &["close-peek"], &peek_strip, 2);
    faults.extend(ring_faults("Peek", &["close-peek"], 0, &seen[0]));
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// In every group of parts joined in one frame, each part focused by Tab
/// draws its ring inside itself: on no neighbour and inside the frame,
/// whichever part is chosen.
#[gpui_kit::test]
async fn the_ring_of_a_joined_part_as_drawn_stays_inside_it_whichever_part_is_chosen(
    cx: &mut TestAppContext,
) {
    let win = open(cx, MANUSCRIPT_THEN_SCENE).await;
    focus_page(cx, &win);
    press(cx, &win, "ctrl-f");
    let mut faults = Vec::new();
    let toggles = ["find-matchcase", "find-wholeword", "find-regex"];
    for chosen in toggles {
        click(cx, &win, chosen);
        click(cx, &win, "find-field");
        let own = |_: &mut TestAppContext, _: &Win, part| part;
        let seen = rings_by_tab(cx, &win, &toggles, &own, 7);
        for (at, drawn) in seen.iter().enumerate() {
            let name = format!("toggles, {chosen} on");
            faults.extend(ring_faults(&name, &toggles, at, drawn));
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
            // Inside its own part, which lies inside the frame's border.
            let own = |cx: &mut TestAppContext, win: &Win, part: Rect| {
                let outer = bounds(cx, win, frame);
                let frame = (outer.0 + 1.0, outer.1 + 1.0, outer.2 - 2.0, outer.3 - 2.0);
                assert!(inside(part, frame), "{part:?} leaves {frame:?}");
                part
            };
            let seen = rings_by_tab(cx, &win, ids, &own, 80);
            for (at, drawn) in seen.iter().enumerate() {
                let name = format!("{frame}, {chosen} chosen");
                faults.extend(ring_faults(&name, ids, at, drawn));
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}
