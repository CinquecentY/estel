//! The menu of an entry: its rows, where it opens, and what each row does
//! with the folder and the cover.

use super::*;

#[gpui_kit::test]
async fn the_menu_shows_remove_cover_only_with_a_cover(cx: &mut TestAppContext) {
    for view in VIEWS {
        let places = Places::new().showing(view);
        let a = places.project("A", "Alpha");
        places.list(&[(&a, "Alpha", None)]);
        let win = launcher(cx, &places).await;
        right_click(cx, &win, entry(0));
        assert_eq!(
            menu_rows(cx, &win),
            ["Open", "Set Cover…", "Show in Folder", "Remove from Recent"],
            "{view:?}"
        );
        assert_eq!(f32::from(bounds(cx, &win, "menu").size.width), 220.0);
        press(cx, &win, "escape");
        settle(cx, &win);
        assert_eq!(stop(cx, &win), "list", "the focus comes back to the list");
        std::fs::create_dir_all(a.join("assets")).unwrap();
        std::fs::write(a.join("assets/cover.jpg"), b"x").unwrap();
        right_click(cx, &win, entry(0));
        assert_eq!(
            menu_rows(cx, &win),
            [
                "Open",
                "Set Cover…",
                "Remove Cover",
                "Show in Folder",
                "Remove from Recent"
            ],
        );
        press(cx, &win, "escape");
        let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
    }
}

#[gpui_kit::test]
async fn shift_f10_opens_the_menu_at_the_focused_entry_at_once(cx: &mut TestAppContext) {
    for view in VIEWS {
        let places = Places::new().showing(view);
        let a = places.project("A", "Alpha");
        let b = places.project("B", "Beta");
        places.list(&[(&a, "Alpha", None), (&b, "Beta", None)]);
        let win = launcher(cx, &places).await;
        focus_entry(cx, &win, 1);
        press(cx, &win, "shift-f10");
        assert!(menu_open(cx, &win), "{view:?}");
        let menu = bounds(cx, &win, "menu");
        let item = match view {
            View::Rows => bounds(cx, &win, entry(1)),
            View::Tiles => bounds(cx, &win, ("launcher-placeholder", 1usize)),
        };
        // Under the entry, clear of a tile's ring: 3 px out, then 4 px.
        let clear = f32::from(menu.top() - item.bottom());
        let want = if view == View::Tiles { 7.0 } else { 0.0 };
        assert!(
            (clear - want).abs() <= 1.0,
            "{view:?}: {clear} px under, not {want}"
        );
        press(cx, &win, "escape");
        let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
    }
}

#[gpui_kit::test]
async fn open_and_show_in_folder_do_what_they_say(cx: &mut TestAppContext) {
    let places = Places::new();
    let a = places.project("A", "Alpha");
    places.list(&[(&a, "Alpha", None)]);
    let win = launcher(cx, &places).await;
    right_click(cx, &win, entry(0));
    choose(cx, &win, "Show in Folder");
    assert_eq!(handed(), (Vec::new(), vec![a.clone()]));
    right_click(cx, &win, entry(0));
    choose(cx, &win, "Open");
    assert_eq!(
        win.view.read_with(cx, |main, cx| main
            .session()
            .read(cx)
            .folder()
            .map(Path::to_path_buf)),
        Some(a)
    );
}

#[gpui_kit::test]
async fn show_in_folder_of_a_gone_folder_opens_its_card(cx: &mut TestAppContext) {
    let places = Places::new();
    let gone = places.parent.path().join("Gone");
    places.list(&[(&gone, "Gone", None)]);
    let win = launcher(cx, &places).await;
    right_click(cx, &win, entry(0));
    choose(cx, &win, "Show in Folder");
    assert!(shows(cx, &win, "launcher-card"));
    assert_eq!(handed(), (Vec::new(), Vec::new()));
}

#[gpui_kit::test]
async fn remove_cover_hands_only_the_cover_to_the_trash(cx: &mut TestAppContext) {
    let places = Places::new().showing(View::Tiles);
    let a = places.project("A", "Alpha");
    std::fs::create_dir_all(a.join("assets")).unwrap();
    std::fs::write(a.join("assets/cover.jpg"), b"x").unwrap();
    places.list(&[(&a, "Alpha", None)]);
    let win = launcher(cx, &places).await;
    right_click(cx, &win, entry(0));
    choose(cx, &win, "Remove Cover");
    assert_eq!(
        handed(),
        (vec![a.join("assets").join("cover.jpg")], Vec::new())
    );
}
