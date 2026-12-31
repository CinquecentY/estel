use super::{ALL, container_count, paste_toast, status_counts, thousands, window_title};

#[test]
fn the_status_bar_reads_manuscript_or_selection_then_scene() {
    let read = |(a, b): (String, String)| format!("{a} · {b}");
    assert_eq!(
        read(status_counts(64_280, None, 1_842)),
        "Manuscript: 64,280 w · Scene: 1,842 w"
    );
    assert_eq!(
        read(status_counts(64_280, Some(17), 1_842)),
        "Selection: 17 w · Scene: 1,842 w"
    );
    assert_eq!(
        read(status_counts(0, None, 0)),
        "Manuscript: 0 w · Scene: 0 w"
    );
    assert_eq!(container_count("Chapter 14", 4120), "Chapter 14: 4,120 w");
}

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
fn the_recovery_wording_reads_as_the_design_writes_it() {
    use super::*;
    let (added, removed) = word_changes(84, 6);
    assert_eq!(
        format!(
            "{}{added}{WORDS_BETWEEN}{removed}",
            recovered_line("18:51", Some("18:40"))
        ),
        "Recovered 18:51 vs saved 18:40 · +84 w / −6 w"
    );
    assert_eq!(
        recovered_line("18:51", None),
        "Recovered 18:51 · Scene not found · "
    );
    assert_eq!(edited_line(Some("18:51")), "Text edited · 18:51");
    assert_eq!(recovered_files(2), "Files (2)");
    assert_eq!(
        damaged_toast(&[Some("The Gate".into())]),
        "Couldn’t read the recovered text of “The Gate”. It was set aside."
    );
    assert_eq!(
        damaged_toast(&[None]),
        "Couldn’t read the recovered text of a scene. It was set aside."
    );
    assert_eq!(
        damaged_toast(&[None, Some("A".into()), None]),
        "Couldn’t read the recovered text of 3 scenes. It was set aside."
    );
    let titles: Vec<String> = ["A", "B", "C", "D", "E", "F", "G", "H"]
        .map(String::from)
        .to_vec();
    assert_eq!(couldnt_save_titles(&titles[..1]), "Couldn’t save: A");
    assert_eq!(couldnt_save_titles(&titles[..2]), "Couldn’t save: A, B");
    assert_eq!(
        couldnt_save_titles(&titles[..6]),
        "Couldn’t save: A, B, C, D, E and 1 more"
    );
    assert_eq!(
        couldnt_save_titles(&titles),
        "Couldn’t save: A, B, C, D, E and 3 more"
    );
    assert_eq!(couldnt_save_files(1), "Estel couldn’t save 1 file.");
    use estel_io::creation::Kind;
    let check = "Check that the project folder is writable and the disk isn’t full.";
    for kind in [Kind::Scene, Kind::Chapter, Kind::Arc] {
        assert_eq!(
            couldnt_create(kind, Some(" The Lantern ")),
            format!("Couldn’t create “The Lantern”. {check}")
        );
        // Named as the title would be stored: one line, trimmed.
        assert_eq!(
            couldnt_create(kind, Some("  The\nLantern \r\n")),
            format!("Couldn’t create “The Lantern”. {check}")
        );
    }
    for (kind, word) in [
        (Kind::Scene, "scene"),
        (Kind::Chapter, "chapter"),
        (Kind::Arc, "arc"),
    ] {
        let plain = format!("Couldn’t create the {word}. {check}");
        assert_eq!(couldnt_create(kind, None), plain);
        assert_eq!(couldnt_create(kind, Some("  ")), plain);
    }
    assert_eq!(couldnt_save_files(2), "Estel couldn’t save 2 files.");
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

/// Whether `text` writes a shortcut itself, as only the keymap may.
fn writes_a_shortcut(text: &str) -> bool {
    [
        "Ctrl+", "Shift+", "Alt+", "Cmd", "\u{2318}", "\u{2325}", "\u{21E7}", "\u{2303}",
    ]
    .iter()
    .any(|written| text.contains(written))
}

#[test]
fn no_shown_text_writes_a_shortcut_itself() {
    for text in ALL {
        assert!(
            !writes_a_shortcut(text),
            "shortcut written into shown text: {text}"
        );
    }
}

#[test]
fn the_shortcut_guard_catches_every_written_form() {
    for text in [
        "Bold  Ctrl+B",
        "Press Shift+F10",
        "Alt+F4 closes",
        "Cmd W",
        "\u{2318}W",
        "\u{2325}F",
        "\u{21E7}\u{2318}M",
        "\u{2303}\u{2318}F",
    ] {
        assert!(writes_a_shortcut(text), "{text}");
    }
    assert!(!writes_a_shortcut("Esc to decide later"));
}

#[test]
fn every_constant_of_the_module_is_in_the_list() {
    let source = include_str!("../shown_text.rs");
    let declared = source
        .lines()
        .filter(|line| {
            line.starts_with("pub const ")
                && !line.starts_with("pub const FOLDER:")
                && !line.starts_with("pub const COUNT:")
                && !line.starts_with("pub const VERSION_NUMBER:")
                && !line.starts_with("pub const TITLE:")
        })
        .count();
    assert_eq!(declared, ALL.len());
}

#[test]
fn the_launcher_writes_no_word_of_its_lines_outside_this_module() {
    let entry = include_str!("../launcher/entry.rs");
    let recent = include_str!("../../../estel-io/src/recent.rs");
    for (file, text) in [("entry.rs", entry), ("recent.rs", recent)] {
        let code = text.split("#[cfg(test)]").next().unwrap_or_default();
        for written in [
            "\" words\"",
            "\"{} words\"",
            "\" · \"",
            " ago\"",
            "\"k\"",
            "}k\"",
        ] {
            assert!(!code.contains(written), "{file} writes {written}");
        }
    }
}

#[test]
fn a_story_window_is_named_by_its_story_and_the_launcher_by_the_program() {
    // (the story's title, the window's system title)
    let table = [
        (Some("Iron"), "Iron – Estel"),
        (Some("The Long Quay"), "The Long Quay – Estel"),
        (Some("Estel"), "Estel – Estel"),
        (Some(""), "Estel"),
        (Some("   "), "Estel"),
        (None, "Estel"),
    ];
    for (story, want) in table {
        assert_eq!(window_title(story), want, "{story:?}");
    }
}
