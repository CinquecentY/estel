//! The Phosphor icons the program uses, compiled in as SVG text.
//!
//! Each icon goes by its Phosphor file name, such as `book-open-text`. Every
//! icon has the Regular weight; the icons of the activity rail, the dock
//! toggles and the milestones also have the Duotone weight, for their active
//! state.

use phosphor_svgs::style::{duotone, regular};

/// The weight an icon is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Duotone,
}

/// One icon: its Phosphor file name and its SVG text in each weight it has.
pub struct Icon {
    pub name: &'static str,
    pub regular: &'static str,
    pub duotone: Option<&'static str>,
}

macro_rules! icons {
    ($($name:literal => $konst:ident $(+ $duo:ident)?),* $(,)?) => {
        /// Every icon, by name.
        pub const ICONS: &[Icon] = &[
            $(Icon {
                name: $name,
                regular: regular::$konst,
                duotone: icons!(@duo $konst $($duo)?),
            }),*
        ];

        /// The name of the package's constant for each icon, in the order
        /// of [`ICONS`]. The package names each constant after the file it
        /// holds, so a test can tell that each name stands for its own file.
        #[cfg(test)]
        const CONSTANT_NAMES: &[&str] = &[$(stringify!($konst)),*];
    };
    (@duo $konst:ident) => { None };
    (@duo $konst:ident duotone) => { Some(duotone::$konst) };
}

icons! {
    // Activity rail
    "book-open-text" => BOOK_OPEN_TEXT + duotone,
    "books" => BOOKS + duotone,
    "notepad" => NOTEPAD + duotone,
    "cards-three" => CARDS_THREE + duotone,
    "clock-counter-clockwise" => CLOCK_COUNTER_CLOCKWISE + duotone,
    "gear-six" => GEAR_SIX + duotone,
    // Title bar, tab strip
    "magnifying-glass" => MAGNIFYING_GLASS,
    "sidebar-simple" => SIDEBAR_SIMPLE + duotone,
    "columns" => COLUMNS,
    "dots-three" => DOTS_THREE,
    // Trees and lists
    "folder-simple" => FOLDER_SIMPLE,
    "folder" => FOLDER,
    "file-text" => FILE_TEXT,
    "archive" => ARCHIVE,
    "caret-right" => CARET_RIGHT,
    "caret-down" => CARET_DOWN,
    "plus" => PLUS,
    // Canon header and filters
    "sliders-horizontal" => SLIDERS_HORIZONTAL,
    "funnel-simple" => FUNNEL_SIMPLE,
    // Formatting bar and block menu
    "text-b" => TEXT_B,
    "text-italic" => TEXT_ITALIC,
    "text-strikethrough" => TEXT_STRIKETHROUGH,
    "list-bullets" => LIST_BULLETS,
    "list-numbers" => LIST_NUMBERS,
    "asterisk" => ASTERISK,
    "chat-centered-text" => CHAT_CENTERED_TEXT,
    "quotes" => QUOTES,
    // The headings of the block menu, as its design draws them.
    "text-h-one" => TEXT_H_ONE,
    "text-h-two" => TEXT_H_TWO,
    "text-h-three" => TEXT_H_THREE,
    // Scene divider actions
    "scissors" => SCISSORS,
    "arrows-merge" => ARROWS_MERGE,
    // Launcher view switch
    "rows" => ROWS,
    "squares-four" => SQUARES_FOUR,
    // Settings categories
    "palette" => PALETTE,
    "pencil-simple" => PENCIL_SIMPLE,
    "text-aa" => TEXT_AA,
    "pulse" => PULSE,
    "clipboard" => CLIPBOARD,
    // Menus
    "eye-slash" => EYE_SLASH,
    "trash" => TRASH,
    // The current choice in a suggestion list (the Chronology picker).
    "check" => CHECK,
    // Drawn by the design on a pin's right-click menu (Keep as Text).
    "brackets-square" => BRACKETS_SQUARE,
    // Drawn by the design beside New Arc on the Manuscript's menus.
    "folders" => FOLDERS,
    "link" => LINK,
    "list-magnifying-glass" => LIST_MAGNIFYING_GLASS,
    // Command Palette, Raw Markdown Peek
    "terminal-window" => TERMINAL_WINDOW,
    "code" => CODE,
    // The Find strip's steps
    "arrow-up" => ARROW_UP,
    "arrow-down" => ARROW_DOWN,
    // Zen Mode in the Editor menu
    "arrows-out" => ARROWS_OUT,
    // Status and warnings
    "warning-circle" => WARNING_CIRCLE,
    "check-circle" => CHECK_CIRCLE,
    // The window that offers unsaved text back.
    "lifebuoy" => LIFEBUOY,
    // Milestones and progressions
    "push-pin-simple" => PUSH_PIN_SIMPLE + duotone,
    "diamonds-four" => DIAMONDS_FOUR,
    // Canon type fallbacks
    "user" => USER,
    "map-pin" => MAP_PIN,
    "sword" => SWORD,
    "cube" => CUBE,
    "scroll" => SCROLL,
    "flag" => FLAG,
    // Window controls
    "minus" => MINUS,
    "square" => SQUARE,
    "x" => X,
    // The modifier keys of macOS, in keycaps and menus.
    "control" => CONTROL,
    "option" => OPTION,
    "arrow-fat-up" => ARROW_FAT_UP,
    "command" => COMMAND,
    // The menu of a recent project.
    "image" => IMAGE,
    "folder-open" => FOLDER_OPEN,
    // The Estel menu.
    "info" => INFO,
    "sign-out" => SIGN_OUT,
}

/// Where asset paths of icons start.
const PREFIX: &str = "icons/";

/// The SVG text of the icon `name` in `weight`, or `None` when there is no
/// such icon or it has no such weight.
pub fn svg(name: &str, weight: Weight) -> Option<&'static str> {
    let icon = ICONS.iter().find(|icon| icon.name == name)?;
    match weight {
        Weight::Regular => Some(icon.regular),
        Weight::Duotone => icon.duotone,
    }
}

/// The asset path the program loads the icon by: the Phosphor file name
/// under `icons/`, as `icons/books.svg` or `icons/books-duotone.svg`.
pub fn path(name: &str, weight: Weight) -> String {
    match weight {
        Weight::Regular => format!("{PREFIX}{name}.svg"),
        Weight::Duotone => format!("{PREFIX}{name}-duotone.svg"),
    }
}

/// The SVG text an asset path made by [`path`] stands for, or `None` for
/// any other path.
pub fn load(asset_path: &str) -> Option<&'static str> {
    let file = asset_path.strip_prefix(PREFIX)?.strip_suffix(".svg")?;
    match file.strip_suffix("-duotone") {
        Some(name) => svg(name, Weight::Duotone),
        None => svg(file, Weight::Regular),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The icon names of the design's icon table, in its order, then the
    /// modifier keys of macOS.
    const DESIGN_NAMES: &[&str] = &[
        "book-open-text",
        "books",
        "notepad",
        "cards-three",
        "clock-counter-clockwise",
        "gear-six",
        "magnifying-glass",
        "sidebar-simple",
        "columns",
        "dots-three",
        "folder-simple",
        "folder",
        "file-text",
        "archive",
        "caret-right",
        "caret-down",
        "plus",
        "sliders-horizontal",
        "funnel-simple",
        "text-b",
        "text-italic",
        "text-strikethrough",
        "list-bullets",
        "list-numbers",
        "asterisk",
        "chat-centered-text",
        "quotes",
        "text-h-one",
        "text-h-two",
        "text-h-three",
        "scissors",
        "arrows-merge",
        "rows",
        "squares-four",
        "palette",
        "pencil-simple",
        "text-aa",
        "pulse",
        "clipboard",
        "eye-slash",
        "trash",
        "check",
        "brackets-square",
        "folders",
        "link",
        "list-magnifying-glass",
        "terminal-window",
        "code",
        "arrow-up",
        "arrow-down",
        "arrows-out",
        "warning-circle",
        "check-circle",
        "lifebuoy",
        "push-pin-simple",
        "diamonds-four",
        "user",
        "map-pin",
        "sword",
        "cube",
        "scroll",
        "flag",
        "minus",
        "square",
        "x",
        // Named by the design's keyboard keys, not its icon table.
        "control",
        "option",
        "arrow-fat-up",
        "command",
        // Named by the menu of a recent project.
        "image",
        "folder-open",
        // Named by the Estel menu.
        "info",
        "sign-out",
    ];

    /// The icons that are drawn in Duotone when active.
    const DUOTONE_NAMES: &[&str] = &[
        "book-open-text",
        "books",
        "notepad",
        "cards-three",
        "clock-counter-clockwise",
        "gear-six",
        "sidebar-simple",
        "push-pin-simple",
    ];

    #[test]
    fn each_name_stands_for_the_phosphor_file_of_that_name() {
        assert_eq!(CONSTANT_NAMES.len(), ICONS.len());
        for (icon, constant) in ICONS.iter().zip(CONSTANT_NAMES) {
            assert_eq!(constant.to_lowercase().replace('_', "-"), icon.name);
        }
        assert_eq!(
            svg("book-open-text", Weight::Regular),
            Some(regular::BOOK_OPEN_TEXT)
        );
        assert_eq!(
            svg("book-open-text", Weight::Duotone),
            Some(duotone::BOOK_OPEN_TEXT)
        );
    }

    #[test]
    fn every_icon_of_the_design_is_in_the_map_and_nothing_else() {
        let names: Vec<_> = ICONS.iter().map(|icon| icon.name).collect();
        assert_eq!(names, DESIGN_NAMES);
    }

    #[test]
    fn exactly_the_active_rail_dock_and_milestone_icons_have_duotone() {
        let duotone: Vec<_> = ICONS
            .iter()
            .filter(|icon| icon.duotone.is_some())
            .map(|icon| icon.name)
            .collect();
        assert_eq!(duotone, DUOTONE_NAMES);
    }

    #[test]
    fn every_svg_is_a_phosphor_svg_on_its_256_unit_grid() {
        for icon in ICONS {
            for (weight, text) in [
                (Weight::Regular, Some(icon.regular)),
                (Weight::Duotone, icon.duotone),
            ] {
                let Some(text) = text else { continue };
                assert!(
                    text.starts_with(
                        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" fill="currentColor">"#
                    ),
                    "{} {weight:?}",
                    icon.name
                );
                assert!(
                    text.contains("<path"),
                    "{} {weight:?} draws nothing",
                    icon.name
                );
                assert!(
                    text.trim_end().ends_with("</svg>"),
                    "{} {weight:?}",
                    icon.name
                );
                if weight == Weight::Duotone {
                    assert!(
                        text.contains(r#"opacity="0.2""#),
                        "{} has no 20 % secondary fill",
                        icon.name
                    );
                }
            }
        }
    }

    #[test]
    fn regular_and_duotone_are_different_drawings() {
        for icon in ICONS {
            if let Some(duotone) = icon.duotone {
                assert_ne!(duotone, icon.regular, "{}", icon.name);
            }
        }
    }

    #[test]
    fn each_path_loads_its_own_icon() {
        for icon in ICONS {
            assert_eq!(load(&path(icon.name, Weight::Regular)), Some(icon.regular));
            assert_eq!(load(&path(icon.name, Weight::Duotone)), icon.duotone);
        }
        assert_eq!(path("books", Weight::Duotone), "icons/books-duotone.svg");
    }

    #[test]
    fn an_unknown_name_or_path_gives_nothing() {
        assert_eq!(svg("lucide-chevron", Weight::Regular), None);
        assert_eq!(svg("", Weight::Regular), None);
        assert_eq!(svg("magnifying-glass", Weight::Duotone), None);
        assert_eq!(load("icons/lucide-chevron.svg"), None);
        assert_eq!(load("icons/books"), None);
        assert_eq!(load("books.svg"), None);
        assert_eq!(load("icons/.svg"), None);
        assert_eq!(load("icons/magnifying-glass-duotone.svg"), None);
    }
}
