//! A sweep over generated projects: open, edit, save after a pause the
//! writer chose, change the story's own settings, close or stop, open again.
//! Every word typed into a saved scene is in its file, every scene not saved
//! is as it was, the story's settings file holds what was set and every key
//! it had, one that could not be read stays as it was, no other file
//! changes, and ids stay unique.
//!
//! It runs only when `ESTEL_SWEEP_SECONDS` names how long it may take:
//! `ESTEL_SWEEP_SECONDS=540 cargo test -p estel-workspace --test sweep -- --nocapture`.

mod common;

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use common::{tree, write};
use estel_core::edit::{Cursor, Point, Selection, splice};
use estel_io::manifest::Manifest;
use estel_io::settings::{Key, Settings, SettingsMap, ThemeKey, Value};
use estel_io::story_config::{self, StoryConfig, StoryRead};
use estel_workspace::shell::ShellState;
use estel_workspace::{
    Autosave, DocId, DocSelection, Intent, PageState, Stamp, StoryWriteError, WorkspaceSession,
};
use gpui_kit::{AppContext, Entity, TestAppContext};

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn chance(&mut self, one_in: usize) -> bool {
        self.below(one_in) == 0
    }
    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

const WORDS: &[&str] = &[
    "the",
    "lamp",
    "Mara’s",
    "river",
    "*quiet*",
    "**iron**",
    "~~gone~~",
    "—",
    "“Wait,”",
    "don’t",
    "[TODO: fix]",
    "café",
    "naïve",
    "日本",
    "👩‍👩‍👧",
    "  ",
    "--",
    "...",
    "#",
    "1.",
    "-",
    ">",
];

fn paragraph(random: &mut Lcg) -> String {
    let count = 1 + random.below(12);
    (0..count)
        .map(|_| random.pick(WORDS))
        .collect::<Vec<_>>()
        .join(" ")
}

fn scene_text(random: &mut Lcg, id: Option<&str>) -> String {
    let mut text = String::new();
    if let Some(id) = id {
        text.push_str(&format!("---\nid: {id}\n---\n\n"));
    }
    for at in 0..1 + random.below(6) {
        if at > 0 && random.chance(7) {
            text.push_str("---\n\n");
        }
        if random.chance(5) {
            text.push_str(&format!(
                "- {}\n- {}\n\n",
                paragraph(random),
                paragraph(random)
            ));
        } else {
            text.push_str(&paragraph(random));
            text.push_str(if random.chance(6) { "\r\n\r\n" } else { "\n\n" });
        }
    }
    text
}

/// A project in `root` with arcs, chapters, listed scenes, files put in by
/// hand, files that are not scenes and a listed scene that is missing.
fn generate(root: &Path, random: &mut Lcg) {
    let mut manifest = String::from("title: Sweep\nmanuscript:\n");
    let mut n = 0;
    let mut ids: Vec<String> = Vec::new();
    for arc in 0..1 + random.below(3) {
        let arc_folder = format!("manuscript/Arc {arc}");
        manifest.push_str(&format!(
            "  - id: con_a{arc:07}\n    label: Arc\n    title: Arc {arc}\n    folder: {arc_folder}\n    children:\n"
        ));
        for chapter in 0..1 + random.below(3) {
            let folder = format!("{arc_folder}/Chapter {chapter}");
            manifest.push_str(&format!(
                "      - id: con_c{arc}{chapter:06}\n        label: Chapter\n        title: ''\n        folder: {folder}\n        children:\n"
            ));
            for _ in 0..random.below(4) {
                n += 1;
                let id = format!("scn_{n:08x}");
                let path = format!("{folder}/s{n}.md");
                manifest.push_str(&format!("          - {{ id: {id}, path: \"{path}\" }}\n"));
                if random.chance(12) {
                    continue; // listed, missing
                }
                // Sometimes the file carries another scene's id, or none.
                let own = match random.below(6) {
                    0 => None,
                    1 if !ids.is_empty() => Some(ids[random.below(ids.len())].clone()),
                    _ => Some(id.clone()),
                };
                write(root, &path, &scene_text(random, own.as_deref()));
                ids.push(id);
            }
            for extra in 0..random.below(3) {
                let own = (random.chance(2) && !ids.is_empty())
                    .then(|| ids[random.below(ids.len())].clone());
                write(
                    root,
                    &format!("{folder}/hand {extra}.md"),
                    &scene_text(random, own.as_deref()),
                );
            }
            if random.chance(3) {
                write(root, &format!("{folder}/notes.txt"), "not a scene\n");
            }
        }
    }
    manifest.push_str("chronology_order: []\n");
    write(root, ".story/manifest.yaml", &manifest);
    if random.chance(4) {
        write(root, "manuscript/loose.md", "No container holds me.\n");
    }
}

/// The story's settings file a round starts with.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StoryFile {
    None,
    Readable,
    Damaged,
}

const STORY_READABLE: &str = "title: Salt\nseries: [one, two]\nsettings:\n  column_width: 70\n";
const STORY_DAMAGED: &str = "settings: [font_size: 20\n";

/// A setting the writer might give the story: a key and a value inside its
/// limits, or the global value, which takes the key out again.
fn some_setting(random: &mut Lcg) -> (Key, Value) {
    let (key, value) = any_setting(random);
    match value {
        // A number as a field gives it: rounded to its step.
        Value::Number(raw) => (key, Value::Number(key.clamp(raw).unwrap())),
        value => (key, value),
    }
}

fn any_setting(random: &mut Lcg) -> (Key, Value) {
    let global = Settings::default();
    match random.below(6) {
        0 => (Key::FontSize, Value::Number(12.0 + random.below(17) as f64)),
        1 => (
            Key::LineHeight,
            Value::Number(1.2 + random.below(13) as f64 / 10.0),
        ),
        2 => (
            Key::ColumnWidth,
            Value::Number(45.0 + random.below(46) as f64),
        ),
        3 => (
            Key::AutosaveDelay,
            Value::Number(1.0 + random.below(30) as f64),
        ),
        4 => (
            Key::Theme,
            Value::Theme(ThemeKey::ALL[random.below(ThemeKey::ALL.len())]),
        ),
        _ => (Key::SmartTypography, global.get(Key::SmartTypography)),
    }
}

fn words(text: &str) -> Vec<String> {
    let body = match text.strip_prefix("---\n") {
        Some(rest) => rest.split_once("\n---\n").map_or(text, |(_, body)| body),
        None => text,
    };
    body.split_whitespace().map(str::to_owned).collect()
}

fn type_somewhere(
    session: &Entity<WorkspaceSession>,
    doc: DocId,
    random: &mut Lcg,
    cx: &mut TestAppContext,
) {
    let text = format!(" {}", paragraph(random));
    session.update(cx, |session, cx| {
        let blocks = session.store().get(doc).unwrap().doc.blocks.clone();
        if blocks.is_empty() {
            return;
        }
        let index = random.below(blocks.len());
        let byte = blocks[index].text().len();
        let Some(edit) = splice(
            &blocks,
            Selection::caret(Point { index, byte }),
            &text,
            None,
        ) else {
            return;
        };
        let cursor = Cursor {
            block: blocks[index].id,
            byte,
        };
        let before = DocSelection {
            doc,
            anchor: cursor,
            head: cursor,
        };
        let stamp = Stamp {
            origin: None,
            now: Instant::now(),
        };
        let _ = session.apply_edit(doc, edit, Intent::Atomic, before, stamp, cx);
        if random.chance(5) {
            session.undo(&[doc], None, cx);
        }
    });
}

#[gpui_kit::test]
async fn generated_projects_keep_every_word_through_open_edit_save_and_reopen(
    cx: &mut TestAppContext,
) {
    let Some(seconds) = std::env::var("ESTEL_SWEEP_SECONDS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
    else {
        return;
    };
    let until = Instant::now() + Duration::from_secs(seconds);
    let mut random = Lcg(0xE57E1);
    let (mut rounds, mut stopped, mut scenes_checked, mut ids_checked) = (0, 0, 0, 0);
    let (mut setting_writes, mut damaged_kept, mut saves_after_pause) = (0, 0, 0);
    while Instant::now() < until {
        rounds += 1;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        generate(root, &mut random);
        let story_file = match random.below(3) {
            0 => StoryFile::None,
            1 => StoryFile::Readable,
            _ => StoryFile::Damaged,
        };
        let story_path = root.join(".story").join(story_config::FILE_NAME);
        match story_file {
            StoryFile::None => {}
            StoryFile::Readable => std::fs::write(&story_path, STORY_READABLE).unwrap(),
            StoryFile::Damaged => std::fs::write(&story_path, STORY_DAMAGED).unwrap(),
        }
        let files_before = tree(root);
        let (session, _) = WorkspaceSession::open_project(root).unwrap();
        let after_open = tree(root);
        // Opening writes the reading order at most.
        for (path, bytes) in &files_before {
            if path != ".story/manifest.yaml" {
                assert_eq!(after_open.get(path), Some(bytes), "round {rounds}: {path}");
            }
        }
        let manifest = Manifest::parse(
            &String::from_utf8(after_open[".story/manifest.yaml"].clone()).unwrap(),
        )
        .unwrap();
        let all = manifest.ids();
        assert_eq!(
            all.iter().collect::<HashSet<_>>().len(),
            all.len(),
            "round {rounds}"
        );
        let docs = session.store().ids().to_vec();
        // Each scene's file as it was after opening, its reading-order id and
        // the id its frontmatter had.
        let scene_ids: HashSet<String> = manifest.scenes().iter().map(|s| s.id.clone()).collect();
        let opened: BTreeMap<DocId, (std::path::PathBuf, Vec<u8>, String, Option<String>)> = docs
            .iter()
            .map(|doc| {
                let open = session.store().get(*doc).unwrap();
                let own = open
                    .doc
                    .frontmatter
                    .as_ref()
                    .and_then(|frontmatter| frontmatter.meta.id.clone());
                let bytes = std::fs::read(&open.path).unwrap();
                (
                    *doc,
                    (
                        open.path.clone(),
                        bytes,
                        open.scene_id.clone().unwrap(),
                        own,
                    ),
                )
            })
            .collect();
        let mut typed: HashSet<DocId> = HashSet::new();
        let unedited_unchanged = |typed: &HashSet<DocId>, when: &str| {
            for (doc, (path, bytes, _, _)) in &opened {
                if !typed.contains(doc) {
                    assert_eq!(
                        &std::fs::read(path).unwrap(),
                        bytes,
                        "round {rounds}, {when}: {} was never edited",
                        path.display()
                    );
                }
            }
        };
        let mut own: SettingsMap = session
            .story_settings()
            .overrides()
            .cloned()
            .unwrap_or_default();
        let session = cx.new(|_| session);
        let autosave = cx.new(|cx| Autosave::new(session.clone(), |_| false, cx));
        let mut delay = Duration::from_secs(1 + random.below(30) as u64);
        autosave.update(cx, |a, cx| a.set_delay(delay, cx));
        for _ in 0..random.below(8) {
            if docs.is_empty() {
                break;
            }
            let doc = docs[random.below(docs.len())];
            type_somewhere(&session, doc, &mut random, cx);
            typed.insert(doc);
            if random.chance(3) {
                // The story's own setting, written while a pause runs.
                let (key, value) = some_setting(&mut random);
                let mut next = own.clone();
                next.set_override(key, value, &Settings::default());
                let result = session.update(cx, |s, _| s.set_story_overrides(next.clone()));
                match story_file {
                    StoryFile::Damaged => {
                        assert!(
                            matches!(result, Err(StoryWriteError::Damaged)),
                            "round {rounds}: a damaged file takes no write"
                        );
                    }
                    _ => {
                        assert!(result.is_ok(), "round {rounds}: {result:?}");
                        own = next;
                        setting_writes += 1;
                    }
                }
            }
            if random.chance(4) {
                // A new pause, set while one runs.
                delay = Duration::from_secs(1 + random.below(30) as u64);
                autosave.update(cx, |a, cx| a.set_delay(delay, cx));
            }
            let waits = random.chance(3);
            let pause = if waits {
                delay + Duration::from_millis(10)
            } else {
                Duration::from_millis(300)
            };
            cx.executor().advance_clock(pause);
            cx.run_until_parked();
            if waits {
                session.read_with(cx, |s, _| s.wait_for_writes());
                cx.executor()
                    .advance_clock(estel_workspace::SAVE_LOOK_EVERY);
                cx.run_until_parked();
                let dirty = session.read_with(cx, |s, _| s.store().get(doc).unwrap().is_dirty());
                assert!(
                    !dirty,
                    "round {rounds}: saved once the pause of {delay:?} ended"
                );
                saves_after_pause += 1;
            }
            unedited_unchanged(&typed, "after a pause");
        }
        // What each scene holds now, and what it held on disk.
        let held: BTreeMap<DocId, (std::path::PathBuf, Vec<String>, bool)> =
            session.read_with(cx, |s, _| {
                docs.iter()
                    .map(|doc| {
                        let open = s.store().get(*doc).unwrap();
                        let text = open.doc.to_markdown().unwrap();
                        (*doc, (open.path.clone(), words(&text), open.is_dirty()))
                    })
                    .collect()
            });
        let stop = random.chance(3);
        session.update(cx, |s, _| {
            if stop {
                stopped += 1;
                s.abandon();
            } else {
                assert!(s.save_dirty().is_empty());
                s.write_workspace(
                    &estel_workspace::tabs::Workspace::default(),
                    |_| PageState::default(),
                    &ShellState::default(),
                )
                .unwrap();
                s.release();
            }
        });
        drop(autosave);
        drop(session);
        unedited_unchanged(&typed, "after the close");
        for (doc, (path, new_words, dirty)) in &held {
            let on_disk = std::fs::read_to_string(path).unwrap();
            if stop && *dirty {
                continue; // not saved before the stop: lost until the journal exists
            }
            assert_eq!(
                &words(&on_disk),
                new_words,
                "round {rounds}: {}",
                path.display()
            );
            scenes_checked += 1;
            // A saved file carries the reading order's id, unless it has an
            // id of its own that no other scene uses.
            let (_, before, listed, own) = &opened[doc];
            if typed.contains(doc) && on_disk.as_bytes() != before.as_slice() {
                let now = estel_core::SceneDoc::parse(&on_disk)
                    .unwrap()
                    .frontmatter
                    .and_then(|frontmatter| frontmatter.meta.id);
                let expected = match own {
                    Some(own) if own == listed || !scene_ids.contains(own) => own,
                    _ => listed,
                };
                assert_eq!(
                    now.as_ref(),
                    Some(expected),
                    "round {rounds}: {}",
                    path.display()
                );
                ids_checked += 1;
            }
        }
        // Files that are not scenes are untouched but for the story's own
        // settings, which hold what was set and every key they had.
        let now = tree(root);
        let story_key = format!(".story/{}", story_config::FILE_NAME);
        for (path, bytes) in &files_before {
            if !path.ends_with(".md") && path != ".story/manifest.yaml" && *path != story_key {
                assert_eq!(now.get(path), Some(bytes), "round {rounds}: {path}");
            }
        }
        match (story_file, StoryConfig::read(&story_path)) {
            (StoryFile::Damaged, _) => {
                assert_eq!(
                    std::fs::read_to_string(&story_path).unwrap(),
                    STORY_DAMAGED,
                    "round {rounds}"
                );
                damaged_kept += 1;
            }
            (_, StoryRead::Readable(config)) => {
                assert_eq!(config.settings, own, "round {rounds}");
                if story_file == StoryFile::Readable {
                    assert!(config.extra.contains_key("title"), "round {rounds}");
                    assert!(config.extra.contains_key("series"), "round {rounds}");
                }
            }
            (StoryFile::None, StoryRead::Missing) => {
                assert!(
                    own.is_empty(),
                    "round {rounds}: made at the first own setting"
                );
            }
            (_, other) => panic!("round {rounds}: {other:?}"),
        }
        let (again, _) = WorkspaceSession::open_project(root).unwrap();
        assert_eq!(again.store().ids().len(), docs.len(), "round {rounds}");
    }
    println!(
        "{rounds} projects, {stopped} stopped, {scenes_checked} scenes checked, {ids_checked} saved ids checked, \
         {saves_after_pause} saves after a chosen pause, {setting_writes} story settings written, \
         {damaged_kept} damaged settings files kept"
    );
    assert!(rounds > 0);
}
