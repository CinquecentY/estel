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
    /// The bubble over a selection and the `+` at the left of an empty line.
    pub bubble: bool,
}

/// What each choice of the setting shows.
pub fn tools(mode: Toolbar) -> Tools {
    Tools {
        bar: mode == Toolbar::Bar,
        bubble: mode == Toolbar::Bubble,
    }
}

/// What stands between a pane's tab strip and its page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bars {
    /// The Formatting toolbar setting.
    pub mode: Toolbar,
    /// The Find strip is open.
    pub find: bool,
    /// Raw Markdown Peek shows; its strip stands where the bar does.
    pub peek: bool,
}

/// How far the page starts below the top of its pane: the tab strip, the
/// breadcrumb, then the formatting bar or Peek's strip when either shows,
/// then the Find strip when it is open, each as drawn at `scale`.
pub fn page_top(bars: Bars, scale: f32) -> f32 {
    let bar = if tools(bars.mode).bar || bars.peek {
        super::FORMAT_BAR
    } else {
        0.0
    };
    let find = if bars.find {
        super::find_strip::FIND_STRIP
    } else {
        0.0
    };
    [crate::panes::STRIP, super::BREADCRUMB, bar, find]
        .map(|length| crate::panes::as_drawn(length, scale))
        .iter()
        .sum()
}

/// What decides whether the bubble shows over a page that offers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BubbleFacts {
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
    facts.focused
        && !facts.selection_empty
        && facts.one_scene
        && !facts.in_marker_source
        && !facts.dragging
        && !facts.dismissed
        && facts.drawn
}

/// Whether the `+` shows on a page that offers it: on the empty line that
/// holds the caret, in the page that has the focus, or while its menu is
/// open.
pub fn plus_shows(focused: bool, on_empty_line: bool, menu_open: bool) -> bool {
    on_empty_line && (focused || menu_open)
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
/// The room between the bubble's outer edge and a button's tooltip.
pub const BUBBLE_TOOLTIP_GAP: f32 = crate::kit::tooltip::CLEAR;
/// How far a button's tooltip stands from the button: the bubble's padding
/// and border lie between them before the gap.
pub const BUBBLE_TOOLTIP_FROM_BUTTON: f32 = BUBBLE_TOOLTIP_GAP + BUBBLE_PADDING + BUBBLE_BORDER;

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
/// The third value says whether it is above. None when nothing of the
/// selection is drawn.
pub fn bubble_place(fills: &[Fill], page: (f32, f32)) -> Option<(f32, f32, bool)> {
    let top = fills.iter().map(|fill| fill.1).reduce(f32::min)?;
    let bottom = fills.iter().map(|fill| fill.3).reduce(f32::max)?;
    let first: Vec<&Fill> = fills.iter().filter(|fill| fill.1 <= top).collect();
    let left = first.iter().map(|fill| fill.0).reduce(f32::min)?;
    let right = first.iter().map(|fill| fill.2).reduce(f32::max)?;
    let (width, height) = bubble_size();
    let over = top - BUBBLE_OFFSET - height;
    let above = over >= 0.0;
    let y = if above { over } else { bottom + BUBBLE_OFFSET };
    let x = ((left + right) / 2.0 - width / 2.0)
        .min(page.0 - width)
        .max(0.0);
    Some((x, y, above))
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
    fn each_choice_shows_its_own_tools() {
        let table = [
            (Toolbar::Bar, (true, false)),
            (Toolbar::Bubble, (false, true)),
            (Toolbar::Off, (false, false)),
        ];
        for (mode, (bar, bubble)) in table {
            assert_eq!(tools(mode), Tools { bar, bubble }, "{mode:?}");
        }
    }

    #[test]
    fn the_page_starts_under_every_bar_that_shows_and_nothing_else() {
        // Tab strip and breadcrumb: 34 + 26; the bar or Peek's strip: 30;
        // the Find strip: 32.
        let table = [
            (Toolbar::Bar, false, false, 90.0),
            (Toolbar::Bar, true, false, 122.0),
            (Toolbar::Bar, false, true, 90.0),
            (Toolbar::Bubble, false, false, 60.0),
            (Toolbar::Bubble, true, false, 92.0),
            (Toolbar::Bubble, false, true, 90.0),
            (Toolbar::Off, false, false, 60.0),
            (Toolbar::Off, true, false, 92.0),
            (Toolbar::Off, false, true, 90.0),
        ];
        for (mode, find, peek, top) in table {
            let bars = Bars { mode, find, peek };
            assert_eq!(page_top(bars, 1.0), top, "{bars:?}");
        }
    }

    fn showing() -> BubbleFacts {
        BubbleFacts {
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
        let off: [Hides; 7] = [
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
    fn the_plus_shows_on_the_caret_line_of_the_focused_page_or_while_its_menu_is_open() {
        for focused in [false, true] {
            for empty in [false, true] {
                for open in [false, true] {
                    assert_eq!(
                        plus_shows(focused, empty, open),
                        empty && (focused || open),
                        "focused={focused} empty={empty} open={open}"
                    );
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
            Some((400.0 - width / 2.0, 200.0 - 8.0 - height, true))
        );
        // Two rows: the first decides.
        assert_eq!(
            bubble_place(
                &[(300.0, 200.0, 700.0, 228.0), (100.0, 228.0, 200.0, 256.0)],
                page
            ),
            Some((500.0 - width / 2.0, 200.0 - 8.0 - height, true))
        );
        // No room above: under the lowest row.
        assert_eq!(
            bubble_place(
                &[(300.0, 10.0, 500.0, 38.0), (100.0, 38.0, 200.0, 66.0)],
                page
            ),
            Some((400.0 - width / 2.0, 66.0 + 8.0, false))
        );
        // Kept inside the page sideways.
        assert_eq!(
            bubble_place(&[(0.0, 200.0, 20.0, 228.0)], page),
            Some((0.0, 200.0 - 8.0 - height, true))
        );
        assert_eq!(
            bubble_place(&[(790.0, 200.0, 800.0, 228.0)], page),
            Some((800.0 - width, 200.0 - 8.0 - height, true))
        );
        assert_eq!(bubble_place(&[], page), None);
    }

    #[test]
    fn the_plus_stands_left_of_the_column_and_inside_the_page() {
        assert_eq!(plus_place(120.0, 300.0, 28.0), (84.0, 302.0));
        assert_eq!(plus_place(20.0, 300.0, 28.0), (0.0, 302.0));
    }

    /// Every action a block of text can be made by: the paragraph styles
    /// but body text, the two lists and the scene break.
    fn block_actions() -> Vec<Box<dyn gpui_kit::Action>> {
        use crate::actions::*;
        use estel_core::edit::Style;
        let mut actions: Vec<Box<dyn gpui_kit::Action>> = (1..=6)
            .map(|level| {
                Box::new(SetBlockStyle(Style::Heading(level))) as Box<dyn gpui_kit::Action>
            })
            .collect();
        actions.push(Box::new(SetBlockStyle(Style::Quote)));
        actions.push(Box::new(ToggleBulletList));
        actions.push(Box::new(ToggleNumberedList));
        actions.push(Box::new(InsertSceneBreak));
        actions
    }

    /// The block menu, the palette and the bar offer the same blocks: each
    /// block has one palette command that runs its action, named after it
    /// and acting where the block can be made; each palette command that
    /// makes a block is in the menu; the bar's style list holds body text and
    /// exactly the menu's styles; the bar's buttons for a block show the
    /// block's name and icon.
    #[test]
    fn the_block_menu_the_palette_and_the_bar_offer_the_same_blocks() {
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
        let commands = &crate::commands::COMMANDS;
        let runs = |command: &crate::commands::Command, action: &dyn gpui_kit::Action| {
            command.action().is_some_and(|own| own.partial_eq(action))
        };
        // Menu to palette.
        for block in &BLOCKS {
            let action = action_of(block.command);
            let found: Vec<_> = commands
                .iter()
                .filter(|command| runs(command, action.as_ref()))
                .collect();
            assert_eq!(found.len(), 1, "{} has one palette command", block.name);
            let command = found[0];
            assert!(
                command.name.ends_with(block.name),
                "{} is named after {}",
                command.name,
                block.name
            );
            let when = match block.command {
                Command::Style(style) => crate::commands::When::NotStyle(style),
                _ => crate::commands::When::Page,
            };
            assert_eq!(
                command.when, when,
                "{} acts where the block can be made",
                command.id
            );
            assert!(
                estel_assets::icons::ICONS
                    .iter()
                    .any(|icon| icon.name == block.icon),
                "{}",
                block.icon
            );
        }
        // Palette to menu.
        for action in block_actions() {
            let in_palette = commands
                .iter()
                .any(|command| runs(command, action.as_ref()));
            let in_menu = BLOCKS
                .iter()
                .any(|block| action_of(block.command).partial_eq(action.as_ref()));
            assert_eq!(
                in_palette,
                in_menu,
                "{} in the palette and the menu",
                action.name()
            );
        }
        // The bar's style list: body text and the menu's styles.
        let mut menu_styles: Vec<estel_core::edit::Style> = vec![estel_core::edit::Style::Body];
        menu_styles.extend(BLOCKS.iter().filter_map(|block| match block.command {
            Command::Style(style) => Some(style),
            _ => None,
        }));
        assert_eq!(super::super::STYLES.to_vec(), menu_styles);
        for block in &BLOCKS {
            if let Command::Style(style) = block.command {
                assert_eq!(super::super::style_name(style), block.name);
            }
        }
        // The bar's buttons that make a block.
        for button in &super::super::BUTTONS {
            if let Some(block) = BLOCKS.iter().find(|block| block.command == button.command) {
                assert_eq!((button.name, button.icon), (block.name, block.icon));
            }
        }
        assert_eq!(
            super::super::BUTTONS
                .iter()
                .filter(|button| BLOCKS.iter().any(|block| block.command == button.command))
                .count(),
            3,
            "the lists and the scene break have bar buttons"
        );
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
