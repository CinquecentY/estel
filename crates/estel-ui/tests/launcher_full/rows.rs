//! The list as rows: their parts, the path and `×` on hover and focus, the
//! tooltip of the `×`, and what a row with no count shows.

use super::*;

use estel_ui::kit::tooltip::CLEAR;

/// A scale at which the rows round to device pixels.
const SCALE: f32 = 1.25;

fn three(places: &Places) {
    let a = places.project("A", "Alpha");
    let b = places.project("B", "Beta");
    let c = places.project("C", "Gamma");
    places.list(&[
        (&a, "Alpha", Some(64_280)),
        (&b, "Beta", Some(999)),
        (&c, "Gamma", None),
    ]);
}

#[gpui_kit::test]
async fn rows_are_joined_and_show_title_count_and_age(cx: &mut TestAppContext) {
    let places = Places::new();
    three(&places);
    let win = launcher(cx, &places).await;
    let mut above: Option<Bounds<Pixels>> = None;
    for at in 0..3 {
        let drawn = bounds(cx, &win, entry(at));
        assert_eq!(f32::from(drawn.size.height), 36.0);
        if let Some(above) = above {
            assert_eq!(drawn.top(), above.bottom(), "rows stand 0 px apart");
        }
        above = Some(drawn);
        // At rest: no path, no `×`, and the line keeps its place.
        assert_eq!(text(cx, &win, ("launcher-recent-path", at)), "");
        assert!(!shows(cx, &win, ("launcher-recent-remove", at)));
    }
    let lines: Vec<String> = (0..3)
        .map(|at: usize| text(cx, &win, ("launcher-recent-line", at)))
        .collect();
    assert!(lines[0].starts_with("64,280 words · "), "{lines:?}");
    assert!(lines[1].starts_with("999 words · "), "{lines:?}");
    assert!(
        !lines[2].contains("words") && lines[2].ends_with(" ago"),
        "{lines:?}"
    );
}

#[gpui_kit::test]
async fn hover_and_focus_show_the_path_and_the_cross_without_moving_the_line(
    cx: &mut TestAppContext,
) {
    let places = Places::new();
    three(&places);
    let win = launcher(cx, &places).await;
    let line = bounds(cx, &win, ("launcher-recent-line", 1usize));
    hover(cx, &win, entry(1));
    settle(cx, &win);
    let path = places.parent.path().join("B").display().to_string();
    assert_eq!(text(cx, &win, ("launcher-recent-path", 1usize)), path);
    assert!(shows(cx, &win, ("launcher-recent-remove", 1usize)));
    assert_eq!(
        label(cx, &win, ("launcher-recent-remove", 1usize)).as_deref(),
        Some("Remove from Recent, Beta")
    );
    assert_eq!(bounds(cx, &win, ("launcher-recent-line", 1usize)), line);
    assert_eq!(
        bounds(cx, &win, ("launcher-recent-remove", 1usize))
            .size
            .width,
        gpui_kit::px(24.0)
    );
    // The pointer leaves; the keyboard brings the focus to the last row.
    hover(cx, &win, "launcher-wordmark");
    focus_entry(cx, &win, 2);
    assert!(shows(cx, &win, ("launcher-recent-remove", 2usize)));
    assert!(!shows(cx, &win, ("launcher-recent-remove", 1usize)));
}

#[gpui_kit::test]
async fn the_tooltips_of_the_cross_and_the_switch_stand_clear_of_their_surface(
    cx: &mut TestAppContext,
) {
    let places = Places::new();
    three(&places);
    let win = launcher(cx, &places).await;
    VisualTestContext::from_window(win.handle, cx).simulate_scale_factor_change(SCALE);
    cx.run_until_parked();
    draw(cx, &win);
    let want = CLEAR * SCALE;
    let mut wrong = Vec::new();
    let table: [(gpui_kit::ElementId, gpui_kit::ElementId, &str); 3] = [
        (
            ("launcher-recent-remove", 1usize).into(),
            entry(1).into(),
            "Remove from Recent",
        ),
        (
            ("launcher-view", 0usize).into(),
            "launcher-recent-heading".into(),
            "Show as Rows",
        ),
        (
            ("launcher-view", 1usize).into(),
            "launcher-recent-heading".into(),
            "Show as Cover Tiles",
        ),
    ];
    for (button, surface, words) in table {
        hover(cx, &win, entry(1));
        settle(cx, &win);
        hover(cx, &win, button.clone());
        settle(cx, &win);
        let tip = bounds(cx, &win, "tooltip");
        let surface = bounds(cx, &win, surface);
        let device = f32::from(surface.top() - tip.bottom()) * SCALE;
        if device < want - 0.5 || device > want + SCALE {
            wrong.push(format!("{words}: {device} device px, not {want}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[gpui_kit::test]
async fn the_cross_takes_its_row_off_and_the_focus_moves_on(cx: &mut TestAppContext) {
    let places = Places::new();
    three(&places);
    let win = launcher(cx, &places).await;
    hover(cx, &win, entry(1));
    settle(cx, &win);
    click(cx, &win, ("launcher-recent-remove", 1usize));
    settle(cx, &win);
    assert_eq!(places.titles(), ["Alpha", "Gamma"]);
    assert_eq!(current(cx, &win), Some(1));
    assert!(!shows(cx, &win, "focus-ring"), "no ring after the pointer");
    assert_eq!(label(cx, &win, entry(1)).as_deref(), Some("Gamma"));
}
