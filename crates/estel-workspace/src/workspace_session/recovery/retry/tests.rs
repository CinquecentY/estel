//! Which scenes a timed try saves.

use super::timed_try_due;

#[test]
fn a_timed_try_saves_a_failed_scene_only_when_its_text_is_not_already_on_its_way() {
    // (differs from the file, a save of this text runs, due)
    let table = [
        (true, false, true),
        (true, true, false),
        (false, false, false),
        (false, true, false),
    ];
    let wrong: Vec<String> = table
        .iter()
        .filter(|(dirty, running, due)| timed_try_due(*dirty, *running) != *due)
        .map(|row| format!("{row:?}"))
        .collect();
    assert!(wrong.is_empty(), "wrong: {}", wrong.join(", "));
}
