//! The focus inside About never rests on a control that is no longer
//! drawn, and `Esc` and a press on the dim close About whatever inside it
//! has the focus.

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

/// About by the palette, Licences opened by the keys, and the focus on
/// the link to the full texts.
async fn on_the_link(cx: &mut TestAppContext, settings: &Settings) -> (Win, tempfile::TempDir) {
    let (win, dir) = open_project(cx, settings).await;
    run_command(cx, &win, "about-estel");
    press(cx, &win, "tab enter");
    wait(cx, &win, 300);
    press(cx, &win, "tab");
    assert!(ring_on(cx, &win, "about-licence-texts"), "on the link");
    (win, dir)
}

/// A press on the dim, beside the card.
fn press_the_dim(cx: &mut TestAppContext, win: &Win) {
    let card = place(cx, win, "about").unwrap();
    let at = gpui_kit::point(px(card.0 / 2.0), px(card.1 + card.3 / 2.0));
    VisualTestContext::from_window(win.handle, cx).simulate_click(at, gpui_kit::Modifiers::none());
    cx.run_until_parked();
}

/// How Licences folds shut while the focus is on the link.
#[derive(Debug, Clone, Copy)]
enum Shut {
    /// A press on the Licences row by the pointer, which keeps the focus.
    Pointer,
    /// Back to the Licences row by `Shift+Tab`, then `Enter`.
    Keys,
}

/// What is tried once the list has folded away.
#[derive(Debug, Clone, Copy)]
enum Then {
    /// `Tab` goes on from the Licences row to Open Log Folder.
    Tab,
    /// `Esc` closes About.
    Esc,
    /// A press on the dim closes About.
    Dim,
}

/// When Licences folds shut with the focus inside it, the focus goes to
/// the Licences row: `Tab` goes on from there, and `Esc` and the dim still
/// close About.
#[gpui_kit::test]
async fn a_fold_that_shuts_over_the_focus_hands_it_to_the_licences_row(cx: &mut TestAppContext) {
    let cases = [
        (Shut::Pointer, Then::Tab),
        (Shut::Pointer, Then::Esc),
        (Shut::Pointer, Then::Dim),
        (Shut::Keys, Then::Tab),
        (Shut::Keys, Then::Esc),
        (Shut::Keys, Then::Dim),
    ];
    let mut wrong = Vec::new();
    for (shut, then) in cases {
        let settings = Settings::default();
        let (win, _dir) = on_the_link(cx, &settings).await;
        match shut {
            Shut::Pointer => click(cx, &win, "about-licences"),
            Shut::Keys => press(cx, &win, "shift-tab enter"),
        }
        wait(cx, &win, 300);
        let folded = win
            .view
            .read_with(cx, |main, _| !main.about().unwrap().licences_open());
        assert!(folded, "{shut:?}: Licences folded");
        let right = match then {
            Then::Tab => {
                press(cx, &win, "tab");
                ring_on(cx, &win, "about-log-folder")
            }
            Then::Esc => {
                press(cx, &win, "escape");
                !about_open(cx, &win)
            }
            Then::Dim => {
                press_the_dim(cx, &win);
                !about_open(cx, &win)
            }
        };
        if !right {
            wrong.push(format!("{shut:?} then {then:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `Esc` closes About from every control, with Licences open and shut.
#[gpui_kit::test]
async fn esc_closes_about_from_every_control_with_the_fold_open_or_shut(cx: &mut TestAppContext) {
    let shut = ["", "tab", "tab tab", "tab tab tab"];
    let open = ["", "tab", "tab tab", "tab tab tab", "tab tab tab tab"];
    let mut wrong = Vec::new();
    for (licences, tabs) in shut
        .iter()
        .map(|tabs| (false, *tabs))
        .chain(open.iter().map(|tabs| (true, *tabs)))
    {
        let settings = Settings::default();
        let (win, _dir) = open_project(cx, &settings).await;
        run_command(cx, &win, "about-estel");
        if licences {
            click(cx, &win, "about-licences");
            wait(cx, &win, 300);
            press(cx, &win, "shift-tab");
        }
        if !tabs.is_empty() {
            press(cx, &win, tabs);
        }
        press(cx, &win, "escape");
        if about_open(cx, &win) {
            wrong.push(format!("Licences open {licences}, after {tabs:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
