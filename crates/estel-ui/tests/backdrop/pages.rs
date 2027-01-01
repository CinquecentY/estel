//! Which pages the backdrop shows for a recent list, and which one a loop
//! shows.

use std::path::PathBuf;

use estel_io::recent::{Backdrop, RecentProject};
use estel_ui::launcher::backdrop::{Page, page_at, shown};

fn entry(name: &str, snippet: bool) -> RecentProject {
    let list = estel_io::recent::touched(
        Vec::new(),
        &PathBuf::from(format!("C:/stories/{name}")),
        name,
        None,
        "2026-12-31T00:00:00Z".into(),
    );
    let mut entry = list.into_iter().next().unwrap();
    entry.backdrop = snippet.then(|| Backdrop {
        scene: format!("{name} scene"),
        text: "She ran.".into(),
        outline: Vec::new(),
    });
    entry
}

/// `pattern` gives one entry per letter: `s` with a snippet, `-` without.
fn list(pattern: &str) -> Vec<RecentProject> {
    pattern
        .chars()
        .enumerate()
        .map(|(at, c)| entry(&format!("P{at}"), c == 's'))
        .collect()
}

#[test]
fn the_first_three_entries_with_a_snippet_take_turns_and_the_rest_wait() {
    use Page::{Entry, Fallback};
    let many = "s".repeat(200);
    let table: [(&str, &[Page]); 13] = [
        ("", &[Fallback]),
        ("-", &[Fallback]),
        ("s", &[Entry(0)]),
        ("--", &[Fallback]),
        ("-s", &[Entry(1)]),
        ("ss", &[Entry(0), Entry(1)]),
        ("---", &[Fallback]),
        ("s-s", &[Entry(0), Entry(2)]),
        ("sss", &[Entry(0), Entry(1), Entry(2)]),
        ("---s", &[Fallback]),
        ("-ss-s", &[Entry(1), Entry(2)]),
        ("ssss", &[Entry(0), Entry(1), Entry(2)]),
        (&many, &[Entry(0), Entry(1), Entry(2)]),
    ];
    for (pattern, pages) in table {
        assert_eq!(shown(&list(pattern)), pages, "list {pattern:?}");
    }
    let without = "-".repeat(200);
    assert_eq!(shown(&list(&without)), [Fallback], "200 entries, none kept");
}

#[test]
fn an_entry_whose_folder_is_gone_still_shows_its_snippet() {
    let gone = entry("Gone", true);
    assert!(!gone.path.exists());
    assert_eq!(shown(&[gone]), [Page::Entry(0)]);
}

#[test]
fn each_loop_of_sixteen_seconds_shows_the_next_page() {
    use Page::{Entry, Fallback};
    let three = [Entry(0), Entry(1), Entry(2)];
    let table: [(&[Page], f32, Page, f32); 11] = [
        (&three, 0.0, Entry(0), 0.0),
        (&three, 15.999, Entry(0), 15.999),
        (&three, 16.0, Entry(1), 0.0),
        (&three, 20.5, Entry(1), 4.5),
        (&three, 32.0, Entry(2), 0.0),
        (&three, 48.0, Entry(0), 0.0),
        (&three, 16.0 * 301.0 + 1.0, Entry(1), 1.0),
        (&[Fallback], 0.0, Fallback, 0.0),
        (&[Fallback], 17.0, Fallback, 1.0),
        (&[Entry(1), Entry(2)], 16.5, Entry(2), 0.5),
        (&[Entry(1), Entry(2)], 33.0, Entry(1), 1.0),
    ];
    for (pages, elapsed, page, into) in table {
        let (got, at) = page_at(pages, elapsed);
        assert_eq!(got, page, "{elapsed} s");
        assert!((at - into).abs() < 1e-3, "{elapsed} s is {at} s into it");
    }
}
