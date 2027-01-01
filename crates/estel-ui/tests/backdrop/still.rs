//! The backdrop costs nothing at rest and takes nothing from the pointer:
//! the launcher draws only while a part of it moves, waits on one timer
//! otherwise, and lets go of the timer when nobody can see it.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use estel_ui::theme::ThemeName;
use estel_workspace::WorkspaceSession;
use gpui_kit::{
    AppContext, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, ScrollDelta, ScrollEvent,
    TestAppContext, VisualTestContext, WindowVisibility, point, px,
};

use gpui_kit::test::TestWindowExt;

use crate::{Settings, Win, draw, open};

/// How often the window's view was told to draw again from now on.
fn redraws(cx: &mut TestAppContext, win: &Win) -> Rc<Cell<usize>> {
    let count = Rc::new(Cell::new(0));
    let counted = count.clone();
    cx.update(|cx| {
        cx.observe(&win.view, move |_, _| counted.set(counted.get() + 1))
            .detach()
    });
    count
}

/// Draws a frame and says whether it asked for the next one.
fn asks_for_a_frame(cx: &mut TestAppContext, win: &Win) -> bool {
    cx.update_window(win.handle, |_, window, cx| {
        window.render_frame(cx);
        window.simulate_next_frame(cx) > 0
    })
    .unwrap()
}

/// Lets `secs` of the test clock go by, a frame at a time while frames are
/// asked for.
fn wait(cx: &mut TestAppContext, win: &Win, secs: f32) {
    let step = Duration::from_millis(16);
    let mut left = Duration::from_secs_f32(secs);
    while !left.is_zero() {
        let now = step.min(left);
        cx.executor().advance_clock(now);
        cx.run_until_parked();
        let _ = asks_for_a_frame(cx, win);
        left -= now;
    }
}

fn has_timer(cx: &mut TestAppContext, win: &Win) -> bool {
    win.view.read_with(cx, |window, _| {
        window.launcher_recents().backdrop.timer.is_some()
    })
}

fn bounds(cx: &mut TestAppContext, win: &Win, id: &str) -> Option<(f32, f32, f32, f32)> {
    cx.update_window(win.handle, |_, window, cx| {
        window.render_frame(cx);
        window.try_find(id.to_owned()).map(|found| {
            let b = found.bounds();
            (
                f32::from(b.origin.x),
                f32::from(b.origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height),
            )
        })
    })
    .unwrap()
}

async fn launcher(cx: &mut TestAppContext, settings: &Settings) -> Win {
    open(
        cx,
        WorkspaceSession::empty(),
        settings,
        ThemeName::SlateDark,
    )
    .await
}

#[gpui_kit::test]
async fn the_first_frame_has_no_backdrop_and_the_next_one_starts_it(cx: &mut TestAppContext) {
    let settings = Settings::new();
    cx.update(gpui_kit::init);
    cx.update(estel_ui::prepare_app);
    let config = estel_ui::ConfigFile::read(settings.config_file());
    let (handle, view) = cx
        .update(|cx| {
            estel_ui::open_main_window_keeping_place(
                cx,
                ThemeName::SlateDark,
                WorkspaceSession::empty(),
                config,
            )
        })
        .await
        .expect("the window opens");
    let win = Win { handle, view };
    let first = cx
        .update_window(win.handle, |_, window, _| {
            (
                window.try_find("launcher-column").is_some(),
                window.try_find("backdrop-page").is_some(),
            )
        })
        .unwrap();
    assert_eq!(first, (true, false), "the first frame: the launcher alone");
    assert!(bounds(cx, &win, "backdrop-page").is_some());
    assert!(asks_for_a_frame(cx, &win), "the panels fade in");
}

#[gpui_kit::test]
async fn at_rest_the_launcher_draws_nothing_for_five_seconds(cx: &mut TestAppContext) {
    let settings = Settings::new();
    let win = launcher(cx, &settings).await;
    // The first page rests from 6.7 s, when its current line is lit, to
    // 13.6 s, when it fades out.
    wait(cx, &win, 7.0);
    assert!(!asks_for_a_frame(cx, &win));
    assert!(has_timer(cx, &win), "one timer waits for the fade");
    let count = redraws(cx, &win);
    wait(cx, &win, 5.0);
    assert_eq!(count.get(), 0, "nothing drawn at rest");
    wait(cx, &win, 1.7);
    assert!(count.get() > 0, "the fade out at 13.6 s draws");
    assert!(asks_for_a_frame(cx, &win));
}

#[gpui_kit::test]
async fn with_reduced_motion_the_backdrop_stands_still_as_at_12_5_seconds(cx: &mut TestAppContext) {
    let settings = Settings::new();
    cx.update(|cx| cx.set_reduce_motion(true));
    let win = launcher(cx, &settings).await;
    draw(cx, &win);
    let lines: Vec<_> = (0..7)
        .map(|i| bounds(cx, &win, &format!("backdrop-line-{i}")).expect("every line"))
        .collect();
    let names: Vec<_> = (0..3)
        .map(|i| bounds(cx, &win, &format!("backdrop-name-{i}")).expect("each name"))
        .collect();
    // The frame that started the backdrop asked for the one that shows it.
    let _ = asks_for_a_frame(cx, &win);
    assert!(!asks_for_a_frame(cx, &win));
    assert!(!has_timer(cx, &win));
    let count = redraws(cx, &win);
    wait(cx, &win, 8.0);
    assert_eq!(count.get(), 0);
    let later: Vec<_> = (0..7)
        .map(|i| bounds(cx, &win, &format!("backdrop-line-{i}")).unwrap())
        .collect();
    assert_eq!(lines, later, "8 s later the outline is where it was");
    let left = lines[1].0;
    assert_eq!(lines[2].0, left, "every scene line has slid in");
    for (at, name) in names.iter().enumerate() {
        assert!(name.2 > 20.0, "name {at} is underlined all along: {name:?}");
    }
}

#[gpui_kit::test]
async fn nobody_seeing_it_drops_the_timer(cx: &mut TestAppContext) {
    let settings = Settings::new();
    let win = launcher(cx, &settings).await;
    wait(cx, &win, 7.0);
    assert!(has_timer(cx, &win));
    cx.simulate_window_visibility_change(win.handle, WindowVisibility::Hidden);
    cx.run_until_parked();
    assert!(!has_timer(cx, &win), "a hidden window waits for nothing");
    let count = redraws(cx, &win);
    wait(cx, &win, 10.0);
    assert_eq!(count.get(), 0);
    cx.simulate_window_visibility_change(win.handle, WindowVisibility::Visible);
    cx.run_until_parked();
    assert!(
        asks_for_a_frame(cx, &win) || has_timer(cx, &win),
        "it goes on"
    );

    cx.update(|cx| cx.set_reduce_motion(true));
    cx.run_until_parked();
    let _ = asks_for_a_frame(cx, &win);
    assert!(!has_timer(cx, &win), "reduced motion stops it");
}

#[gpui_kit::test]
async fn opening_a_project_drops_the_timer(cx: &mut TestAppContext) {
    let settings = Settings::new();
    let folder = crate::support::project(&[("a.md", "One.\n")]);
    let list = estel_io::recent::touched(Vec::new(), folder.path(), "Test", None, "t".into());
    estel_io::recent::write(&settings.list_file(), &list).unwrap();
    let win = launcher(cx, &settings).await;
    wait(cx, &win, 7.0);
    assert!(has_timer(cx, &win));
    crate::support::click(cx, &win, ("launcher-recent", 0usize));
    cx.run_until_parked();
    draw(cx, &win);
    assert!(bounds(cx, &win, "backdrop-page").is_none());
    assert!(
        !has_timer(cx, &win),
        "the launcher is gone, and so is its timer"
    );
}

#[gpui_kit::test]
async fn the_backdrop_takes_no_press_no_hover_and_no_wheel(cx: &mut TestAppContext) {
    let settings = Settings::new();
    let win = launcher(cx, &settings).await;
    wait(cx, &win, 7.0);
    let page = bounds(cx, &win, "backdrop-page").unwrap();
    let outline = bounds(cx, &win, "backdrop-outline").unwrap();
    let veil = bounds(cx, &win, "backdrop-veil").unwrap();
    let spots = [
        (page.0 + 40.0, page.1 + 80.0),
        (outline.0 + 40.0, outline.1 + 60.0),
        (veil.0 + 10.0, veil.1 + 10.0),
    ];
    let visual = &mut VisualTestContext::from_window(win.handle, cx);
    let before = format!("{:?}", visual.debug_bounds("launcher-column"));
    for (x, y) in spots {
        let at = point(px(x), px(y));
        for button in [MouseButton::Left, MouseButton::Right] {
            visual.simulate_mouse_move(at, None, Modifiers::default());
            visual.simulate_event(MouseDownEvent {
                position: at,
                button,
                click_count: 1,
                ..Default::default()
            });
            visual.simulate_event(MouseUpEvent {
                position: at,
                button,
                click_count: 1,
                ..Default::default()
            });
        }
        visual.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.0), px(-60.0))),
            ..Default::default()
        });
        visual.run_until_parked();
    }
    let after = format!("{:?}", visual.debug_bounds("launcher-column"));
    assert_eq!(before, after, "the column did not move");
    win.view.read_with(cx, |window, cx| {
        let recents = window.launcher_recents();
        assert_eq!(recents.menu_for, None, "no menu opened");
        assert_eq!(recents.hovered.map(|(at, _)| at), None, "no row is hovered");
        assert!(window.session().read(cx).folder().is_none());
    });
    assert!(!has_timer(cx, &win) || bounds(cx, &win, "backdrop-page").is_some());
}
