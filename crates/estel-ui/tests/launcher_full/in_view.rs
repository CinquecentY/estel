//! The entry that takes the keyboard focus is scrolled into view, in rows
//! and in tiles, in the smallest window.

use super::*;

#[gpui_kit::test]
async fn the_focused_entry_is_scrolled_into_view(cx: &mut TestAppContext) {
    for view in [View::Rows, View::Tiles] {
        let places = Places::new().showing(view);
        let folders: Vec<PathBuf> = (0..200)
            .map(|at| places.parent.path().join(format!("Story {at}")))
            .collect();
        let entries: Vec<(&Path, &str, Option<u64>)> = folders
            .iter()
            .map(|folder| (folder.as_path(), "Story", Some(1_000)))
            .collect();
        places.list(&entries);
        let win = launcher(cx, &places).await;
        VisualTestContext::from_window(win.handle, cx)
            .simulate_resize(gpui_kit::size(gpui_kit::px(1024.0), gpui_kit::px(680.0)));
        draw(cx, &win);
        focus_entry(cx, &win, 0);
        for keys in ["down"; 25].into_iter().chain(["end", "up", "home"]) {
            press(cx, &win, keys);
            draw(cx, &win);
            let at = current(cx, &win).expect("an entry has the focus");
            let (list, row) = (
                bounds(cx, &win, "launcher-recents"),
                bounds(cx, &win, entry(at)),
            );
            assert!(
                row.top() >= list.top() && row.bottom() <= list.bottom(),
                "{view:?}, {keys} to {at}: {row:?} outside {list:?}"
            );
        }
        let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
    }
}
