//! The rings of the new stops: each one stands where the ring rule puts it
//! and meets no neighbour and no frame.

use estel_ui::kit::ring;

use super::*;

/// `a` and `b` overlap by more than the rounding to device pixels.
fn overlaps(a: Place, b: Place) -> bool {
    let slack = 1.0 / 1.25;
    a.0 + a.2 > b.0 + slack
        && b.0 + b.2 > a.0 + slack
        && a.1 + a.3 > b.1 + slack
        && b.1 + b.3 > a.1 + slack
}

/// `inner` lies within `outer`, to a device pixel.
fn within(inner: Place, outer: Place) -> bool {
    let slack = 1.0 / 1.25 + 0.001;
    inner.0 >= outer.0 - slack
        && inner.1 >= outer.1 - slack
        && inner.0 + inner.2 <= outer.0 + outer.2 + slack
        && inner.1 + inner.3 <= outer.1 + outer.3 + slack
}

fn grown((x, y, w, h): Place, by: f32) -> Place {
    (x - by, y - by, w + 2.0 * by, h + 2.0 * by)
}

/// How a stop takes its ring: outside its edge, or inside it under its own
/// hairline.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Reach {
    Outside,
    InsideUnderHairline,
}

/// One stop: its id, how its ring stands, the frame it must stay in, and
/// the neighbours it must not meet.
struct Stop {
    id: &'static str,
    reach: Reach,
    frame: &'static str,
    neighbours: &'static [&'static str],
}

/// The window's buttons, drawn by the program only on the systems that
/// leave them to it: checked where they are drawn.
const DRAWN_ON_SOME_SYSTEMS: [&str; 3] = ["window-minimise", "window-maximise", "window-close"];

/// Checks the ring that shows now against `stop`.
fn check(cx: &mut TestAppContext, win: &Win, stop: &Stop, wrong: &mut Vec<String>) {
    let Some(control) = place(cx, win, stop.id) else {
        wrong.push(format!("{}: not drawn", stop.id));
        return;
    };
    let Some(edge) = place(cx, win, "focus-ring-edge") else {
        wrong.push(format!("{}: no ring after Tab", stop.id));
        return;
    };
    let expected = match stop.reach {
        Reach::Outside => grown(control, ring::WIDTH + ring::GAP),
        Reach::InsideUnderHairline => (control.0, control.1 + 1.0, control.2, control.3 - 1.0),
    };
    let off = [
        edge.0 - expected.0,
        edge.1 - expected.1,
        edge.2 - expected.2,
        edge.3 - expected.3,
    ];
    if off.iter().any(|d| d.abs() > 1.0 / 1.25 + 0.001) {
        wrong.push(format!("{}: ring {edge:?}, not {expected:?}", stop.id));
    }
    match place(cx, win, stop.frame) {
        Some(frame) if within(edge, frame) => {}
        frame => wrong.push(format!(
            "{}: ring {edge:?} out of {} {frame:?}",
            stop.id, stop.frame
        )),
    }
    for neighbour in stop.neighbours {
        match place(cx, win, neighbour) {
            Some(at) if overlaps(edge, at) => {
                wrong.push(format!(
                    "{}: ring {edge:?} meets {neighbour} {at:?}",
                    stop.id
                ));
            }
            Some(_) => {}
            None if DRAWN_ON_SOME_SYSTEMS.contains(neighbour) => {}
            None => wrong.push(format!("{}: no {neighbour} to check", stop.id)),
        }
    }
}

const BAR_STOPS: [Stop; 2] = [
    Stop {
        id: "title-estel-menu",
        reach: Reach::Outside,
        frame: "title-bar",
        neighbours: &["title-bar-divider", "title-story-menu"],
    },
    Stop {
        id: "title-story-menu",
        reach: Reach::Outside,
        frame: "title-bar",
        neighbours: &[
            "title-bar-divider",
            "title-estel-menu",
            "title-bar-quick-open",
            "title-bar-left-dock",
            "window-minimise",
            "window-maximise",
            "window-close",
        ],
    },
];

/// On the Launcher the Estel button stands alone in the bar.
const LAUNCHER_ESTEL: Stop = Stop {
    id: "title-estel-menu",
    reach: Reach::Outside,
    frame: "title-bar",
    neighbours: &["window-minimise", "window-maximise", "window-close"],
};

/// `Tab` from nothing goes to the Estel button, then the story's; each
/// shows its ring clear of the hairline, the other button and the bar's
/// edges; a press of the pointer puts it out.
///
/// At the narrowest window, with a title long enough to fill the bar, the
/// story button's ring keeps clear of the dock toggle and the window's
/// buttons too.
#[gpui_kit::test]
async fn the_bar_buttons_ring_clear_of_their_neighbours(cx: &mut TestAppContext) {
    let long = "The Exceedingly Long and Winding Chronicle of the Last Lighthouse \
        Keeper of the Northern Reaches and Everything That Came After";
    let mut wrong = Vec::new();
    for (title, width) in [("A", 1440.0), (long, 1024.0)] {
        let dir = tempfile::tempdir().unwrap();
        estel_io::project::write_plain_project(dir.path(), title, &[("a.md", "One.\n")]).unwrap();
        let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
        let settings = Settings::default();
        let win = open_with(cx, session, Some(&settings), record_open).await;
        let visual = VisualTestContext::from_window(win.handle, cx);
        visual.simulate_resize(size(px(width), px(800.0)));
        visual.simulate_scale_factor_change(1.25);
        draw(cx, &win);
        with(cx, &win, |window, cx| window.blur(cx));
        let mut found = Vec::new();
        for stop in &BAR_STOPS {
            press(cx, &win, "tab");
            check(cx, &win, stop, &mut found);
        }
        wrong.extend(found.into_iter().map(|line| format!("at {width}: {line}")));
        click(cx, &win, "title-bar-caption");
        if place(cx, &win, "focus-ring-edge").is_some() {
            wrong.push(format!("at {width}: a press leaves the ring"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// On the Launcher, `Tab` comes to the Estel button after the list; its
/// ring keeps to the bar and clear of the window's buttons.
#[gpui_kit::test]
async fn the_launchers_estel_button_rings_clear_of_its_neighbours(cx: &mut TestAppContext) {
    let settings = Settings::default();
    let win = open_with(cx, WorkspaceSession::empty(), Some(&settings), record_open).await;
    VisualTestContext::from_window(win.handle, cx).simulate_scale_factor_change(1.25);
    with(cx, &win, |window, cx| window.blur(cx));
    let on_estel = |cx: &mut TestAppContext| {
        with(cx, &win, |window, _| {
            window
                .try_find("title-estel-menu".to_owned())
                .and_then(|found| found.focused())
                == Some(true)
        })
    };
    for _ in 0..12 {
        if on_estel(cx) {
            break;
        }
        press(cx, &win, "tab");
    }
    assert!(on_estel(cx), "Tab reaches the Estel button");
    let mut wrong = Vec::new();
    check(cx, &win, &LAUNCHER_ESTEL, &mut wrong);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

const ABOUT_CLOSED: [Stop; 3] = [
    Stop {
        id: "about-licences",
        reach: Reach::InsideUnderHairline,
        frame: "about",
        neighbours: &["about-close", "about-brand", "about-log-folder"],
    },
    Stop {
        id: "about-log-folder",
        reach: Reach::InsideUnderHairline,
        frame: "about",
        neighbours: &["about-licences"],
    },
    Stop {
        id: "about-close",
        reach: Reach::Outside,
        frame: "about",
        neighbours: &["about-brand", "about-licences"],
    },
];

const ABOUT_OPEN: [Stop; 4] = [
    Stop {
        id: "about-licence-texts",
        reach: Reach::Outside,
        frame: "about-licence-list",
        neighbours: &[
            "about-licences",
            "about-log-folder",
            "about-licence-names-3",
        ],
    },
    Stop {
        id: "about-log-folder",
        reach: Reach::InsideUnderHairline,
        frame: "about",
        neighbours: &["about-licence-list"],
    },
    Stop {
        id: "about-close",
        reach: Reach::Outside,
        frame: "about",
        neighbours: &["about-brand", "about-licences"],
    },
    Stop {
        id: "about-licences",
        reach: Reach::InsideUnderHairline,
        frame: "about",
        neighbours: &["about-close", "about-brand", "about-licence-list"],
    },
];

/// In About, `Tab` goes from Close through Licences, the link while the
/// list is open, and Open Log Folder, back to Close; every ring keeps to
/// the card and clear of the rows, the hairlines and the list.
#[gpui_kit::test]
async fn the_about_stops_ring_clear_of_their_neighbours(cx: &mut TestAppContext) {
    let settings = Settings::default();
    let (win, _dir) = open_project(cx, &settings).await;
    VisualTestContext::from_window(win.handle, cx).simulate_scale_factor_change(1.25);
    run_command(cx, &win, "about-estel");
    let mut wrong = Vec::new();
    for stop in &ABOUT_CLOSED {
        press(cx, &win, "tab");
        check(cx, &win, stop, &mut wrong);
    }
    // From Close to Licences, which opens its list.
    press(cx, &win, "tab");
    press(cx, &win, "space");
    wait(cx, &win, 400);
    for stop in &ABOUT_OPEN {
        press(cx, &win, "tab");
        check(cx, &win, stop, &mut wrong);
    }
    click(cx, &win, "about-brand");
    if place(cx, &win, "focus-ring-edge").is_some() {
        wrong.push("a press leaves the ring".to_owned());
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
