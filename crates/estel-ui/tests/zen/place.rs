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

async fn open_shaped(
    cx: &mut TestAppContext,
    shape: Shape,
    toolbar: &'static str,
    typewriter: bool,
) -> Win {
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
            toolbar,
            typewriter,
        },
    )
    .await;
    // A scale whose device pixels do not fall on whole logical pixels.
    VisualTestContext::from_window(win.handle, cx).simulate_scale_factor_change(1.25);
    draw(cx, &win);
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

/// At a scale of 1.25, in every layout and with every formatting toolbar
/// choice, each row is drawn on the same device pixels before Zen Mode,
/// inside the fade out, with the page grown, inside the fade in and after.
#[gpui_kit::test]
async fn every_row_stays_where_it_was_through_entering_and_leaving_zen_mode(
    cx: &mut TestAppContext,
) {
    let mut wrong = Vec::new();
    for toolbar in ["bar", "bubble", "off"] {
        for shape in [
            Shape::OnePane,
            Shape::DockOpen,
            Shape::SideBySide,
            Shape::Stacked,
        ] {
            let win = open_shaped(cx, shape, toolbar, false).await;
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
                for line in moved(&start, &rows_on_screen(cx, &win)) {
                    wrong.push(format!("{toolbar} {shape:?} {moment}: {line}"));
                }
                let (_, top, _, height) = area(cx, &win);
                if grown && (top, height) != (0.0, 900.0) {
                    wrong.push(format!(
                        "{toolbar} {shape:?} {moment}: the page from {top} high {height}"
                    ));
                }
            }
            save(cx, &win);
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// At the very end of a story with typewriter centring on, in every layout,
/// leaving Zen Mode and switching centring off in Zen Mode move no line.
#[gpui_kit::test]
async fn at_the_end_of_the_story_leaving_and_switching_centring_off_move_no_line(
    cx: &mut TestAppContext,
) {
    let mut wrong = Vec::new();
    for (way, shape) in ["leave", "switch off"].into_iter().flat_map(|way| {
        [
            Shape::OnePane,
            Shape::DockOpen,
            Shape::SideBySide,
            Shape::Stacked,
        ]
        .map(|shape| (way, shape))
    }) {
        let win = open_shaped(cx, shape, "bar", true).await;
        press(cx, &win, "ctrl-k z");
        wait(cx, &win, 400);
        press(cx, &win, "ctrl-end");
        type_in(cx, &win, " Endmark");
        wait(cx, &win, 50);
        let (middle, height) = row_middle(cx, &win, "Endmark").expect("the last row shows");
        if (middle - 450.0).abs() > height / 2.0 {
            wrong.push(format!(
                "{way} {shape:?}: the last row at {middle}, not the middle"
            ));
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
            wrong.push(format!("{way} {shape:?}: {line}"));
        }
        save(cx, &win);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The session file written while Zen Mode is on, the page grown, opens the
/// story with its first rows where they stood outside Zen Mode.
#[gpui_kit::test]
async fn the_place_written_in_zen_mode_opens_where_it_stood_outside_it(cx: &mut TestAppContext) {
    let win = open(cx, Setup::default()).await;
    focus_page(cx, &win);
    press(cx, &win, "pagedown pagedown");
    wait(cx, &win, 50);
    let outside: Vec<_> = rows_on_screen(cx, &win).into_iter().take(8).collect();
    press(cx, &win, "ctrl-k z");
    assert!(in_zen(cx, &win));
    let win = reopen(cx, win).await;
    wait(cx, &win, 50);
    let reopened = rows_on_screen(cx, &win);
    let wrong = moved(&outside, &reopened);
    assert!(wrong.is_empty(), "reopened: {}", wrong.join("\n"));
    assert_eq!(reopened.first(), outside.first());
}

/// Where the row holding `word` is drawn, in device pixels from the
/// window's top.
fn row_of(cx: &mut TestAppContext, win: &Win, word: &str) -> f32 {
    let rows = rows_on_screen(cx, win);
    let row = rows.iter().find(|(text, _, _)| text.contains(word));
    row.unwrap_or_else(|| panic!("{word} shows")).2
}

/// Sets the font size to `size` for the whole window.
fn font_size(window: &mut gpui_kit::Window, cx: &mut gpui_kit::App, win: &Win, size: f64) {
    use estel_io::settings::{Key, Value};
    let scope = estel_ui::settings_state::Scope::Global;
    win.view.update(cx, |main, cx| {
        main.change_setting(scope, Key::FontSize, Value::Number(size), window, cx);
    });
}

/// A narrower window and a font of another size lay the page out again. In
/// Zen Mode, its page grown, the caret's row goes where it goes outside Zen
/// Mode, and so does the page scrolled away from the caret in the same
/// frame: the room above the text is no part of where the page stood.
#[gpui_kit::test]
async fn a_new_layout_in_zen_mode_keeps_the_page_as_it_does_outside(cx: &mut TestAppContext) {
    let mut moves = Vec::new();
    for zen in [false, true] {
        let win = open(cx, Setup::default()).await;
        focus_page(cx, &win);
        press(cx, &win, "pagedown pagedown");
        type_in(cx, &win, " Caretmark");
        if zen {
            press(cx, &win, "ctrl-k z");
            assert!(in_zen(cx, &win));
        }
        let mut at = row_of(cx, &win, "Caretmark");
        let mut moved = Vec::new();
        for (change, to) in [("width", 760.0), ("height", 700.0), ("font size", 24.0)] {
            match change {
                "width" => VisualTestContext::from_window(win.handle, cx)
                    .simulate_resize(size(px(to), px(900.0))),
                "height" => VisualTestContext::from_window(win.handle, cx)
                    .simulate_resize(size(px(760.0), px(to))),
                _ => with(cx, &win, |window, cx| {
                    font_size(window, cx, &win, f64::from(to))
                }),
            }
            wait(cx, &win, 50);
            let now = row_of(cx, &win, "Caretmark");
            moved.push(format!("{change}: the caret's row by {}", now - at));
            at = now;
        }
        // Scrolled far from the caret, and laid out again before a frame
        // shows the new place: no row of the old layout is found, and the
        // page is kept by the place it was scrolled to.
        let page = page(cx, &win);
        let kept = with(cx, &win, |window, cx| {
            page.update(cx, |page, cx| page.scroll_to(9000.0, cx));
            let kept = page.read(cx).page().anchor();
            font_size(window, cx, &win, 16.0);
            kept
        });
        wait(cx, &win, 50);
        let now = page.read_with(cx, |page, _| page.page().anchor());
        moved.push(format!("scrolled away: from {kept:?} to {now:?}"));
        moves.push(moved);
        save(cx, &win);
    }
    assert_eq!(moves[1], moves[0], "in Zen Mode, then outside");
}
