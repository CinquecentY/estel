//! Which splash line a program start shows.

use std::collections::BTreeSet;

use estel_ui::launcher::splash::{Splash, decide, pick, seed_of, usable};

const SKIPPED: [&str; 5] = [
    "[IDEA: Add your own marker types in Settings.]",
    "Check your Stash.",
    "Hover a name to see what they\u{2019}re all about.",
    "F2 once, rename everywhere.",
    "History remembers every draft.",
];

fn pool() -> Vec<&'static str> {
    estel_assets::SPLASH_LINES.lines().collect()
}

#[test]
fn twenty_of_the_twenty_five_lines_may_show_and_the_five_others_never() {
    let pool = pool();
    assert_eq!(pool.len(), 25);
    let usable = usable();
    assert_eq!(usable.len(), 20);
    let left_out: Vec<&str> = (0..25)
        .filter(|at| !usable.contains(at))
        .map(|at| pool[at])
        .collect();
    assert_eq!(left_out, SKIPPED);
}

#[test]
fn a_pick_is_never_the_last_line_and_never_a_skipped_one() {
    let usable = usable();
    let skipped: Vec<i64> = (0..25)
        .filter(|at| !usable.contains(at))
        .map(|at| at as i64)
        .collect();
    let mut lasts: Vec<Option<i64>> = vec![None, Some(-1), Some(25), Some(999)];
    lasts.extend(usable.iter().map(|&at| Some(at as i64)));
    lasts.extend(skipped.iter().map(|&at| Some(at)));
    for last in lasts {
        let mut reached = Vec::new();
        for seed in 0..200 {
            let at = pick(last, &usable, seed).expect("a line");
            assert!(usable.contains(&at), "{last:?} {seed}: {at}");
            assert_ne!(Some(at as i64), last, "{last:?} {seed}");
            reached.push(at);
        }
        reached.sort();
        reached.dedup();
        // Every line but the last one shown is reached.
        let expected = if last.is_some_and(|l| usable.contains(&(l as usize)) && l >= 0) {
            19
        } else {
            20
        };
        assert_eq!(reached.len(), expected, "{last:?}");
    }
}

#[test]
fn small_pools_and_two_hundred_launches_in_a_row() {
    assert_eq!(pick(None, &[], 7), None);
    assert_eq!(pick(Some(3), &[3], 7), Some(3), "a pool of one repeats");
    for seed in 0..50 {
        assert_eq!(pick(Some(4), &[4, 9], seed), Some(9));
        assert_eq!(pick(Some(9), &[4, 9], seed), Some(4));
    }
    // Two hundred program starts, each from what the one before wrote.
    let usable = usable();
    let mut last = None;
    let mut done = None;
    let mut shown = Vec::new();
    for seed in 0..200u64 {
        let splash = decide(done, last, seed.wrapping_mul(2_654_435_761));
        shown.push(splash);
        done = Some(true);
        if let Splash::Line(at) = splash {
            last = Some(at as i64);
        }
    }
    assert_eq!(shown[0], Splash::Tagline);
    for pair in shown[1..].windows(2) {
        assert_ne!(pair[0], pair[1]);
    }
    assert!(
        shown[1..]
            .iter()
            .all(|s| matches!(s, Splash::Line(at) if usable.contains(at)))
    );
}

#[test]
fn only_a_completed_first_launch_shows_a_pool_line() {
    for done in [None, Some(false)] {
        for seed in 0..20 {
            assert_eq!(decide(done, Some(3), seed), Splash::Tagline, "{done:?}");
        }
    }
    assert!(matches!(decide(Some(true), None, 0), Splash::Line(_)));
}

#[test]
fn a_clock_that_steps_by_100_ns_still_reaches_every_line() {
    let usable = usable();
    let all: BTreeSet<usize> = usable.iter().copied().collect();
    // Times of a clock that only counts whole 100 ns, near the end of 2026.
    let start: u128 = 1_798_675_200 * 1_000_000_000;
    for process in [4, 12_345, u32::MAX] {
        for last in [None, Some(usable[3] as i64)] {
            let seen: BTreeSet<usize> = (0..400u128)
                .filter_map(|step| pick(last, &usable, seed_of(start + step * 100, process)))
                .collect();
            assert!(seen.len() > 1, "process {process}, last {last:?}: {seen:?}");
            let expected: BTreeSet<usize> = all
                .iter()
                .copied()
                .filter(|&at| Some(at as i64) != last)
                .collect();
            assert_eq!(seen, expected, "process {process}, last {last:?}");
        }
    }
}
