//! What a page offers for formatting under each choice of the Formatting
//! toolbar setting, and the parts of the Bubble choice: the selection
//! bubble and the `+` of an empty line with its block menu. The rules are
//! here, once; the page draws the bubble and the `+` from its own frame, and
//! the window opens the block menu.

use estel_io::settings::Toolbar;

use crate::prose::commands::Command;
use crate::shown_text as shown;

/// What a page shows for formatting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tools {
    /// The 30 px bar under the breadcrumb.
    pub bar: bool,
    /// The bubble over a selection.
    pub bubble: bool,
    /// The `+` at the left of an empty line.
    pub plus: bool,
}

/// What each choice of the setting shows.
pub fn tools(mode: Toolbar) -> Tools {
    Tools {
        bar: mode == Toolbar::Bar,
        bubble: mode == Toolbar::Bubble,
        plus: mode == Toolbar::Bubble,
    }
}

/// How far the page starts below the top of its pane: the tab strip, the
/// breadcrumb and, when it shows, the formatting bar.
pub fn page_top(mode: Toolbar) -> f32 {
    let bar = if tools(mode).bar {
        super::FORMAT_BAR
    } else {
        0.0
    };
    crate::panes::STRIP + super::BREADCRUMB + bar
}

/// What decides whether the bubble shows over a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BubbleFacts {
    pub mode: Toolbar,
    /// The page has the keyboard focus. Everything that floats over the
    /// window takes it, except a toast.
    pub focused: bool,
    pub selection_empty: bool,
    /// Both ends of the selection lie in one scene.
    pub one_scene: bool,
    /// The selection lies in a marker whose source is open for editing.
    pub in_marker_source: bool,
    /// A press of the pointer is still growing the selection.
    pub dragging: bool,
    /// `Esc` was pressed on this selection.
    pub dismissed: bool,
    /// Some of the selection is drawn on the page.
    pub drawn: bool,
}

/// Whether the bubble shows.
pub fn bubble_shows(facts: &BubbleFacts) -> bool {
    tools(facts.mode).bubble
        && facts.focused
        && !facts.selection_empty
        && facts.one_scene
        && !facts.in_marker_source
        && !facts.dragging
        && !facts.dismissed
        && facts.drawn
}

/// Whether the `+` shows: in Bubble mode, on the empty line that holds the
/// caret, in the page that has the focus, or while its menu is open.
pub fn plus_shows(mode: Toolbar, focused: bool, on_empty_line: bool, menu_open: bool) -> bool {
    tools(mode).plus && on_empty_line && (focused || menu_open)
}

/// One block of the block menu: what it runs, its name, its icon and the
/// Markdown that makes it when typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block {
    pub command: Command,
    pub name: &'static str,
    pub icon: &'static str,
    pub hint: &'static str,
}

/// The blocks of the menu, in its order.
pub const BLOCKS: [Block; 7] = [
    Block {
        command: Command::Style(estel_core::edit::Style::Heading(1)),
        name: shown::HEADING_1,
        icon: "text-h-one",
        hint: "#",
    },
    Block {
        command: Command::Style(estel_core::edit::Style::Heading(2)),
        name: shown::HEADING_2,
        icon: "text-h-two",
        hint: "##",
    },
    Block {
        command: Command::Style(estel_core::edit::Style::Heading(3)),
        name: shown::HEADING_3,
        icon: "text-h-three",
        hint: "###",
    },
    Block {
        command: Command::Style(estel_core::edit::Style::Quote),
        name: shown::QUOTE,
        icon: "quotes",
        hint: ">",
    },
    Block {
        command: Command::BulletList,
        name: shown::BULLET_LIST,
        icon: "list-bullets",
        hint: "-",
    },
    Block {
        command: Command::NumberedList,
        name: shown::NUMBERED_LIST,
        icon: "list-numbers",
        hint: "1.",
    },
    Block {
        command: Command::SceneBreak,
        name: shown::SCENE_BREAK,
        icon: "asterisk",
        hint: "---",
    },
];

/// The bubble: its buttons, their icons, the gap and padding between them,
/// its border and corners, and how far it keeps from the selection.
pub const BUBBLE_BUTTON_WIDTH: f32 = 28.0;
pub const BUBBLE_BUTTON_HEIGHT: f32 = 26.0;
pub const BUBBLE_BUTTONS: usize = 3;
pub const BUBBLE_ICON: f32 = 16.0;
pub const BUBBLE_GAP: f32 = 1.0;
pub const BUBBLE_PADDING: f32 = 3.0;
pub const BUBBLE_BORDER: f32 = 1.0;
pub const BUBBLE_RADIUS: f32 = 8.0;
pub const BUBBLE_BUTTON_RADIUS: f32 = 4.0;
pub const BUBBLE_OFFSET: f32 = 8.0;
/// How far a bubble button's tooltip stands above it, as the bar's does.
pub const BUBBLE_TOOLTIP_GAP: f32 = 4.0;

/// The bubble's outer size.
pub const fn bubble_size() -> (f32, f32) {
    let buttons = BUBBLE_BUTTONS as f32;
    (
        buttons * BUBBLE_BUTTON_WIDTH
            + (buttons - 1.0) * BUBBLE_GAP
            + 2.0 * (BUBBLE_PADDING + BUBBLE_BORDER),
        BUBBLE_BUTTON_HEIGHT + 2.0 * (BUBBLE_PADDING + BUBBLE_BORDER),
    )
}

/// The `+`: its size, how far its left edge is left of the column, its
/// corners and its icon; the block menu's width, its icons, and how far it
/// hangs under the line.
pub const PLUS: f32 = 24.0;
pub const PLUS_LEFT: f32 = 36.0;
pub const PLUS_RADIUS: f32 = 4.0;
pub const PLUS_ICON: f32 = 14.0;
pub const BLOCK_MENU_WIDTH: f32 = 248.0;
pub const BLOCK_MENU_ICON: f32 = 16.0;
pub const BLOCK_MENU_GAP: f32 = 6.0;

/// A stretch of the selection as the page draws it: left, top, right and
/// bottom, from the page's top left corner.
pub type Fill = (f32, f32, f32, f32);

/// Where the bubble's top left corner goes for the drawn stretches `fills`
/// of the selection on a page `page` wide and high: centred over the
/// topmost row of the selection, its bottom edge 8 px above it; below the
/// lowest row when there is no room above; kept inside the page sideways.
/// None when nothing of the selection is drawn.
pub fn bubble_place(fills: &[Fill], page: (f32, f32)) -> Option<(f32, f32)> {
    let top = fills.iter().map(|fill| fill.1).reduce(f32::min)?;
    let bottom = fills.iter().map(|fill| fill.3).reduce(f32::max)?;
    let first: Vec<&Fill> = fills.iter().filter(|fill| fill.1 <= top).collect();
    let left = first.iter().map(|fill| fill.0).reduce(f32::min)?;
    let right = first.iter().map(|fill| fill.2).reduce(f32::max)?;
    let (width, height) = bubble_size();
    let above = top - BUBBLE_OFFSET - height;
    let y = if above >= 0.0 {
        above
    } else {
        bottom + BUBBLE_OFFSET
    };
    let x = ((left + right) / 2.0 - width / 2.0)
        .min(page.0 - width)
        .max(0.0);
    Some((x, y))
}

/// Where the `+` of an empty line goes, from the page's left and top edges:
/// 36 px left of the column, never past the page's left edge, centred on the
/// line box that starts `line_top` and is `line_height` high.
pub fn plus_place(column_left: f32, line_top: f32, line_height: f32) -> (f32, f32) {
    (
        (column_left - PLUS_LEFT).max(0.0),
        line_top + line_height / 2.0 - PLUS / 2.0,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The action whose key and palette command run `command`.
    fn action_of(command: Command) -> Box<dyn gpui_kit::Action> {
        use crate::actions::*;
        match command {
            Command::Bold => Box::new(ToggleBold),
            Command::Italic => Box::new(ToggleItalic),
            Command::Strike => Box::new(ToggleStrike),
            Command::Style(style) => Box::new(SetBlockStyle(style)),
            Command::BulletList => Box::new(ToggleBulletList),
            Command::NumberedList => Box::new(ToggleNumberedList),
            Command::SceneBreak => Box::new(InsertSceneBreak),
        }
    }

    #[test]
    fn each_choice_shows_its_own_tools_and_gives_the_bar_room_back() {
        let bars = super::super::BREADCRUMB + crate::panes::STRIP;
        let table = [
            (
                Toolbar::Bar,
                (true, false, false),
                bars + super::super::FORMAT_BAR,
            ),
            (Toolbar::Bubble, (false, true, true), bars),
            (Toolbar::Off, (false, false, false), bars),
        ];
        for (mode, (bar, bubble, plus), top) in table {
            assert_eq!(tools(mode), Tools { bar, bubble, plus }, "{mode:?}");
            assert_eq!(page_top(mode), top, "{mode:?}");
        }
    }

    fn showing() -> BubbleFacts {
        BubbleFacts {
            mode: Toolbar::Bubble,
            focused: true,
            selection_empty: false,
            one_scene: true,
            in_marker_source: false,
            dragging: false,
            dismissed: false,
            drawn: true,
        }
    }

    /// A fact that alone hides the bubble.
    type Hides = (&'static str, fn(&mut BubbleFacts));

    #[test]
    fn the_bubble_shows_only_when_every_fact_allows_it() {
        assert!(bubble_shows(&showing()));
        let off: [Hides; 9] = [
            ("bar", |f| f.mode = Toolbar::Bar),
            ("off", |f| f.mode = Toolbar::Off),
            ("not focused", |f| f.focused = false),
            ("empty", |f| f.selection_empty = true),
            ("two scenes", |f| f.one_scene = false),
            ("marker source", |f| f.in_marker_source = true),
            ("dragging", |f| f.dragging = true),
            ("dismissed", |f| f.dismissed = true),
            ("not drawn", |f| f.drawn = false),
        ];
        for (name, turn) in off {
            let mut facts = showing();
            turn(&mut facts);
            assert!(!bubble_shows(&facts), "{name}");
        }
    }

    #[test]
    fn the_plus_shows_on_the_caret_line_of_the_focused_page_in_bubble_mode_only() {
        for mode in Toolbar::ALL {
            for focused in [false, true] {
                for empty in [false, true] {
                    for open in [false, true] {
                        let expected = mode == Toolbar::Bubble && empty && (focused || open);
                        assert_eq!(
                            plus_shows(mode, focused, empty, open),
                            expected,
                            "{mode:?} focused={focused} empty={empty} open={open}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_bubble_sits_over_the_first_row_or_under_the_last() {
        let (width, height) = bubble_size();
        assert_eq!((width, height), (94.0, 34.0));
        let page = (800.0, 600.0);
        // One row: centred, 8 px above.
        assert_eq!(
            bubble_place(&[(300.0, 200.0, 500.0, 228.0)], page),
            Some((400.0 - width / 2.0, 200.0 - 8.0 - height))
        );
        // Two rows: the first decides.
        assert_eq!(
            bubble_place(
                &[(300.0, 200.0, 700.0, 228.0), (100.0, 228.0, 200.0, 256.0)],
                page
            ),
            Some((500.0 - width / 2.0, 200.0 - 8.0 - height))
        );
        // No room above: under the lowest row.
        assert_eq!(
            bubble_place(
                &[(300.0, 10.0, 500.0, 38.0), (100.0, 38.0, 200.0, 66.0)],
                page
            ),
            Some((400.0 - width / 2.0, 66.0 + 8.0))
        );
        // Kept inside the page sideways.
        assert_eq!(
            bubble_place(&[(0.0, 200.0, 20.0, 228.0)], page),
            Some((0.0, 200.0 - 8.0 - height))
        );
        assert_eq!(
            bubble_place(&[(790.0, 200.0, 800.0, 228.0)], page),
            Some((800.0 - width, 200.0 - 8.0 - height))
        );
        assert_eq!(bubble_place(&[], page), None);
    }

    #[test]
    fn the_plus_stands_left_of_the_column_and_inside_the_page() {
        assert_eq!(plus_place(120.0, 300.0, 28.0), (84.0, 302.0));
        assert_eq!(plus_place(20.0, 300.0, 28.0), (0.0, 302.0));
    }

    #[test]
    fn every_block_has_a_palette_command_that_runs_it_and_the_styles_match_the_bar() {
        let names: Vec<&str> = BLOCKS.iter().map(|block| block.name).collect();
        assert_eq!(
            names,
            [
                "Heading 1",
                "Heading 2",
                "Heading 3",
                "Quote",
                "Bullet List",
                "Numbered List",
                "Scene Break"
            ]
        );
        let hints: Vec<&str> = BLOCKS.iter().map(|block| block.hint).collect();
        assert_eq!(hints, ["#", "##", "###", ">", "-", "1.", "---"]);
        for block in &BLOCKS {
            let action = action_of(block.command);
            let command = crate::commands::COMMANDS
                .iter()
                .find(|command| {
                    command
                        .action()
                        .is_some_and(|own| own.partial_eq(action.as_ref()))
                })
                .unwrap_or_else(|| panic!("{} has a palette command", block.name));
            assert!(command.when.on_page(), "{} acts on the page", command.id);
            if let Command::Style(style) = block.command {
                assert!(super::super::STYLES.contains(&style), "{}", block.name);
                assert_eq!(super::super::style_name(style), block.name);
            }
            assert!(
                estel_assets::icons::ICONS
                    .iter()
                    .any(|icon| icon.name == block.icon),
                "{}",
                block.icon
            );
        }
    }

    #[test]
    fn nothing_offers_code_maths_or_tables() {
        let refused = ["code", "math", "table", "```", "~~~", "$$", "|"];
        let mut offered: Vec<String> = Vec::new();
        offered.extend(super::super::BUTTONS.iter().map(|b| b.name.to_owned()));
        offered.extend(super::super::BUTTONS.iter().map(|b| b.icon.to_owned()));
        offered.extend(
            super::super::STYLES
                .iter()
                .map(|s| super::super::style_name(*s).to_owned()),
        );
        offered.extend(
            BLOCKS
                .iter()
                .flat_map(|b| [b.name, b.icon, b.hint].map(str::to_owned)),
        );
        offered.extend(
            crate::commands::COMMANDS
                .iter()
                .map(|c| c.name.to_lowercase()),
        );
        offered.extend(crate::commands::COMMANDS.iter().map(|c| c.id.to_owned()));
        assert!(offered.len() > 60);
        for text in &offered {
            let lower = text.to_lowercase();
            for word in refused {
                assert!(!lower.contains(word), "{text} offers {word}");
            }
        }
    }
}
