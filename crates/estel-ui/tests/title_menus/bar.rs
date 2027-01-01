//! What the title bar shows in each state: the Launcher has the Estel
//! button alone; a project adds the hairline and the story's button, whose
//! title gives way before anything else does.

use super::*;

fn right((x, _, w, _): Place) -> f32 {
    x + w
}

/// The same place to a device pixel at the scale of 1.25: the toolkit
/// rounds each edge to the device's pixels.
fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1.0 / 1.25 + 0.001
}

fn near_all(a: &[f32], b: &[f32]) -> bool {
    a.iter().zip(b).all(|(a, b)| near(*a, *b))
}

/// Two places share no pixel.
fn apart(a: Place, b: Place) -> bool {
    right(a) <= b.0 || right(b) <= a.0 || a.1 + a.3 <= b.1 || b.1 + b.3 <= a.1
}

const SHORT: &str = "The Gate";
const LONG: &str = "The Exceedingly Long and Winding Chronicle of the Last \
    Lighthouse Keeper of the Northern Reaches and Everything That Came After";
const OTHER: &str = "Ворон и ржавчина 鉄と錆 🦊";

/// One state of the bar and what must show.
struct Case {
    title: Option<&'static str>,
    width: f32,
    /// The title is squeezed: the middle is at its narrowest.
    squeezed: bool,
}

const CASES: [Case; 9] = [
    // Narrower than a window can be made, so that the title is at its
    // least: the Estel button keeps its width all the same. Only the Estel
    // button is checked here.
    Case {
        title: Some(LONG),
        width: 360.0,
        squeezed: true,
    },
    Case {
        title: None,
        width: 1024.0,
        squeezed: false,
    },
    Case {
        title: None,
        width: 1440.0,
        squeezed: false,
    },
    Case {
        title: Some(SHORT),
        width: 1024.0,
        squeezed: false,
    },
    Case {
        title: Some(SHORT),
        width: 1440.0,
        squeezed: false,
    },
    Case {
        title: Some(LONG),
        width: 1024.0,
        squeezed: true,
    },
    Case {
        title: Some(LONG),
        width: 1440.0,
        squeezed: false,
    },
    Case {
        title: Some(OTHER),
        width: 1024.0,
        squeezed: false,
    },
    Case {
        title: Some(OTHER),
        width: 1440.0,
        squeezed: false,
    },
];

async fn bar_of(cx: &mut TestAppContext, case: &Case) -> (Win, Option<tempfile::TempDir>) {
    let (session, dir) = match case.title {
        Some(title) => {
            let dir = tempfile::tempdir().unwrap();
            estel_io::project::write_plain_project(dir.path(), title, &[("a.md", "One.\n")])
                .unwrap();
            let (session, _) = WorkspaceSession::open_project(dir.path()).unwrap();
            (session, Some(dir))
        }
        None => (WorkspaceSession::empty(), None),
    };
    let settings = Settings::default();
    let win = open_with(cx, session, Some(&settings), record_open).await;
    let visual = VisualTestContext::from_window(win.handle, cx);
    visual.simulate_resize(size(px(case.width), px(800.0)));
    visual.simulate_scale_factor_change(1.25);
    draw(cx, &win);
    (win, dir)
}

#[gpui_kit::test]
async fn the_bar_shows_its_buttons_by_state_and_the_title_gives_way_first(cx: &mut TestAppContext) {
    let mut wrong = Vec::new();
    let mut story_widths = Vec::new();
    for case in &CASES {
        let name = format!(
            "{:?} at {}",
            case.title.map(|t| &t[..8.min(t.len())]),
            case.width
        );
        let (win, _dir) = bar_of(cx, case).await;
        let estel = place(cx, &win, "title-estel-menu");
        let mark = place(cx, &win, "title-bar-wordmark");
        match (estel, mark) {
            (Some(estel), Some(mark)) => {
                if !near_all(&[estel.1, estel.3], &[6.0, 24.0]) {
                    wrong.push(format!("{name}: the Estel button is at {estel:?}"));
                }
                if !near_all(&[estel.0, right(estel)], &[mark.0 - 8.0, right(mark) + 8.0]) {
                    wrong.push(format!("{name}: the Estel fill {estel:?} round {mark:?}"));
                }
            }
            _ => wrong.push(format!("{name}: no Estel button")),
        }
        if case.width < 1024.0 {
            continue;
        }
        let story = place(cx, &win, "title-story-menu");
        let divider = place(cx, &win, "title-bar-divider");
        let Some(title) = case.title else {
            if story.is_some() || divider.is_some() {
                wrong.push(format!(
                    "{name}: the Launcher shows a story button or hairline"
                ));
            }
            if place(cx, &win, "title-bar-quick-open").is_some() {
                wrong.push(format!("{name}: the Launcher shows Quick Open"));
            }
            continue;
        };
        let (Some(story), Some(text), Some(caret), Some(caption), Some(quick), Some(dock)) = (
            story,
            place(cx, &win, "title-bar-story"),
            place(cx, &win, "title-bar-story-caret"),
            place(cx, &win, "title-bar-caption"),
            place(cx, &win, "title-bar-quick-open"),
            place(cx, &win, "title-bar-left-dock"),
        ) else {
            wrong.push(format!("{name}: a part of a project's bar is missing"));
            continue;
        };
        if !near_all(&[story.1, story.3], &[6.0, 24.0]) {
            wrong.push(format!("{name}: the story button is at {story:?}"));
        }
        if !near_all(
            &[caret.2, caret.3, right(caret)],
            &[12.0, 12.0, right(story) - 8.0],
        ) {
            wrong.push(format!("{name}: the caret {caret:?} in {story:?}"));
        }
        if caret.0 < right(text) + 6.0 - 1.0 / 1.25 - 0.001 {
            wrong.push(format!("{name}: the caret {caret:?} on the title {text:?}"));
        }
        if caption.2 < 48.0 - 0.01 {
            wrong.push(format!("{name}: the middle is {} px", caption.2));
        }
        if case.squeezed != (caption.2 < 48.0 + 0.01) {
            wrong.push(format!(
                "{name}: squeezed is {}, the middle {}",
                case.squeezed, caption.2
            ));
        }
        for (part, at) in [
            ("Quick Open", quick),
            ("the dock toggle", dock),
            ("the middle", caption),
        ] {
            if !apart(story, at) {
                wrong.push(format!("{name}: the story button covers {part}"));
            }
        }
        for id in ["window-minimise", "window-maximise", "window-close"] {
            if let Some(button) = place(cx, &win, id)
                && (!apart(story, button) || button.0 < right(dock))
            {
                wrong.push(format!("{name}: {id} at {button:?}"));
            }
        }
        if let Some(divider) = divider {
            if !(right(estel.unwrap_or_default()) < divider.0 && right(divider) < story.0) {
                wrong.push(format!(
                    "{name}: the hairline {divider:?} is not between the buttons"
                ));
            }
        } else {
            wrong.push(format!("{name}: no hairline"));
        }
        story_widths.push((title, case.width, text.2));
    }
    // A title that fits shows whole at both widths; only the long one
    // shrinks.
    for title in [SHORT, LONG, OTHER] {
        let widths: Vec<f32> = story_widths
            .iter()
            .filter(|(t, _, _)| *t == title)
            .map(|(_, _, w)| *w)
            .collect();
        let shrinks = title == LONG;
        if widths.len() == 2 && (widths[0] < widths[1] - 0.01) != shrinks {
            wrong.push(format!("{}: widths {widths:?}", &title[..8]));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
