//! About as a floating window: how it opens, where the focus and the ring
//! go, its keys, and what closes it.

use super::*;

fn about_open(cx: &mut TestAppContext, win: &Win) -> bool {
    win.view.read_with(cx, |main, _| main.about().is_some())
}

fn ring_on(cx: &mut TestAppContext, win: &Win, id: &str) -> bool {
    match (place(cx, win, "focus-ring-edge"), place(cx, win, id)) {
        (Some(ring), Some(at)) => ring.0 <= at.0 + 0.01 && ring.0 + ring.2 >= at.0 + at.2 - 0.01,
        _ => false,
    }
}

/// Opens About by the keys: `Tab` to the Estel button, `Enter`, then down
/// to About Estel past the hairline, and `Enter`.
fn about_by_keys(cx: &mut TestAppContext, win: &Win) {
    with(cx, win, |window, cx| window.blur(cx));
    press(cx, win, "tab enter down down down enter");
    wait(cx, win, 100);
}

/// Opened by a press, About takes the focus on Close with no ring; opened
/// by the keys, the ring the window showed stays on Close.
#[gpui_kit::test]
async fn about_opens_with_the_focus_on_close(cx: &mut TestAppContext) {
    let settings = Settings::default();
    let (win, _dir) = open_project(cx, &settings).await;
    click(cx, &win, "title-estel-menu");
    click(cx, &win, ("menu-row", 4usize));
    wait(cx, &win, 100);
    assert!(about_open(cx, &win), "by a press");
    assert!(
        place(cx, &win, "focus-ring-edge").is_none(),
        "no ring by a press"
    );
    press(cx, &win, "escape");
    assert!(!about_open(cx, &win));

    about_by_keys(cx, &win);
    assert!(about_open(cx, &win), "by the keys");
    assert!(ring_on(cx, &win, "about-close"), "the ring stays, on Close");
}

/// `Esc` from every stop closes About and gives the focus and the ring back
/// to the Estel button; so do Close and a press on the dim, by the pointer.
#[gpui_kit::test]
async fn esc_close_and_the_dim_close_about_and_give_back(cx: &mut TestAppContext) {
    for tabs in ["", "tab", "tab tab", "tab tab tab"] {
        let settings = Settings::default();
        let (win, _dir) = open_project(cx, &settings).await;
        about_by_keys(cx, &win);
        if !tabs.is_empty() {
            press(cx, &win, tabs);
        }
        press(cx, &win, "escape");
        assert!(!about_open(cx, &win), "Esc after {tabs:?}");
        assert!(ring_on(cx, &win, "title-estel-menu"), "back after {tabs:?}");
    }
    for id in ["about-close", "about-backdrop"] {
        let settings = Settings::default();
        let (win, _dir) = open_project(cx, &settings).await;
        run_command(cx, &win, "about-estel");
        if id == "about-backdrop" {
            let card = place(cx, &win, "about").unwrap();
            let at = gpui_kit::point(px(card.0 / 2.0), px(card.1 + card.3 / 2.0));
            VisualTestContext::from_window(win.handle, cx)
                .simulate_click(at, gpui_kit::Modifiers::none());
            cx.run_until_parked();
        } else {
            click(cx, &win, id);
        }
        assert!(!about_open(cx, &win), "{id}");
    }
}

/// `Shift+Tab` from Close goes round to Open Log Folder; inside About the
/// focus never leaves it.
#[gpui_kit::test]
async fn tab_and_shift_tab_stay_inside_about(cx: &mut TestAppContext) {
    let settings = Settings::default();
    let (win, _dir) = open_project(cx, &settings).await;
    about_by_keys(cx, &win);
    press(cx, &win, "shift-tab");
    assert!(ring_on(cx, &win, "about-log-folder"));
    for _ in 0..7 {
        press(cx, &win, "tab");
        let inside = ["about-close", "about-licences", "about-log-folder"]
            .iter()
            .any(|id| ring_on(cx, &win, id));
        assert!(inside, "the focus left About");
    }
}

/// Over About, `Ctrl+S` saves, the palette's key closes About and opens
/// the palette, and the other window keys do nothing.
#[gpui_kit::test]
async fn the_window_keys_over_about_act_as_over_settings(cx: &mut TestAppContext) {
    let settings = Settings::default();
    let (win, dir) = open_project(cx, &settings).await;
    with(cx, &win, |window, cx| window.input("Saved ", cx));
    run_command(cx, &win, "about-estel");
    press(cx, &win, "ctrl-s");
    support::settle_saves(cx, &win.view);
    let scene = std::fs::read_to_string(dir.path().join("manuscript/Chapter/a.md")).unwrap();
    assert!(
        scene.contains("Saved Alpha."),
        "Ctrl+S saves over About: {scene}"
    );
    for key in ["ctrl-n", "ctrl-o", "ctrl-,", "ctrl-w", "ctrl-k b", "ctrl-q"] {
        press(cx, &win, key);
        wait(cx, &win, 50);
        assert!(about_open(cx, &win), "{key} over About");
        assert!(!shows(cx, &win, "settings"), "{key} over About");
    }
    press(cx, &win, "ctrl-shift-p");
    assert!(!about_open(cx, &win), "the palette's key closes About");
    assert!(win.view.read_with(cx, |main, _| main.palette().is_some()));
}

/// Close Project and the window's close shut About first.
#[gpui_kit::test]
async fn closing_the_project_or_the_window_closes_about(cx: &mut TestAppContext) {
    let settings = Settings::default();
    let (win, _dir) = open_project(cx, &settings).await;
    run_command(cx, &win, "about-estel");
    run_command(cx, &win, "close-project");
    assert!(!about_open(cx, &win));
    assert!(
        win.view
            .read_with(cx, |main, cx| main.session().read(cx).folder().is_none())
    );

    let (win, _dir) = open_project(cx, &settings).await;
    run_command(cx, &win, "about-estel");
    assert!(VisualTestContext::from_window(win.handle, cx).simulate_close());
}

/// `Enter` and `Space` on each stop act once.
#[gpui_kit::test]
async fn enter_and_space_on_each_stop_act_once(cx: &mut TestAppContext) {
    log_folder();
    for key in ["enter", "space"] {
        let settings = Settings::default();
        let (win, _dir) = open_project(cx, &settings).await;
        run_command(cx, &win, "about-estel");
        press(cx, &win, "tab");
        press(cx, &win, key);
        wait(cx, &win, 400);
        let open = win
            .view
            .read_with(cx, |main, _| main.about().unwrap().licences_open());
        assert!(open, "{key} opens Licences once");
        press(cx, &win, "tab");
        press(cx, &win, key);
        wait(cx, &win, 50);
        assert_eq!(opened().len(), 1, "{key} on the link");
        press(cx, &win, "tab");
        press(cx, &win, key);
        wait(cx, &win, 50);
        assert_eq!(opened().len(), 1, "{key} on Open Log Folder");
        press(cx, &win, "tab");
        press(cx, &win, key);
        assert!(!about_open(cx, &win), "{key} on Close");
    }
}
