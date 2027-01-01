//! The program stopped between any two writes while autosave runs with the
//! pause the writer chose, and while a story setting is written next to
//! scene saves. After each stop every word is in its file or in the
//! journal, and the story's settings file is whole: old, new or absent.
//!
//! A test's gate lets a set number of changes through and then refuses
//! everything, as a program stopped at that moment would.

mod common;

use std::time::Duration;

use common::{project, settle_saves, type_at_end};
use estel_io::settings::{Key, SettingsMap, Value};
use estel_io::story_config::{StoryConfig, StoryRead};
use estel_workspace::{Autosave, MIRROR_EVERY, WorkspaceSession};
use gpui_kit::{AppContext, Entity, TestAppContext};

const FILES: [(&str, &str); 2] = [
    ("a.md", "---\nid: scn_0000000a\ntitle: One\n---\n\nAlpha.\n"),
    ("b.md", "---\nid: scn_0000000b\ntitle: Two\n---\n\nBravo.\n"),
];

const STOPS: u32 = 14;

fn stop_after(session: &Entity<WorkspaceSession>, cx: &mut TestAppContext, changes: u32) {
    session.read_with(cx, |s, _| s.store().gate().stop_after(changes));
}

fn advance(session: &Entity<WorkspaceSession>, cx: &mut TestAppContext, by: Duration) {
    cx.executor().advance_clock(by);
    cx.run_until_parked();
    session.read_with(cx, |s, _| s.wait_for_writes());
}

/// Every text a fresh start holds or offers back.
fn fresh_start(root: &std::path::Path, cx: &mut TestAppContext) -> Vec<String> {
    let (session, skipped) = WorkspaceSession::open_project(root).unwrap();
    assert!(skipped.is_empty(), "a scene file was left half written");
    let session = cx.new(|_| session);
    session.update(cx, |s, _| {
        assert!(
            s.take_damaged().is_empty(),
            "a journal file was left half written"
        );
        let mut texts: Vec<String> = s
            .recovery()
            .iter()
            .map(|offered| offered.entry.text.clone())
            .collect();
        for doc in s.store().ids().to_vec() {
            texts.push(s.body_now(doc).unwrap());
        }
        s.release();
        texts
    })
}

fn holds(texts: &[String], words: &str) -> bool {
    texts.iter().any(|text| text.contains(words))
}

#[gpui_kit::test]
async fn a_stop_during_an_autosave_at_the_shortest_and_longest_pause_keeps_every_word(
    cx: &mut TestAppContext,
) {
    for seconds in [1_u64, 30] {
        for stop in 0..STOPS {
            let (dir, session) = project(&FILES);
            let ids = session.store().ids().to_vec();
            let session = cx.new(|_| session);
            let autosave = cx.new(|cx| Autosave::new(session.clone(), |_| false, cx));
            autosave.update(cx, |a, cx| a.set_delay(Duration::from_secs(seconds), cx));
            for doc in &ids {
                type_at_end(&session, *doc, " typed", cx);
            }
            advance(&session, cx, MIRROR_EVERY);
            stop_after(&session, cx, stop);
            // The pause ends and the autosave writes, as far as the stop
            // lets it.
            advance(&session, cx, Duration::from_secs(seconds) + MIRROR_EVERY);
            settle_saves(&session, cx);
            session.update(cx, |s, _| s.abandon());
            drop(autosave);
            let texts = fresh_start(dir.path(), cx);
            for scene in ["Alpha. typed", "Bravo. typed"] {
                assert!(
                    holds(&texts, scene),
                    "{scene}, {seconds} s, stop {stop}: {texts:?}"
                );
            }
        }
    }
}

#[gpui_kit::test]
async fn a_stop_between_scene_saves_and_a_story_setting_keeps_every_word_and_a_whole_file(
    cx: &mut TestAppContext,
) {
    for stop in 0..STOPS {
        let (dir, session) = project(&FILES);
        let ids = session.store().ids().to_vec();
        let session = cx.new(|_| session);
        // An earlier own setting, so a stop can leave the old file.
        let mut old = SettingsMap::default();
        old.insert(Key::FontSize, Value::Number(18.0));
        session
            .update(cx, |s, _| s.set_story_overrides(old.clone()))
            .unwrap();
        for doc in &ids {
            type_at_end(&session, *doc, " typed", cx);
        }
        advance(&session, cx, MIRROR_EVERY);
        stop_after(&session, cx, stop);
        let mut new = SettingsMap::default();
        new.insert(Key::LineHeight, Value::Number(2.0));
        session.update(cx, |s, cx| {
            s.save_dirty_in_background(cx);
            let _ = s.set_story_overrides(new.clone());
        });
        settle_saves(&session, cx);
        session.update(cx, |s, _| s.abandon());
        let path = dir.path().join(".story/project.yaml");
        match StoryConfig::read(&path) {
            StoryRead::Readable(read) => assert!(
                read.settings == old || read.settings == new,
                "stop {stop}: {read:?}"
            ),
            other => panic!("stop {stop}: {other:?}"),
        }
        let texts = fresh_start(dir.path(), cx);
        for scene in ["Alpha. typed", "Bravo. typed"] {
            assert!(holds(&texts, scene), "{scene} after {stop}: {texts:?}");
        }
    }
}
