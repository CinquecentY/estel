use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use estel_core::SceneDoc;
use estel_core::marker::words_outside_markers;
use serde_json::Value;

use super::*;

/// Every file under `root`, by its path with `/`, with its bytes.
fn read_tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, into: &mut BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, into);
            } else {
                let relative = path.strip_prefix(root).unwrap().to_string_lossy();
                into.insert(relative.replace('\\', "/"), std::fs::read(&path).unwrap());
            }
        }
    }
    let mut files = BTreeMap::new();
    walk(root, root, &mut files);
    files
}

fn words(text: &str) -> usize {
    let doc = SceneDoc::parse(text).expect("a scene file the app reads");
    doc.blocks
        .iter()
        .map(|block| words_outside_markers(block.text(), block.escaped()))
        .sum()
}

fn manifest(files: &[File]) -> Value {
    let text = &files
        .iter()
        .find(|file| file.path == ".story/manifest.yaml")
        .unwrap()
        .text;
    serde_saphyr::from_str(text).expect("the manifest is YAML")
}

/// A scene of the manifest as `(id, path)`.
type SceneEntry = (String, String);

/// A container of the manifest as `(id, label, folder)`.
type ContainerEntry = (String, String, String);

/// Every scene and every container of the manifest, in reading order.
fn entries(manifest: &Value) -> (Vec<SceneEntry>, Vec<ContainerEntry>) {
    fn visit(nodes: &Value, scenes: &mut Vec<SceneEntry>, containers: &mut Vec<ContainerEntry>) {
        for node in nodes.as_array().unwrap() {
            let id = node["id"].as_str().unwrap().to_owned();
            if let Some(path) = node.get("path") {
                scenes.push((id, path.as_str().unwrap().to_owned()));
            } else {
                containers.push((
                    id,
                    node["label"].as_str().unwrap().to_owned(),
                    node["folder"].as_str().unwrap().to_owned(),
                ));
                assert!(node["title"].is_string());
                assert_eq!(node["auto_number"], Value::Bool(true));
                assert_eq!(node["exclude_from_story"], Value::Bool(false));
                visit(&node["children"], scenes, containers);
            }
        }
    }
    let mut scenes = Vec::new();
    let mut containers = Vec::new();
    visit(&manifest["manuscript"], &mut scenes, &mut containers);
    (scenes, containers)
}

#[test]
fn two_runs_write_the_same_bytes() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let out_a = first.path().join("fixture");
    let out_b = second.path().join("somewhere/else");
    let stats_a = build(&out_a, &SMALL).unwrap();
    let stats_b = build(&out_b, &SMALL).unwrap();
    assert_eq!(stats_a, stats_b);
    let (a, b) = (read_tree(&out_a), read_tree(&out_b));
    assert_eq!(a.len(), stats_a.files);
    assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>());
    for (path, bytes) in &a {
        assert!(b[path] == *bytes, "{path} differs between runs");
    }
}

#[test]
fn the_full_story_is_generated_the_same_every_time() {
    let first = generate(&FULL);
    let second = generate(&FULL);
    assert_eq!(first.len(), second.len());
    for (a, b) in first.iter().zip(&second) {
        assert_eq!(a.path, b.path);
        assert!(a.text == b.text, "{} differs between runs", a.path);
    }
}

#[test]
fn a_run_replaces_the_project_an_earlier_run_wrote() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("fixture");
    build(&out, &SMALL).unwrap();
    let before = read_tree(&out);
    std::fs::write(out.join("manuscript/stray.md"), "left over\n").unwrap();
    std::fs::write(out.join(".story/workspace.json"), "{}").unwrap();
    build(&out, &SMALL).unwrap();
    assert_eq!(read_tree(&out), before);
}

#[test]
fn a_folder_that_holds_other_files_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("keep.txt"), "mine").unwrap();
    assert!(build(dir.path(), &SMALL).is_err());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("keep.txt")).unwrap(),
        "mine"
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn a_folder_shaped_like_a_real_project_is_refused_and_left_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("My Novel");
    std::fs::create_dir_all(out.join(".story")).unwrap();
    std::fs::create_dir_all(out.join("manuscript/Chapter")).unwrap();
    std::fs::create_dir_all(out.join("notes")).unwrap();
    std::fs::write(
        out.join(".story/manifest.yaml"),
        "title: My Novel\nmanuscript: []\nchronology_order: []\n",
    )
    .unwrap();
    std::fs::write(
        out.join("manuscript/Chapter/Opening.md"),
        "---\nid: scn_00000001\ntitle: Opening\n---\n\nThe first line.\n",
    )
    .unwrap();
    let before = read_tree(&out);
    let error = build(&out, &SMALL).unwrap_err();
    assert!(error.to_string().contains("nothing was changed"), "{error}");
    assert_eq!(read_tree(&out), before);
    let top: Vec<_> = std::fs::read_dir(&out)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(top.len(), 3);
    assert!(out.join("notes").is_dir());
}

#[test]
fn a_manifest_that_names_the_story_differently_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".story")).unwrap();
    for title in ["title: Salt & Ember Again", "title: Salt and Ember", ""] {
        let text = format!("{title}\nmanuscript: []\n");
        std::fs::write(dir.path().join(".story/manifest.yaml"), &text).unwrap();
        assert!(build(dir.path(), &SMALL).is_err(), "{title}");
        assert_eq!(
            std::fs::read_to_string(dir.path().join(".story/manifest.yaml")).unwrap(),
            text
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}

#[test]
fn the_manifest_is_the_first_file_written() {
    assert_eq!(generate(&SMALL)[0].path, ".story/manifest.yaml");
}

#[test]
fn clearing_an_earlier_project_keeps_its_manifest_to_the_end() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("fixture");
    build(&out, &SMALL).unwrap();
    std::fs::write(out.join(".story/workspace.json"), "{}").unwrap();
    clear(&out).unwrap();
    let left: Vec<String> = read_tree(&out).into_keys().collect();
    assert_eq!(left, [".story/manifest.yaml"]);
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);
}

#[test]
fn an_interrupted_run_is_cleared_and_rebuilt() {
    let fresh = tempfile::tempdir().unwrap();
    build(fresh.path(), &SMALL).unwrap();
    let whole = read_tree(fresh.path());
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path();
    std::fs::create_dir_all(out.join(".story")).unwrap();
    std::fs::create_dir_all(out.join("manuscript/The Salt Road/Chapter")).unwrap();
    std::fs::write(
        out.join(".story/manifest.yaml"),
        &whole[".story/manifest.yaml"],
    )
    .unwrap();
    std::fs::write(
        out.join("manuscript/The Salt Road/Chapter/Half.md"),
        "---\nid: scn_",
    )
    .unwrap();
    build(out, &SMALL).unwrap();
    assert_eq!(read_tree(out), whole);
}

#[test]
fn the_project_has_the_folders_and_files_of_a_new_project_and_no_others() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("fixture");
    build(&out, &SMALL).unwrap();
    for folder in [
        "manuscript",
        "canon",
        "notes",
        "archive",
        "assets/canon",
        ".story",
    ] {
        assert!(out.join(folder).is_dir(), "{folder}");
    }
    let story: Vec<String> = std::fs::read_dir(out.join(".story"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(story, ["manifest.yaml", "templates.yaml"]);
    for (path, bytes) in read_tree(&out) {
        let text = String::from_utf8(bytes).expect("UTF-8");
        assert!(!text.contains('\r'), "{path} has a carriage return");
        assert!(text.ends_with('\n'), "{path} does not end with a line end");
        let lower = text.to_lowercase();
        assert!(!lower.contains("version"), "{path} names a version");
    }
}

#[test]
fn the_manifest_lists_every_scene_file_and_every_path_exists() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("fixture");
    let stats = build(&out, &SMALL).unwrap();
    let files = generate(&SMALL);
    let manifest = manifest(&files);
    assert_eq!(manifest["title"], "Salt & Ember");
    assert_eq!(manifest["chronology_order"], Value::Array(vec![]));
    let (scenes, containers) = entries(&manifest);
    assert_eq!(scenes.len(), stats.scenes);
    for (_, label, folder) in &containers {
        assert!(label == "Arc" || label == "Chapter");
        assert!(out.join(folder).is_dir(), "{folder}");
    }
    let listed: HashSet<&str> = scenes.iter().map(|(_, path)| path.as_str()).collect();
    for (_, path) in &scenes {
        assert!(out.join(path).is_file(), "{path}");
        assert!(!path.contains('\\'));
    }
    let on_disk: Vec<String> = read_tree(&out)
        .into_keys()
        .filter(|path| path.starts_with("manuscript/"))
        .collect();
    assert_eq!(on_disk.len(), listed.len());
    assert!(on_disk.iter().all(|path| listed.contains(path.as_str())));
}

#[test]
fn every_id_is_unique_and_well_formed() {
    let files = generate(&FULL);
    let (scenes, containers) = entries(&manifest(&files));
    let mut seen = HashSet::new();
    let well_formed = |id: &str, prefix: &str| {
        id.len() == 12
            && id.starts_with(prefix)
            && id[4..]
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    };
    for (id, _) in &scenes {
        assert!(well_formed(id, "scn_"), "{id}");
        assert!(seen.insert(id.clone()), "{id} twice");
    }
    for (id, _, _) in &containers {
        assert!(well_formed(id, "con_"), "{id}");
        assert!(seen.insert(id.clone()), "{id} twice");
    }
    // Each scene file carries the id and title the manifest points to.
    let by_path: BTreeMap<&str, &str> = files
        .iter()
        .map(|file| (file.path.as_str(), file.text.as_str()))
        .collect();
    for (id, path) in &scenes {
        let doc = SceneDoc::parse(by_path[path.as_str()]).unwrap();
        assert_eq!(doc.id(), Some(id.as_str()), "{path}");
        let title = doc.frontmatter.as_ref().unwrap().meta.title.clone();
        assert!(title.is_some_and(|title| !title.is_empty()), "{path}");
    }
}

#[test]
fn the_full_story_has_over_500_000_words_in_about_345_chapters() {
    let files = generate(&FULL);
    let (scenes, containers) = entries(&manifest(&files));
    let arcs = containers
        .iter()
        .filter(|(_, label, _)| label == "Arc")
        .count();
    let chapters = containers.len() - arcs;
    assert_eq!((arcs, chapters), (6, 345));
    let total: usize = files
        .iter()
        .filter(|file| file.path.starts_with("manuscript/"))
        .map(|file| words(&file.text))
        .sum();
    assert!(total > 500_000, "{total} words");
    assert!(total < 700_000, "{total} words");
    assert!(scenes.len() > 600);
}

#[test]
fn the_story_holds_the_kinds_of_text_writers_write() {
    let files = generate(&FULL);
    let text: String = files
        .iter()
        .filter(|file| file.path.starts_with("manuscript/"))
        .map(|file| file.text.as_str())
        .collect();
    let count = |needle: &str| text.matches(needle).count();
    assert!(count("“") > 1000 && count("”") > 1000);
    assert!(count("—") > 500);
    assert!(count("’") > 500);
    assert!(count("**") > 50);
    assert!(count("\n## ") > 10);
    assert!(count("\n> ") > 100);
    assert!(count("\n- ") > 100 && count("\n1. ") > 50);
    assert!(count("\n* * *\n") > 50);
    let todos = count("[TODO: ");
    let retcons = count("[RETCON: ");
    assert!((20..400).contains(&todos), "{todos} todo markers");
    assert!((5..150).contains(&retcons), "{retcons} retcon markers");
    let chronology = count("\nchronology: ");
    assert!(
        (50..400).contains(&chronology),
        "{chronology} chronology labels"
    );
}

#[test]
fn every_scene_reads_back_as_the_app_writes_it() {
    for file in generate(&FULL)
        .iter()
        .filter(|file| file.path.starts_with("manuscript/"))
    {
        let doc = SceneDoc::parse(&file.text).unwrap();
        assert_eq!(doc.to_markdown().unwrap(), file.text, "{}", file.path);
    }
}

#[test]
fn file_names_follow_the_safe_name_rules() {
    let files = generate(&FULL);
    let mut awkward = 0;
    for file in files
        .iter()
        .filter(|file| file.path.starts_with("manuscript/"))
    {
        for part in file.path.split('/').skip(1) {
            let stem = part.strip_suffix(".md").unwrap_or(part);
            assert!(!stem.is_empty() && stem.len() <= 130, "{part}");
            assert!(
                !stem
                    .chars()
                    .any(|c| "/\\:*?\"<>|".contains(c) || c.is_control())
            );
            assert!(stem.trim() == stem && !stem.ends_with('.'), "{part}");
        }
        let title = SceneDoc::parse(&file.text)
            .unwrap()
            .frontmatter
            .unwrap()
            .meta
            .title
            .unwrap();
        if AWKWARD_TITLES.contains(&title.as_str()) {
            awkward += 1;
        }
    }
    assert!(awkward >= AWKWARD_TITLES.len(), "{awkward} awkward titles");
}

#[test]
fn safe_names_drop_what_a_file_name_cannot_hold() {
    assert_eq!(safe_name("Who Is Sera?"), "Who Is Sera");
    assert_eq!(safe_name("Ash: Before Dawn"), "Ash Before Dawn");
    assert_eq!(safe_name("Either/Or"), "EitherOr");
    assert_eq!(safe_name("And Then..."), "And Then");
    assert_eq!(safe_name("  Spaces Around  "), "Spaces Around");
    assert_eq!(safe_name("???"), "Untitled");
    assert_eq!(safe_name("CON"), "CON_");
    assert_eq!(safe_name("aux"), "aux_");
    assert_eq!(safe_name("com7.notes"), "com7_.notes");
    assert_eq!(safe_name("CON.txt"), "CON_.txt");
    assert_eq!(safe_name("lpt1.a.b"), "lpt1_.a.b");
    assert_eq!(safe_name("Console"), "Console");
    assert_eq!(safe_name("“Run,” She Said"), "“Run,” She Said");
    let long = safe_name(&"é".repeat(100));
    assert_eq!(long.len(), 120);
}

#[test]
fn clashing_names_get_a_number_without_regard_to_case() {
    let mut siblings = Siblings::default();
    assert_eq!(siblings.claim("Chapter"), "Chapter");
    assert_eq!(siblings.claim("Chapter"), "Chapter (2)");
    assert_eq!(siblings.claim("chapter"), "chapter (3)");
    assert_eq!(siblings.claim("The Lamp"), "The Lamp");
}

#[test]
fn yaml_scalars_read_back_as_the_text_they_hold() {
    let samples = AWKWARD_TITLES.iter().copied().chain([
        "Day 3 — Dusk",
        "Mara’s Lamp",
        "yes",
        "1984",
        "",
        "Salt & Ember",
    ]);
    for text in samples {
        let yaml_text = format!("key: {}\n", yaml(text));
        let value: Value = serde_saphyr::from_str(&yaml_text).unwrap();
        assert_eq!(value["key"], Value::String(text.to_owned()), "{yaml_text}");
    }
}

#[test]
fn templates_hold_the_five_starting_types() {
    let files = generate(&SMALL);
    let text = &files
        .iter()
        .find(|file| file.path == ".story/templates.yaml")
        .unwrap()
        .text;
    let value: Value = serde_saphyr::from_str(text).unwrap();
    let folders: Vec<&str> = value
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["folder"].as_str().unwrap())
        .collect();
    assert_eq!(
        folders,
        ["Characters", "Locations", "Items", "Lore", "Factions"]
    );
}
