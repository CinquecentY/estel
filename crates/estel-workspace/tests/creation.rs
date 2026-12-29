//! Making scenes, chapters and arcs in an open project: what lands on disk
//! and in the reading order, what a failed write leaves, and a program
//! stopped between any two writes of a creation.

mod common;

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use common::{project, tree, write};
use estel_core::SceneDoc;
use estel_io::creation::{Kind, Origin};
use estel_io::manifest::{Manifest, Node};
use estel_workspace::WorkspaceSession;
use estel_workspace::outline::Scope;

const FILES: [(&str, &str); 2] = [
    (
        "a.md",
        "---\nid: scn_aaaaaaaa\ntitle: Alpha\n---\n\nAlpha words here.\n",
    ),
    (
        "b.md",
        "---\nid: scn_bbbbbbbb\ntitle: Bravo\n---\n\nBravo words.\n",
    ),
];

fn manifest_of(root: &Path) -> Manifest {
    Manifest::parse(&std::fs::read_to_string(root.join(".story/manifest.yaml")).unwrap()).unwrap()
}

fn plus(selected: Option<&str>) -> Origin {
    Origin::Plus {
        selected: selected.map(str::to_owned),
    }
}

/// An open project with no container and an empty manuscript folder.
fn empty_project() -> (tempfile::TempDir, WorkspaceSession) {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        ".story/manifest.yaml",
        "title: Empty\nmanuscript: []\n",
    );
    std::fs::create_dir_all(dir.path().join("manuscript")).unwrap();
    let (session, skipped) = WorkspaceSession::open_project(dir.path()).unwrap();
    assert!(skipped.is_empty());
    (dir, session)
}

fn scene_files(before: &BTreeMap<String, Vec<u8>>) -> BTreeMap<String, Vec<u8>> {
    before
        .iter()
        .filter(|(name, _)| name.ends_with(".md"))
        .map(|(n, b)| (n.clone(), b.clone()))
        .collect()
}

#[test]
fn a_named_scene_is_written_after_the_selected_one_and_opens_as_a_document() {
    let (dir, mut session) = project(&FILES);
    let before = scene_files(&tree(dir.path()));
    let created = session
        .create(
            Kind::Scene,
            &plus(Some("scn_aaaaaaaa")),
            Some("  Who is Sera?  "),
        )
        .unwrap();
    let file = dir.path().join("manuscript/Chapter/Who is Sera.md");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("title: Who is Sera?"), "{text}");
    assert!(text.contains(&format!("id: {}", created.id)), "{text}");
    // Every scene that was there keeps its bytes.
    let after = tree(dir.path());
    for (name, bytes) in &before {
        assert_eq!(after.get(name), Some(bytes), "{name}");
    }
    let manifest = manifest_of(dir.path());
    let ids: Vec<&str> = manifest.scenes().iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["scn_aaaaaaaa", created.id.as_str(), "scn_bbbbbbbb"]);
    // The new scene is a document of the session, numbered 02.
    let doc = created.doc.unwrap();
    assert_eq!(session.store().get(doc).unwrap().title(), "Who is Sera?");
    assert_eq!(
        session.label_of(&Scope::Scene(created.id.clone())),
        "02. Who is Sera?"
    );
    assert_eq!(
        session.label_of(&Scope::Scene("scn_bbbbbbbb".into())),
        "03. Bravo"
    );
    assert_eq!(session.docs_of(&Scope::Manuscript)[1], doc);
    // Not a step of the history, and nothing to save.
    assert!(session.history().undo_target(&[doc]).is_none());
    assert!(!session.any_dirty());
}

#[test]
fn a_new_scene_file_reads_as_one_empty_place_and_saves_to_the_same_bytes() {
    let text = estel_io::creation::scene_text("scn_12345678", "Untitled Scene").unwrap();
    let doc = SceneDoc::parse(&text).unwrap();
    assert_eq!(doc.id(), Some("scn_12345678"));
    assert!(doc.blocks.iter().all(|block| block.text().is_empty()));
    assert_eq!(doc.to_markdown().unwrap(), text);
}

#[test]
fn defaults_name_what_was_left_blank() {
    assert_eq!(
        WorkspaceSession::title_for(Kind::Scene, None),
        "Untitled Scene"
    );
    assert_eq!(
        WorkspaceSession::title_for(Kind::Scene, Some(" \n ")),
        "Untitled Scene"
    );
    assert_eq!(WorkspaceSession::title_for(Kind::Chapter, Some("")), "");
    assert_eq!(WorkspaceSession::title_for(Kind::Arc, None), "");
    assert_eq!(
        WorkspaceSession::title_for(Kind::Arc, Some(" Ash\nfall ")),
        "Ash fall"
    );
}

#[test]
fn a_scene_in_an_empty_project_comes_with_chapter_1() {
    let (dir, mut session) = empty_project();
    let created = session.create(Kind::Scene, &plus(None), None).unwrap();
    let chapter = match &session.outline().items()[0] {
        estel_workspace::outline::Item::Container { id, .. } => id.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        session.label_of(&Scope::Container(chapter.clone())),
        "Chapter 1"
    );
    assert!(
        dir.path()
            .join("manuscript/Chapter/Untitled Scene.md")
            .is_file()
    );
    let manifest = manifest_of(dir.path());
    let Node::Container(made) = &manifest.manuscript[0] else {
        panic!()
    };
    assert_eq!(made.id, chapter);
    assert_eq!(made.title.as_deref(), Some(""));
    assert_eq!(made.folder, "manuscript/Chapter");
    // It reopens the same.
    session.release();
    let (again, _) = WorkspaceSession::open_project(dir.path()).unwrap();
    assert_eq!(
        again.label_of(&Scope::Scene(created.id)),
        "01. Untitled Scene"
    );
}

#[test]
fn chapters_and_arcs_are_folders_and_renumber_the_ones_after() {
    let (dir, mut session) = project(&FILES);
    let first = session.outline().items()[0].clone();
    let estel_workspace::outline::Item::Container { id: old, .. } = first else {
        panic!()
    };
    // A chapter right after the selected one, unnamed.
    let chapter = session
        .create(Kind::Chapter, &plus(Some(&old)), Some(""))
        .unwrap();
    assert!(dir.path().join("manuscript/Chapter (2)").is_dir());
    assert_eq!(
        session.label_of(&Scope::Container(chapter.id.clone())),
        "Chapter 2"
    );
    // A named arc goes last at the top; then a chapter inside it.
    let arc = session
        .create(Kind::Arc, &plus(None), Some("The Road: Part *1*"))
        .unwrap();
    assert!(dir.path().join("manuscript/The Road Part 1").is_dir());
    assert_eq!(
        session.label_of(&Scope::Container(arc.id.clone())),
        "Arc I: The Road: Part *1*"
    );
    let inner = session
        .create(Kind::Chapter, &Origin::Row(arc.id.clone()), Some("Inner"))
        .unwrap();
    assert!(dir.path().join("manuscript/The Road Part 1/Inner").is_dir());
    assert_eq!(
        session.label_of(&Scope::Container(inner.id.clone())),
        "Chapter 3: Inner"
    );
    // A chapter inserted before the others renumbers them.
    let before = session
        .create(Kind::Chapter, &Origin::Row(old.clone()), None)
        .unwrap();
    assert_eq!(session.label_of(&Scope::Container(before.id)), "Chapter 2");
    assert_eq!(session.label_of(&Scope::Container(chapter.id)), "Chapter 3");
    assert_eq!(
        session.label_of(&Scope::Container(inner.id)),
        "Chapter 4: Inner"
    );
    // Every id in the reading order is unique.
    let ids = manifest_of(dir.path()).ids();
    assert_eq!(ids.len(), ids.iter().collect::<HashSet<_>>().len());
}

#[test]
fn a_failed_write_leaves_the_reading_order_and_deletes_nothing() {
    let (dir, mut session) = project(&FILES);
    // The chapter's folder is replaced by a file, so nothing can be made in it.
    let folder = dir.path().join("manuscript/Chapter");
    let moved = dir.path().join("manuscript/Moved");
    std::fs::rename(&folder, &moved).unwrap();
    std::fs::write(&folder, "in the way").unwrap();
    let manifest_before = std::fs::read(dir.path().join(".story/manifest.yaml")).unwrap();
    let error = session
        .create(Kind::Scene, &plus(Some("scn_aaaaaaaa")), Some("New"))
        .unwrap_err();
    assert!(
        matches!(error, estel_workspace::CreateError::Store(_)),
        "{error}"
    );
    assert_eq!(
        std::fs::read(dir.path().join(".story/manifest.yaml")).unwrap(),
        manifest_before
    );
    assert_eq!(std::fs::read_to_string(&folder).unwrap(), "in the way");
    assert_eq!(session.outline().scenes().len(), 2);
    assert!(std::fs::read_dir(&moved).unwrap().count() == 2);
}

#[test]
fn a_new_scene_whose_file_cannot_be_opened_stays_listed_and_the_next_creation_keeps_it() {
    let (dir, mut session) = project(&FILES);
    let made = session
        .plan_creation(Kind::Scene, &plus(Some("scn_aaaaaaaa")), Some("Broken"))
        .unwrap();
    for write in &made.writes {
        session.write_step(write).unwrap();
    }
    // The file is replaced by bytes that are not text before it is opened.
    let file = made.scene_file.clone().unwrap();
    std::fs::write(&file, [0x66, 0xff]).unwrap();
    let id = made.id.clone();
    assert!(session.finish_creation(made).is_err());
    // Memory has what the disk has: listed, without a document or a row.
    assert!(session.outline().holds(&Scope::Scene(id.clone())));
    assert!(session.store().of_scene(&id).is_none());
    assert_eq!(session.row_label(&Scope::Scene(id.clone())), None);
    // The next creation writes a reading order that still lists it.
    session.create(Kind::Chapter, &plus(None), None).unwrap();
    assert!(manifest_of(dir.path()).ids().contains(&id));
    assert_eq!(std::fs::read(&file).unwrap(), [0x66, 0xff]);
}

#[test]
fn the_new_document_carries_its_scene_id() {
    let (_dir, mut session) = project(&FILES);
    let created = session
        .create(Kind::Scene, &plus(None), Some("Carried"))
        .unwrap();
    let doc = created.doc.unwrap();
    assert_eq!(
        session.store().get(doc).unwrap().scene_id.as_deref(),
        Some(created.id.as_str())
    );
    assert_eq!(session.store().of_scene(&created.id), Some(doc));
}

#[test]
fn a_name_taken_after_planning_is_refused_and_planned_again() {
    let (dir, mut session) = project(&FILES);
    let made = session
        .plan_creation(Kind::Scene, &plus(None), Some("Taken"))
        .unwrap();
    // Another program makes a file of that name before the write.
    let file = made.scene_file.clone().unwrap();
    std::fs::write(&file, "someone else's").unwrap();
    let error = session.write_step(&made.writes[0]).unwrap_err();
    assert!(
        matches!(&error, estel_workspace::StoreError::File(file) if estel_io::fs::already_there(file)),
        "{error}"
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "someone else's");
    let created = session
        .create(Kind::Scene, &plus(None), Some("Taken"))
        .unwrap();
    let doc = created.doc.unwrap();
    assert!(
        session
            .store()
            .get(doc)
            .unwrap()
            .path
            .ends_with("Taken (2).md")
    );
    drop(dir);
}

#[test]
fn nothing_is_written_after_the_project_is_closed() {
    let (dir, mut session) = project(&FILES);
    let before = tree(dir.path());
    session.release();
    assert!(session.create(Kind::Chapter, &plus(None), None).is_err());
    assert_eq!(tree(dir.path()), before);
}

/// One creation to stop part of the way.
struct Case {
    name: &'static str,
    kind: Kind,
    empty: bool,
    selected: Option<&'static str>,
}

const CASES: [Case; 4] = [
    Case {
        name: "scene in a chapter",
        kind: Kind::Scene,
        empty: false,
        selected: Some("scn_aaaaaaaa"),
    },
    Case {
        name: "scene in an empty project",
        kind: Kind::Scene,
        empty: true,
        selected: None,
    },
    Case {
        name: "chapter",
        kind: Kind::Chapter,
        empty: false,
        selected: None,
    },
    Case {
        name: "arc",
        kind: Kind::Arc,
        empty: false,
        selected: None,
    },
];

/// The entries of the reading order as (id, path or folder), in order.
fn entries(manifest: &Manifest) -> Vec<(String, String)> {
    let mut all = Vec::new();
    manifest.visit(&mut |node| {
        all.push(match node {
            Node::Scene(scene) => (scene.id.clone(), scene.path.clone()),
            Node::Container(container) => (container.id.clone(), container.folder.clone()),
        })
    });
    all
}

#[test]
fn a_program_stopped_between_any_two_writes_of_a_creation_loses_nothing() {
    for case in &CASES {
        // How many writes the whole creation makes.
        let writes = if case.empty || case.kind != Kind::Scene {
            if case.empty { 3 } else { 2 }
        } else {
            2
        };
        for stop in 0..=writes {
            let (dir, mut session) = if case.empty {
                empty_project()
            } else {
                project(&FILES)
            };
            let before = tree(dir.path());
            let old = entries(&manifest_of(dir.path()));
            // The writes as the session makes them, the program stopped after
            // the first `stop` of them.
            let made = session
                .plan_creation(case.kind, &plus(case.selected), Some("Kept Name"))
                .unwrap();
            assert_eq!(made.writes.len(), writes, "{}", case.name);
            for write in &made.writes[..stop] {
                session.write_step(write).unwrap();
            }
            let created = made.clone();
            session.abandon();
            drop(session);
            let (again, skipped) = WorkspaceSession::open_project(dir.path()).unwrap();
            assert!(skipped.is_empty(), "{}: {stop}", case.name);
            let after = tree(dir.path());
            // Every word of every scene that was there.
            for (name, bytes) in scene_files(&before) {
                assert_eq!(
                    after.get(&name),
                    Some(&bytes),
                    "{}: {stop}: {name}",
                    case.name
                );
            }
            // Every entry that was there is there, in the same order, and
            // every entry has its file or folder.
            let now = entries(&manifest_of(dir.path()));
            let kept: Vec<_> = now.iter().filter(|entry| old.contains(entry)).collect();
            assert_eq!(kept.len(), old.len(), "{}: {stop}", case.name);
            assert!(
                kept.iter().zip(&old).all(|(a, b)| *a == b),
                "{}: {stop}",
                case.name
            );
            for (_, path) in &now {
                assert!(
                    dir.path().join(path).exists(),
                    "{}: {stop}: {path}",
                    case.name
                );
            }
            let new_listed = now.iter().any(|(id, _)| *id == created.id);
            let outcome = if stop == writes {
                assert!(new_listed, "{}: complete", case.name);
                "after"
            } else if case.kind == Kind::Scene && !case.empty && stop >= 1 {
                // The scene file without its entry: the next open lists it at
                // the end of its chapter, under its own id.
                assert!(new_listed, "{}: {stop}", case.name);
                let scenes = again.outline().scenes();
                assert_eq!(scenes.last(), Some(&created.id), "{}: {stop}", case.name);
                "after, at its chapter's end"
            } else {
                assert!(!new_listed, "{}: {stop}", case.name);
                assert_eq!(now, old, "{}: {stop}", case.name);
                // Whatever was left on disk holds no words of the writer.
                for (name, bytes) in &after {
                    if !before.contains_key(name) {
                        let text = String::from_utf8(bytes.clone()).unwrap();
                        let doc = SceneDoc::parse(&text).unwrap();
                        assert!(
                            doc.blocks
                                .iter()
                                .all(|block| block.text().trim().is_empty()),
                            "{}: {stop}: {name}",
                            case.name
                        );
                    }
                }
                "before"
            };
            eprintln!(
                "{}: stopped after {stop} of {writes} writes: {outcome}",
                case.name
            );
        }
    }
}
