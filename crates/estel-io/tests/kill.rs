//! A program killed while it writes a file leaves the old file or the new
//! one, complete, and never a part of either.
//!
//! The test runs its own test binary again as a child that writes one file
//! over and over, and kills it at a random moment, a hundred times.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use estel_io::fs::{is_leftover_temp, write_atomic};

const CHILD: &str = "ESTEL_KILL_TEST_FILE";

/// Two texts large enough that a write takes a while, each recognisable as a
/// whole.
fn texts() -> (String, String) {
    let old = "The old text of the scene.\n".repeat(40_000);
    let new = "A new text, a little longer than the old one.\n".repeat(40_000);
    (old, new)
}

/// Run as the child: writes the two texts in turn until it is killed.
#[test]
fn child_that_writes_until_killed() {
    let Some(path) = std::env::var_os(CHILD) else {
        return;
    };
    let path = Path::new(&path);
    let (old, new) = texts();
    println!("ready");
    loop {
        write_atomic(path, &new).unwrap();
        write_atomic(path, &old).unwrap();
    }
}

/// A small seeded generator, so a failure can be run again.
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

#[test]
fn a_write_killed_a_hundred_times_leaves_a_whole_file_every_time() {
    let (old, new) = texts();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("scene.md");
    let mut random = Lcg(0x5EED);
    let (mut saw_old, mut saw_new) = (0, 0);
    for round in 0..100 {
        std::fs::write(&path, &old).unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "child_that_writes_until_killed",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD, &path)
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
        std::thread::sleep(Duration::from_millis(random.below(40)));
        child.kill().unwrap();
        child.wait().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        if bytes == old.as_bytes() {
            saw_old += 1;
        } else if bytes == new.as_bytes() {
            saw_new += 1;
        } else {
            panic!(
                "round {round}: the file is {} bytes, neither old nor new",
                bytes.len()
            );
        }
        // Nothing but the file and, perhaps, the temporary file of the write
        // that was stopped.
        for entry in std::fs::read_dir(folder.path()).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            assert!(
                name == "scene.md" || is_leftover_temp(&name),
                "round {round}: {name}"
            );
            if name != "scene.md" {
                std::fs::remove_file(folder.path().join(&name)).unwrap();
            }
        }
    }
    println!("old {saw_old}, new {saw_new}");
    assert_eq!(saw_old + saw_new, 100);
}
