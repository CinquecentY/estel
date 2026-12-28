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

/// Where a toast puts a number.
pub const COUNT: &str = "{count}";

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

/// The buttons of the dialog for a folder that did not open.
pub const CANCEL: &str = "Cancel";
pub const CHOOSE_ANOTHER: &str = "Choose Another…";

/// A pin's right-click menu, and its spoken name.
pub const MARKER_MENU: &str = "Marker";
pub const EDIT_NOTE: &str = "Edit Note";
pub const KEEP_AS_TEXT: &str = "Keep as Text";
pub const DELETE_MARKER: &str = "Delete Marker";

/// The toast after a paste that holds scene-break lines.
pub const PASTED_WORDS: &str = "Pasted {count} words";
pub const PASTED_ONE_WORD: &str = "Pasted 1 word";
pub const MAKE_SCENE_BREAKS: &str = "Make {count} Scene Breaks";
pub const MAKE_ONE_SCENE_BREAK: &str = "Make 1 Scene Break";
pub const UNDO: &str = "Undo";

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
    CANCEL,
    CHOOSE_ANOTHER,
    MARKER_MENU,
    EDIT_NOTE,
    KEEP_AS_TEXT,
    DELETE_MARKER,
    PASTED_WORDS,
    PASTED_ONE_WORD,
    MAKE_SCENE_BREAKS,
    MAKE_ONE_SCENE_BREAK,
    UNDO,
    MINIMISE,
    MAXIMISE,
    RESTORE,
    CLOSE,
    ACTIVITY_RAIL,
    MANUSCRIPT,
    RESIZE_PANEL,
    RESIZE_HINT,
];

/// `count` with a comma between thousands, as counts are shown.
pub fn thousands(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The paste toast's line and its first link, with the real counts.
pub fn paste_toast(words: usize, breaks: usize) -> (String, String) {
    let line = if words == 1 {
        PASTED_ONE_WORD.to_owned()
    } else {
        PASTED_WORDS.replace(COUNT, &thousands(words))
    };
    let link = if breaks == 1 {
        MAKE_ONE_SCENE_BREAK.to_owned()
    } else {
        MAKE_SCENE_BREAKS.replace(COUNT, &thousands(breaks))
    };
    (line, link)
}

#[cfg(test)]
mod tests {
    use super::{ALL, paste_toast, thousands};

    #[test]
    fn counts_get_a_comma_between_thousands_and_the_toast_its_numbers() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(2140), "2,140");
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(
            paste_toast(2140, 3),
            (
                "Pasted 2,140 words".to_owned(),
                "Make 3 Scene Breaks".to_owned()
            )
        );
        assert_eq!(
            paste_toast(1, 1),
            ("Pasted 1 word".to_owned(), "Make 1 Scene Break".to_owned())
        );
    }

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
            .filter(|line| {
                line.starts_with("pub const ")
                    && !line.contains("FOLDER:")
                    && !line.contains("COUNT:")
            })
            .count();
        assert_eq!(declared, ALL.len());
    }
}
