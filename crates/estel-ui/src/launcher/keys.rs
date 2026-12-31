//! The keys of the launcher's recent list: one key context, one action
//! carrying the key, and one rule for where the arrows lead.

use gpui_kit::{App, KeyBinding};

/// The key context of the recent list.
pub const LIST_CONTEXT: &str = "LauncherList";

/// How many tiles stand on one line.
pub const TILES_PER_LINE: usize = 5;

/// A key of the recent list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListKey {
    Up,
    Down,
    Left,
    Right,
    First,
    Last,
    Open,
    Remove,
    Close,
}

/// A key pressed in the recent list.
#[derive(Clone, PartialEq, Debug, gpui_kit::Action)]
#[action(namespace = estel, no_json)]
pub struct RecentKey(pub ListKey);

pub(crate) fn bind_keys(cx: &mut App) {
    let list = Some(LIST_CONTEXT);
    let key = |keys, key| KeyBinding::new(keys, RecentKey(key), list);
    cx.bind_keys([
        key("up", ListKey::Up),
        key("down", ListKey::Down),
        key("left", ListKey::Left),
        key("right", ListKey::Right),
        key("home", ListKey::First),
        key("end", ListKey::Last),
        key("enter", ListKey::Open),
        key("delete", ListKey::Remove),
        key("escape", ListKey::Close),
        KeyBinding::new("shift-f10", crate::OpenContextMenu, list),
        KeyBinding::new("menu", crate::OpenContextMenu, list),
    ]);
}

/// The entry an arrow, `Home` or `End` leads to from `at` in a list of
/// `count`, as rows or as tiles. Rows go up and down and stop at the ends;
/// tiles go left and right in reading order across the lines, and up and
/// down by a line, to the last tile when the line below is shorter. With
/// nothing current, any of them lands on the first entry.
pub fn step(tiles: bool, count: usize, at: Option<usize>, key: ListKey) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let Some(at) = at.map(|at| at.min(last)) else {
        return Some(if key == ListKey::Last { last } else { 0 });
    };
    let line = TILES_PER_LINE;
    Some(match (tiles, key) {
        (_, ListKey::First) => 0,
        (_, ListKey::Last) => last,
        (false, ListKey::Up) | (true, ListKey::Left) => at.saturating_sub(1),
        (false, ListKey::Down) | (true, ListKey::Right) => (at + 1).min(last),
        (true, ListKey::Up) if at >= line => at - line,
        (true, ListKey::Down) if at / line < last / line => (at + line).min(last),
        _ => at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ListKey::*;

    #[test]
    fn rows_move_up_and_down_and_stop_at_the_ends() {
        for (count, at, key, to) in [
            (3, Some(1), Up, Some(0)),
            (3, Some(0), Up, Some(0)),
            (3, Some(1), Down, Some(2)),
            (3, Some(2), Down, Some(2)),
            (3, Some(1), Left, Some(1)),
            (3, Some(1), Right, Some(1)),
            (3, Some(1), First, Some(0)),
            (3, Some(0), Last, Some(2)),
            (1, Some(0), Down, Some(0)),
            (1, Some(0), Up, Some(0)),
            (0, None, Down, None),
            (0, None, Last, None),
            (3, None, Down, Some(0)),
            (3, None, Last, Some(2)),
            (3, Some(7), Up, Some(1)),
        ] {
            assert_eq!(step(false, count, at, key), to, "{count} {at:?} {key:?}");
        }
    }

    #[test]
    fn tiles_move_through_the_grid_in_reading_order() {
        // Twelve tiles: lines of 0 to 4, 5 to 9, and 10 and 11.
        for (at, key, to) in [
            (0, Left, 0),
            (0, Right, 1),
            (4, Right, 5),
            (5, Left, 4),
            (11, Right, 11),
            (2, Up, 2),
            (7, Up, 2),
            (2, Down, 7),
            (6, Down, 11),
            (9, Down, 11),
            (10, Down, 10),
            (11, Up, 6),
            (7, First, 0),
            (7, Last, 11),
        ] {
            assert_eq!(step(true, 12, Some(at), key), Some(to), "{at} {key:?}");
        }
        assert_eq!(step(true, 1, Some(0), Down), Some(0));
        assert_eq!(step(true, 1, Some(0), Right), Some(0));
        assert_eq!(step(true, 5, Some(3), Down), Some(3));
        assert_eq!(step(true, 0, None, Right), None);
    }
}
