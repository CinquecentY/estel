//! A story's own settings in `.story/project.yaml`, as the session reads and
//! writes them: through the project's write gate, never while the file is
//! damaged, and never behind a scene save that is still running.

mod common;

use std::time::Duration;

use common::{project, type_at_end};
use estel_io::settings::{Key, SettingsMap, Value};
use estel_workspace::{StorySettings, WorkspaceSession};
use gpui_kit::{AppContext, TestAppContext};

fn file(root: &std::path::Path) -> std::path::PathBuf {
    root.join(".story/project.yaml")
}

fn font_size(size: f64) -> SettingsMap {
    let mut map = SettingsMap::default();
    map.insert(Key::FontSize, Value::Number(size));
    map
}

fn reopen(root: &std::path::Path) -> WorkspaceSession {
    WorkspaceSession::open_project(root).unwrap().0
}

#[test]
fn the_file_is_made_at_the_first_own_setting_and_keeps_every_other_key() {
    let (dir, mut session) = project(&[("a.md", "A.\n")]);
    assert_eq!(session.story_settings(), &StorySettings::Missing);
    assert!(!file(dir.path()).exists(), "nothing at open");
    session.set_story_overrides(font_size(20.0)).unwrap();
    assert_eq!(
        std::fs::read_to_string(file(dir.path())).unwrap(),
        "settings:\n  font_size: 20\n"
    );
    session.release();
    // Another key written by hand is kept by the next write.
    std::fs::write(
        file(dir.path()),
        "cover: a.jpg\nsettings:\n  font_size: 20\n  sky: blue\n",
    )
    .unwrap();
    let mut session = reopen(dir.path());
    let StorySettings::Readable(read) = session.story_settings().clone() else {
        panic!("readable");
    };
    let mut map = read.settings.clone();
    map.remove(Key::FontSize);
    session.set_story_overrides(map).unwrap();
    let text = std::fs::read_to_string(file(dir.path())).unwrap();
    assert!(
        text.contains("cover: a.jpg") && text.contains("sky: blue"),
        "{text}"
    );
    assert!(!text.contains("font_size"), "{text}");
    // The last own setting and the unknown one go: the file stays, without
    // `settings:`.
    session.set_story_overrides(SettingsMap::default()).unwrap();
    assert_eq!(
        std::fs::read_to_string(file(dir.path())).unwrap(),
        "cover: a.jpg\n"
    );
    session.release();
}

#[test]
fn a_damaged_file_is_never_written_and_stays_byte_for_byte() {
    for damaged in [
        "settings:\n  theme: neon\n",
        "settings: [\n",
        "- not\n- a map\n",
    ] {
        let (dir, mut session) = project(&[("a.md", "A.\n")]);
        session.release();
        std::fs::write(file(dir.path()), damaged).unwrap();
        let mut session = reopen(dir.path());
        assert!(
            matches!(session.story_settings(), StorySettings::Damaged(_)),
            "{damaged:?}"
        );
        assert!(session.set_story_overrides(font_size(20.0)).is_err());
        assert!(session.save_dirty().is_empty());
        session.release();
        assert_eq!(std::fs::read_to_string(file(dir.path())).unwrap(), damaged);
        // Repaired by hand: the next open works as before.
        std::fs::write(file(dir.path()), "settings:\n  font_size: 18\n").unwrap();
        let session = reopen(dir.path());
        let StorySettings::Readable(read) = session.story_settings() else {
            panic!("readable again");
        };
        assert_eq!(read.settings.get(Key::FontSize), Some(&Value::Number(18.0)));
    }
}

#[test]
fn a_write_that_fails_keeps_the_change_for_the_session_and_says_why() {
    let (dir, mut session) = project(&[("a.md", "A.\n")]);
    // A folder where the file should be: nothing can be written there.
    std::fs::create_dir(file(dir.path())).unwrap();
    // A folder is no file Estel can read: it opens as damaged next time,
    // but in this session the first write is what fails.
    assert!(session.set_story_overrides(font_size(20.0)).is_err());
    let StorySettings::Readable(kept) = session.story_settings() else {
        panic!("the change holds for the session");
    };
    assert_eq!(kept.settings.get(Key::FontSize), Some(&Value::Number(20.0)));
    session.release();
}

#[gpui_kit::test]
async fn a_story_setting_never_waits_behind_a_scene_save_that_is_held(cx: &mut TestAppContext) {
    let (dir, session) = project(&[("a.md", "---\nid: x\n---\n\nA.\n")]);
    let doc = session.store().ids()[0];
    let session = cx.new(|_| session);
    session.read_with(cx, |s, _| s.hold_saves(true));
    type_at_end(&session, doc, "1", cx);
    session.update(cx, |s, cx| s.save_dirty_in_background(cx));
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    let started = std::time::Instant::now();
    session
        .update(cx, |s, _| s.set_story_overrides(font_size(22.0)))
        .unwrap();
    assert!(started.elapsed() < Duration::from_millis(500));
    // Written whole while the scene save is still held.
    assert_eq!(
        std::fs::read_to_string(file(dir.path())).unwrap(),
        "settings:\n  font_size: 22\n"
    );
    session.read_with(cx, |s, _| s.hold_saves(false));
    cx.run_until_parked();
    session.read_with(cx, |s, _| s.wait_for_writes());
    session.update(cx, |s, _| s.release());
}

#[test]
fn a_closed_project_writes_no_story_settings() {
    let (dir, mut session) = project(&[("a.md", "A.\n")]);
    session.release();
    assert!(session.set_story_overrides(font_size(20.0)).is_err());
    assert!(!file(dir.path()).exists());
}
