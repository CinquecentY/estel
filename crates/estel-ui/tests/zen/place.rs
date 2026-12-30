//! The prose column stays put: the same rows stand in the same places of
//! the window before Zen Mode, inside each fade, with the page grown to the
//! window's height, and after it.

use super::*;

/// How the window is set out when Zen Mode starts.
#[derive(Debug, Clone, Copy)]
enum Shape {
    OnePane,
    DockOpen,
    SideBySide,
    Stacked,
}

async fn open_shaped(cx: &mut TestAppContext, shape: Shape) -> Win {
    let (tabs, width) = match shape {
        Shape::OnePane | Shape::DockOpen => (MANUSCRIPT_THEN_SCENE, 1440.0),
        Shape::SideBySide => (TWO_PANES, 1440.0),
        Shape::Stacked => (TWO_PANES, 1100.0),
    };
    let win = open(
        cx,
        Setup {
            tabs,
            width,
            ..Setup::default()
        },
    )
    .await;
    focus_page(cx, &win);
    if matches!(shape, Shape::OnePane) {
        press(cx, &win, "ctrl-k b");
    }
    let dock = win.view.read_with(cx, |main, _| main.shell().left.open);
    assert_eq!(dock, !matches!(shape, Shape::OnePane), "{shape:?}");
    focus_page(cx, &win);
    // Somewhere in the middle of the page, so rows lie above and below.
    press(cx, &win, "pagedown pagedown");
    win
}

/// The rows the window shows in both looks: the rows of the earlier
/// look that the later one still shows must stand where they stood.
fn moved(before: &[(String, f32, f32)], after: &[(String, f32, f32)]) -> Vec<String> {
    let mut moved = Vec::new();
    let mut shared = 0;
    for (text, x, y) in before {
        if let Some((_, x2, y2)) = after.iter().find(|(t, _, _)| t == text) {
            shared += 1;
            if (x2 - x).abs() > 0.01 || (y2 - y).abs() > 0.01 {
                moved.push(format!("{text:?} from {x},{y} to {x2},{y2}"));
            }
        }
    }
    if shared < 5 {
        moved.push(format!("only {shared} rows in both"));
    }
    moved
}

#[gpui_kit::test]
async fn every_row_stays_where_it_was_through_entering_and_leaving_zen_mode(
    cx: &mut TestAppContext,
) {
    let mut wrong = Vec::new();
    for shape in [
        Shape::OnePane,
        Shape::DockOpen,
        Shape::SideBySide,
        Shape::Stacked,
    ] {
        let win = open_shaped(cx, shape).await;
        let normal = area(cx, &win);
        let start = rows_on_screen(cx, &win);
        press(cx, &win, "ctrl-k z");
        // (moment, ms since the last one, page grown)
        let steps: [(&str, u64, bool); 4] = [
            ("inside the fade out", 120, false),
            ("after the fade out", 300, true),
            ("inside the fade in", 80, false),
            ("after the fade in", 300, false),
        ];
        for (moment, ms, grown) in steps {
            if moment == "inside the fade in" {
                press(cx, &win, "ctrl-k z");
            }
            wait(cx, &win, ms);
            let now = rows_on_screen(cx, &win);
            for line in moved(&start, &now) {
                wrong.push(format!("{shape:?} {moment}: {line}"));
            }
            let (left, top, width, height) = area(cx, &win);
            let expected = if grown {
                (normal.0, 0.0, normal.2, 900.0)
            } else {
                normal
            };
            if (left, top, width, height) != expected {
                wrong.push(format!(
                    "{shape:?} {moment}: the page at {:?}, not {expected:?}",
                    (left, top, width, height)
                ));
            }
        }
        save(cx, &win);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// At the very end of a story with typewriter centring on, leaving Zen Mode
/// and switching centring off in Zen Mode move no line.
#[gpui_kit::test]
async fn at_the_end_of_the_story_leaving_and_switching_centring_off_move_no_line(
    cx: &mut TestAppContext,
) {
    let mut wrong = Vec::new();
    for way in ["leave", "switch off"] {
        let win = open(
            cx,
            Setup {
                typewriter: true,
                ..Setup::default()
            },
        )
        .await;
        focus_page(cx, &win);
        press(cx, &win, "ctrl-k z");
        wait(cx, &win, 400);
        press(cx, &win, "ctrl-end");
        type_in(cx, &win, " Endmark");
        wait(cx, &win, 50);
        let (middle, height) = row_middle(cx, &win, "Endmark").expect("the last row shows");
        if (middle - 450.0).abs() > height / 2.0 {
            wrong.push(format!("{way}: the last row at {middle}, not the middle"));
        }
        let before = rows_on_screen(cx, &win);
        if way == "leave" {
            press(cx, &win, "ctrl-k z");
        } else {
            press(cx, &win, "ctrl-,");
            click(cx, &win, "settings-category-editor");
            click(cx, &win, "settings-typewriter");
            press(cx, &win, "escape");
            focus_page(cx, &win);
        }
        wait(cx, &win, 400);
        for line in moved(&before, &rows_on_screen(cx, &win)) {
            wrong.push(format!("{way}: {line}"));
        }
        save(cx, &win);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
