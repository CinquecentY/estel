//! File and folder names made from titles, and the paths a project stores.

use std::collections::HashSet;

/// The longest a name made from a title may be, in bytes, so that the name
/// with ` (99).md` stays well under every system's limit for one part of a
/// path.
pub const MOST_NAME_BYTES: usize = 120;

/// A title made safe for a file or folder name: no character a system
/// forbids, no blanks around it, no dot at its end, no name Windows
/// reserves, and at most [`MOST_NAME_BYTES`]. "Untitled" when nothing is
/// left.
pub fn safe_name(title: &str) -> String {
    let kept: String = title
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .filter(|c| !c.is_control())
        .collect();
    let mut name = trim(&kept).to_owned();
    if name.len() > MOST_NAME_BYTES {
        let mut end = MOST_NAME_BYTES;
        while !name.is_char_boundary(end) {
            end -= 1;
        }
        name.truncate(end);
        name = trim(&name).to_owned();
    }
    if name.is_empty() {
        return "Untitled".to_owned();
    }
    // Windows reserves these names with any extension, so the mark goes
    // before the first dot.
    let base_end = name.find('.').unwrap_or(name.len());
    let base = name[..base_end].to_ascii_uppercase();
    let reserved = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((base.starts_with("COM") || base.starts_with("LPT"))
            && base.len() == 4
            && matches!(base.as_bytes()[3], b'1'..=b'9'));
    if reserved {
        name.insert(base_end, '_');
    }
    name
}

fn trim(text: &str) -> &str {
    text.trim().trim_end_matches(['.', ' ']).trim()
}

/// The folder name of a container: its title made safe, or its label
/// ("Chapter", "Arc") when it has no title.
pub fn container_stem(title: &str, label: &str) -> String {
    if title.trim().is_empty() {
        safe_name(label)
    } else {
        safe_name(title)
    }
}

/// The names already used in one folder, compared without case as on every
/// system, so that a project made on one system opens on another.
#[derive(Debug, Default)]
pub struct Siblings(HashSet<String>);

impl Siblings {
    /// Siblings that already hold `names`.
    pub fn of<'a>(names: impl IntoIterator<Item = &'a str>) -> Self {
        Self(names.into_iter().map(str::to_lowercase).collect())
    }

    /// `stem` itself, or `stem (2)`, `stem (3)` and on when that is taken.
    pub fn claim(&mut self, stem: &str) -> String {
        let mut name = stem.to_owned();
        let mut n = 1;
        while !self.0.insert(name.to_lowercase()) {
            n += 1;
            name = format!("{stem} ({n})");
        }
        name
    }
}

/// Why a path stored in a project file cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BadPath {
    /// It starts at a root or a drive, or holds a backslash.
    NotRelative,
    /// One of its parts is empty, `.` or `..`.
    OddPart,
    /// It does not lie under `manuscript/`.
    OutsideManuscript,
}

/// Checks a path a project file stores for something under `manuscript/`:
/// relative, with `/` between its parts, no part empty, `.` or `..`, no
/// drive and no backslash. Such a path can never lead out of the project.
pub fn check_manuscript_path(path: &str) -> Result<(), BadPath> {
    if path.starts_with('/') || path.contains('\\') || path.contains(':') {
        return Err(BadPath::NotRelative);
    }
    if path
        .split('/')
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(BadPath::OddPart);
    }
    if path != "manuscript" && !path.starts_with("manuscript/") {
        return Err(BadPath::OutsideManuscript);
    }
    Ok(())
}

/// Whether the folder `outer` holds `inner`, by whole parts of the paths:
/// `manuscript/Arc` holds `manuscript/Arc/Ch` but not `manuscript/Arcs`.
pub fn folder_holds(outer: &str, inner: &str) -> bool {
    inner == outer
        || inner
            .strip_prefix(outer)
            .is_some_and(|rest| rest.starts_with('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_names_drop_what_a_file_name_cannot_hold() {
        assert_eq!(safe_name("The Arrival"), "The Arrival");
        assert_eq!(safe_name("Who Is Sera?"), "Who Is Sera");
        assert_eq!(safe_name("Ash: Before Dawn"), "Ash Before Dawn");
        assert_eq!(safe_name("Either/Or"), "EitherOr");
        assert_eq!(safe_name("Back\\Slash"), "BackSlash");
        assert_eq!(safe_name("And Then..."), "And Then");
        assert_eq!(safe_name("  Spaces Around  "), "Spaces Around");
        assert_eq!(safe_name("Tab\there"), "Tabhere");
        assert_eq!(safe_name("???"), "Untitled");
        assert_eq!(safe_name(""), "Untitled");
        assert_eq!(safe_name("“Run,” She Said"), "“Run,” She Said");
    }

    #[test]
    fn names_windows_reserves_get_a_mark_before_the_first_dot() {
        assert_eq!(safe_name("CON"), "CON_");
        assert_eq!(safe_name("aux"), "aux_");
        assert_eq!(safe_name("com7.notes"), "com7_.notes");
        assert_eq!(safe_name("CON.txt"), "CON_.txt");
        assert_eq!(safe_name("lpt1.a.b"), "lpt1_.a.b");
        assert_eq!(safe_name("Console"), "Console");
        assert_eq!(safe_name("COM0"), "COM0");
    }

    #[test]
    fn a_long_title_is_cut_on_a_character_boundary() {
        assert_eq!(safe_name(&"é".repeat(100)).len(), 120);
        assert_eq!(safe_name(&"a".repeat(300)).len(), 120);
        // The cut leaves no blank or dot at the end.
        let cut = safe_name(&format!("{} .x", "a".repeat(119)));
        assert_eq!(cut, "a".repeat(119));
    }

    #[test]
    fn an_unnamed_container_takes_its_label() {
        assert_eq!(container_stem("", "Chapter"), "Chapter");
        assert_eq!(container_stem("  ", "Arc"), "Arc");
        assert_eq!(container_stem("Arc One", "Arc"), "Arc One");
    }

    #[test]
    fn clashing_names_get_a_number_without_regard_to_case() {
        let mut siblings = Siblings::default();
        assert_eq!(siblings.claim("Chapter"), "Chapter");
        assert_eq!(siblings.claim("Chapter"), "Chapter (2)");
        assert_eq!(siblings.claim("chapter"), "chapter (3)");
        assert_eq!(siblings.claim("The Lamp"), "The Lamp");
        let mut taken = Siblings::of(["The Arrival"]);
        assert_eq!(taken.claim("the arrival"), "the arrival (2)");
    }

    #[test]
    fn only_relative_paths_under_the_manuscript_are_accepted() {
        assert_eq!(check_manuscript_path("manuscript/Arc One/a.md"), Ok(()));
        assert_eq!(check_manuscript_path("manuscript"), Ok(()));
        for path in ["/etc/passwd", "C:/x.md", "manuscript\\a.md", "c:x.md"] {
            assert_eq!(
                check_manuscript_path(path),
                Err(BadPath::NotRelative),
                "{path}"
            );
        }
        for path in [
            "manuscript/../x.md",
            "manuscript//a.md",
            "manuscript/./a.md",
            "",
        ] {
            assert_eq!(check_manuscript_path(path), Err(BadPath::OddPart), "{path}");
        }
        for path in ["notes/a.md", "manuscripts/a.md", ".story/manifest.yaml"] {
            assert_eq!(
                check_manuscript_path(path),
                Err(BadPath::OutsideManuscript),
                "{path}"
            );
        }
    }

    #[test]
    fn a_folder_holds_only_what_lies_under_its_whole_name() {
        assert!(folder_holds("manuscript/Arc", "manuscript/Arc/Ch"));
        assert!(folder_holds("manuscript/Arc", "manuscript/Arc"));
        assert!(!folder_holds("manuscript/Arc", "manuscript/Arcs"));
        assert!(!folder_holds("manuscript/Arc/Ch", "manuscript/Arc"));
    }
}
