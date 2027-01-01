//! The card of an entry whose folder is gone: where it shows in both
//! views, its buttons, and Locate Folder….

use super::*;

fn with_gone(places: &Places) -> (PathBuf, PathBuf) {
    let here = places.project("Here", "Here");
    let gone = places.parent.path().join("Gone");
    places.list(&[(&here, "Here", None), (&gone, "Gone", Some(5))]);
    (here, gone)
}

#[gpui_kit::test]
async fn the_card_shows_in_place_of_the_row_and_under_the_line_of_tiles(cx: &mut TestAppContext) {
    for view in VIEWS {
        let places = Places::new().showing(view);
        with_gone(&places);
        let win = launcher(cx, &places).await;
        let tile = bounds(cx, &win, entry(1));
        click(cx, &win, entry(1));
        let card = bounds(cx, &win, "launcher-card");
        assert_eq!(text(cx, &win, "launcher-card-text"), "Folder not found");
        assert!(text(cx, &win, "launcher-card-path").ends_with("Gone"));
        assert_eq!(
            label(cx, &win, "launcher-card-locate").as_deref(),
            Some("Locate Folder…")
        );
        assert_eq!(
            label(cx, &win, "launcher-card-remove").as_deref(),
            Some("Remove from Recent")
        );
        let column = bounds(cx, &win, "launcher-column");
        assert_eq!(
            (card.left(), card.size.width),
            (column.left(), column.size.width),
            "{view:?}: full width"
        );
        if view == View::Tiles {
            assert!(shows(cx, &win, entry(1)), "the tile stays");
            let now = bounds(cx, &win, entry(1));
            assert!(
                card.top() >= now.bottom(),
                "under the tiles: {card:?} {tile:?} {now:?}"
            );
        }
        // One card at a time; Esc closes it and the entry keeps the focus.
        press(cx, &win, "escape");
        assert!(!shows(cx, &win, "launcher-card"));
        assert_eq!((stop(cx, &win), current(cx, &win)), ("list", Some(1)));
        let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
    }
}

#[gpui_kit::test]
async fn locate_folder_opens_the_chosen_project_and_the_gone_entry_goes(cx: &mut TestAppContext) {
    let places = Places::new();
    let (_, gone) = with_gone(&places);
    let moved = places.project("Moved", "Found Again");
    let win = launcher(cx, &places).await;
    click(cx, &win, entry(1));
    click(cx, &win, "launcher-card-locate");
    assert!(cx.did_prompt_for_paths());
    let chosen = moved.clone();
    cx.simulate_path_prompt_response(move |_| Some(vec![chosen]));
    cx.run_until_parked();
    assert_eq!(
        win.view.read_with(cx, |main, cx| main
            .session()
            .read(cx)
            .folder()
            .map(Path::to_path_buf)),
        Some(moved.clone())
    );
    let list = estel_io::recent::read(&places.recent_file());
    let paths: Vec<&Path> = list.iter().map(|entry| entry.path.as_path()).collect();
    assert_eq!(
        paths,
        [moved.as_path(), places.parent.path().join("Here").as_path()]
    );
    assert!(!paths.contains(&gone.as_path()));
    assert_eq!(list[0].title, "Found Again");
}

#[gpui_kit::test]
async fn locate_folder_cancelled_or_refused_changes_nothing(cx: &mut TestAppContext) {
    for refused in [false, true] {
        let places = Places::new();
        with_gone(&places);
        let loose = tempfile::tempdir().unwrap();
        let before = std::fs::read(places.recent_file()).unwrap();
        let win = launcher(cx, &places).await;
        click(cx, &win, entry(1));
        click(cx, &win, "launcher-card-locate");
        let chosen = loose.path().to_path_buf();
        cx.simulate_path_prompt_response(move |_| refused.then(|| vec![chosen]));
        cx.run_until_parked();
        draw(cx, &win);
        assert_eq!(std::fs::read(places.recent_file()).unwrap(), before);
        assert!(shows(cx, &win, "launcher-card"), "refused: {refused}");
        assert_eq!(shows(cx, &win, "dialog-title"), refused);
        let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
    }
}

#[gpui_kit::test]
async fn locate_folder_onto_a_folder_already_in_the_list_keeps_one_entry_on_top(
    cx: &mut TestAppContext,
) {
    let places = Places::new();
    let (here, gone) = with_gone(&places);
    let win = launcher(cx, &places).await;
    click(cx, &win, entry(1));
    click(cx, &win, "launcher-card-locate");
    let chosen = here.clone();
    cx.simulate_path_prompt_response(move |_| Some(vec![chosen]));
    cx.run_until_parked();
    let list = estel_io::recent::read(&places.recent_file());
    let paths: Vec<&Path> = list.iter().map(|entry| entry.path.as_path()).collect();
    assert_eq!(
        paths,
        [here.as_path()],
        "one entry, the gone one gone: {gone:?}"
    );
}
