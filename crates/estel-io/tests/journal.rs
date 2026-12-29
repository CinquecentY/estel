//! The crash journal's files: their names, what counts as damaged, and the
//! promotion of what a stopped program left behind.

use std::collections::BTreeMap;
use std::path::Path;

use estel_io::gate::WriteGate;
use estel_io::journal::{
    self, CORRUPT, Damage, Entry, LIVE, PENDING, SceneOnDisk, body_of, live_file, name_of, promote,
    recovery_dir,
};

const SAVED: &str = "---\nid: scn_00000001\ntitle: One\n---\n\nThe saved text.\n";
const TYPED: &str = "---\nid: scn_00000001\ntitle: One\n---\n\nThe saved text and more.\n";

fn scene(text: Option<&str>) -> Vec<SceneOnDisk> {
    vec![SceneOnDisk {
        id: "scn_00000001".to_owned(),
        path: "manuscript/Chapter/One.md".to_owned(),
        file: text.map(str::to_owned),
    }]
}

fn entry(text: &str) -> Entry {
    Entry::new(
        "scn_00000001",
        "manuscript/Chapter/One.md",
        text.to_owned(),
        "0".repeat(16),
    )
}

/// Every file under `.story/recovery`, by its path from there, with its bytes.
fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, folder: &Path, into: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(items) = std::fs::read_dir(folder) else {
            return;
        };
        for item in items.flatten() {
            let path = item.path();
            if path.is_dir() {
                walk(base, &path, into);
            } else {
                let name = path
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                into.insert(name, std::fs::read(&path).unwrap());
            }
        }
    }
    let mut found = BTreeMap::new();
    let base = recovery_dir(root);
    walk(&base, &base, &mut found);
    found
}

fn names_in(root: &Path, folder: &str) -> Vec<String> {
    files(root)
        .keys()
        .filter_map(|name| name.strip_prefix(&format!("{folder}/")).map(str::to_owned))
        .collect()
}

fn project() -> (tempfile::TempDir, WriteGate) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".story")).unwrap();
    let gate = WriteGate::new(Some(dir.path()));
    (dir, gate)
}

#[test]
fn names_are_made_in_one_place_and_unsafe_ids_are_hashed() {
    assert_eq!(name_of("scn_7be2c41a"), "scn_7be2c41a");
    assert_eq!(name_of("a-b_C9"), "a-b_C9");
    for unsafe_id in ["../x", "a/b", "a b", "", "é", "a.json", &"x".repeat(65)] {
        let name = name_of(unsafe_id);
        assert_eq!(name.len(), 16, "{unsafe_id:?}");
        assert!(name.bytes().all(|b| b.is_ascii_hexdigit()), "{unsafe_id:?}");
    }
    assert_ne!(name_of("a/b"), name_of("a\\b"));
    let root = Path::new("root");
    assert_eq!(
        live_file(root, "../../x"),
        recovery_dir(root)
            .join(LIVE)
            .join(format!("{}.json", name_of("../../x")))
    );
    // The id stays inside the file, and the name is checked by the same rule.
    let odd = Entry::new("a/b", "p", "t".to_owned(), String::new());
    let file = format!("{}.json", name_of("a/b"));
    assert_eq!(Entry::parse(&file, odd.to_json().as_bytes()).unwrap(), odd);
}

#[test]
fn an_entry_reads_back_and_each_kind_of_damage_is_told() {
    let good = entry(TYPED);
    let json = good.to_json();
    let live = "scn_00000001.json";
    assert_eq!(Entry::parse(live, json.as_bytes()).unwrap(), good);
    let pending = good.pending_name(1);
    assert!(pending.starts_with("scn_00000001_"), "{pending}");
    let mut at = good.clone();
    at.written_at = "2026-12-29T16:16:00.25Z".to_owned();
    let hash8 = &good.text_hash[..8];
    assert_eq!(
        at.pending_name(1),
        format!("scn_00000001_20261229T161600Z_{hash8}.json")
    );
    assert_eq!(
        at.pending_name(2),
        format!("scn_00000001_20261229T161600Z_{hash8}-2.json")
    );
    assert_eq!(Entry::parse(&pending, json.as_bytes()).unwrap(), good);
    assert_eq!(
        Entry::parse(&good.pending_name(3), json.as_bytes()).unwrap(),
        good
    );
    assert_eq!(Entry::parse(live, &[0xff, 0x7b]), Err(Damage::NotText));
    assert_eq!(
        Entry::parse(live, &json.as_bytes()[..json.len() / 2]),
        Err(Damage::NotAnEntry)
    );
    assert_eq!(
        Entry::parse(live, br#"{"doc_id":"scn_00000001"}"#),
        Err(Damage::NotAnEntry)
    );
    let mut wrong = good.clone();
    wrong.text.push('!');
    assert_eq!(
        Entry::parse(live, wrong.to_json().as_bytes()),
        Err(Damage::HashMismatch)
    );
    assert_eq!(
        Entry::parse("scn_00000002.json", json.as_bytes()),
        Err(Damage::WrongName)
    );
    let mut late = good.clone();
    late.written_at = "yesterday".to_owned();
    assert_eq!(
        Entry::parse(live, late.to_json().as_bytes()),
        Err(Damage::NotAnEntry)
    );
    // A key this build does not know is not damage.
    let extra = json.replacen('{', r#"{"later":1,"#, 1);
    assert_eq!(Entry::parse(live, extra.as_bytes()).unwrap(), good);
}

#[test]
fn only_an_equal_body_removes_an_entry() {
    assert_eq!(body_of(SAVED), "The saved text.\n");
    assert_eq!(
        body_of("---\nid: x\n---\nThe saved text.\n"),
        body_of(SAVED)
    );
    assert_eq!(
        body_of("---\r\nid: x\r\n---\r\n\r\nThe saved text.\r\n"),
        body_of(SAVED)
    );
    // Equal body: the live entry goes without asking.
    let (dir, gate) = project();
    journal::write_live(dir.path(), &gate, &entry(SAVED)).unwrap();
    let found = promote(dir.path(), &gate, &scene(Some(SAVED)));
    assert!(found.offered.is_empty());
    assert!(files(dir.path()).is_empty());
    // One character more, or a file that is gone: offered.
    for disk in [Some("---\nid: scn_00000001\n---\n\nThe saved text\n"), None] {
        let (dir, gate) = project();
        journal::write_live(dir.path(), &gate, &entry(SAVED)).unwrap();
        let found = promote(dir.path(), &gate, &scene(disk));
        assert_eq!(found.offered.len(), 1, "{disk:?}");
        assert!(names_in(dir.path(), LIVE).is_empty());
    }
    // A pending entry equal to its file is never removed by promotion.
    let (dir, gate) = project();
    journal::write_live(dir.path(), &gate, &entry(TYPED)).unwrap();
    promote(dir.path(), &gate, &scene(Some(SAVED)));
    let before = files(dir.path());
    let found = promote(dir.path(), &gate, &scene(Some(TYPED)));
    assert_eq!(found.offered.len(), 1);
    assert_eq!(files(dir.path()), before);
}

#[test]
fn an_entry_whose_id_is_not_found_is_matched_by_its_path() {
    let (dir, gate) = project();
    let moved = Entry::new(
        "scn_0000ffff",
        "manuscript/Chapter/One.md",
        SAVED.to_owned(),
        "0".repeat(16),
    );
    assert_eq!(
        journal::scene_of(&moved, &scene(None)).map(|s| s.id.as_str()),
        Some("scn_00000001")
    );
    // Its body equals that scene's file: it goes without asking.
    journal::write_live(dir.path(), &gate, &moved).unwrap();
    let found = promote(dir.path(), &gate, &scene(Some(SAVED)));
    assert!(found.offered.is_empty());
    assert!(files(dir.path()).is_empty());
}

#[test]
fn promotion_is_new_file_then_removal_and_repeats_safely() {
    let (dir, gate) = project();
    let typed = entry(TYPED);
    journal::write_live(dir.path(), &gate, &typed).unwrap();
    let found = promote(dir.path(), &gate, &scene(Some(SAVED)));
    assert_eq!(found.offered.len(), 1);
    assert_eq!(found.offered[0].entry, typed);
    assert_eq!(names_in(dir.path(), PENDING), [typed.pending_name(1)]);
    assert!(names_in(dir.path(), LIVE).is_empty());

    // Stopped between the new file and the removal: the live entry is still
    // there; the next open only removes it.
    journal::write_live(dir.path(), &gate, &typed).unwrap();
    let found = promote(dir.path(), &gate, &scene(Some(SAVED)));
    assert_eq!(found.offered.len(), 1);
    assert_eq!(names_in(dir.path(), PENDING), [typed.pending_name(1)]);
    assert!(names_in(dir.path(), LIVE).is_empty());
}

#[test]
fn a_pending_name_taken_by_another_text_gets_a_number() {
    let (dir, gate) = project();
    let typed = entry(TYPED);
    let other = entry(&TYPED.replace("more", "else"));
    // A pending file under the name `typed` will want, holding another text.
    let taken = recovery_dir(dir.path())
        .join(PENDING)
        .join(typed.pending_name(1));
    std::fs::create_dir_all(taken.parent().unwrap()).unwrap();
    std::fs::write(&taken, other.to_json()).unwrap();
    journal::write_live(dir.path(), &gate, &typed).unwrap();
    let found = promote(dir.path(), &gate, &scene(Some(SAVED)));
    assert_eq!(std::fs::read(&taken).unwrap(), other.to_json().as_bytes());
    assert!(names_in(dir.path(), PENDING).contains(&typed.pending_name(2)));
    assert_eq!(found.offered.len(), 2);
}

#[test]
fn damaged_entries_move_untouched_and_never_over_a_file() {
    let (dir, gate) = project();
    let recovery = recovery_dir(dir.path());
    std::fs::create_dir_all(recovery.join(LIVE)).unwrap();
    std::fs::create_dir_all(recovery.join(PENDING)).unwrap();
    std::fs::create_dir_all(recovery.join(CORRUPT)).unwrap();
    let cut = entry(TYPED).to_json();
    let cut = &cut.as_bytes()[..20];
    std::fs::write(recovery.join(LIVE).join("scn_00000001.json"), cut).unwrap();
    std::fs::write(recovery.join(PENDING).join("scn_00000002_x.json"), [0xff]).unwrap();
    // A file already in `corrupt/` under the same name, with other bytes.
    std::fs::write(recovery.join(CORRUPT).join("scn_00000001.json"), "older").unwrap();
    // Not entries: other files and a leftover temp file.
    std::fs::write(recovery.join(LIVE).join("notes.txt"), "mine").unwrap();
    std::fs::write(recovery.join(LIVE).join(".estel-save-a1B2c3.tmp"), "x").unwrap();
    let found = promote(dir.path(), &gate, &scene(Some(SAVED)));
    assert_eq!(found.damaged.len(), 2);
    assert!(found.offered.is_empty());
    let all = files(dir.path());
    assert_eq!(all["corrupt/scn_00000001.json"], b"older");
    assert_eq!(all["corrupt/scn_00000001 (2).json"], cut);
    assert_eq!(all["corrupt/scn_00000002_x.json"], [0xff]);
    assert_eq!(all["live/notes.txt"], b"mine");
    assert!(!all.contains_key("live/.estel-save-a1B2c3.tmp"));
    assert!(!all.contains_key("live/scn_00000001.json"));
    let names: Vec<&str> = found.damaged.iter().map(|d| d.name.as_str()).collect();
    assert!(names.contains(&"scn_00000001"), "{names:?}");
}

#[test]
fn a_move_into_corrupt_stopped_halfway_finishes_without_a_copy() {
    let (dir, gate) = project();
    let recovery = recovery_dir(dir.path());
    std::fs::create_dir_all(recovery.join(LIVE)).unwrap();
    std::fs::create_dir_all(recovery.join(CORRUPT)).unwrap();
    std::fs::write(recovery.join(LIVE).join("scn_00000001.json"), "cut").unwrap();
    std::fs::write(recovery.join(CORRUPT).join("scn_00000001.json"), "cut").unwrap();
    promote(dir.path(), &gate, &scene(Some(SAVED)));
    let all = files(dir.path());
    assert_eq!(all.len(), 1, "{:?}", all.keys().collect::<Vec<_>>());
    assert_eq!(all["corrupt/scn_00000001.json"], b"cut");
}

#[test]
fn nothing_is_made_or_read_behind_a_link_or_where_nothing_is() {
    let (dir, gate) = project();
    let found = promote(dir.path(), &gate, &scene(Some(SAVED)));
    assert_eq!(found, Default::default());
    assert!(!recovery_dir(dir.path()).exists(), "no folder made at open");

    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(outside.path().join(LIVE)).unwrap();
    std::fs::write(outside.path().join(LIVE).join("scn_00000001.json"), "cut").unwrap();
    link(&recovery_dir(dir.path()), outside.path());
    let found = promote(dir.path(), &gate, &scene(Some(SAVED)));
    assert_eq!(found, Default::default());
    assert_eq!(
        std::fs::read(outside.path().join(LIVE).join("scn_00000001.json")).unwrap(),
        b"cut"
    );
    assert!(journal::write_live(dir.path(), &gate, &entry(TYPED)).is_err());
    assert!(
        !outside
            .path()
            .join(LIVE)
            .join("scn_00000001.json.tmp")
            .exists()
    );
    assert_eq!(
        std::fs::read_dir(outside.path().join(LIVE))
            .unwrap()
            .count(),
        1
    );
}

/// Every file under `folder` with its bytes, without going through a link.
fn plain_files(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, folder: &Path, into: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(items) = std::fs::read_dir(folder) else {
            return;
        };
        for item in items.flatten() {
            let path = item.path();
            let kind = std::fs::symlink_metadata(&path).unwrap().file_type();
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                walk(base, &path, into);
            } else {
                let name = path.strip_prefix(base).unwrap().to_string_lossy();
                into.insert(name.replace('\\', "/"), std::fs::read(&path).unwrap());
            }
        }
    }
    let mut found = BTreeMap::new();
    walk(folder, folder, &mut found);
    found
}

#[test]
fn no_folder_of_the_journal_is_read_or_written_through_a_link() {
    let typed = entry(TYPED);
    let cut = &typed.to_json().into_bytes()[..20];
    for linked in ["", LIVE, PENDING, CORRUPT] {
        let (dir, gate) = project();
        let recovery = recovery_dir(dir.path());
        // What the linked folder holds, as the journal would write it.
        let outside = tempfile::tempdir().unwrap();
        let held = |name: &str| {
            if linked.is_empty() {
                outside.path().join(name)
            } else {
                outside.path().to_path_buf()
            }
        };
        if linked.is_empty() || linked == LIVE {
            std::fs::create_dir_all(held(LIVE)).unwrap();
            std::fs::write(held(LIVE).join("scn_00000001.json"), typed.to_json()).unwrap();
            std::fs::write(held(LIVE).join("scn_00000009.json"), cut).unwrap();
        }
        if linked.is_empty() || linked == PENDING {
            std::fs::create_dir_all(held(PENDING)).unwrap();
            let name = typed.pending_name(1);
            std::fs::write(held(PENDING).join(name), typed.to_json()).unwrap();
        }
        if linked == CORRUPT {
            std::fs::write(outside.path().join("older.json"), "older").unwrap();
        }
        // A damaged file of the project's own, where a real folder is.
        let own = if linked.is_empty() {
            None
        } else {
            let at = if linked == PENDING { LIVE } else { PENDING };
            std::fs::create_dir_all(recovery.join(at)).unwrap();
            let file = recovery.join(at).join("scn_00000002.json");
            std::fs::write(&file, cut).unwrap();
            Some(file)
        };
        link(
            &if linked.is_empty() {
                recovery.clone()
            } else {
                recovery.join(linked)
            },
            outside.path(),
        );
        let before = plain_files(outside.path());
        let found = promote(dir.path(), &gate, &scene(Some(SAVED)));
        assert!(found.offered.is_empty(), "{linked:?}: {:?}", found.offered);
        assert_eq!(plain_files(outside.path()), before, "{linked:?}");
        let copied = plain_files(dir.path())
            .into_iter()
            .filter(|(_, bytes)| *bytes == typed.to_json().into_bytes())
            .count();
        assert_eq!(copied, 0, "{linked:?}: copied into the project");
        if linked == CORRUPT {
            let own = own.as_ref().unwrap();
            assert_eq!(std::fs::read(own).unwrap(), cut, "not moved out");
        }
        // Nor is anything written there later.
        let refused = journal::write_live(dir.path(), &gate, &typed).is_err();
        assert_eq!(refused, linked.is_empty() || linked == LIVE, "{linked:?}");
        assert_eq!(plain_files(outside.path()), before, "{linked:?}");
    }
}

#[test]
fn a_stop_between_any_two_writes_of_promotion_and_quarantine_loses_nothing() {
    // A live entry to promote, one damaged live file and one damaged pending
    // file: several writes. Stop after each count, then open again.
    let setup = || {
        let (dir, gate) = project();
        let recovery = recovery_dir(dir.path());
        journal::write_live(dir.path(), &gate, &entry(TYPED)).unwrap();
        std::fs::create_dir_all(recovery.join(PENDING)).unwrap();
        std::fs::write(recovery.join(LIVE).join("scn_00000009.json"), "cut").unwrap();
        std::fs::write(recovery.join(PENDING).join("scn_00000008_y.json"), "bad").unwrap();
        (dir, gate)
    };
    let (whole, gate) = setup();
    let expected = promote(whole.path(), &gate, &scene(Some(SAVED)));
    let expected_files = files(whole.path());
    for stop in 0..12 {
        let (dir, gate) = setup();
        gate.stop_after(stop);
        promote(dir.path(), &gate, &scene(Some(SAVED)));
        // What a stopped program leaves: every text and every damaged byte
        // is somewhere, and no file is half written.
        let left = files(dir.path());
        let typed = left
            .values()
            .any(|bytes| std::str::from_utf8(bytes).is_ok_and(|text| text.contains("and more")));
        assert!(
            typed,
            "stop {stop}: the typed text is in a live or pending entry"
        );
        for (name, bytes) in &left {
            if name.ends_with(".json") && name.contains("scn_00000001") {
                let file = name.rsplit('/').next().unwrap();
                assert!(
                    Entry::parse(file, bytes).is_ok(),
                    "stop {stop}: {name} whole"
                );
            }
        }
        assert!(left.values().any(|b| b == b"cut"), "stop {stop}");
        assert!(left.values().any(|b| b == b"bad"), "stop {stop}");
        // The next open finishes the work as one that was never stopped.
        let fresh = WriteGate::new(Some(dir.path()));
        let found = promote(dir.path(), &fresh, &scene(Some(SAVED)));
        assert_eq!(found.offered.len(), expected.offered.len(), "stop {stop}");
        assert_eq!(found.offered[0].entry.text, TYPED, "stop {stop}");
        // Names without the pending file's time, which each set-up gives anew.
        let names = |f: &BTreeMap<String, Vec<u8>>| {
            f.keys()
                .map(|name| name.split('_').next().unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(&files(dir.path())),
            names(&expected_files),
            "stop {stop}"
        );
    }
}

fn link(at: &Path, to: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).unwrap();
    #[cfg(windows)]
    {
        let native = |path: &Path| path.to_string_lossy().replace('/', "\\");
        let made = std::process::Command::new("cmd")
            .arg("/c")
            .arg("mklink")
            .arg("/J")
            .arg(native(at))
            .arg(native(to))
            .output()
            .unwrap();
        assert!(made.status.success(), "a junction is needed here");
    }
}
