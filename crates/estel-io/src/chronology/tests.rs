use super::*;
use crate::frontmatter::split;
use crate::text::normalize;

/// The label a file shows when it is read again.
fn shown(file: &str) -> Option<String> {
    label_of(parse(file).unwrap().as_ref())
}

/// The body of `file` as raw bytes after the closing fence, or the whole
/// file without one.
fn raw_body(file: &str) -> &str {
    let text = file.trim_start_matches('\u{feff}');
    let mut lines = text.split_inclusive('\n');
    let Some(first) = lines.next().filter(|line| is_fence(line)) else {
        return text;
    };
    let mut at = first.len();
    for line in lines {
        at += line.len();
        if is_fence(line) {
            return &text[at..];
        }
    }
    text
}

const TYPED: &[&str] = &[
    "Day 14",
    "Day 14 — Dusk",
    "Dawn: the second day",
    "# not a comment",
    "“curly” and ‘single’",
    "\"straight\" and 'single'",
    "- not a list",
    "[not a list]",
    "{not a map}",
    "14",
    "true",
    "null",
    "~",
    "2026-12-29",
    "1.5",
    "yes",
    "@at",
    "`tick",
    "*star",
    "&anchor",
    "!tag",
    "%percent",
    "a #hash inside",
    "ends with colon:",
    "Ночь четырнадцатого дня",
    "第十四日の夕暮れ",
    "يوم ١٤",
];

#[test]
fn every_typed_label_reads_back_as_typed() {
    let long = "Day 14 — Dusk, ".repeat(80);
    let mut typed: Vec<String> = TYPED.iter().map(|s| (*s).to_owned()).collect();
    typed.push(long.trim().to_owned());
    for label in &typed {
        let file = "---\nid: scn_00000001\ntitle: A\n---\n\nBody.\n";
        let written = set_label(file, Some(label)).unwrap().expect("changed");
        assert_eq!(
            shown(&written).as_deref(),
            Some(label.as_str()),
            "{label:?}"
        );
        assert_eq!(raw_body(&written), raw_body(file), "{label:?}");
        let line = line_of(label);
        assert!(!line.contains('\n'), "{label:?}");
    }
}

#[test]
fn labels_are_trimmed_and_kept_on_one_line() {
    let file = "---\ntitle: A\n---\n\nBody.\n";
    let written = set_label(file, Some("  Day\n14\t— Dusk  "))
        .unwrap()
        .unwrap();
    assert_eq!(shown(&written).as_deref(), Some("Day 14 — Dusk"));
}

#[test]
fn plain_text_is_written_plain() {
    assert_eq!(line_of("Day 14 — Dusk"), "chronology: Day 14 — Dusk");
    assert_eq!(line_of("14"), "chronology: \"14\"");
    assert_eq!(line_of("true"), "chronology: \"true\"");
}

/// Each shape of file, with the label set, changed and removed: the body
/// and every other line keep their bytes.
#[test]
fn the_body_and_every_other_line_keep_their_bytes() {
    let files = [
        "Just prose.\n\nMore prose.\n",
        "---\nid: scn_00000001\ntitle: The Arrival\n---\n\nBody.\n",
        "---\nid: scn_00000001\ntitle: The Arrival\nchronology: Day 3\n---\n\nBody.\n",
        "---\nid: scn_00000001\nchronology: \"Day: 3\"\ntitle: The Arrival\n---\n\nBody.\n",
        "---\nid: scn_00000001\nchronology: >\n  Day 3\n  at dusk\ntitle: T\n---\n\nBody.\n",
        "---\n# a comment\nz_unknown: [1, 2]\ntitle:   'Odd'   # kept\nmap:\n  inner: 1\nid: scn_00000001\n---\n\nBody *text*.\n",
        "---\r\nid: scn_00000001\r\ntitle: T\r\nchronology: Day 3\r\n---\r\n\r\nBody.\r\nMore.\r\n",
        "\u{feff}---\nid: scn_00000001\ntitle: T\n---\n\nBody.\n",
        "---\n---\nBody right away.\n",
        "---\nid: scn_00000001\n---\nBody.",
        "---\nchronology:\n- a\n- b\ntitle: T\n---\n\nBody.\n",
    ];
    for file in files {
        for label in [Some("Day 14 — Dusk"), Some("14"), None] {
            let Some(written) = set_label(file, label).unwrap() else {
                assert_eq!(shown(file).as_deref(), label, "{file:?}");
                continue;
            };
            assert_eq!(shown(&written).as_deref(), label, "{file:?} {label:?}");
            // A new block stands one blank line above the untouched text.
            let body = raw_body(&written);
            let body = if file.starts_with("---") || file.starts_with('\u{feff}') {
                body
            } else {
                body.strip_prefix('\n').unwrap()
            };
            assert_eq!(body, raw_body(file), "{file:?} {label:?}");
            if file.starts_with('\u{feff}') {
                assert!(written.starts_with('\u{feff}'));
            }
        }
    }
}

#[test]
fn a_file_without_front_matter_gets_a_block_above_its_untouched_body() {
    let file = "Just prose.\r\n";
    let written = set_label(file, Some("Day 1")).unwrap().unwrap();
    // The block takes the file's own line ends.
    assert_eq!(
        written,
        "---\r\nchronology: Day 1\r\n---\r\n\r\nJust prose.\r\n"
    );
    assert_eq!(set_label(file, None).unwrap(), None);
    let plain = "Just prose.\n";
    assert_eq!(
        set_label(plain, Some("Day 1")).unwrap().unwrap(),
        "---\nchronology: Day 1\n---\n\nJust prose.\n"
    );
}

/// Each file with the label set (or taken away) gives exactly this text.
#[test]
fn each_shape_gives_exactly_the_expected_text() {
    let cases: &[(&str, Option<&str>, &str)] = &[
        // A comment under the label stays where it is.
        (
            "---\nid: a\nchronology: old\n  # keep me\ntitle: T\n---\n\nB\n",
            Some("new"),
            "---\nid: a\nchronology: new\n  # keep me\ntitle: T\n---\n\nB\n",
        ),
        (
            "---\nid: a\nchronology: old\n# keep me too\ntitle: T\n---\n\nB\n",
            None,
            "---\nid: a\n# keep me too\ntitle: T\n---\n\nB\n",
        ),
        // Comments between the items of a list stay; the items go.
        (
            "---\nchronology:\n  - a\n  # note\n  - b\ntitle: T\n---\n\nB\n",
            Some("Day 2"),
            "---\nchronology: Day 2\n  # note\ntitle: T\n---\n\nB\n",
        ),
        // A folded value is one entry, every indented line of it.
        (
            "---\nchronology: >\n  Day 3\n  # part of the text\ntitle: T\n---\n\nB\n",
            Some("Day 4"),
            "---\nchronology: Day 4\ntitle: T\n---\n\nB\n",
        ),
        // Quoted keys and blanks before the colon are the same key.
        (
            "---\n\"chronology\": old\ntitle: T\n---\n\nB\n",
            Some("new"),
            "---\nchronology: new\ntitle: T\n---\n\nB\n",
        ),
        (
            "---\n'chronology': old\ntitle: T\n---\n\nB\n",
            Some("new"),
            "---\nchronology: new\ntitle: T\n---\n\nB\n",
        ),
        (
            "---\nchronology : old\ntitle: T\n---\n\nB\n",
            None,
            "---\ntitle: T\n---\n\nB\n",
        ),
        (
            "---\n'title': T\nid: a\n---\n\nB\n",
            Some("Day 1"),
            "---\n'title': T\nchronology: Day 1\nid: a\n---\n\nB\n",
        ),
        (
            "---\r\nid: a\r\ntitle: T\r\n---\r\n\r\nB\r\n",
            Some("Day 1"),
            "---\r\nid: a\r\ntitle: T\r\nchronology: Day 1\r\n---\r\n\r\nB\r\n",
        ),
    ];
    for (file, label, expected) in cases {
        assert_eq!(
            set_label(file, *label).unwrap().as_deref(),
            Some(*expected),
            "{file:?}"
        );
    }
}

#[test]
fn a_new_line_goes_after_title_else_after_id_else_last() {
    let set = |file: &str| set_label(file, Some("D")).unwrap().unwrap();
    assert_eq!(
        set("---\nid: x\ntitle: T\nz: 1\n---\n"),
        "---\nid: x\ntitle: T\nchronology: D\nz: 1\n---\n"
    );
    assert_eq!(
        set("---\nid: x\nz: 1\n---\n"),
        "---\nid: x\nchronology: D\nz: 1\n---\n"
    );
    assert_eq!(set("---\nz: 1\n---\n"), "---\nz: 1\nchronology: D\n---\n");
    assert_eq!(set("---\n---\n"), "---\nchronology: D\n---\n");
}

#[test]
fn an_unchanged_or_empty_commit_on_an_unset_label_writes_nothing() {
    let file = "---\ntitle: T\nchronology: Day 3\n---\n\nBody.\n";
    assert_eq!(set_label(file, Some("Day 3")).unwrap(), None);
    assert_eq!(set_label(file, Some("  Day 3 ")).unwrap(), None);
    let unset = "---\ntitle: T\n---\n\nBody.\n";
    assert_eq!(set_label(unset, None).unwrap(), None);
    assert_eq!(set_label(unset, Some("   ")).unwrap(), None);
    // A list is no label: an empty commit leaves it alone.
    let list = "---\nchronology:\n- a\n---\n";
    assert_eq!(shown(list), None);
    assert_eq!(set_label(list, None).unwrap(), None);
}

#[test]
fn a_hand_written_value_shows_as_written_and_a_commit_replaces_the_whole_entry() {
    assert_eq!(shown("---\nchronology: 14\n---\n").as_deref(), Some("14"));
    assert_eq!(
        shown("---\nchronology: true\n---\n").as_deref(),
        Some("true")
    );
    assert_eq!(shown("---\nchronology: {a: 1}\n---\n"), None);
    let list = "---\nchronology:\n  - a\n  - b\ntitle: T\n---\n";
    let written = set_label(list, Some("Day 2")).unwrap().unwrap();
    assert_eq!(written, "---\nchronology: Day 2\ntitle: T\n---\n");
}

#[test]
fn a_file_whose_front_matter_cannot_be_read_is_refused() {
    for file in [
        "---\nid: a\nBody without a closing fence\n",
        "---\n- a\n- b\n---\nBody\n",
    ] {
        assert!(set_label(file, Some("Day 1")).is_err(), "{file:?}");
    }
}

#[test]
fn the_normalized_text_reads_as_the_project_reads_it() {
    let file = "---\r\ntitle: T\r\n---\r\n\r\nBody.\r\n";
    let written = set_label(file, Some("Day 9")).unwrap().unwrap();
    let text = normalize(&written);
    let parts = split(&text).unwrap();
    assert_eq!(parts.body, "\nBody.\n");
    assert!(written.contains("chronology: Day 9\r\n"));
}
