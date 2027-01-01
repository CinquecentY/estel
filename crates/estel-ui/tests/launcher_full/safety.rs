//! Taking an entry off the list never touches its project: every way of
//! doing it, in both views, for a folder that is there and one that is
//! gone, changes the list and nothing on disk.

use super::*;

/// A way of taking an entry off the list.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    /// The `×` of a hovered row.
    Cross,
    /// `Delete` with the entry focused.
    DeleteKey,
    /// Remove from Recent in the entry's menu.
    Menu,
    /// Remove from Recent on the card of a folder that is gone.
    Card,
}

const WAYS: [Way; 4] = [Way::Cross, Way::DeleteKey, Way::Menu, Way::Card];

impl Way {
    /// Whether the way is there: tiles have no `×`, and only a gone folder
    /// has a card.
    fn offered(self, view: View, gone: bool) -> bool {
        match self {
            Way::Cross => view == View::Rows,
            Way::Card => gone,
            _ => true,
        }
    }

    fn take_off(self, cx: &mut TestAppContext, win: &Win, at: usize) {
        match self {
            Way::Cross => {
                hover(cx, win, entry(at));
                settle(cx, win);
                click(cx, win, ("launcher-recent-remove", at));
            }
            Way::DeleteKey => {
                focus_entry(cx, win, at);
                press(cx, win, "delete");
            }
            Way::Menu => {
                right_click(cx, win, entry(at));
                assert!(menu_open(cx, win));
                choose(cx, win, "Remove from Recent");
            }
            Way::Card => {
                click(cx, win, entry(at));
                assert!(shows(cx, win, "launcher-card"));
                click(cx, win, "launcher-card-remove");
            }
        }
        settle(cx, win);
    }
}

#[gpui_kit::test]
async fn taking_an_entry_off_the_list_never_touches_a_project(cx: &mut TestAppContext) {
    for view in VIEWS {
        for gone in [false, true] {
            for way in WAYS.into_iter().filter(|way| way.offered(view, gone)) {
                let what = format!("{way:?} in {view:?}, gone: {gone}");
                let places = Places::new().showing(view);
                let first = places.project("First", "First");
                let target = places.parent.path().join("Target");
                if !gone {
                    places.project("Target", "Target");
                    std::fs::create_dir_all(target.join("assets")).unwrap();
                    std::fs::write(target.join("assets/cover.jpg"), b"a cover").unwrap();
                }
                let last = places.project("Last", "Last");
                places.list(&[
                    (&first, "First", Some(10)),
                    (&target, "Target", Some(20)),
                    (&last, "Last", None),
                ]);
                let before = listing(places.parent.path());
                let win = launcher(cx, &places).await;
                way.take_off(cx, &win, 1);
                assert_eq!(places.titles(), ["First", "Last"], "{what}");
                assert_eq!(listing(places.parent.path()), before, "{what}");
                assert_eq!(handed(), (Vec::new(), Vec::new()), "{what}");
                assert!(
                    !win.view
                        .read_with(cx, |main, cx| main.session().read(cx).folder().is_some()),
                    "{what}: nothing opened"
                );
                assert!(!shows(cx, &win, "launcher-card"), "{what}");
                let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
            }
        }
    }
}
