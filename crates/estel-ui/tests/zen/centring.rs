//! Typewriter centring: in Zen Mode with centring on, a key that moves the
//! caret or edits puts its row in the middle of the page; nothing done with
//! the pointer scrolls; off, or outside Zen Mode, the row keeps one line of
//! room from the page's edges as everywhere.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Place {
    Start,
    Middle,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Event {
    Type,
    Left,
    ShiftLeft,
    Backspace,
    Home,
    Press,
    Drag,
    Bubble,
    BlockRow,
    PinPress,
    PinMenuRow,
    Wheel,
    KeyAfterPress,
}

impl Event {
    fn by_key(self) -> bool {
        matches!(
            self,
            Event::Type
                | Event::Left
                | Event::ShiftLeft
                | Event::Backspace
                | Event::Home
                | Event::KeyAfterPress
        )
    }
}

/// What became of the caret's row.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Outcome {
    /// Its middle is the page's middle, within half a row.
    Centred,
    /// The page stands at its top.
    Top,
    /// The page did not scroll, or not to bring the row to the middle.
    Still,
    /// The row is in view, one line clear of the edges, and not centred.
    Kept,
    /// The page scrolled and the caret stayed where it was.
    CaretStays,
    /// The bubble or the `+` the event needs did not show.
    NoTools,
    /// The row is out of view or too near an edge.
    Gone,
}

fn expected(centring: bool, zen: bool, event: Event, place: Place) -> Outcome {
    if event == Event::Wheel {
        return Outcome::CaretStays;
    }
    if !event.by_key() {
        return Outcome::Still;
    }
    // The first row of the story stands below the middle, under the
    // chapter's and the scene's openings, so centring scrolls it up too.
    // A press a third of the way down the page at the start puts the
    // caret above the middle, where no room lies above to centre it.
    if event == Event::KeyAfterPress && place == Place::Start {
        return Outcome::Top;
    }
    match (centring && zen, place) {
        (true, _) => Outcome::Centred,
        (false, Place::Start) => Outcome::Top,
        (false, _) => Outcome::Kept,
    }
}

fn wheel(cx: &mut TestAppContext, win: &Win, by: f32) {
    let id = page_element();
    with(cx, win, |window, cx| {
        window.scroll(
            id,
            gpui_kit::ScrollDelta::Pixels(point(px(0.0), px(by))),
            cx,
        )
    });
}

/// A point of the page, from its corner, that a press takes to its pin.
fn pin_point(cx: &mut TestAppContext, win: &Win) -> Option<(f32, f32)> {
    page(cx, win).read_with(cx, |page, _| {
        let pin = page.pin_geometry().first()?.clone();
        let xs = (0..40).map(|dx| pin.x - 10.0 + dx as f32);
        let points: Vec<(f32, f32)> = xs
            .flat_map(|x| (0..80).map(move |dy| (x, pin.y - 40.0 + dy as f32)))
            .collect();
        points
            .into_iter()
            .find(|(x, y)| page.pin_at(*x, *y).is_some())
    })
}

fn outcome(cx: &mut TestAppContext, win: &Win, zen: bool, event: Event, place: Place) -> Outcome {
    focus_page(cx, win);
    if zen {
        press(cx, win, "ctrl-k z");
        wait(cx, win, 400);
    }
    match place {
        Place::Start => press(cx, win, "ctrl-home end"),
        Place::Middle => press(cx, win, "ctrl-home pagedown pagedown end"),
        Place::End => press(cx, win, "ctrl-end"),
    }
    type_in(cx, win, " Zqxw");
    if matches!(event, Event::PinPress | Event::PinMenuRow) {
        type_in(cx, win, " [TODO: tide] tail");
    }
    if matches!(event, Event::Bubble) {
        press(cx, win, "shift-left shift-left");
    }
    if matches!(event, Event::BlockRow) {
        // An empty paragraph after the row, the caret in it: a second
        // `Enter` in an empty paragraph does nothing.
        let keys = if place == Place::End {
            "enter"
        } else {
            "enter enter up"
        };
        press(cx, win, keys);
    }
    if place == Place::Middle {
        wheel(cx, win, 60.0);
    }
    wait(cx, win, 50);
    let scroll = scroll_top(cx, win);
    let caret = page(cx, win).read_with(cx, |page, _| page.selection());
    let (_, _, width, height) = area(cx, win);
    match event {
        Event::Type => type_in(cx, win, "a"),
        Event::Left => press(cx, win, "left"),
        Event::ShiftLeft => press(cx, win, "shift-left"),
        Event::Backspace => press(cx, win, "backspace"),
        Event::Home => press(cx, win, "home"),
        Event::Press => {
            let id = page_element();
            with(cx, win, |window, cx| {
                window.click_at(id, point(px(width / 2.0), px(height / 3.0)), cx)
            })
        }
        Event::Drag => {
            let from = from_page(cx, win, (0.0, 0.0));
            let (left, top) = (-f32::from(from.x), -f32::from(from.y));
            with(cx, win, |window, cx| {
                window.drag(
                    point(px(left + width / 2.0), px(top + height / 3.0)),
                    point(px(left + width / 2.0 + 80.0), px(top + height / 3.0 + 40.0)),
                    cx,
                )
            })
        }
        Event::Bubble => {
            if !shows(cx, win, ("bubble", 0usize)) {
                return Outcome::NoTools;
            }
            click(cx, win, ("bubble", 0usize));
        }
        Event::BlockRow => {
            if !shows(cx, win, "format-plus") {
                return Outcome::NoTools;
            }
            click(cx, win, "format-plus");
            click(cx, win, ("menu-row", 0usize));
        }
        Event::PinPress | Event::PinMenuRow => {
            let Some(at) = pin_point(cx, win) else {
                return Outcome::NoTools;
            };
            let button = if event == Event::PinPress {
                gpui_kit::MouseButton::Left
            } else {
                gpui_kit::MouseButton::Right
            };
            let options = gpui_kit::test::ClickOptions::new()
                .with_button(button)
                .with_offset(point(px(at.0), px(at.1)));
            let id = page_element();
            with(cx, win, |window, cx| {
                window.click_with_options(id, options, cx)
            });
            if event == Event::PinMenuRow {
                // Its first row: Edit Note.
                click(cx, win, ("menu-row", 0usize));
            }
        }
        Event::Wheel => wheel(cx, win, -120.0),
        Event::KeyAfterPress => {
            let id = page_element();
            with(cx, win, |window, cx| {
                window.click_at(id, point(px(width / 2.0), px(height / 3.0)), cx)
            });
            type_in(cx, win, "Zqx");
        }
    }
    wait(cx, win, 50);
    let (_, top, _, height) = area(cx, win);
    let now = scroll_top(cx, win);
    if event == Event::Wheel {
        let still = page(cx, win).read_with(cx, |page, _| page.selection()) == caret;
        return if still && now != scroll {
            Outcome::CaretStays
        } else {
            Outcome::Still
        };
    }
    let Some((middle, row)) = row_middle(cx, win, "Zq") else {
        return Outcome::Gone;
    };
    let centred = (middle - (top + height / 2.0)).abs() <= row / 2.0;
    if !event.by_key() {
        // The pointer may keep the row in view; it never brings it to the
        // middle.
        let scrolled = (now - scroll).abs() >= 0.01;
        return if scrolled && centred {
            Outcome::Centred
        } else {
            Outcome::Still
        };
    }
    if place == Place::Start && now < 0.01 {
        return Outcome::Top;
    }
    if centred {
        return Outcome::Centred;
    }
    let inside = middle - row / 2.0 >= top + row && middle + row / 2.0 <= top + height - row;
    if inside { Outcome::Kept } else { Outcome::Gone }
}

#[gpui_kit::test]
async fn centring_follows_keys_only_and_only_in_zen_mode_with_centring_on(cx: &mut TestAppContext) {
    let events = [
        Event::Type,
        Event::Left,
        Event::ShiftLeft,
        Event::Backspace,
        Event::Home,
        Event::Press,
        Event::Drag,
        Event::Bubble,
        Event::BlockRow,
        Event::PinPress,
        Event::PinMenuRow,
        Event::Wheel,
        Event::KeyAfterPress,
    ];
    let mut wrong = Vec::new();
    for centring in [true, false] {
        for zen in [true, false] {
            for event in events {
                for place in [Place::Start, Place::Middle, Place::End] {
                    // The bubble and the `+` are offered outside Zen Mode
                    // only by the Bubble choice; these rows need Zen Mode.
                    if !zen && matches!(event, Event::Bubble | Event::BlockRow) {
                        continue;
                    }
                    let want = expected(centring, zen, event, place);
                    let win = open(
                        cx,
                        Setup {
                            typewriter: centring,
                            ..Setup::default()
                        },
                    )
                    .await;
                    let got = outcome(cx, &win, zen, event, place);
                    save(cx, &win);
                    if got != want {
                        wrong.push(format!(
                            "centring {centring}, Zen {zen}, {event:?} at {place:?}: {got:?}, not {want:?}"
                        ));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
