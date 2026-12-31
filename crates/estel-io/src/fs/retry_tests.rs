//! A replace refused while another program holds the target is tried
//! again for about a second; every other refusal is reported at once.

use std::io;
use std::time::Duration;

use super::{Refusal, again, refusal_of};

fn ms(n: u64) -> Option<Duration> {
    Some(Duration::from_millis(n))
}

#[test]
fn only_a_refusal_that_can_pass_is_tried_again_after_its_pause() {
    use Refusal::{Denied, Lock, Other, Sharing};
    // (refusal, the target is read-only, tries so far, the pause or none)
    let table = [
        (Sharing, false, 0, ms(50)),
        (Sharing, false, 1, ms(100)),
        (Sharing, false, 2, ms(150)),
        (Sharing, false, 3, ms(250)),
        (Sharing, false, 4, ms(450)),
        (Sharing, false, 5, None),
        (Sharing, false, 9, None),
        (Lock, false, 0, ms(50)),
        (Lock, false, 4, ms(450)),
        (Lock, false, 5, None),
        (Lock, true, 1, ms(100)),
        (Denied, false, 0, ms(50)),
        (Denied, false, 2, ms(150)),
        (Denied, false, 4, ms(450)),
        (Denied, false, 5, None),
        (Denied, true, 0, None),
        (Denied, true, 3, None),
        (Sharing, true, 0, ms(50)),
        (Other, false, 0, None),
        (Other, true, 0, None),
        (Other, false, 3, None),
    ];
    let wrong: Vec<String> = table
        .iter()
        .filter(|(refusal, read_only, tries, want)| again(*refusal, *read_only, *tries) != *want)
        .map(|(refusal, read_only, tries, want)| {
            let got = again(*refusal, *read_only, *tries);
            format!("{refusal:?}, read-only {read_only}, after {tries}: {got:?}, not {want:?}")
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_pauses_add_up_to_about_a_second() {
    let total: Duration = (0..)
        .map_while(|tries| again(Refusal::Sharing, false, tries))
        .sum();
    assert_eq!(total, Duration::from_millis(1000));
}

#[test]
fn only_windows_names_a_refusal_that_can_pass() {
    // (the system's error number, what it means on Windows)
    let table = [
        (32, Refusal::Sharing),
        (33, Refusal::Lock),
        (5, Refusal::Denied),
        (2, Refusal::Other),
        (112, Refusal::Other),
        (3, Refusal::Other),
    ];
    for (code, on_windows) in table {
        let want = if cfg!(windows) {
            on_windows
        } else {
            Refusal::Other
        };
        assert_eq!(
            refusal_of(&io::Error::from_raw_os_error(code)),
            want,
            "{code}"
        );
    }
    assert_eq!(refusal_of(&io::Error::other("no number")), Refusal::Other);
}

/// The names in `folder` that a save leaves behind while it runs.
#[cfg(windows)]
fn leftovers(folder: &std::path::Path) -> Vec<String> {
    std::fs::read_dir(folder)
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| super::is_leftover_temp(name))
        .collect()
}

/// `file` opened as a backup tool or a scanner would: read, shared for
/// reading only, so it cannot be replaced while open.
#[cfg(windows)]
fn hold(file: &std::path::Path) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARE_READ: u32 = 1;
    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ)
        .open(file)
        .unwrap()
}

#[cfg(windows)]
#[test]
fn a_save_lands_once_another_program_lets_go_of_the_file() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("scene.md");
    std::fs::write(&file, "old text").unwrap();
    let held = hold(&file);
    let letting_go = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        drop(held);
    });
    let saved = super::write_atomic(&file, "new text");
    letting_go.join().unwrap();
    assert!(saved.is_ok(), "{saved:?}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "new text");
    assert_eq!(leftovers(folder.path()), Vec::<String>::new());
}

#[cfg(windows)]
#[test]
fn a_file_held_past_the_last_try_keeps_its_old_text_and_the_failure_is_told() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("scene.md");
    std::fs::write(&file, "old text").unwrap();
    let held = hold(&file);
    let saved = super::write_atomic(&file, "new text");
    drop(held);
    assert!(
        matches!(&saved, Err(super::FileError::Write { source, .. }) if source.raw_os_error() == Some(5)),
        "{saved:?}"
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "old text");
    assert_eq!(leftovers(folder.path()), Vec::<String>::new());
}

#[test]
fn a_read_only_target_keeps_its_old_text_and_is_refused_without_the_repeat() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("scene.md");
    std::fs::write(&file, "old text").unwrap();
    let mut permissions = std::fs::metadata(&file).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&file, permissions.clone()).unwrap();
    let began = std::time::Instant::now();
    let saved = super::write_atomic(&file, "new text");
    let took = began.elapsed();
    #[expect(clippy::permissions_set_readonly_false, reason = "the test's own file")]
    permissions.set_readonly(false);
    std::fs::set_permissions(&file, permissions).unwrap();
    if cfg!(windows) {
        assert!(saved.is_err(), "{saved:?}");
        // The repeat's pauses alone take a second; one try takes far less.
        assert!(took < Duration::from_millis(400), "tried again: {took:?}");
    }
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        if saved.is_ok() {
            "new text"
        } else {
            "old text"
        }
    );
}
