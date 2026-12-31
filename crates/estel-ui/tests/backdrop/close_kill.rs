//! A clean close writes the changed scenes, then `workspace.json`, then the
//! window's place in `config.yaml`, then the project's entry in the recent
//! list. A program stopped between any two of those writes, or inside the
//! list's own write, leaves every file whole, old or new, and every typed
//! word in its scene file or in the journal.

use std::path::Path;
use std::time::Instant;

use estel_core::edit::{Cursor, Point, Selection, splice};
use estel_io::config::{self, GlobalConfig, WindowPlace};
use estel_io::journal::{LIVE, recovery_dir};
use estel_io::recent::{self, Backdrop, Kind, OutlineLine, RecentProject};
use estel_ui::ConfigFile;
use estel_workspace::shell::ShellState;
use estel_workspace::tabs::Workspace;
use estel_workspace::{
    DocId, DocSelection, Intent, MIRROR_EVERY, PageState, Stamp, WorkspaceSession,
};
use gpui_kit::{AppContext, Entity, TestAppContext};

use crate::tree;

const SCENES: [(&str, &str); 2] = [
    ("a.md", "---\nid: a1\ntitle: Alpha\n---\n\nAlpha.\n"),
    ("b.md", "---\nid: b1\ntitle: Bravo\n---\n\nBravo.\n"),
];

fn old_backdrop() -> Backdrop {
    Backdrop {
        scene: "Before".into(),
        text: "Old words.".into(),
        outline: vec![OutlineLine {
            kind: Kind::Scene,
            title: "01. Before".into(),
            words: 2,
            current: true,
        }],
    }
}

fn type_at_end(session: &Entity<WorkspaceSession>, doc: DocId, cx: &mut TestAppContext) {
    session.update(cx, |session, cx| {
        let blocks = session.store().get(doc).unwrap().doc.blocks.clone();
        let byte = blocks[0].text().len();
        let edit = splice(
            &blocks,
            Selection::caret(Point { index: 0, byte }),
            " typed",
            None,
        )
        .unwrap();
        let cursor = Cursor {
            block: blocks[0].id,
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
        session
            .apply_edit(doc, edit, Intent::Atomic, before, stamp, cx)
            .unwrap();
    });
}

/// The journal's text for the scene `id`, when it holds one.
fn journal(root: &Path, id: &str) -> Option<String> {
    std::fs::read_to_string(recovery_dir(root).join(LIVE).join(format!("{id}.json"))).ok()
}

const LEFTOVER: &str = ".estel-save-k1ll3d.tmp";

#[gpui_kit::test]
async fn a_close_stopped_between_any_two_writes_leaves_whole_files_and_no_lost_word(
    cx: &mut TestAppContext,
) {
    // Five writes: two scenes, workspace.json, config.yaml, the list; so six
    // places to stop, and a seventh inside the list's own write.
    for stop in 0..=6 {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        estel_io::project::write_plain_project(root, "Glass", &SCENES).unwrap();
        let settings = tempfile::tempdir().unwrap();
        let config_path = settings.path().join(config::FILE_NAME);
        let list_path = settings.path().join(recent::FILE_NAME);
        let mut config = ConfigFile::read(config_path.clone());
        config
            .change(|c| c.window = Some(WindowPlace::new(10.0, 20.0, 1200.0, 800.0, false)))
            .unwrap();
        let old_list = vec![
            RecentProject {
                path: root.to_path_buf(),
                title: "Glass".into(),
                time: "2026-12-30T10:00:00Z".into(),
                word_count: Some(2),
                backdrop: Some(old_backdrop()),
                extra: Default::default(),
            },
            RecentProject {
                path: root.join("elsewhere"),
                title: "Other".into(),
                time: "2026-12-29T10:00:00Z".into(),
                word_count: None,
                backdrop: None,
                extra: Default::default(),
            },
        ];
        recent::write(&list_path, &old_list).unwrap();
        let (session, _) = WorkspaceSession::open_project(root).unwrap();
        // Opening may tidy the manifest; the close starts from here.
        let project_before = tree(root);
        let settings_before = tree(settings.path());
        let docs = session.store().ids().to_vec();
        let session = cx.new(|_| session);
        for doc in &docs {
            type_at_end(&session, *doc, cx);
        }
        cx.executor().advance_clock(MIRROR_EVERY);
        cx.run_until_parked();
        session.read_with(cx, |s, _| s.wait_for_writes());

        session.update(cx, |session, _| {
            // Stopped inside the list's write: the four before it are done.
            let done = if stop == 6 { 4 } else { stop };
            let mut writes = 0;
            let step = |writes: &mut usize, write: &mut dyn FnMut()| {
                if *writes < done {
                    write();
                    *writes += 1;
                }
            };
            for doc in &docs {
                step(&mut writes, &mut || session.save(*doc).unwrap());
            }
            step(&mut writes, &mut || {
                session
                    .write_workspace(
                        &Workspace::default(),
                        |_| PageState::default(),
                        &ShellState::default(),
                    )
                    .unwrap()
            });
            step(&mut writes, &mut || {
                config
                    .change(|c| c.window = Some(WindowPlace::new(30.0, 40.0, 1300.0, 850.0, true)))
                    .unwrap()
            });
            let snippet = session.backdrop(docs[0], 0);
            step(&mut writes, &mut || {
                recent::closed(
                    &list_path,
                    root,
                    Some(4),
                    "2026-12-31T09:00:00Z".into(),
                    snippet.clone(),
                )
                .unwrap();
            });
            if stop == 6 {
                // Stopped inside the list's write: its temporary file stays.
                std::fs::write(settings.path().join(LEFTOVER), "[\n  {\n    \"path\"").unwrap();
            }
            session.abandon();
        });
        drop(session);

        // The project: each scene whole, old or new, and its typed word in
        // the file or the journal; workspace.json only from its write on.
        let project_after = tree(root);
        for (name, text) in [("a1", "Alpha."), ("b1", "Bravo.")] {
            let file = format!("manuscript/Chapter/{}.md", &name[..1]);
            let old = String::from_utf8(project_before[&file].clone()).unwrap();
            let now = String::from_utf8(project_after[&file].clone()).unwrap();
            if now == old {
                let held = journal(root, name).unwrap_or_default();
                assert!(
                    held.contains(&format!("{text} typed")),
                    "stop {stop}, {name}: {held}"
                );
            } else {
                assert_eq!(
                    now,
                    old.replace(text, &format!("{text} typed")),
                    "stop {stop}"
                );
            }
        }
        let saved = |file: &str| project_after[file] != project_before[file];
        let inside = stop == 6;
        let stop = if inside { 4 } else { stop };
        assert_eq!(saved("manuscript/Chapter/a.md"), stop >= 1, "stop {stop}");
        assert_eq!(saved("manuscript/Chapter/b.md"), stop >= 2, "stop {stop}");
        assert_eq!(
            project_after.contains_key(".story/workspace.json")
                && project_after.get(".story/workspace.json")
                    != project_before.get(".story/workspace.json"),
            stop >= 3,
            "stop {stop}"
        );
        for (file, bytes) in &project_before {
            if !file.starts_with("manuscript/") && file != ".story/workspace.json" {
                assert_eq!(project_after.get(file), Some(bytes), "stop {stop}: {file}");
            }
        }

        // The settings: config.yaml whole, old or new.
        let settings_after = tree(settings.path());
        let config::Read::Readable(read) = GlobalConfig::read(&config_path) else {
            panic!("stop {stop}: config.yaml reads");
        };
        let place = read.window.unwrap();
        assert_eq!(
            (place.x, place.maximized),
            if stop >= 4 {
                (30.0, true)
            } else {
                (10.0, false)
            }
        );
        if stop < 4 {
            assert_eq!(
                settings_after["config.yaml"],
                settings_before["config.yaml"]
            );
        }

        // The list: the old bytes until its write is done, then the new
        // entry; a leftover of a stopped write harms nothing.
        let list = recent::read(&list_path);
        if stop == 5 {
            assert_eq!(list.len(), 2);
            assert_eq!(list[0].word_count, Some(4));
            assert_eq!(list[0].time, "2026-12-31T09:00:00Z");
            let backdrop = list[0].backdrop.as_ref().unwrap();
            assert_eq!(
                (&*backdrop.scene, &*backdrop.text),
                ("Alpha", "Alpha. typed")
            );
            assert_eq!(list[1], old_list[1]);
        } else {
            assert_eq!(
                settings_after["recent_projects.json"], settings_before["recent_projects.json"],
                "stop {stop}"
            );
            assert_eq!(list, old_list, "stop {stop}");
        }
        assert_eq!(settings_after.contains_key(LEFTOVER), inside, "stop {stop}");
        assert!(estel_io::fs::is_leftover_temp(LEFTOVER));
    }
}
