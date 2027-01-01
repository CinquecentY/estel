//! The list as cover tiles: the grid, the placeholder, the short counts,
//! the ring, and the choice of view kept across a restart.

use super::*;

fn seven(places: &Places) -> Vec<PathBuf> {
    let counts = [64_280, 112_400, 41_399, 18_900, 0, 999, 1_000];
    let folders: Vec<PathBuf> = (0..7)
        .map(|at| places.project(&format!("P{at}"), &format!("Project {at}")))
        .collect();
    let titles: Vec<String> = (0..7).map(|at| format!("Project {at}")).collect();
    let entries: Vec<(&Path, &str, Option<u64>)> = (0..7)
        .map(|at| (folders[at].as_path(), titles[at].as_str(), Some(counts[at])))
        .collect();
    places.list(&entries);
    folders
}

#[gpui_kit::test]
async fn tiles_stand_five_to_a_line_twenty_pixels_apart(cx: &mut TestAppContext) {
    let places = Places::new().showing(View::Tiles);
    seven(&places);
    let win = launcher(cx, &places).await;
    let first = bounds(cx, &win, entry(0));
    let second = bounds(cx, &win, entry(1));
    let sixth = bounds(cx, &win, entry(5));
    let cover = bounds(cx, &win, ("launcher-placeholder", 0usize));
    assert_eq!(
        (f32::from(cover.size.width), f32::from(cover.size.height)),
        (96.0, 144.0)
    );
    assert_eq!(f32::from(second.left() - first.right()), 20.0);
    assert_eq!(
        sixth.left(),
        first.left(),
        "the sixth starts the second line"
    );
    assert_eq!(f32::from(sixth.top() - first.bottom()), 20.0);
    let lines: Vec<String> = (0..7usize)
        .map(|at| {
            let line = text(cx, &win, ("launcher-recent-line", at));
            line.split(" · ").next().unwrap().to_owned()
        })
        .collect();
    assert_eq!(lines, ["64k", "112k", "41.3k", "18.9k", "0", "999", "1k"]);
}

#[gpui_kit::test]
async fn a_placeholder_shows_the_title_inside_its_tile_and_the_mark(cx: &mut TestAppContext) {
    let places = Places::new().showing(View::Tiles);
    let long = "The Very Long Title of a Story That Never Ends In Time";
    let a = places.project("A", long);
    places.list(&[(&a, long, None)]);
    let win = launcher(cx, &places).await;
    let tile = bounds(cx, &win, ("launcher-placeholder", 0usize));
    let title = bounds(cx, &win, ("launcher-placeholder-title", 0usize));
    assert_eq!(text(cx, &win, ("launcher-placeholder-title", 0usize)), long);
    assert!(
        f32::from(title.size.height) > 13.0 * 1.2 * 1.5,
        "the title wraps"
    );
    assert!(
        title.left() >= tile.left() && title.right() <= tile.right(),
        "{title:?} in {tile:?}"
    );
    assert!(shows(cx, &win, ("launcher-placeholder-mark", 0usize)));
}

#[gpui_kit::test]
async fn hover_the_open_menu_and_the_keyboard_ring_a_tile(cx: &mut TestAppContext) {
    let places = Places::new().showing(View::Tiles);
    seven(&places);
    let win = launcher(cx, &places).await;
    assert!(!shows(cx, &win, "focus-ring"));
    hover(cx, &win, entry(2));
    settle(cx, &win);
    // The hover ring is no focus ring, but it stands as one does.
    assert!(!shows(cx, &win, "focus-ring"));
    focus_entry(cx, &win, 3);
    let ring = bounds(cx, &win, "focus-ring-edge");
    let cover = bounds(cx, &win, ("launcher-placeholder", 3usize));
    assert_eq!(
        f32::from(cover.left() - ring.left()),
        3.0,
        "the ring stands 3 px out"
    );
}

#[gpui_kit::test]
async fn the_view_is_kept_across_a_restart_and_an_unknown_one_shows_rows(cx: &mut TestAppContext) {
    let places = Places::new();
    seven(&places);
    let win = launcher(cx, &places).await;
    assert!(
        shows(cx, &win, ("launcher-recent-path", 0usize)),
        "a new install shows rows"
    );
    click(cx, &win, ("launcher-view", 1usize));
    assert!(shows(cx, &win, ("launcher-placeholder", 0usize)));
    let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
    let written = std::fs::read_to_string(places.config_file()).unwrap();
    assert!(written.contains("launcher_view_mode: tiles"), "{written}");
    let win = launcher(cx, &places).await;
    assert!(shows(cx, &win, ("launcher-placeholder", 0usize)));
    let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
    std::fs::write(places.config_file(), "launcher_view_mode: shelves\n").unwrap();
    let win = launcher(cx, &places).await;
    assert!(!shows(cx, &win, ("launcher-placeholder", 0usize)));
    let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
    let kept = std::fs::read_to_string(places.config_file()).unwrap();
    assert!(kept.contains("shelves"), "{kept}");
}

#[gpui_kit::test]
async fn the_arrows_and_the_card_cross_the_second_line_of_tiles(cx: &mut TestAppContext) {
    let places = Places::new().showing(View::Tiles);
    let folders = seven(&places);
    for gone in [2, 6] {
        std::fs::remove_dir_all(&folders[gone]).unwrap();
    }
    let win = launcher(cx, &places).await;
    let line_of = |cx: &mut TestAppContext, at: usize| bounds(cx, &win, entry(at)).top();
    let (first, second) = (line_of(cx, 0), line_of(cx, 5));
    assert!(second > first, "two lines");
    focus_entry(cx, &win, 1);
    for (key, to) in [
        ("down", 6),
        ("up", 1),
        ("right", 2),
        ("right", 3),
        ("right", 4),
        ("right", 5),
        ("left", 4),
        ("down", 6),
        ("down", 6),
        ("up", 1),
        ("up", 1),
    ] {
        press(cx, &win, key);
        assert_eq!(current(cx, &win), Some(to), "{key} to {to}");
        let ring = bounds(cx, &win, "focus-ring-edge");
        let tile = bounds(cx, &win, entry(to));
        assert!(
            ring.top() < tile.top() && ring.bottom() > tile.top(),
            "{key}: the ring is on {to}"
        );
    }
    // The card of a gone tile comes under its own line.
    for (at, head) in [(2, 0), (6, 5)] {
        focus_entry(cx, &win, at);
        press(cx, &win, "enter");
        let card = bounds(cx, &win, "launcher-card");
        assert_eq!(line_of(cx, at), line_of(cx, head), "{at} keeps its line");
        let below = bounds(cx, &win, entry(at)).bottom();
        assert!(card.top() >= below, "{at}: the card under its line");
        if at == 2 {
            assert!(card.bottom() <= line_of(cx, 5), "and above the second line");
        }
        press(cx, &win, "escape");
    }
}
