//! The settings files under a program that is killed while it writes them:
//! `config.yaml` and `.story/project.yaml` are always whole, old or new, and
//! a damaged `config.yaml` ends with exactly one copy beside it however many
//! times the program is stopped between the copy and the new file.
//!
//! Each test runs its own test binary again as a child that writes until it
//! is killed at a random moment.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use estel_io::config::{self, GlobalConfig, Read, keep_damaged_copy};
use estel_io::fs::is_leftover_temp;
use estel_io::gate::WriteGate;
use estel_io::settings::{Key, SettingsMap, Value};
use estel_io::story_config::{StoryConfig, StoryRead};

const CHILD: &str = "ESTEL_SETTINGS_KILL_FILE";
const KIND: &str = "ESTEL_SETTINGS_KILL_KIND";

/// A seeded generator, so a failure can be run again.
struct Lcg(u64);

impl Lcg {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

/// A settings map with `size` as its font size and many unknown keys, so a
/// write takes long enough to be stopped inside.
fn settings(size: f64) -> SettingsMap {
    let mut map = SettingsMap::default();
    map.insert(Key::FontSize, Value::Number(size));
    for n in 0..4000 {
        map.extra.insert(
            format!("kept_{n}"),
            serde_json::json!("a value kept as it was"),
        );
    }
    map
}

fn global(size: f64) -> GlobalConfig {
    GlobalConfig {
        settings: Some(settings(size)),
        ..GlobalConfig::default()
    }
}

fn story(size: f64) -> StoryConfig {
    StoryConfig {
        settings: settings(size),
        ..StoryConfig::default()
    }
}

/// Run as the child: writes the file named in the environment, two ways in
/// turn, until it is killed.
#[test]
fn child_that_writes_settings_until_killed() {
    let Some(path) = std::env::var_os(CHILD) else {
        return;
    };
    let path = PathBuf::from(path);
    let kind = std::env::var(KIND).unwrap();
    println!("ready");
    match kind.as_str() {
        "config" => loop {
            global(20.0).write(&path).unwrap();
            global(24.0).write(&path).unwrap();
        },
        "story" => {
            let root = path.parent().unwrap().parent().unwrap();
            let gate = WriteGate::new(Some(root));
            loop {
                gate.write(&path, story(20.0).to_text()).unwrap();
                gate.write(&path, story(24.0).to_text()).unwrap();
            }
        }
        // The steps of the first write over a damaged file: the copy, then
        // the new file; once, as at one start of the program.
        "damaged" => {
            keep_damaged_copy(&path).unwrap();
            println!("copied");
            global(20.0).write(&path).unwrap();
            println!("written");
            std::thread::sleep(Duration::from_secs(60));
        }
        other => panic!("{other}"),
    }
}

/// Starts the child for `kind` on `path`, waits until it has started and
/// kills it after `wait`, or once it prints `until` when given.
fn run_child(kind: &str, path: &Path, wait: Duration, until: Option<&str>) {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "child_that_writes_settings_until_killed",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD, path)
        .env(KIND, kind)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    while let Some(Ok(line)) = lines.next() {
        if line.contains("ready") {
            break;
        }
    }
    match until {
        Some(mark) => {
            while let Some(Ok(line)) = lines.next() {
                if line.contains(mark) {
                    break;
                }
            }
        }
        None => std::thread::sleep(wait),
    }
    child.kill().unwrap();
    child.wait().unwrap();
}

fn font_size(map: &SettingsMap) -> Option<f64> {
    match map.get(Key::FontSize) {
        Some(Value::Number(size)) => Some(*size),
        _ => None,
    }
}

/// Only `keep` and, perhaps, the temporary file of the stopped write.
fn only_these_and_leftovers(folder: &Path, keep: &[&str]) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if keep.contains(&name.as_str()) {
            continue;
        }
        assert!(is_leftover_temp(&name), "{name}");
        std::fs::remove_file(folder.join(&name)).unwrap();
    }
}

#[test]
fn a_config_write_killed_thirty_times_leaves_a_whole_file_every_time() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(config::FILE_NAME);
    global(16.5).write(&path).unwrap();
    let mut random = Lcg(0xC0F1);
    for round in 0..30 {
        run_child(
            "config",
            &path,
            Duration::from_millis(random.below(60)),
            None,
        );
        let Read::Readable(read) = GlobalConfig::read(&path) else {
            panic!("round {round}: the file does not read");
        };
        let map = read.settings.expect("settings");
        assert!(
            matches!(font_size(&map), Some(16.5 | 20.0 | 24.0)),
            "round {round}"
        );
        assert_eq!(map.extra.len(), 4000, "round {round}");
        only_these_and_leftovers(folder.path(), &[config::FILE_NAME]);
    }
}

#[test]
fn a_story_settings_write_killed_thirty_times_leaves_a_whole_file_every_time() {
    let folder = tempfile::tempdir().unwrap();
    let story_dir = folder.path().join(".story");
    std::fs::create_dir(&story_dir).unwrap();
    let path = story_dir.join(estel_io::story_config::FILE_NAME);
    let mut random = Lcg(0x5701);
    for round in 0..30 {
        run_child(
            "story",
            &path,
            Duration::from_millis(random.below(60)),
            None,
        );
        match StoryConfig::read(&path) {
            // Stopped before the first write landed: no file, Global
            // Defaults.
            StoryRead::Missing => {}
            StoryRead::Readable(read) => {
                assert!(
                    matches!(font_size(&read.settings), Some(20.0 | 24.0)),
                    "round {round}"
                );
                assert_eq!(read.settings.extra.len(), 4000, "round {round}");
            }
            StoryRead::Damaged(reason) => panic!("round {round}: {reason}"),
        }
        only_these_and_leftovers(&story_dir, &[estel_io::story_config::FILE_NAME]);
    }
}

#[test]
fn a_stop_between_the_copy_of_a_damaged_config_and_the_new_file_twice_leaves_one_copy() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(config::FILE_NAME);
    let damaged = "settings:\n  theme: neon\n";
    std::fs::write(&path, damaged).unwrap();
    // Two starts, each stopped right after the copy.
    for _ in 0..2 {
        run_child("damaged", &path, Duration::ZERO, Some("copied"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), damaged);
    }
    let copies: Vec<String> = std::fs::read_dir(folder.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.starts_with("config.damaged"))
        .collect();
    assert_eq!(copies, [config::DAMAGED_COPY]);
    // A third start runs to the end: still one copy, and a good new file.
    run_child("damaged", &path, Duration::ZERO, Some("written"));
    assert!(matches!(GlobalConfig::read(&path), Read::Readable(_)));
    assert_eq!(
        std::fs::read_to_string(folder.path().join(config::DAMAGED_COPY)).unwrap(),
        damaged
    );
    only_these_and_leftovers(folder.path(), &[config::FILE_NAME, config::DAMAGED_COPY]);
}

#[test]
fn a_damaged_config_killed_at_random_moments_never_loses_the_damaged_bytes() {
    let mut random = Lcg(0xDA4A);
    for round in 0..20 {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(config::FILE_NAME);
        let damaged = format!("settings:\n  font_size: big {round}\n");
        std::fs::write(&path, &damaged).unwrap();
        run_child(
            "damaged",
            &path,
            Duration::from_millis(random.below(30)),
            None,
        );
        let copy = folder.path().join(config::DAMAGED_COPY);
        let kept_somewhere = std::fs::read_to_string(&path).unwrap() == damaged
            || std::fs::read_to_string(&copy).is_ok_and(|text| text == damaged);
        assert!(kept_somewhere, "round {round}");
        // The new file is only there once the copy is.
        if matches!(GlobalConfig::read(&path), Read::Readable(_)) {
            assert_eq!(
                std::fs::read_to_string(&copy).unwrap(),
                damaged,
                "round {round}"
            );
        }
    }
}
