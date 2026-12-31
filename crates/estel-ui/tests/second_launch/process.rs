//! The program started a second time: it hands its folder over and ends,
//! and it touches nothing on the way, neither the project nor the settings
//! folder, and writes no log.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::sync::mpsc;
use std::time::{Duration, SystemTime};

use estel_io::single_instance::{self, Channel, Handed, Inbox, Start};

/// How long a test waits for a program before it fails.
const BOUND: Duration = Duration::from_secs(20);

/// Every file under `root` with its bytes and its time of change.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
    let mut files = BTreeMap::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            let meta = std::fs::metadata(&path).unwrap();
            if meta.is_dir() {
                folders.push(path.clone());
            }
            let bytes = if meta.is_dir() {
                Vec::new()
            } else {
                std::fs::read(&path).unwrap()
            };
            files.insert(path, (bytes, meta.modified().unwrap()));
        }
    }
    files
}

/// The program, with its settings in `config`.
fn estel(config: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_estel"));
    command.env("ESTEL_CONFIG_DIR", config);
    command
}

/// Waits for `child` to end, at most the bound; kills it when it does not.
fn ended(child: &mut Child) -> Option<ExitStatus> {
    for _ in 0..BOUND.as_millis() / 20 {
        if let Ok(Some(status)) = child.try_wait() {
            return Some(status);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

/// The next thing handed to `inbox`, within the bound.
fn taken_from(inbox: &Inbox) -> Option<Handed> {
    let (sent, got) = mpsc::channel();
    let inbox = inbox.clone();
    std::thread::spawn(move || {
        let _ = sent.send(gpui_kit::block_on(inbox.next()));
    });
    got.recv_timeout(BOUND).ok()
}

/// The channel of `config`, held by this test as the running program; none
/// where the system offers no private place for one.
fn running(config: &Path) -> Option<Inbox> {
    match single_instance::hand_over_or_listen(&Channel::of(config), None) {
        Start::Listening(inbox) => Some(inbox),
        Start::Alone(why) => {
            if cfg!(windows) {
                panic!("Windows always offers the channel: {why}");
            }
            eprintln!("skipped: {why}");
            None
        }
        Start::HandedOver => panic!("nothing else runs for this folder"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Named {
    Folder,
    Nothing,
    /// The folder by its name, from the folder above it.
    Relative,
    /// A folder that is not there.
    Missing,
}

#[test]
fn a_second_start_hands_its_folder_over_touches_nothing_and_ends() {
    for named in [
        Named::Folder,
        Named::Nothing,
        Named::Relative,
        Named::Missing,
    ] {
        let config = tempfile::tempdir().unwrap();
        let place = tempfile::tempdir().unwrap();
        let story = place.path().join("Iron Road ünd Ærø");
        estel_io::project::write_plain_project(
            &story,
            "Iron Road",
            &[("a.md", "---\nid: s1\ntitle: One\n---\n\nWords.\n")],
        )
        .unwrap();
        let Some(inbox) = running(config.path()) else {
            return;
        };
        let project_before = snapshot(place.path());
        let config_before = snapshot(config.path());
        let mut command = estel(config.path());
        let sent = match named {
            Named::Folder => {
                command.arg(&story);
                Some(story.clone())
            }
            Named::Nothing => None,
            Named::Relative => {
                command
                    .current_dir(place.path())
                    .arg(story.file_name().unwrap());
                Some(std::path::absolute(place.path().join(story.file_name().unwrap())).unwrap())
            }
            Named::Missing => {
                command.arg(place.path().join("gone"));
                Some(place.path().join("gone"))
            }
        };
        let mut child = command.spawn().unwrap();
        let Some(handed) = taken_from(&inbox) else {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{named:?}: nothing was handed over in time");
        };
        assert_eq!(handed.folder, sent, "{named:?}");
        handed.answer(true);
        let status = ended(&mut child);
        assert!(status.is_some_and(|s| s.success()), "{named:?}: {status:?}");
        assert!(
            snapshot(place.path()) == project_before,
            "{named:?}: the project is untouched"
        );
        assert!(
            snapshot(config.path()) == config_before,
            "{named:?}: the settings are untouched"
        );
        assert!(!config.path().join("logs").exists(), "{named:?}: no log");
    }
}

/// Two real programs: the second hands over and ends, the first keeps the
/// project's only lock.
#[test]
fn a_second_program_ends_and_the_first_keeps_the_only_lock() {
    let no_desktop = cfg!(unix)
        && (std::env::var_os("XDG_RUNTIME_DIR").is_none()
            || (std::env::var_os("DISPLAY").is_none()
                && std::env::var_os("WAYLAND_DISPLAY").is_none()));
    if no_desktop {
        eprintln!("skipped: no desktop or runtime folder");
        return;
    }
    let config = tempfile::tempdir().unwrap();
    let place = tempfile::tempdir().unwrap();
    let story = place.path().join("Glass");
    estel_io::project::write_plain_project(
        &story,
        "Glass",
        &[("a.md", "---\nid: s1\ntitle: One\n---\n\nWords.\n")],
    )
    .unwrap();
    let mut first = estel(config.path()).arg(&story).spawn().unwrap();
    // The channel is made before any project opens, so a lock on the
    // project means the first program listens.
    let lock = story.join(".story/.lock");
    let ready = (0..BOUND.as_millis() / 50).any(|_| {
        std::thread::sleep(Duration::from_millis(50));
        lock.exists()
    });
    if !ready {
        let _ = first.kill();
        let _ = first.wait();
        panic!("the first program did not open the project in time");
    }
    let mut second = estel(config.path()).arg(&story).spawn().unwrap();
    let status = ended(&mut second);
    let lock_kept = lock.exists();
    let _ = first.kill();
    let _ = first.wait();
    assert!(
        status.is_some_and(|s| s.success()),
        "the second ends well: {status:?}"
    );
    assert!(lock_kept, "the first program keeps its lock");
}
