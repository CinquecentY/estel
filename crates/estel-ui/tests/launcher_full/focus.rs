//! Where the focus and its ring are after each act on the launcher, the
//! ring read where it is drawn, in device pixels, at a scale that rounds.
//! A ring is lit only when `Tab`, `Shift+Tab` or an arrow moved the focus;
//! a press of the pointer puts it out; no other key lights it or puts it
//! out; closing a surface gives back what was there; one ring at most.

use super::*;

const SCALE: f32 = 1.25;
/// From New Project to the list: the three other actions and the switch.
const TO_LIST: &str = "tab tab tab tab tab tab";

/// One step of an act.
#[derive(Debug, Clone, Copy)]
enum Op {
    Keys(&'static str),
    Click(&'static str),
    ClickEntry(usize),
    RightClickEntry(usize),
    HoverEntry(usize),
    ClickCross(usize),
    Choose(&'static str),
}

/// Where the ring stands after an act.
#[derive(Debug, Clone, PartialEq)]
enum Ring {
    None,
    /// Inside the edge of the element.
    Inside(gpui_kit::ElementId),
    /// 3 px out from the element.
    Outside(gpui_kit::ElementId),
}

fn run(cx: &mut TestAppContext, win: &Win, op: Op) {
    match op {
        Op::Keys(keys) => press(cx, win, keys),
        Op::Click(id) => click(cx, win, id),
        Op::ClickEntry(at) => click(cx, win, entry(at)),
        Op::RightClickEntry(at) => right_click(cx, win, entry(at)),
        Op::HoverEntry(at) => hover(cx, win, entry(at)),
        Op::ClickCross(at) => click(cx, win, ("launcher-recent-remove", at)),
        Op::Choose(row) => choose(cx, win, row),
    }
    settle(cx, win);
}

/// How far the ring's edge stands out from `of`, in device pixels, on
/// each side.
fn ring_reach(cx: &mut TestAppContext, win: &Win, of: gpui_kit::ElementId) -> [f32; 4] {
    with(cx, win, |window, _| {
        let ring = window.find("focus-ring-edge").bounds();
        let of = window.find(of).bounds();
        let device = |px: Pixels| f32::from(px) * SCALE;
        [
            device(of.left() - ring.left()),
            device(of.top() - ring.top()),
            device(ring.right() - of.right()),
            device(ring.bottom() - of.bottom()),
        ]
    })
}

/// A row of the table: the view, the act, the stop and entry after it,
/// and the ring.
type Row = (
    View,
    &'static str,
    Vec<Op>,
    &'static str,
    Option<usize>,
    Ring,
);

fn table() -> Vec<Row> {
    use Op::*;
    let row = |at: usize| Ring::Inside(entry(at).into());
    let tile = |at: usize| Ring::Outside(("launcher-placeholder", at).into());
    let action = |id: &'static str| Ring::Inside(id.into());
    let mut rows: Vec<Row> = vec![
        (
            View::Rows,
            "tab to the list",
            vec![Keys(TO_LIST)],
            "list",
            Some(0),
            row(0),
        ),
        (
            View::Rows,
            "arrow down",
            vec![Keys(TO_LIST), Keys("down")],
            "list",
            Some(1),
            row(1),
        ),
        (
            View::Rows,
            "delete key",
            vec![Keys(TO_LIST), Keys("delete")],
            "list",
            Some(0),
            row(0),
        ),
        (
            View::Rows,
            "delete every entry",
            vec![
                Keys(TO_LIST),
                Keys("delete delete delete delete delete delete delete"),
            ],
            "new",
            None,
            action("launcher-new-project"),
        ),
        (
            View::Rows,
            "cross click",
            vec![HoverEntry(0), ClickCross(0)],
            "list",
            Some(0),
            Ring::None,
        ),
        (
            View::Rows,
            "click a gone entry",
            vec![ClickEntry(1)],
            "list",
            Some(1),
            Ring::None,
        ),
        (
            View::Rows,
            "card by click, then esc",
            vec![ClickEntry(1), Keys("escape")],
            "list",
            Some(1),
            Ring::None,
        ),
        (
            View::Rows,
            "card by enter on a ringed entry, then esc",
            vec![Keys(TO_LIST), Keys("down enter escape")],
            "list",
            Some(1),
            row(1),
        ),
        (
            View::Rows,
            "ring elsewhere, right press, then esc",
            vec![
                Keys(TO_LIST),
                Keys("down down"),
                RightClickEntry(0),
                Keys("escape"),
            ],
            "list",
            Some(0),
            Ring::None,
        ),
    ];
    for view in VIEWS {
        let ring = |at: usize| {
            if view == View::Rows {
                row(at)
            } else {
                tile(at)
            }
        };
        rows.extend([
            (
                view,
                "right press, then esc",
                vec![RightClickEntry(0), Keys("escape")],
                "list",
                Some(0),
                Ring::None,
            ),
            (
                view,
                "right press, then a press outside",
                vec![RightClickEntry(0), Click("launcher-wordmark")],
                "list",
                Some(0),
                Ring::None,
            ),
            (
                view,
                "right press, then remove from recent",
                vec![RightClickEntry(0), Choose("Remove from Recent")],
                "list",
                Some(0),
                Ring::None,
            ),
            (
                view,
                "shift-f10 from a ringed entry, then esc",
                vec![Keys(TO_LIST), Keys("shift-f10 escape")],
                "list",
                Some(0),
                ring(0),
            ),
            (
                view,
                "menu key from a ringed entry, then esc",
                vec![Keys(TO_LIST), Keys("menu escape")],
                "list",
                Some(0),
                ring(0),
            ),
            (
                view,
                "shift-f10 from a ringed entry, then remove from recent",
                vec![Keys(TO_LIST), Keys("shift-f10 end enter")],
                "list",
                Some(0),
                ring(0),
            ),
        ]);
    }
    rows.extend([
        (
            View::Tiles,
            "tab to the list",
            vec![Keys(TO_LIST)],
            "list",
            Some(0),
            tile(0),
        ),
        (
            View::Tiles,
            "arrows across the second line",
            vec![Keys(TO_LIST), Keys("down right left up")],
            "list",
            Some(0),
            tile(0),
        ),
        (
            View::Tiles,
            "arrow down to the second line",
            vec![Keys(TO_LIST), Keys("right down")],
            "list",
            Some(6),
            tile(6),
        ),
        (
            View::Tiles,
            "card by enter on a gone tile",
            vec![Keys(TO_LIST), Keys("right enter")],
            "list",
            Some(1),
            tile(1),
        ),
        (
            View::Tiles,
            "card by click, then esc",
            vec![ClickEntry(1), Keys("escape")],
            "list",
            Some(1),
            Ring::None,
        ),
    ]);
    // Each action opened by a click, by Tab and Enter, and by its key,
    // then closed by Esc: the ring only when Tab brought the focus.
    let actions: [(&str, &str, &str, &str); 3] = [
        ("launcher-new-project", "new", "tab shift-tab", "ctrl-n"),
        ("launcher-palette", "palette", "tab tab", "ctrl-shift-p"),
        ("launcher-settings", "settings", "tab tab tab", "ctrl-,"),
    ];
    for (id, name, walk, key) in actions {
        rows.extend([
            (
                View::Rows,
                "an action by click, then esc",
                vec![Click(id), Keys("escape")],
                name,
                None,
                Ring::None,
            ),
            (
                View::Rows,
                "an action by tab and enter, then esc",
                vec![Keys(walk), Keys("enter"), Keys("escape")],
                name,
                None,
                action(id),
            ),
            (
                View::Rows,
                "an action by its key, then esc",
                vec![Keys(key), Keys("escape")],
                "new",
                None,
                Ring::None,
            ),
        ]);
    }
    rows
}

#[gpui_kit::test]
async fn after_every_act_the_focus_and_ring_are_where_the_keys_put_them(cx: &mut TestAppContext) {
    let mut wrong = Vec::new();
    for (view, what, ops, want_stop, want_current, want_ring) in table() {
        let what = format!("{what} in {view:?}");
        let places = Places::new().showing(view);
        let gone = places.parent.path().join("Gone");
        let folders: Vec<PathBuf> = (0..7)
            .map(|at| match at {
                1 => gone.clone(),
                _ => places.project(&format!("P{at}"), &format!("Project {at}")),
            })
            .collect();
        let titles: Vec<String> = (0..7).map(|at| format!("Project {at}")).collect();
        let entries: Vec<(&Path, &str, Option<u64>)> = folders
            .iter()
            .zip(&titles)
            .map(|(folder, title)| (folder.as_path(), title.as_str(), None))
            .collect();
        places.list(&entries);
        let win = launcher(cx, &places).await;
        VisualTestContext::from_window(win.handle, cx).simulate_scale_factor_change(SCALE);
        cx.run_until_parked();
        draw(cx, &win);
        for op in ops {
            run(cx, &win, op);
        }
        let got_stop = stop(cx, &win);
        let got_current = if want_current.is_none() {
            None
        } else {
            current(cx, &win)
        };
        if (got_stop, got_current) != (want_stop, want_current) {
            wrong.push(format!(
                "{what}: focus {got_stop} {got_current:?}, not {want_stop} {want_current:?}"
            ));
        }
        let rings = with(cx, &win, |window, _| window.find_all("focus-ring").len());
        match &want_ring {
            Ring::None if rings > 0 => wrong.push(format!("{what}: {rings} ring(s) show")),
            Ring::None => {}
            Ring::Inside(of) | Ring::Outside(of) if rings != 1 => {
                wrong.push(format!("{what}: {rings} rings, not one on {of:?}"))
            }
            Ring::Inside(of) | Ring::Outside(of) => {
                let out = if matches!(want_ring, Ring::Inside(_)) {
                    0.0
                } else {
                    3.0 * SCALE
                };
                let reach = ring_reach(cx, &win, of.clone());
                if reach.iter().any(|side| (side - out).abs() > 0.5) {
                    wrong.push(format!("{what}: ring {reach:?} device px out, not {out}"));
                }
            }
        }
        let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
