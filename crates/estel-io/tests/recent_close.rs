//! What a clean close writes into the recent list, how a backdrop that is
//! too large is cut, and how a list with a damaged backdrop still reads.

use std::path::{Path, PathBuf};

use estel_io::recent::{
    self, BACKDROP_LIMIT, Backdrop, Changed, Kind, OutlineLine, RecentProject, Snippet,
};
use serde_json::{Value, json};

fn line(kind: Kind, title: &str, words: u64, current: bool) -> OutlineLine {
    OutlineLine {
        kind,
        title: title.into(),
        words,
        current,
    }
}

fn new_backdrop() -> Backdrop {
    Backdrop {
        scene: "The Ferry".into(),
        text: "She ran for the ferry.\n\nIt had gone.".into(),
        outline: vec![
            line(Kind::Chapter, "Crossing", 4200, false),
            line(Kind::Scene, "The Ferry", 1200, true),
        ],
    }
}

/// The same backdrop as the list is expected to hold it, written out by hand.
fn new_backdrop_json() -> Value {
    json!({
        "scene": "The Ferry",
        "text": "She ran for the ferry.\n\nIt had gone.",
        "outline": [
            {"kind": "chapter", "title": "Crossing", "words": 4200},
            {"kind": "scene", "title": "The Ferry", "words": 1200, "current": true}
        ]
    })
}

fn old_backdrop_json() -> Value {
    json!({
        "scene": "Harbour",
        "text": "The harbour was quiet.",
        "outline": [{"kind": "scene", "title": "Harbour", "words": 4, "current": true}]
    })
}

fn path_text(path: &Path) -> String {
    path.to_str().unwrap().to_owned()
}

struct Folders {
    _dir: tempfile::TempDir,
    root: PathBuf,
    list: PathBuf,
    alpha: PathBuf,
    beta: PathBuf,
}

fn folders() -> Folders {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let alpha = root.join("Alpha");
    let beta = root.join("Beta");
    std::fs::create_dir(&alpha).unwrap();
    std::fs::create_dir(&beta).unwrap();
    Folders {
        list: root.join("config").join(recent::FILE_NAME),
        _dir: dir,
        root,
        alpha,
        beta,
    }
}

/// Beta first, then Alpha with an old backdrop and keys of its own.
fn two_entries(f: &Folders, alpha_path: &Path) -> Value {
    json!([
        {"path": path_text(&f.beta), "title": "Beta", "time": "t-beta", "word_count": 10, "cover": "b.jpg"},
        {"path": path_text(alpha_path), "title": "Alpha", "time": "t-open", "word_count": 5,
         "backdrop": old_backdrop_json(), "pinned": true}
    ])
}

fn put(f: &Folders, value: &Value) {
    std::fs::create_dir_all(f.list.parent().unwrap()).unwrap();
    std::fs::write(&f.list, serde_json::to_vec_pretty(value).unwrap()).unwrap();
}

fn file_value(f: &Folders) -> Value {
    serde_json::from_slice(&std::fs::read(&f.list).unwrap()).unwrap()
}

fn snippets() -> [(&'static str, Snippet); 3] {
    [
        ("set", Snippet::Set(new_backdrop())),
        ("keep", Snippet::Keep),
        ("clear", Snippet::Clear),
    ]
}

/// Alpha's entry after the close, as `name` says its backdrop goes.
fn alpha_after(alpha_path: &Path, name: &str) -> Value {
    let mut entry = json!({"path": path_text(alpha_path), "title": "Alpha", "time": "t-close",
        "word_count": 777, "pinned": true});
    match name {
        "set" => entry["backdrop"] = new_backdrop_json(),
        "keep" => entry["backdrop"] = old_backdrop_json(),
        _ => {}
    }
    entry
}

fn close(f: &Folders, folder: &Path, snippet: Snippet) -> Changed {
    recent::closed(&f.list, folder, Some(777), "t-close".into(), snippet).unwrap()
}

#[test]
fn a_close_changes_only_its_own_entry_and_writes_nothing_when_it_is_gone() {
    for (name, snippet) in snippets() {
        // The entry is there: its count, time and backdrop change, nothing else.
        let f = folders();
        put(&f, &two_entries(&f, &f.alpha));
        let closed = close(&f, &f.alpha, snippet.clone());
        let expected = json!([
            {"path": path_text(&f.beta), "title": "Beta", "time": "t-beta", "word_count": 10, "cover": "b.jpg"},
            alpha_after(&f.alpha, name)
        ]);
        assert_eq!(file_value(&f), expected, "present, {name}");
        let Changed::Written(list) = closed else {
            panic!("present, {name}: {closed:?}");
        };
        assert_eq!(
            serde_json::to_value(&list).unwrap(),
            expected,
            "present, {name}"
        );

        // The same folder under another spelling is the same entry, and
        // keeps the spelling the list holds.
        let f = folders();
        let other = f.root.join("Beta").join("..").join("Alpha");
        put(&f, &two_entries(&f, &other));
        close(&f, &f.alpha, snippet.clone());
        let expected = json!([
            {"path": path_text(&f.beta), "title": "Beta", "time": "t-beta", "word_count": 10, "cover": "b.jpg"},
            alpha_after(&other, name)
        ]);
        assert_eq!(file_value(&f), expected, "other spelling, {name}");

        // The writer removed the entry while the project was open.
        let f = folders();
        let only_beta = json!([
            {"path": path_text(&f.beta), "title": "Beta", "time": "t-beta"}
        ]);
        put(&f, &only_beta);
        let before = std::fs::read(&f.list).unwrap();
        assert!(
            matches!(close(&f, &f.alpha, snippet.clone()), Changed::Kept(_)),
            "removed, {name}"
        );
        assert_eq!(std::fs::read(&f.list).unwrap(), before, "removed, {name}");

        // A damaged list is left exactly as it is.
        let f = folders();
        std::fs::create_dir_all(f.list.parent().unwrap()).unwrap();
        std::fs::write(&f.list, b"[{\"path\": \"Alpha\", \"title\"").unwrap();
        assert_eq!(
            close(&f, &f.alpha, snippet.clone()),
            Changed::Unreadable,
            "damaged, {name}"
        );
        assert_eq!(
            std::fs::read(&f.list).unwrap(),
            b"[{\"path\": \"Alpha\", \"title\"",
            "damaged, {name}"
        );

        // No list at all: none is made.
        let f = folders();
        assert_eq!(
            close(&f, &f.alpha, snippet.clone()),
            Changed::Missing,
            "missing, {name}"
        );
        assert!(!f.list.exists(), "missing, {name}");

        // A list written before backdrops existed.
        let f = folders();
        put(
            &f,
            &json!([{"path": path_text(&f.alpha), "title": "Alpha", "time": "t-open", "colour": "red"}]),
        );
        close(&f, &f.alpha, snippet);
        let mut expected = json!({"path": path_text(&f.alpha), "title": "Alpha", "time": "t-close",
            "word_count": 777, "colour": "red"});
        if name == "set" {
            expected["backdrop"] = new_backdrop_json();
        }
        assert_eq!(file_value(&f), json!([expected]), "older list, {name}");
    }
}

#[test]
fn opening_a_project_keeps_its_backdrop() {
    let f = folders();
    put(&f, &two_entries(&f, &f.alpha));
    let list = recent::read(&f.list);
    let list = recent::touched(list, &f.alpha, "Alpha", Some(6), "t-again".into());
    assert_eq!(list[0].path, f.alpha);
    assert_eq!(
        serde_json::to_value(&list[0]).unwrap()["backdrop"],
        old_backdrop_json()
    );
}

/// One list entry with `backdrop` set to the value given, and a key of its own.
fn entry_with(backdrop: Value) -> Value {
    json!({"path": "a", "title": "A", "time": "t", "cover": "c.jpg", "backdrop": backdrop})
}

#[test]
fn a_damaged_backdrop_never_costs_the_entry_or_the_list() {
    let good = |outline: Value| json!({"scene": "S", "text": "T", "outline": outline});
    let s = |title: &str, words: u64, current: bool| line(Kind::Scene, title, words, current);
    let cases: Vec<(&str, Value, Option<Backdrop>)> = vec![
        ("not an object", json!("x"), None),
        ("a list", json!([1, 2]), None),
        (
            "scene not text",
            json!({"scene": 3, "text": "T", "outline": []}),
            None,
        ),
        ("no text", json!({"scene": "S", "outline": []}), None),
        ("no outline", json!({"scene": "S", "text": "T"}), None),
        ("outline not a list", good(json!({"kind": "scene"})), None),
        (
            "fine",
            good(json!([
                {"kind": "arc", "title": "Book", "words": 9},
                {"kind": "chapter", "title": "One", "words": 8},
                {"kind": "scene", "title": "Here", "words": 7, "current": true}
            ])),
            Some(Backdrop {
                scene: "S".into(),
                text: "T".into(),
                outline: vec![
                    line(Kind::Arc, "Book", 9, false),
                    line(Kind::Chapter, "One", 8, false),
                    s("Here", 7, true),
                ],
            }),
        ),
        (
            "bad lines are skipped",
            good(json!([
                {"kind": "volume", "title": "V", "words": 1},
                {"kind": "scene", "words": 2},
                {"kind": "scene", "title": "Neg", "words": -2},
                {"kind": "scene", "title": "Yes", "words": 3, "current": "yes"},
                {"kind": "scene", "title": "Kept", "words": 4},
                "not a line",
                {"kind": "scene", "title": "Also", "words": 5, "current": false}
            ])),
            Some(Backdrop {
                scene: "S".into(),
                text: "T".into(),
                outline: vec![s("Kept", 4, false), s("Also", 5, false)],
            }),
        ),
    ];
    // A text made too large by hand is cut as a close cuts it.
    let mut cases = cases;
    cases.push((
        "a huge text",
        json!({"scene": "S", "text": "a".repeat(5000), "outline": []}),
        Some(Backdrop {
            scene: "S".into(),
            text: String::new(),
            outline: Vec::new(),
        }),
    ));
    for (name, value, expected) in cases {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(recent::FILE_NAME);
        let list = json!([entry_with(value), {"path": "b", "title": "B", "time": "t"}]);
        std::fs::write(&path, serde_json::to_vec(&list).unwrap()).unwrap();
        let read = recent::read(&path);
        assert_eq!(read.len(), 2, "{name}");
        assert_eq!(read[0].title, "A", "{name}");
        assert_eq!(read[0].extra["cover"], json!("c.jpg"), "{name}");
        assert_eq!(read[0].backdrop, expected, "{name}");
    }
}

#[test]
fn keys_inside_a_backdrop_that_estel_does_not_know_are_not_written_back() {
    let value = json!({"scene": "S", "text": "T", "outline": [], "mood": "grey"});
    let entry: RecentProject = serde_json::from_value(entry_with(value)).unwrap();
    let written = serde_json::to_value(&entry).unwrap();
    assert_eq!(
        written["backdrop"],
        json!({"scene": "S", "text": "T", "outline": []})
    );
}

#[test]
fn a_backdrop_too_large_loses_outline_ends_then_early_paragraphs_then_title_tail() {
    // Forty lines of 200 characters, the caret's at 30. In the file the rest
    // takes 71 bytes, the first line 298, each further one 292 and the
    // current one 27 more: thirteen lines fit, so lines 24 to 36 stay, the farther end going first and the
    // later end on a tie.
    let outline: Vec<_> = (0..40)
        .map(|i| {
            let title = format!("{i:03}{}", "x".repeat(197));
            line(Kind::Scene, &title, 1, i == 30)
        })
        .collect();
    let lines = Backdrop {
        scene: "S".into(),
        text: "Short.".into(),
        outline,
    };
    let kept: Vec<String> = (24..=36)
        .map(|i| format!("{i:03}{}", "x".repeat(197)))
        .collect();

    // Ten paragraphs of 500 bytes; a blank line is four bytes in the file.
    // Eight fit, so the first two go. The outline goes before any paragraph.
    let paragraphs: Vec<String> = (0..10).map(|i| format!("{i}{}", "a".repeat(499))).collect();
    let long_text = Backdrop {
        scene: "S".into(),
        text: paragraphs.join("\n\n"),
        outline: vec![
            line(Kind::Chapter, "C", 1, false),
            line(Kind::Scene, "S", 1, true),
        ],
    };

    // Quotes take two bytes each in the file: one paragraph of 1,500 fits.
    let quote = "\"".repeat(1500);
    let quotes = Backdrop {
        scene: "S".into(),
        text: format!("{quote}\n\n{quote}"),
        outline: Vec::new(),
    };

    // A control character takes six bytes: 700 of them never fit.
    let controls = Backdrop {
        scene: "S".into(),
        text: "\u{1}".repeat(700),
        outline: Vec::new(),
    };

    // A title of 5,000 two-byte letters: the text goes first, then the
    // title keeps 2,015 whole letters.
    let title = Backdrop {
        scene: "é".repeat(5000),
        text: "t".into(),
        outline: Vec::new(),
    };

    let small = new_backdrop();
    let cases: Vec<(&str, Backdrop, Backdrop)> = vec![
        ("small", small.clone(), small),
        (
            "outline",
            lines.clone(),
            Backdrop {
                outline: lines.outline[24..=36].to_vec(),
                ..lines
            },
        ),
        (
            "paragraphs",
            long_text,
            Backdrop {
                scene: "S".into(),
                text: paragraphs[2..].join("\n\n"),
                outline: Vec::new(),
            },
        ),
        (
            "quotes",
            quotes,
            Backdrop {
                scene: "S".into(),
                text: quote.clone(),
                outline: Vec::new(),
            },
        ),
        (
            "controls",
            controls,
            Backdrop {
                scene: "S".into(),
                text: String::new(),
                outline: Vec::new(),
            },
        ),
        (
            "title",
            title,
            Backdrop {
                scene: "é".repeat(2015),
                text: String::new(),
                outline: Vec::new(),
            },
        ),
    ];
    for (name, backdrop, expected) in cases {
        assert_eq!(backdrop.fitted(), expected, "{name}");
    }
    let titles: Vec<_> = Backdrop {
        scene: "S".into(),
        text: "Short.".into(),
        outline: (0..40)
            .map(|i| {
                line(
                    Kind::Scene,
                    &format!("{i:03}{}", "x".repeat(197)),
                    1,
                    i == 30,
                )
            })
            .collect(),
    }
    .fitted()
    .outline
    .into_iter()
    .map(|line| line.title)
    .collect();
    assert_eq!(titles, kept);
}

#[test]
fn removing_an_entry_takes_its_backdrop_with_it() {
    let f = folders();
    put(&f, &two_entries(&f, &f.alpha));
    let list = recent::removed(recent::read(&f.list), &f.alpha);
    recent::write(&f.list, &list).unwrap();
    let text = std::fs::read_to_string(&f.list).unwrap();
    assert!(
        !text.contains("backdrop") && !text.contains("Harbour"),
        "{text}"
    );
    assert_eq!(recent::read(&f.list)[0].title, "Beta");
}

/// The bytes the backdrop of the list's only entry takes in the file, read
/// out of the file's text: from after its key to its closing brace.
fn backdrop_bytes_in_file(f: &Folders) -> usize {
    let text = std::fs::read_to_string(&f.list).unwrap();
    let start = text.find("\"backdrop\": ").unwrap() + "\"backdrop\": ".len();
    let end = start + text[start..].find("\n    }").unwrap() + "\n    }".len();
    end - start
}

/// One entry for Alpha with `backdrop`, written as the program writes lists.
fn alpha_with(f: &Folders, backdrop: Backdrop) {
    let list = recent::touched(Vec::new(), &f.alpha, "Alpha", None, "t".into());
    let mut list = list;
    list[0].backdrop = Some(backdrop);
    recent::write(&f.list, &list).unwrap();
}

#[test]
fn a_backdrop_is_measured_as_it_stands_in_the_file() {
    let f = folders();
    let plain = |text: String| Backdrop {
        scene: "S".into(),
        text,
        outline: Vec::new(),
    };
    // How much a backdrop with no text takes in the file, uncut.
    alpha_with(&f, plain(String::new()));
    let room = BACKDROP_LIMIT - backdrop_bytes_in_file(&f);

    let long_lines: Vec<_> = (0..8)
        .map(|i| line(Kind::Scene, &format!("{i}{}", "y".repeat(599)), 1, i == 3))
        .collect();
    let cases: Vec<(&str, Backdrop, Backdrop)> = vec![
        (
            "the largest that fits",
            plain("a".repeat(room)),
            plain("a".repeat(room)),
        ),
        (
            "one byte over",
            plain("a".repeat(room + 1)),
            plain(String::new()),
        ),
        (
            "eight long outline lines",
            Backdrop {
                scene: "S".into(),
                text: "Short.".into(),
                outline: long_lines.clone(),
            },
            Backdrop {
                scene: "S".into(),
                text: "Short.".into(),
                outline: long_lines[1..=5].to_vec(),
            },
        ),
        (
            "three-byte letters",
            Backdrop {
                scene: "日".repeat(2000),
                text: "t".into(),
                outline: Vec::new(),
            },
            Backdrop {
                scene: "日".repeat(1343),
                text: String::new(),
                outline: Vec::new(),
            },
        ),
    ];
    for (name, backdrop, expected) in cases {
        alpha_with(&f, new_backdrop());
        let closed = close(&f, &f.alpha, Snippet::Set(backdrop));
        assert!(matches!(closed, Changed::Written(_)), "{name}");
        let taken = backdrop_bytes_in_file(&f);
        assert!(taken <= BACKDROP_LIMIT, "{name}: {taken} bytes in the file");
        assert_eq!(
            recent::read(&f.list)[0].backdrop.as_ref(),
            Some(&expected),
            "{name}"
        );
    }
    alpha_with(&f, plain("a".repeat(room)));
    assert_eq!(
        backdrop_bytes_in_file(&f),
        BACKDROP_LIMIT,
        "the largest fills it"
    );
}
