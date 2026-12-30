//! The formatting tools in Zen Mode: those of the Bubble choice, whatever
//! the writer chose, while the page's top keeps following the choice.

use super::*;

/// (bubble over a selection, `+` on an empty line, the bar) as drawn.
fn tools_seen(cx: &mut TestAppContext, win: &Win) -> (bool, bool, bool) {
    focus_page(cx, win);
    press(cx, win, "ctrl-home shift-ctrl-right");
    wait(cx, win, 50);
    let bubble = shows(cx, win, "format-bubble");
    press(cx, win, "ctrl-home enter up");
    wait(cx, win, 50);
    let plus = shows(cx, win, "format-plus");
    press(cx, win, "ctrl-z");
    let bar = shows(cx, win, "format-bar");
    (bubble, plus, bar)
}

#[gpui_kit::test]
async fn zen_mode_offers_the_bubble_and_the_plus_under_every_choice(cx: &mut TestAppContext) {
    // (choice, Zen Mode, what shows)
    let table: [(&str, bool, (bool, bool, bool)); 6] = [
        ("bar", false, (false, false, true)),
        ("bubble", false, (true, true, false)),
        ("off", false, (false, false, false)),
        ("bar", true, (true, true, false)),
        ("bubble", true, (true, true, false)),
        ("off", true, (true, true, false)),
    ];
    let mut wrong = Vec::new();
    for (toolbar, zen, expected) in table {
        let win = open(
            cx,
            Setup {
                toolbar,
                ..Setup::default()
            },
        )
        .await;
        focus_page(cx, &win);
        let top = area(cx, &win).1;
        if zen {
            press(cx, &win, "ctrl-k z");
            wait(cx, &win, 100);
            let still = area(cx, &win).1;
            if still != top {
                wrong.push(format!(
                    "{toolbar}: the page's top went from {top} to {still}"
                ));
            }
            wait(cx, &win, 300);
        }
        let got = tools_seen(cx, &win);
        if got != expected {
            wrong.push(format!(
                "{toolbar}, Zen Mode {zen}: {got:?}, not {expected:?}"
            ));
        }
        if zen {
            press(cx, &win, "ctrl-k z");
            wait(cx, &win, 300);
            let back = tools_seen(cx, &win);
            let own = table
                .iter()
                .find(|row| row.0 == toolbar && !row.1)
                .unwrap()
                .2;
            if back != own {
                wrong.push(format!("{toolbar} after Zen Mode: {back:?}, not {own:?}"));
            }
        }
        save(cx, &win);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
