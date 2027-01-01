//! A sweep of the one atomic write while another handle holds the target
//! open at random moments and for random lengths: after every save the
//! file holds either the whole new text (the save worked) or the whole old
//! text (the save was reported as failed), and no temporary file is left.
//!
//! It runs only on Windows, where an open handle can refuse the replace,
//! and only when `ESTEL_SWEEP_SECONDS` names how long it may take:
//! `ESTEL_SWEEP_SECONDS=540 cargo test -p estel-io --test held_sweep -- --ignored --nocapture`.

#![cfg(windows)]

use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

use estel_io::fs::{is_leftover_temp, write_atomic};

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

const WORDS: &[&str] = &[
    "the",
    "quay",
    "lamp",
    "gull",
    "tide",
    "“night”",
    "’twas",
    "é",
    "—",
];

fn text(random: &mut Lcg) -> String {
    let mut out = String::from("---\nid: s1\n---\n\n");
    for _ in 0..random.below(400) + 1 {
        out.push_str(WORDS[random.below(WORDS.len() as u64) as usize]);
        out.push(if random.below(12) == 0 { '\n' } else { ' ' });
    }
    out
}

fn leftovers(folder: &Path) -> usize {
    std::fs::read_dir(folder)
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| is_leftover_temp(name))
        .count()
}

#[test]
#[ignore = "a long sweep: run it with ESTEL_SWEEP_SECONDS set and --ignored"]
fn a_save_over_a_file_held_at_random_lands_whole_or_leaves_the_old_text_whole() {
    let Some(seconds) = std::env::var("ESTEL_SWEEP_SECONDS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
    else {
        panic!("ESTEL_SWEEP_SECONDS names how many seconds the sweep may take");
    };
    let until = Instant::now() + Duration::from_secs(seconds);
    let mut random = Lcg(0x5A7E);
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.md");
    let mut old = text(&mut random);
    std::fs::write(&file, &old).unwrap();
    let (mut saves, mut landed, mut refused, mut held) = (0u64, 0u64, 0u64, 0u64);
    while Instant::now() < until {
        saves += 1;
        let new = text(&mut random);
        // A holder that opens the file after a random wait and keeps it
        // for a random length, up to longer than every try together.
        let holder = (random.below(3) != 0).then(|| {
            held += 1;
            let (after, keep) = (random.below(300), random.below(1600));
            let path = file.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(after));
                let handle = std::fs::OpenOptions::new()
                    .read(true)
                    .share_mode(1)
                    .open(&path);
                std::thread::sleep(Duration::from_millis(keep));
                drop(handle);
            })
        });
        let saved = write_atomic(&file, &new);
        if let Some(holder) = holder {
            holder.join().unwrap();
        }
        let now = std::fs::read_to_string(&file).unwrap();
        match saved {
            Ok(()) => {
                landed += 1;
                assert_eq!(now, new, "save {saves} worked: the new text whole");
                old = new;
            }
            Err(_) => {
                refused += 1;
                assert_eq!(now, old, "save {saves} failed: the old text whole");
            }
        }
        assert_eq!(
            leftovers(folder.path()),
            0,
            "save {saves}: no temporary file"
        );
    }
    println!(
        "held sweep: {saves} saves, {held} with a holder, {landed} landed, {refused} refused and reported; no text lost or changed, no temporary file left"
    );
}
