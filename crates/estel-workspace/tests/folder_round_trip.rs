//! Opening a folder of scenes and saving it again.

use std::path::Path;

use estel_workspace::WorkspaceSession;

fn read_all(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            (
                entry.file_name().to_string_lossy().into_owned(),
                std::fs::read(entry.path()).unwrap(),
            )
        })
        .collect();
    files.sort();
    files
}

#[test]
fn the_sample_opens_in_name_order_and_saves_to_the_same_bytes() {
    let (session, folder, skipped) = WorkspaceSession::open_sample().unwrap();
    assert!(skipped.is_empty());
    let before = read_all(&folder);
    assert_eq!(before.len(), 4);
    assert_eq!(session.store().ids().len(), 4);
    assert_eq!(session.multibuffer().slots().len(), 4);
    let names: Vec<_> = before.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "01-the-lamp.md",
            "02-the-ledger.md",
            "03-the-signal.md",
            "04-morning.md"
        ]
    );

    assert!(session.save_all().is_empty());
    assert_eq!(read_all(&folder), before);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn every_start_without_a_folder_uses_a_new_folder() {
    let (_, first, _) = WorkspaceSession::open_sample().unwrap();
    let (_, second, _) = WorkspaceSession::open_sample().unwrap();
    assert_ne!(first, second);
    std::fs::remove_dir_all(&first).unwrap();
    std::fs::remove_dir_all(&second).unwrap();
}

#[test]
fn a_folder_of_other_files_is_saved_without_losing_a_word_and_without_touching_the_rest() {
    let folder = tempfile::tempdir().unwrap();
    let files: [(&str, &str); 4] = [
        (
            "a.md",
            "---\r\nid: a\r\nai_exclude: true\r\nnote: kept  # as is\r\n---\r\n\r\n\r\nOne __bold__ word.\r\n\r\n\r\n* star\r\n* list\r\n",
        ),
        ("b.md", "No frontmatter here.\n\n---\n\nA second scene.\n"),
        ("c.md", "---\nid: c\n---\n\n---\n\nStarts with a break.\n"),
        ("broken.md", "---\nid: broken\nnever closed\n"),
    ];
    for (name, text) in files {
        std::fs::write(folder.path().join(name), text).unwrap();
    }
    std::fs::write(folder.path().join("picture.png"), [1, 2, 3, 255]).unwrap();
    std::fs::write(folder.path().join("notes.txt"), "keep me\n").unwrap();
    let before = read_all(folder.path());

    let (session, skipped) = WorkspaceSession::open_folder(folder.path()).unwrap();
    assert_eq!(skipped.len(), 1);
    assert!(skipped[0].path.ends_with("broken.md"));
    assert!(session.save_all().is_empty());

    let after = read_all(folder.path());
    let changed: Vec<&str> = after
        .iter()
        .zip(&before)
        .filter(|(now, was)| now != was)
        .map(|(now, _)| now.0.as_str())
        .collect();
    // Only the file that was not in Estel's own form changed; the rest is as it was.
    assert_eq!(changed, ["a.md"]);
    let a = String::from_utf8(after[0].1.clone()).unwrap();
    assert_eq!(
        a,
        "---\nid: a\nai_exclude: true\nnote: kept  # as is\n---\n\nOne __bold__ word.\n\n* star\n* list\n"
    );
}
