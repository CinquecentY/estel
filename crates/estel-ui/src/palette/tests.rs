use super::*;
use crate::commands::COMMANDS;

fn names(rows: &[Row]) -> Vec<String> {
    rows.iter()
        .map(|row| match row {
            Row::Label(Group::Recent) => "[Recently used]".to_owned(),
            Row::Label(Group::All) => "[All commands]".to_owned(),
            Row::Command { index, .. } => COMMANDS[*index].name.to_owned(),
            Row::NoMatches => "[No matches]".to_owned(),
            Row::Scene { title, .. } => title.clone(),
        })
        .collect()
}

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|id| (*id).to_owned()).collect()
}

fn launcher(command: &Command) -> bool {
    command.when == When::Anywhere
}

#[test]
fn the_command_rows_group_and_order_as_the_palette_shows_them() {
    let everything = |_: &Command| true;
    let mut fuzzy = Fuzzy::new();
    // (query, recent ids, who can act, the first rows expected, rows not expected)
    type Can = fn(&Command) -> bool;
    type Case = (
        &'static str,
        Vec<String>,
        Can,
        Vec<&'static str>,
        Vec<&'static str>,
    );
    let cases: Vec<Case> = vec![
        // No recent: only "All commands", alphabetical.
        (
            "",
            vec![],
            everything,
            vec!["[All commands]", "About Estel", "Bold", "Bullet List"],
            vec!["[Recently used]"],
        ),
        // Recent first, newest first, at most three, left out below.
        (
            "",
            ids(&["save-now", "bold", "undo", "redo"]),
            everything,
            vec![
                "[Recently used]",
                "Save Now",
                "Bold",
                "Undo",
                "[All commands]",
                "About Estel",
                "Bullet List",
            ],
            vec![],
        ),
        // A repeat and an unknown id are skipped.
        (
            "",
            ids(&["from-a-later-build", "bold", "bold", "copy"]),
            everything,
            vec!["[Recently used]", "Bold", "Copy", "[All commands]"],
            vec![],
        ),
        // A recent command that cannot act is hidden; on the Launcher only
        // the window commands show.
        (
            "",
            ids(&["save-now", "settings"]),
            launcher,
            vec![
                "[Recently used]",
                "Settings…",
                "[All commands]",
                "About Estel",
                "New Project…",
                "Open Project Folder…",
                "Quit Estel",
            ],
            vec!["Save Now", "Bold"],
        ),
        // A query filters both groups and keeps their labels.
        (
            "save",
            ids(&["save-now", "bold"]),
            everything,
            vec!["[Recently used]", "Save Now"],
            vec!["Bold"],
        ),
        // A group with no match shows no label.
        (
            "heading 2",
            ids(&["save-now"]),
            everything,
            vec!["[All commands]", "Paragraph Style: Heading 2"],
            vec!["[Recently used]"],
        ),
        // Nothing matches.
        ("xqzv", vec![], everything, vec!["[No matches]"], vec![]),
    ];
    for (query, recent, can, first, absent) in cases {
        let rows = command_rows(query, &recent, can, &mut fuzzy);
        let shown = names(&rows);
        assert_eq!(&shown[..first.len()], &first[..], "{query:?} {recent:?}");
        for name in absent {
            assert!(
                !shown.iter().any(|each| each == name),
                "{name} in {shown:?}"
            );
        }
        // No command shows twice.
        let mut commands: Vec<_> = shown.iter().filter(|n| !n.starts_with('[')).collect();
        let before = commands.len();
        commands.sort();
        commands.dedup();
        assert_eq!(commands.len(), before, "{shown:?}");
    }
}

#[test]
fn all_commands_without_a_query_are_alphabetical_without_the_recent_ones() {
    let rows = command_rows("", &ids(&["undo"]), |_| true, &mut Fuzzy::new());
    let all: Vec<String> = names(&rows)
        .into_iter()
        .skip_while(|name| name != "[All commands]")
        .skip(1)
        .collect();
    let mut sorted = all.clone();
    sorted.sort_by_key(|name| name.to_lowercase());
    assert_eq!(all, sorted);
    assert!(!all.contains(&"Undo".to_owned()));
}

#[test]
fn quick_open_lists_every_scene_in_reading_order_and_matches_by_title() {
    let candidates: Vec<SceneCandidate> = ["Before the Seal", "Inside the Vault", "Ashfall"]
        .iter()
        .enumerate()
        .map(|(n, title)| SceneCandidate {
            scope: Scope::Scene(format!("s{n}")),
            title: (*title).to_owned(),
            path: "Arc I \u{203A} Chapter 1".to_owned(),
        })
        .collect();
    let mut fuzzy = Fuzzy::new();
    assert_eq!(
        names(&scene_rows("", &candidates, &mut fuzzy)),
        ["Before the Seal", "Inside the Vault", "Ashfall"]
    );
    assert_eq!(
        names(&scene_rows("vault", &candidates, &mut fuzzy)),
        ["Inside the Vault"]
    );
    assert_eq!(
        names(&scene_rows("zzq", &candidates, &mut fuzzy)),
        ["[No matches]"]
    );
    assert_eq!(scene_rows("", &[], &mut fuzzy), [Row::NoMatches]);
}
