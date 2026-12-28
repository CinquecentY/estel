//! The shell layout: sizes at the designed window sizes, the order in which
//! the docks give way in a narrow window, and when two panes stack.

use estel_workspace::shell::{
    Dock, LEFT_DOCK, Rect, ShellLayout, ShellState, Split, clamp_left_width, solve_shell_layout,
};

const HEIGHT: f32 = 900.0;

fn state(left: Option<f32>, right: Option<f32>, bottom: bool, split: bool) -> ShellState {
    let defaults = ShellState::default();
    ShellState {
        left: Dock {
            open: left.is_some(),
            size: left.unwrap_or(LEFT_DOCK),
        },
        right: Dock {
            open: right.is_some(),
            size: right.unwrap_or(280.0),
        },
        bottom: Dock {
            open: bottom,
            ..defaults.bottom
        },
        split,
    }
}

fn width_of(rect: Option<Rect>) -> f32 {
    rect.map_or(0.0, |rect| rect.width)
}

fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

/// Every drawn region inside the window, no two overlapping, and the widths
/// across the body summing to the window's width.
fn assert_sound(layout: &ShellLayout, width: f32, height: f32) {
    let mut regions = vec![layout.title_bar, layout.rail];
    regions.extend(layout.left_dock);
    regions.extend(layout.right_dock);
    regions.extend(layout.bottom_dock);
    regions.extend(layout.panes.iter().copied());
    for region in &regions {
        assert!(region.width >= 0.0 && region.height >= 0.0, "{region:?}");
        assert!(
            region.x >= 0.0 && region.right() <= width + 0.001,
            "{region:?} in {width}"
        );
        assert!(
            region.y >= 0.0 && region.bottom() <= height + 0.001,
            "{region:?}"
        );
    }
    for (i, a) in regions.iter().enumerate() {
        for b in &regions[i + 1..] {
            assert!(!overlaps(a, b), "{a:?} overlaps {b:?} at {width}");
        }
    }
    let centre: f32 = match layout.split {
        Split::SideBySide => layout.panes.iter().map(|pane| pane.width).sum(),
        _ => layout.panes[0].width,
    };
    let row = layout.rail.width + width_of(layout.left_dock) + centre + width_of(layout.right_dock);
    assert!((row - width).abs() < 0.001, "{row} != {width}: {layout:?}");
}

#[test]
fn a_new_project_shows_the_rail_and_the_left_dock_at_the_designed_sizes() {
    for (width, height) in [(1024.0, 680.0), (1440.0, 900.0), (1920.0, 1080.0)] {
        let layout = solve_shell_layout(width, height, &ShellState::default());
        assert_eq!(layout.title_bar, Rect::new(0.0, 0.0, width, 36.0));
        assert_eq!(layout.rail, Rect::new(0.0, 36.0, 40.0, height - 36.0));
        assert_eq!(
            layout.left_dock,
            Some(Rect::new(40.0, 36.0, 244.0, height - 36.0))
        );
        assert_eq!(layout.right_dock, None);
        assert_eq!(layout.bottom_dock, None);
        assert_eq!(layout.split, Split::Single);
        assert_eq!(
            layout.panes,
            vec![Rect::new(284.0, 36.0, width - 284.0, height - 36.0)]
        );
        assert_sound(&layout, width, height);
    }
}

#[test]
fn a_closed_left_dock_gives_its_width_to_the_page() {
    let layout = solve_shell_layout(1440.0, 900.0, &state(None, None, false, false));
    assert_eq!(layout.left_dock, None);
    assert_eq!(layout.panes[0], Rect::new(40.0, 36.0, 1400.0, 864.0));
}

#[test]
fn a_left_dock_width_is_kept_inside_its_limits() {
    assert_eq!(clamp_left_width(100.0), 180.0);
    assert_eq!(clamp_left_width(500.0), 380.0);
    assert_eq!(clamp_left_width(300.0), 300.0);
    assert_eq!(clamp_left_width(f32::NAN), 244.0);
    let layout = solve_shell_layout(1440.0, 900.0, &state(Some(1000.0), None, false, false));
    assert_eq!(width_of(layout.left_dock), 380.0);
}

#[test]
fn one_pane_hides_the_right_dock_first_then_narrows_the_left_dock() {
    let both = state(Some(244.0), Some(280.0), false, false);
    // 40 + 244 + 280 + 480 = 1044.
    let layout = solve_shell_layout(1044.0, HEIGHT, &both);
    assert_eq!(width_of(layout.right_dock), 280.0);
    assert_eq!(width_of(layout.left_dock), 244.0);
    let layout = solve_shell_layout(1043.0, HEIGHT, &both);
    assert_eq!(layout.right_dock, None);
    assert_eq!(width_of(layout.left_dock), 244.0);
    // Below the smallest window, for the rule's sake: 40 + 244 + 480 = 764.
    assert_eq!(
        width_of(solve_shell_layout(764.0, HEIGHT, &both).left_dock),
        244.0
    );
    assert_eq!(
        width_of(solve_shell_layout(763.0, HEIGHT, &both).left_dock),
        243.0
    );
    assert_eq!(
        width_of(solve_shell_layout(700.0, HEIGHT, &both).left_dock),
        180.0
    );
    assert_eq!(
        width_of(solve_shell_layout(500.0, HEIGHT, &both).left_dock),
        180.0
    );
    for width in [1024.0, 1180.0, 1244.0, 1440.0, 1920.0] {
        let layout = solve_shell_layout(width, HEIGHT, &both);
        assert_eq!(layout.split, Split::Single);
        assert!(layout.panes[0].width >= 480.0);
        assert_sound(&layout, width, HEIGHT);
    }
}

#[test]
fn two_panes_hide_the_right_dock_then_narrow_the_left_dock_then_stack() {
    let both = state(Some(244.0), Some(280.0), false, true);
    let at = |width: f32| solve_shell_layout(width, HEIGHT, &both);
    // 40 + 244 + 280 + 960 = 1524: everything fits side by side.
    assert_eq!(at(1524.0).split, Split::SideBySide);
    assert_eq!(width_of(at(1524.0).right_dock), 280.0);
    assert_eq!(at(1524.0).panes[0].width, 480.0);
    // One pixel less: the right dock goes first.
    assert_eq!(at(1523.0).right_dock, None);
    assert_eq!(width_of(at(1523.0).left_dock), 244.0);
    assert_eq!(at(1523.0).split, Split::SideBySide);
    // 40 + 244 + 960 = 1244: then the left dock narrows.
    assert_eq!(width_of(at(1244.0).left_dock), 244.0);
    assert_eq!(width_of(at(1243.0).left_dock), 243.0);
    assert_eq!(at(1243.0).split, Split::SideBySide);
    // 40 + 180 + 960 = 1180: the left dock at its smallest, still side by side.
    assert_eq!(width_of(at(1180.0).left_dock), 180.0);
    assert_eq!(at(1180.0).split, Split::SideBySide);
    assert!(at(1180.0).panes.iter().all(|pane| pane.width >= 480.0));
    // One pixel less: the panes stack, and a single centre of 480 is
    // protected the same way from the set widths. The left dock is back at
    // its set width; the right dock comes back where it fits (today's rule;
    // the slice that draws the right dock may change that).
    let stacked = at(1179.0);
    assert_eq!(stacked.split, Split::Stacked);
    assert_eq!(width_of(stacked.left_dock), 244.0);
    assert_eq!(width_of(stacked.right_dock), 280.0);
    assert_eq!(stacked.panes[0].width, 1179.0 - 40.0 - 244.0 - 280.0);
    assert_eq!(stacked.panes[0].x, stacked.panes[1].x);
    assert_eq!(stacked.panes[1].y, stacked.panes[0].bottom());
    // At 1044 and below the right dock goes again, for the single centre.
    assert_eq!(width_of(at(1044.0).right_dock), 280.0);
    assert_eq!(at(1043.0).right_dock, None);
    // The smallest window: stacked, left dock at 244, no right dock.
    let smallest = solve_shell_layout(1024.0, 680.0, &both);
    assert_eq!(smallest.split, Split::Stacked);
    assert_eq!(width_of(smallest.left_dock), 244.0);
    assert_eq!(smallest.right_dock, None);
    for width in [1024.0, 1180.0, 1244.0, 1440.0, 1920.0] {
        assert_sound(&at(width), width, HEIGHT);
    }
}

#[test]
fn two_panes_without_a_right_dock_stack_at_the_same_place() {
    let left = state(Some(244.0), None, false, true);
    let at = |width: f32| solve_shell_layout(width, HEIGHT, &left);
    assert_eq!(at(1244.0).split, Split::SideBySide);
    assert_eq!(width_of(at(1200.0).left_dock), 200.0);
    assert_eq!(at(1180.0).split, Split::SideBySide);
    assert_eq!(at(1179.0).split, Split::Stacked);
    assert_eq!(width_of(at(1179.0).left_dock), 244.0);
    let none = state(None, None, false, true);
    assert_eq!(
        solve_shell_layout(1000.0, HEIGHT, &none).split,
        Split::SideBySide
    );
    assert_eq!(
        solve_shell_layout(999.0, HEIGHT, &none).split,
        Split::Stacked
    );
}

#[test]
fn the_bottom_dock_sits_under_the_panes_between_the_side_docks() {
    let open = state(Some(244.0), Some(280.0), true, false);
    let layout = solve_shell_layout(1920.0, 1080.0, &open);
    let bottom = layout.bottom_dock.expect("open");
    assert_eq!(bottom.height, 175.0);
    assert_eq!(bottom.x, layout.panes[0].x);
    assert_eq!(bottom.width, layout.panes[0].width);
    assert_eq!(bottom.y, layout.panes[0].bottom());
    assert_eq!(bottom.bottom(), 1080.0);
    let mut tall = open;
    tall.bottom.size = 2000.0;
    let most = solve_shell_layout(1920.0, 1080.0, &tall)
        .bottom_dock
        .unwrap();
    assert!((most.height - (1080.0 - 36.0) * 0.45).abs() < 0.01);
    tall.bottom.size = 10.0;
    let least = solve_shell_layout(1920.0, 1080.0, &tall)
        .bottom_dock
        .unwrap();
    assert_eq!(least.height, 120.0);
    for width in [1024.0, 1180.0, 1244.0, 1440.0, 1920.0] {
        for split in [false, true] {
            let mut state = open;
            state.split = split;
            assert_sound(&solve_shell_layout(width, 680.0, &state), width, 680.0);
        }
    }
}

#[test]
fn the_layout_never_changes_what_the_writer_set() {
    let both = state(Some(300.0), Some(300.0), true, true);
    let copy = both;
    let _ = solve_shell_layout(1024.0, 680.0, &both);
    assert_eq!(both, copy);
}

/// A region's size jumping by more than a pixel between two window widths
/// one pixel apart.
#[derive(Debug, PartialEq)]
struct Step {
    at: u32,
    region: &'static str,
    from: f32,
    to: f32,
}

fn steps_while_narrowing(state: &ShellState) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut last: Option<ShellLayout> = None;
    for width in (1024..=1920).rev() {
        let layout = solve_shell_layout(width as f32, HEIGHT, state);
        assert_sound(&layout, width as f32, HEIGHT);
        if let Some(before) = &last {
            for (region, from, to) in [
                (
                    "left",
                    width_of(before.left_dock),
                    width_of(layout.left_dock),
                ),
                (
                    "right",
                    width_of(before.right_dock),
                    width_of(layout.right_dock),
                ),
            ] {
                if (from - to).abs() > 1.0 {
                    steps.push(Step {
                        at: width,
                        region,
                        from,
                        to,
                    });
                }
            }
        }
        last = Some(layout);
    }
    steps
}

#[test]
fn narrowing_the_window_pixel_by_pixel_steps_only_where_the_rule_says() {
    // One pane: only the right dock hiding.
    assert_eq!(
        steps_while_narrowing(&state(Some(244.0), Some(280.0), false, false)),
        vec![Step {
            at: 1043,
            region: "right",
            from: 280.0,
            to: 0.0
        }]
    );
    // Two panes: the right dock hides, the left narrows smoothly to 180,
    // then at the stack the left dock steps back to its set width and the
    // right dock comes back, until the single centre needs its room.
    assert_eq!(
        steps_while_narrowing(&state(Some(244.0), Some(280.0), false, true)),
        vec![
            Step {
                at: 1523,
                region: "right",
                from: 280.0,
                to: 0.0
            },
            Step {
                at: 1179,
                region: "left",
                from: 180.0,
                to: 244.0
            },
            Step {
                at: 1179,
                region: "right",
                from: 0.0,
                to: 280.0
            },
            Step {
                at: 1043,
                region: "right",
                from: 280.0,
                to: 0.0
            },
        ]
    );
    // Two panes, left dock only: the one step at the stack.
    assert_eq!(
        steps_while_narrowing(&state(Some(244.0), None, false, true)),
        vec![Step {
            at: 1179,
            region: "left",
            from: 180.0,
            to: 244.0
        }]
    );
    // Nothing steps without a split or a right dock, with the bottom dock
    // open or closed.
    for bottom in [false, true] {
        assert!(steps_while_narrowing(&state(Some(380.0), None, bottom, false)).is_empty());
        assert!(steps_while_narrowing(&state(None, None, bottom, false)).is_empty());
    }
}
