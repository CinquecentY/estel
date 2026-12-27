//! Every colour comes from the theme file. This reads the program's source
//! (comments included) and looks for colour values anywhere else.

use std::path::{Path, PathBuf};

/// Names that make a colour when called.
const COLOUR_FUNCTIONS: [&str; 13] = [
    "rgb",
    "rgba",
    "hsl",
    "hsla",
    "black",
    "white",
    "red",
    "green",
    "blue",
    "yellow",
    "opaque_grey",
    "transparent_black",
    "transparent_white",
];

/// Types written out field by field.
const COLOUR_TYPES: [&str; 3] = ["Rgba {", "Hsla {", "Color {"];

fn is_identifier(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// The first colour value found in a line of source.
fn colour_value(line: &str) -> Option<String> {
    for (at, _) in line.match_indices('#') {
        let digits = line[at + 1..]
            .chars()
            .take_while(char::is_ascii_hexdigit)
            .count();
        let after = line[at + 1 + digits..].chars().next();
        if matches!(digits, 3 | 4 | 6 | 8) && !after.is_some_and(is_identifier) {
            return Some(format!("hex colour {}", &line[at..at + 1 + digits]));
        }
    }
    for (at, _) in line.match_indices("0x") {
        let digits = line[at + 2..]
            .chars()
            .take_while(|ch| ch.is_ascii_hexdigit() || *ch == '_')
            .count();
        let before = line[..at].chars().next_back();
        if matches!(digits, 6 | 8) && !before.is_some_and(is_identifier) {
            return Some(format!("colour number {}", &line[at..at + 2 + digits]));
        }
    }
    for name in COLOUR_FUNCTIONS {
        for (at, _) in line.match_indices(name) {
            let before = line[..at].chars().next_back();
            let after = line[at + name.len()..].chars().next();
            let is_call =
                after == Some('(') && !before.is_some_and(|ch| is_identifier(ch) || ch == '.');
            if is_call {
                return Some(format!("colour function {name}()"));
            }
        }
    }
    COLOUR_TYPES
        .iter()
        .find(|ty| line.contains(*ty))
        .map(|ty| format!("colour type {ty}"))
}

fn rust_files(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("a source folder") {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

/// Reads every file but `exempt` and returns how many were read and every
/// colour value found, as `path:line: what`.
fn colours_outside(files: &[PathBuf], exempt: &Path) -> (usize, Vec<String>) {
    let mut scanned = 0;
    let mut found = Vec::new();
    for path in files.iter().filter(|path| path.as_path() != exempt) {
        scanned += 1;
        let text = std::fs::read_to_string(path).expect("a source file");
        for (number, line) in text.lines().enumerate() {
            if let Some(what) = colour_value(line) {
                found.push(format!("{}:{}: {what}", path.display(), number + 1));
            }
        }
    }
    (scanned, found)
}

#[test]
fn no_colour_value_outside_the_theme_file() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rust_files(&here.join("src"), &mut files);
    rust_files(&here.join("../estel-workspace/src"), &mut files);
    assert!(
        files.iter().any(|path| path.ends_with("src/lib.rs")),
        "the scan did not find the program's source"
    );
    let theme_file = here.join("src").join("theme.rs");
    assert!(files.contains(&theme_file), "the theme file was not found");
    let (scanned, found) = colours_outside(&files, &theme_file);
    println!(
        "{scanned} source files scanned, {} colour values found outside the theme file",
        found.len()
    );
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn a_planted_colour_is_reported_and_only_this_crates_theme_file_is_exempt() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let write = |name: &str, text: &str| {
        let path = folder.path().join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
        std::fs::write(&path, text).expect("a file");
        path
    };
    let own_theme = write("ui/src/theme.rs", "let c = rgb(0x112233);\n");
    let clean = write("ui/src/lib.rs", "let c = theme.color(Token::BgApp);\n");
    let planted = write("ui/src/window.rs", "let c = opaque_grey(0.5, 1.0);\n");
    let other_theme = write("workspace/src/theme.rs", "let c = rgb(0x112233);\n");

    let files = [
        own_theme.clone(),
        clean,
        planted.clone(),
        other_theme.clone(),
    ];
    let (scanned, found) = colours_outside(&files, &own_theme);
    assert_eq!(scanned, 3);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert!(
        found
            .iter()
            .any(|hit| hit.starts_with(&planted.display().to_string()))
    );
    assert!(
        found
            .iter()
            .any(|hit| hit.starts_with(&other_theme.display().to_string()))
    );

    let (_, without) = colours_outside(std::slice::from_ref(&own_theme), &own_theme);
    assert!(without.is_empty());
}

#[test]
fn the_scan_finds_colour_values() {
    for line in [
        "let background = rgb(0x112233);",
        "    .bg(gpui_kit::rgba(0x11223344))",
        "let c = \"#D9A35B\";",
        "// the brand is #d9a",
        "let c = 0x11_22_33;",
        "div().bg(red())",
        "let c = gpui_kit::black();",
        "let c = Hsla { h: 0.0, s: 0.0, l: 0.0, a: 1.0 };",
        "let c = Color { red: 1, green: 2, blue: 3, alpha: 1.0 };",
        "let c = transparent_black();",
        "let c = opaque_grey(0.5, 1.0);",
        "let c = Hsla::opaque_grey(0.5, 1.0);",
    ] {
        assert!(colour_value(line).is_some(), "not found in: {line}");
    }
}

#[test]
fn the_scan_leaves_ordinary_code_alone() {
    for line in [
        "    .bg(theme.color(Token::BgApp).rgba())",
        "# A heading in a doc comment",
        "#[derive(Debug)]",
        "#![cfg_attr(all(not(debug_assertions)), windows_subsystem = \"windows\")]",
        "let hundred = 0x64;",
        "fn sred() {}",
        "let readiness = 3;",
        "let blueprint = whiteboard(1);",
    ] {
        assert_eq!(colour_value(line), None, "found in: {line}");
    }
}
