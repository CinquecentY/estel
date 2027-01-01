//! The launcher's head: the mark and wordmark, Get started with its four
//! actions, each pressed by a click and by `Enter`.

use super::*;

/// What an action opened.
pub fn opened(cx: &mut TestAppContext, win: &Win, row: &str) -> bool {
    match row {
        "launcher-new-project" => shows(cx, win, "new-project-title"),
        "launcher-open-folder" => cx.did_prompt_for_paths(),
        "launcher-palette" => win.view.read_with(cx, |main, _| main.palette().is_some()),
        "launcher-settings" => win
            .view
            .read_with(cx, |main, _| main.settings_panel().is_some()),
        _ => unreachable!(),
    }
}

const ACTIONS: [(&str, &str); 4] = [
    ("launcher-new-project", "New Project"),
    ("launcher-open-folder", "Open Project Folder"),
    ("launcher-palette", "Open Command Palette"),
    ("launcher-settings", "Settings"),
];

#[gpui_kit::test]
async fn the_head_shows_the_wordmark_and_four_joined_actions(cx: &mut TestAppContext) {
    let places = Places::new();
    let win = launcher(cx, &places).await;
    assert_eq!(text(cx, &win, "launcher-wordmark"), "estel");
    assert!(shows(cx, &win, "launcher-wordmark"));
    assert_eq!(
        bounds(cx, &win, "launcher-column").size.width,
        gpui_kit::px(560.0)
    );
    assert_eq!(
        label(cx, &win, "heading-Get started").as_deref(),
        Some("Get started")
    );
    let mut above: Option<Bounds<Pixels>> = None;
    for (row, name) in ACTIONS {
        assert_eq!(label(cx, &win, row).as_deref(), Some(name));
        let drawn = bounds(cx, &win, row);
        assert_eq!(f32::from(drawn.size.height), 36.0, "{row}");
        if let Some(above) = above {
            assert_eq!(drawn.top(), above.bottom(), "{row} joins the row above");
        }
        above = Some(drawn);
    }
    // No list: no heading, no switch.
    assert!(!shows(cx, &win, "heading-Recent projects"));
    assert!(!shows(cx, &win, "launcher-view"));
}

#[gpui_kit::test]
async fn each_action_opens_its_surface_by_click_and_by_enter(cx: &mut TestAppContext) {
    for (at, (row, _)) in ACTIONS.into_iter().enumerate() {
        for by_key in [false, true] {
            let places = Places::new();
            let win = launcher(cx, &places).await;
            if by_key {
                for _ in 0..at {
                    press(cx, &win, "tab");
                }
                assert_eq!(stop(cx, &win), ["new", "open", "palette", "settings"][at]);
                press(cx, &win, "enter");
            } else {
                click(cx, &win, row);
            }
            settle(cx, &win);
            assert!(opened(cx, &win, row), "{row}, by key: {by_key}");
            if row == "launcher-open-folder" {
                cx.simulate_path_prompt_response(|_| None);
                cx.run_until_parked();
            }
            let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
        }
    }
}

#[gpui_kit::test]
async fn a_cold_start_with_a_list_shows_the_launcher_and_its_list(cx: &mut TestAppContext) {
    let places = Places::new();
    let a = places.project("A", "Alpha");
    places.list(&[(&a, "Alpha", Some(64_280))]);
    let win = launcher(cx, &places).await;
    assert_eq!(stop(cx, &win), "new");
    assert!(shows(cx, &win, "heading-Recent projects"));
    assert_eq!(label(cx, &win, entry(0)).as_deref(), Some("Alpha"));
    let line = text(cx, &win, ("launcher-recent-line", 0usize));
    assert!(
        line.starts_with("64,280 words · ") && line.ends_with(" ago"),
        "{line}"
    );
}

#[gpui_kit::test]
async fn a_project_let_go_keeps_its_count_in_the_list(cx: &mut TestAppContext) {
    let places = Places::new();
    let a = places.project("A", "Alpha");
    let b = places.project("B", "Beta");
    let win = launcher(cx, &places).await;
    for folder in [&a, &b] {
        with(cx, &win, |window, cx| {
            win.view
                .update(cx, |main, cx| main.open_chosen(folder.clone(), window, cx));
        });
    }
    let list = estel_io::recent::read(&places.recent_file());
    let entries: Vec<(&str, Option<u64>)> = list
        .iter()
        .map(|entry| (entry.title.as_str(), entry.word_count))
        .collect();
    // Each project's count is what the status bar counts for it.
    assert_eq!(entries, [("Beta", Some(1)), ("Alpha", Some(1))]);
}

#[gpui_kit::test]
async fn the_launcher_stands_on_the_sidebar_colour_in_every_theme(cx: &mut TestAppContext) {
    use estel_ui::theme::{Theme, ThemeName, Token};
    for theme in [
        ThemeName::SlateDark,
        ThemeName::WarmLight,
        ThemeName::SepiaDark,
    ] {
        let places = Places::new();
        let win = launcher_in(cx, &places, theme).await;
        let area = bounds(cx, &win, "window-content");
        let want = gpui_kit::fill(
            Bounds::default(),
            gpui_kit::Hsla::from(Theme::new(theme).color(Token::BgSidebar).rgba()),
        )
        .background;
        let painted = with(cx, &win, |window, _| {
            let scale = window.scale_factor();
            window.painted_quads().iter().any(|quad| {
                let b = quad.bounds;
                quad.background == want
                    && (b.origin.y.0 / scale - f32::from(area.top())).abs() < 0.6
                    && (b.size.width.0 / scale - f32::from(area.size.width)).abs() < 0.6
                    && (b.size.height.0 / scale - f32::from(area.size.height)).abs() < 0.6
            })
        });
        assert!(
            painted,
            "{theme:?}: the launcher's area is not on --bg-sidebar"
        );
        let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
    }
}

#[gpui_kit::test]
async fn a_cold_start_after_a_project_was_open_still_shows_the_launcher(cx: &mut TestAppContext) {
    let places = Places::new();
    let a = places.project("A", "Alpha");
    let b = places.project("B", "Beta");
    places.list(&[(&b, "Beta", None), (&a, "Alpha", None)]);
    let win = launcher(cx, &places).await;
    click(cx, &win, entry(1));
    assert!(!shows(cx, &win, "launcher-column"), "Alpha opened");
    let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
    cx.run_until_parked();
    // The program starts again with no folder named, as it always does.
    let win = launcher(cx, &places).await;
    assert!(shows(cx, &win, "launcher-column"));
    assert_eq!(stop(cx, &win), "new");
    assert_eq!(label(cx, &win, entry(0)).as_deref(), Some("Alpha"));
    let open = win.view.read_with(cx, |main, cx| {
        main.session().read(cx).folder().map(Path::to_path_buf)
    });
    assert_eq!(open, None, "no project reopens by itself");
}
