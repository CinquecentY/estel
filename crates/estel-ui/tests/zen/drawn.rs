//! The window puts each page where it is drawn, on whole device pixels, so
//! that whatever stands on the page's place (Zen Mode's page, the bubble,
//! the `+`, the tooltips) stands on what the writer sees.

use super::*;

/// At four scales, with every formatting toolbar choice, Find open or not,
/// Peek or not, and in every layout, each pane's page is drawn exactly
/// where the window placed it. Peek's column has no story timeline, so
/// only its top and height are the page's.
#[gpui_kit::test]
async fn every_page_is_drawn_where_the_window_placed_it_at_every_scale(cx: &mut TestAppContext) {
    let mut wrong = Vec::new();
    for scale in [1.0, 1.25, 1.5, 1.75] {
        for toolbar in ["bar", "bubble", "off"] {
            for (find, peek) in [(false, false), (true, false), (false, true), (true, true)] {
                for shape in ["one pane", "dock", "side by side", "stacked"] {
                    let (tabs, width) = match shape {
                        "one pane" | "dock" => (MANUSCRIPT_THEN_SCENE, 1440.0),
                        "side by side" => (TWO_PANES, 1440.0),
                        _ => (TWO_PANES, 1100.0),
                    };
                    let setup = Setup {
                        tabs,
                        width,
                        toolbar,
                        ..Setup::default()
                    };
                    let win = open(cx, setup).await;
                    VisualTestContext::from_window(win.handle, cx)
                        .simulate_scale_factor_change(scale);
                    focus_page(cx, &win);
                    if shape == "one pane" {
                        press(cx, &win, "ctrl-k b");
                        focus_page(cx, &win);
                    }
                    if peek {
                        press(cx, &win, "ctrl-shift-p");
                        type_in(cx, &win, "Raw Markdown Peek");
                        press(cx, &win, "enter");
                    }
                    if find {
                        press(cx, &win, "ctrl-f");
                    }
                    wait(cx, &win, 50);
                    let case = format!("{scale} {toolbar} find {find} peek {peek} {shape}");
                    wrong.extend(misplaced(cx, &win, &case));
                    save(cx, &win);
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Each pane's page that is not drawn where the window placed it.
fn misplaced(cx: &mut TestAppContext, win: &Win, case: &str) -> Vec<String> {
    let views: Vec<_> = win.view.read_with(cx, |main, _| {
        (0..2)
            .filter_map(|pane| main.panes.shown(pane).cloned())
            .collect()
    });
    let drawn = with(cx, win, |window, _| {
        let mut drawn = Vec::new();
        for id in ["peek-column", "prose-editor"] {
            for element in window.find_all(id) {
                let bounds = element.bounds();
                let at = [
                    bounds.origin.x,
                    bounds.origin.y,
                    bounds.size.width,
                    bounds.size.height,
                ];
                drawn.push((id == "peek-column", at.map(f32::from)));
            }
        }
        drawn
    });
    let mut wrong = Vec::new();
    for (pane, view) in views.iter().enumerate() {
        let (x, y, width, height) = view.read_with(cx, |page, _| page.area().unwrap());
        let near = |at: &[f32; 4]| (at[0] - x).abs() + (at[1] - y).abs();
        let Some((peek, at)) = drawn
            .iter()
            .min_by(|a, b| near(&a.1).total_cmp(&near(&b.1)))
        else {
            wrong.push(format!("{case}, pane {pane}: no page is drawn"));
            continue;
        };
        let placed = [x, y, width, height];
        let same = (0..4).all(|i| (*peek && i == 2) || (at[i] - placed[i]).abs() < 0.001);
        if !same {
            wrong.push(format!(
                "{case}, pane {pane}: placed {placed:?}, drawn {at:?}"
            ));
        }
    }
    wrong
}
