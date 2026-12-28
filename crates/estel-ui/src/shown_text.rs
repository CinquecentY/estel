//! Every piece of wording the program itself shows or speaks: notices,
//! names, spoken labels and tooltips. The code uses these constants, so the
//! list below is the only place the wording lives, and a test reads all of
//! it. What the writer types, the names of their folders and stories, file
//! contents and lines written to standard error are not the program's
//! wording and are not here.
//!
//! A shown string written anywhere else is not checked.

/// The name of the program, as the title bar and the system show it.
pub const ESTEL: &str = "Estel";

/// Where a notice puts the name of a folder.
pub const FOLDER: &str = "{folder}";

pub const NOT_FOUND_TITLE: &str = "Folder not found";
pub const NOT_PROJECT_TITLE: &str = "This folder isn’t an Estel project";
pub const NOT_PROJECT_BODY: &str =
    "“{folder}” has no story in it. Start a new project, or choose another folder.";
pub const ALREADY_OPEN_TITLE: &str = "This project is already open";
pub const ALREADY_OPEN_BODY: &str = "“{folder}” is open in another Estel window.";
pub const CANNOT_OPEN_TITLE: &str = "This story can’t be opened";
pub const DAMAGED_BODY: &str =
    "Its reading order can’t be read. The file .story/manifest.yaml was left untouched.";
pub const UNWRITABLE_BODY: &str = "Its folder can’t be written to. Nothing was changed.";

/// What the window buttons are called aloud.
pub const MINIMISE: &str = "Minimise";
pub const MAXIMISE: &str = "Maximise";
pub const RESTORE: &str = "Restore";
pub const CLOSE: &str = "Close";

/// The column of view icons down the left edge, as it is called aloud.
pub const ACTIVITY_RAIL: &str = "Activity rail";
/// The Manuscript view: its rail icon, its tooltip and its dock's title.
pub const MANUSCRIPT: &str = "Manuscript";
/// A dock's edge: its spoken name and its tooltip.
pub const RESIZE_PANEL: &str = "Resize panel";
pub const RESIZE_HINT: &str = "Drag to resize · double-click to reset";

/// Every constant above.
#[cfg(test)]
const ALL: &[&str] = &[
    ESTEL,
    NOT_FOUND_TITLE,
    NOT_PROJECT_TITLE,
    NOT_PROJECT_BODY,
    ALREADY_OPEN_TITLE,
    ALREADY_OPEN_BODY,
    CANNOT_OPEN_TITLE,
    DAMAGED_BODY,
    UNWRITABLE_BODY,
    MINIMISE,
    MAXIMISE,
    RESTORE,
    CLOSE,
    ACTIVITY_RAIL,
    MANUSCRIPT,
    RESIZE_PANEL,
    RESIZE_HINT,
];

#[cfg(test)]
mod tests {
    use super::ALL;

    #[test]
    fn the_programs_own_wording_uses_typographic_quotes_and_apostrophes() {
        for text in ALL {
            assert!(
                !text.contains(['\'', '"']),
                "straight quote or apostrophe in shown text: {text}"
            );
        }
    }

    #[test]
    fn every_constant_of_the_module_is_in_the_list() {
        let source = include_str!("shown_text.rs");
        let declared = source
            .lines()
            .filter(|line| line.starts_with("pub const ") && !line.contains("FOLDER:"))
            .count();
        assert_eq!(declared, ALL.len());
    }
}
