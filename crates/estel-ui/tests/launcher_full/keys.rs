//! The keys of the recent list with the card of a gone folder closed and
//! open: `Enter`, `Delete`, `Shift+F10`, `Esc` and the arrows, from the
//! entry and from the card's buttons.

use super::*;

/// Where the focus is before the key.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Start {
    /// The entry, the card closed.
    Entry,
    /// The entry, its card open.
    EntryWithCard,
    /// Locate Folder… on the open card.
    LocateButton,
}

/// What the window shows after the key.
#[derive(Debug, PartialEq)]
struct After {
    card: bool,
    opened: bool,
    menu: bool,
    stop: &'static str,
    current: Option<usize>,
    titles: Vec<&'static str>,
}

fn after(
    card: bool,
    opened: bool,
    menu: bool,
    stop: &'static str,
    current: Option<usize>,
    titles: &[&'static str],
) -> After {
    After {
        card,
        opened,
        menu,
        stop,
        current,
        titles: titles.to_vec(),
    }
}

#[gpui_kit::test]
async fn each_key_of_the_list_does_one_thing_with_the_card_open_or_closed(cx: &mut TestAppContext) {
    use Start::*;
    let all = ["Here", "Gone", "Last"];
    let without_gone = ["Here", "Last"];
    // (focus, entry, key, what follows); entry 0 is there, entry 1 is gone.
    let table: Vec<(Start, usize, &str, After)> = vec![
        (
            Entry,
            0,
            "enter",
            after(false, true, false, "elsewhere", None, &all),
        ),
        (
            Entry,
            1,
            "enter",
            after(true, false, false, "list", Some(1), &all),
        ),
        (
            Entry,
            1,
            "delete",
            after(false, false, false, "list", Some(1), &without_gone),
        ),
        (
            Entry,
            1,
            "shift-f10",
            after(false, false, true, "elsewhere", Some(1), &all),
        ),
        (
            Entry,
            1,
            "escape",
            after(false, false, false, "list", Some(1), &all),
        ),
        (
            EntryWithCard,
            1,
            "enter",
            after(true, false, false, "list", Some(1), &all),
        ),
        (
            EntryWithCard,
            1,
            "escape",
            after(false, false, false, "list", Some(1), &all),
        ),
        (
            EntryWithCard,
            1,
            "delete",
            after(false, false, false, "list", Some(1), &without_gone),
        ),
        (
            EntryWithCard,
            1,
            "shift-f10",
            after(true, false, true, "elsewhere", Some(1), &all),
        ),
        (
            EntryWithCard,
            1,
            "down",
            after(false, false, false, "list", Some(2), &all),
        ),
        (
            EntryWithCard,
            1,
            "up",
            after(false, false, false, "list", Some(0), &all),
        ),
        (
            LocateButton,
            1,
            "escape",
            after(false, false, false, "list", Some(1), &all),
        ),
        (
            LocateButton,
            1,
            "delete",
            after(true, false, false, "locate", Some(1), &all),
        ),
        (
            LocateButton,
            1,
            "tab",
            after(true, false, false, "remove", Some(1), &all),
        ),
        (
            LocateButton,
            1,
            "shift-tab",
            after(true, false, false, "list", Some(1), &all),
        ),
    ];
    for (from, at, key, want) in table {
        let what = format!("{key} from {from:?} on {at}");
        let places = Places::new();
        let here = places.project("Here", "Here");
        let gone = places.parent.path().join("Gone");
        let last = places.project("Last", "Last");
        places.list(&[
            (&here, "Here", None),
            (&gone, "Gone", None),
            (&last, "Last", None),
        ]);
        let win = launcher(cx, &places).await;
        focus_entry(cx, &win, at);
        if from != Entry {
            press(cx, &win, "enter");
            assert!(shows(cx, &win, "launcher-card"), "{what}");
        }
        if from == LocateButton {
            press(cx, &win, "tab");
            assert_eq!(stop(cx, &win), "locate", "{what}");
        }
        press(cx, &win, key);
        settle(cx, &win);
        let opened = win
            .view
            .read_with(cx, |main, cx| main.session().read(cx).folder().is_some());
        let got = After {
            card: shows(cx, &win, "launcher-card"),
            opened,
            menu: menu_open(cx, &win),
            stop: if opened { "elsewhere" } else { stop(cx, &win) },
            current: if opened { None } else { current(cx, &win) },
            titles: if opened {
                all.to_vec()
            } else {
                places
                    .titles()
                    .iter()
                    .map(|title| *all.iter().find(|known| *known == title).unwrap())
                    .collect()
            },
        };
        assert_eq!(got, want, "{what}");
        assert_eq!(handed(), (Vec::new(), Vec::new()), "{what}");
        let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
    }
}

#[gpui_kit::test]
async fn tab_walks_the_launcher_and_the_list_is_one_stop(cx: &mut TestAppContext) {
    let places = Places::new();
    let a = places.project("A", "A");
    let b = places.project("B", "B");
    places.list(&[(&a, "A", None), (&b, "B", None)]);
    let win = launcher(cx, &places).await;
    assert_eq!(stop(cx, &win), "new");
    let mut walked = Vec::new();
    for key in ["tab"; 7].into_iter().chain(["shift-tab"; 7]) {
        press(cx, &win, key);
        walked.push(stop(cx, &win));
    }
    assert_eq!(
        walked,
        [
            "open",
            "palette",
            "settings",
            "rows",
            "tiles",
            "list",
            "estel menu",
            "list",
            "tiles",
            "rows",
            "settings",
            "palette",
            "open",
            "new"
        ]
    );
}
