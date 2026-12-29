use super::*;

fn manifest(yaml: &str) -> Manifest {
    Manifest::parse(yaml).unwrap()
}

/// Two arcs; the second holds Chapter 14 with three scenes and Chapter 15.
const ARCS: &str = "title: T
manuscript:
  - id: arc1
    label: Arc
    title: The Rust Road
    folder: manuscript/The Rust Road
    children:
      - id: ch1
        label: Chapter
        title: One
        folder: manuscript/The Rust Road/One
        children:
          - { id: s1, path: manuscript/The Rust Road/One/a.md }
  - id: arc2
    label: Arc
    title: Deep Vaults
    folder: manuscript/Deep Vaults
    children:
      - id: ch14
        label: Chapter
        title: The Deep Vault
        folder: manuscript/Deep Vaults/The Deep Vault
        children:
          - { id: s01, path: manuscript/Deep Vaults/The Deep Vault/Before.md }
          - { id: s02, path: manuscript/Deep Vaults/The Deep Vault/Inside.md }
          - { id: s03, path: manuscript/Deep Vaults/The Deep Vault/Relic.md }
      - id: ch15
        label: Chapter
        title: Ashfall
        folder: manuscript/Deep Vaults/Ashfall
";

/// Chapters only, no arc.
const FLAT: &str = "title: T
manuscript:
  - id: c1
    label: Chapter
    folder: manuscript/Chapter
    children:
      - { id: s1, path: manuscript/Chapter/a.md }
      - { id: s2, path: manuscript/Chapter/b.md }
  - id: c2
    label: Chapter
    folder: manuscript/Chapter (2)
";

/// Three levels: a part holding an arc holding a chapter, and an arc
/// without chapters.
const DEEP: &str = "title: T
manuscript:
  - id: part
    label: Part
    folder: manuscript/Part
    children:
      - id: arc
        label: Arc
        folder: manuscript/Part/Arc
        children:
          - id: ch
            label: Chapter
            folder: manuscript/Part/Arc/Chapter
            children:
              - { id: s1, path: manuscript/Part/Arc/Chapter/a.md }
  - id: bare
    label: Arc
    folder: manuscript/Bare
";

/// How many containers stand at or above the node with `id`.
fn level_of(manifest: &Manifest, id: &str) -> Option<usize> {
    let path = path_of(manifest, id)?;
    Some(
        (1..=path.len())
            .filter(|end| matches!(node_at(manifest, &path[..*end]), Some(Node::Container(_))))
            .count(),
    )
}

fn plus(selected: Option<&str>) -> Origin {
    Origin::Plus {
        selected: selected.map(str::to_owned),
    }
}

fn at(parent: &[usize], index: usize) -> Option<Placement> {
    Some(Placement {
        parent: parent.to_vec(),
        index,
        wrap: false,
    })
}

#[test]
fn a_new_scene_goes_right_after_the_selected_scene() {
    let m = manifest(ARCS);
    assert_eq!(place(&m, Kind::Scene, &plus(Some("s02"))), at(&[1, 0], 2));
    assert_eq!(place(&m, Kind::Scene, &plus(Some("s1"))), at(&[0, 0], 1));
}

#[test]
fn a_new_scene_goes_last_in_a_selected_chapter() {
    let m = manifest(ARCS);
    assert_eq!(place(&m, Kind::Scene, &plus(Some("ch14"))), at(&[1, 0], 3));
    assert_eq!(
        place(&m, Kind::Scene, &Origin::Row("ch15".into())),
        at(&[1, 1], 0)
    );
}

#[test]
fn a_new_scene_goes_last_in_an_arcs_last_chapter_or_directly_in_the_arc() {
    let m = manifest(ARCS);
    assert_eq!(place(&m, Kind::Scene, &plus(Some("arc2"))), at(&[1, 1], 0));
    assert_eq!(
        place(&m, Kind::Scene, &Origin::Row("arc1".into())),
        at(&[0, 0], 1)
    );
    let d = manifest(DEEP);
    assert_eq!(
        place(&d, Kind::Scene, &Origin::Row("bare".into())),
        at(&[1], 0)
    );
    // An upper container holding arcs: the last chapter inside it.
    assert_eq!(
        place(&d, Kind::Scene, &Origin::Row("part".into())),
        at(&[0, 0, 0], 1)
    );
}

#[test]
fn a_new_scene_with_nothing_selected_goes_last_into_the_last_chapter() {
    assert_eq!(
        place(&manifest(ARCS), Kind::Scene, &plus(None)),
        at(&[1, 1], 0)
    );
    assert_eq!(
        place(&manifest(FLAT), Kind::Scene, &plus(None)),
        at(&[1], 0)
    );
    // An id that is not in the reading order (the pinned row) is nothing.
    assert_eq!(
        place(&manifest(FLAT), Kind::Scene, &plus(Some("manuscript"))),
        at(&[1], 0)
    );
}

#[test]
fn a_new_scene_with_nothing_selected_prefers_the_last_chapter_to_a_later_empty_arc() {
    let m = manifest(&format!(
        "{FLAT}  - id: late
    label: Arc
    folder: manuscript/Late
"
    ));
    assert_eq!(place(&m, Kind::Scene, &plus(None)), at(&[1], 0));
}

#[test]
fn a_new_scene_in_a_project_without_containers_makes_chapter_1() {
    let empty = manifest("title: T\nmanuscript: []\n");
    assert_eq!(
        place(&empty, Kind::Scene, &plus(None)),
        Some(Placement {
            parent: vec![],
            index: 0,
            wrap: true
        })
    );
    let loose = manifest("title: T\nmanuscript:\n  - { id: s1, path: manuscript/a.md }\n");
    assert_eq!(
        place(&loose, Kind::Scene, &plus(None)),
        Some(Placement {
            parent: vec![],
            index: 1,
            wrap: true
        })
    );
}

#[test]
fn a_new_chapter_goes_after_the_selected_chapter_or_its_scenes_chapter() {
    let m = manifest(ARCS);
    assert_eq!(place(&m, Kind::Chapter, &plus(Some("ch14"))), at(&[1], 1));
    assert_eq!(place(&m, Kind::Chapter, &plus(Some("s02"))), at(&[1], 1));
    assert_eq!(
        place(&m, Kind::Chapter, &Origin::Row("ch1".into())),
        at(&[0], 1)
    );
    let f = manifest(FLAT);
    assert_eq!(place(&f, Kind::Chapter, &plus(Some("s1"))), at(&[], 1));
}

#[test]
fn a_new_chapter_goes_last_in_a_selected_or_right_clicked_arc() {
    let m = manifest(ARCS);
    assert_eq!(place(&m, Kind::Chapter, &plus(Some("arc1"))), at(&[0], 1));
    assert_eq!(
        place(&m, Kind::Chapter, &Origin::Row("arc1".into())),
        at(&[0], 1)
    );
}

#[test]
fn a_new_chapter_with_nothing_selected_goes_last_in_the_last_arc_or_the_top() {
    assert_eq!(
        place(&manifest(ARCS), Kind::Chapter, &plus(None)),
        at(&[1], 2)
    );
    assert_eq!(
        place(&manifest(FLAT), Kind::Chapter, &plus(None)),
        at(&[], 2)
    );
    let empty = manifest("title: T\nmanuscript: []\n");
    assert_eq!(place(&empty, Kind::Chapter, &plus(None)), at(&[], 0));
}

#[test]
fn a_new_chapter_for_a_scene_directly_in_an_arc_goes_last_in_that_arc() {
    let m = manifest(
        "title: T
manuscript:
  - id: a
    label: Arc
    folder: manuscript/A
    children:
      - { id: s1, path: manuscript/A/x.md }
",
    );
    assert_eq!(place(&m, Kind::Chapter, &plus(Some("s1"))), at(&[0], 1));
}

#[test]
fn a_new_arc_goes_after_the_selected_arc_or_the_arc_above_the_selection() {
    let m = manifest(ARCS);
    assert_eq!(place(&m, Kind::Arc, &plus(Some("arc1"))), at(&[], 1));
    assert_eq!(place(&m, Kind::Arc, &plus(Some("s02"))), at(&[], 2));
    assert_eq!(place(&m, Kind::Arc, &Origin::Row("ch1".into())), at(&[], 1));
    assert_eq!(place(&m, Kind::Arc, &plus(None)), at(&[], 2));
    // A chapter with no arc above it: last at the top.
    let f = manifest(FLAT);
    assert_eq!(place(&f, Kind::Arc, &Origin::Row("c1".into())), at(&[], 2));
}

#[test]
fn no_command_makes_a_fourth_container_level() {
    let d = manifest(DEEP);
    // The arc is at level 2: a chapter inside it is at level 3.
    assert_eq!(level_of(&d, "arc"), Some(2));
    assert_eq!(offered(&d, "arc"), [Kind::Scene, Kind::Chapter, Kind::Arc]);
    // The chapter at level 3: its siblings stay at level 3.
    assert_eq!(level_of(&d, "ch"), Some(3));
    assert_eq!(offered(&d, "ch"), [Kind::Scene, Kind::Chapter, Kind::Arc]);
    // An arc at level 3 offers no chapter inside it.
    let three = manifest(
        "title: T
manuscript:
  - id: p
    label: Part
    folder: manuscript/P
    children:
      - id: q
        label: Part
        folder: manuscript/P/Q
        children:
          - id: r
            label: Arc
            folder: manuscript/P/Q/R
",
    );
    assert_eq!(level_of(&three, "r"), Some(3));
    assert_eq!(offered(&three, "r"), [Kind::Scene, Kind::Arc]);
    assert_eq!(place(&three, Kind::Chapter, &plus(Some("r"))), None);
}

#[test]
fn only_containers_have_a_row_menu() {
    assert!(offered(&manifest(ARCS), "s02").is_empty());
    assert!(offered(&manifest(ARCS), "nothing").is_empty());
}

#[test]
fn the_kind_is_the_label_or_what_the_container_holds() {
    let d = manifest(DEEP);
    let Node::Container(part) = &d.manuscript[0] else {
        panic!()
    };
    assert!(part.is_arc(), "a part holding containers counts as an arc");
    let Node::Container(bare) = &d.manuscript[1] else {
        panic!()
    };
    assert!(bare.is_arc(), "labelled Arc, though it holds nothing");
}

#[test]
fn a_typed_name_is_trimmed_and_made_one_line() {
    assert_eq!(settled_name("  The  Gate \n"), Some("The  Gate".into()));
    assert_eq!(
        settled_name("One\r\ntwo\nthree"),
        Some("One two three".into())
    );
    assert_eq!(settled_name(" \t\n "), None);
    assert_eq!(settled_name(""), None);
}

fn project(yaml: &str, files: &[&str]) -> (tempfile::TempDir, Manifest) {
    let dir = tempfile::tempdir().unwrap();
    for file in files {
        let path = dir.path().join(file);
        if file.ends_with('/') {
            std::fs::create_dir_all(&path).unwrap();
            continue;
        }
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "x").unwrap();
    }
    (dir, manifest(yaml))
}

#[test]
fn a_scene_takes_its_title_made_safe_and_keeps_the_title() {
    let (dir, m) = project(FLAT, &["manuscript/Chapter/a.md"]);
    let place = place(&m, Kind::Scene, &plus(Some("s2"))).unwrap();
    let made = plan(
        dir.path(),
        &m,
        &place,
        Kind::Scene,
        "Who is Sera?",
        &HashSet::new(),
    )
    .unwrap();
    let file = dir
        .path()
        .join("manuscript")
        .join("Chapter")
        .join("Who is Sera.md");
    assert_eq!(made.scene_file.as_deref(), Some(file.as_path()));
    let Write::NewFile(path, text) = &made.writes[0] else {
        panic!("{:?}", made.writes)
    };
    assert_eq!(path, &file);
    assert!(text.starts_with("---\nid: scn_"), "{text}");
    assert!(text.contains("title: Who is Sera?"), "{text}");
    assert!(text.ends_with("---\n\n"), "{text}");
    assert!(matches!(&made.writes[1], Write::Replace(p, _) if p.ends_with("manifest.yaml")));
    assert_eq!(made.writes.len(), 2);
    let scenes: Vec<&str> = made
        .manifest
        .scenes()
        .iter()
        .map(|s| s.path.as_str())
        .collect();
    assert_eq!(
        scenes,
        [
            "manuscript/Chapter/a.md",
            "manuscript/Chapter/b.md",
            "manuscript/Chapter/Who is Sera.md"
        ]
    );
}

#[test]
fn a_name_clash_without_regard_to_case_takes_a_number() {
    // `b.md` is listed but not on disk; `UNTITLED SCENE.md` is on disk.
    let (dir, m) = project(FLAT, &["manuscript/Chapter/UNTITLED SCENE.md"]);
    let place = place(&m, Kind::Scene, &plus(Some("s1"))).unwrap();
    let made = plan(
        dir.path(),
        &m,
        &place,
        Kind::Scene,
        "Untitled Scene",
        &HashSet::new(),
    )
    .unwrap();
    assert!(made.scene_file.unwrap().ends_with("Untitled Scene (2).md"));
    let made = plan(dir.path(), &m, &place, Kind::Scene, "B", &HashSet::new()).unwrap();
    assert!(made.scene_file.unwrap().ends_with("B (2).md"));
}

#[test]
fn an_unnamed_container_takes_its_label_as_folder_with_a_number_on_a_clash() {
    let (dir, m) = project(FLAT, &["manuscript/chapter (3)/"]);
    let place = place(&m, Kind::Chapter, &plus(None)).unwrap();
    let made = plan(dir.path(), &m, &place, Kind::Chapter, "", &HashSet::new()).unwrap();
    assert_eq!(
        made.writes[0],
        Write::Folder(dir.path().join("manuscript").join("Chapter (4)"))
    );
    let Node::Container(new) = made.manifest.manuscript.last().unwrap() else {
        panic!()
    };
    assert_eq!(new.title.as_deref(), Some(""));
    assert_eq!(new.label.as_deref(), Some("Chapter"));
    assert_eq!(new.folder, "manuscript/Chapter (4)");
    let arc = plan(
        dir.path(),
        &m,
        &place,
        Kind::Arc,
        "Who: The *Sequel*",
        &HashSet::new(),
    )
    .unwrap();
    let Node::Container(new) = arc.manifest.manuscript.last().unwrap() else {
        panic!()
    };
    assert_eq!(new.folder, "manuscript/Who The Sequel");
    assert_eq!(new.title.as_deref(), Some("Who: The *Sequel*"));
    assert_eq!(new.label.as_deref(), Some("Arc"));
}

#[test]
fn reserved_long_and_empty_names_are_made_safe() {
    let (dir, m) = project(FLAT, &[]);
    let place = place(&m, Kind::Scene, &plus(Some("c2"))).unwrap();
    let name = |title: &str| {
        let made = plan(dir.path(), &m, &place, Kind::Scene, title, &HashSet::new()).unwrap();
        made.scene_file
            .unwrap()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned()
    };
    assert_eq!(name("CON"), "CON_.md");
    assert_eq!(name("nul"), "nul_.md");
    assert_eq!(name("???"), "Untitled.md");
    assert_eq!(name(&"é".repeat(100)).len(), 123);
}

#[test]
fn a_scene_in_an_empty_project_makes_its_chapter_folder_first() {
    let (dir, m) = project("title: T\nmanuscript: []\n", &["manuscript/"]);
    let place = place(&m, Kind::Scene, &plus(None)).unwrap();
    let made = plan(
        dir.path(),
        &m,
        &place,
        Kind::Scene,
        "Untitled Scene",
        &HashSet::new(),
    )
    .unwrap();
    let chapter = dir.path().join("manuscript").join("Chapter");
    assert_eq!(made.writes[0], Write::Folder(chapter.clone()));
    assert!(
        matches!(&made.writes[1], Write::NewFile(p, _) if *p == chapter.join("Untitled Scene.md"))
    );
    assert!(matches!(&made.writes[2], Write::Replace(..)));
    let Node::Container(new) = &made.manifest.manuscript[0] else {
        panic!()
    };
    assert!(new.id.starts_with("con_"));
    assert_eq!(new.children.len(), 1);
    assert_eq!(new.title.as_deref(), Some(""));
}

#[test]
fn every_new_id_differs_from_every_id_in_use() {
    let (dir, m) = project(FLAT, &[]);
    let place = place(&m, Kind::Scene, &plus(None)).unwrap();
    let used: HashSet<String> = (0..2000).map(|n| format!("scn_{n:08x}")).collect();
    for _ in 0..50 {
        let made = plan(dir.path(), &m, &place, Kind::Scene, "S", &used).unwrap();
        assert!(!used.contains(&made.id));
        assert!(!m.ids().contains(&made.id));
    }
}

#[test]
fn the_new_manifest_reads_back_and_keeps_unknown_keys() {
    let yaml = format!("{FLAT}summaries_rev: 3\n");
    let (dir, m) = project(&yaml, &[]);
    let place = place(&m, Kind::Chapter, &plus(None)).unwrap();
    let made = plan(
        dir.path(),
        &m,
        &place,
        Kind::Chapter,
        "Two",
        &HashSet::new(),
    )
    .unwrap();
    let Write::Replace(_, text) = made.writes.last().unwrap() else {
        panic!()
    };
    let again = Manifest::parse(text).unwrap();
    assert_eq!(again, made.manifest);
    assert_eq!(again.extra["summaries_rev"], serde_json::json!(3));
}
