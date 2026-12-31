//! Which scenes a timed try saves.

use super::timed_try_due;

#[test]
fn a_timed_try_saves_only_a_failed_scene_whose_text_is_not_already_on_its_way() {
    // (last save failed, differs from the file, a save of this text runs, due)
    let table = [
        (true, true, false, true),
        (true, true, true, false),
        (true, false, false, false),
        (true, false, true, false),
        (false, true, false, false),
        (false, true, true, false),
        (false, false, false, false),
    ];
    let wrong: Vec<String> = table
        .iter()
        .filter(|(failed, dirty, running, due)| timed_try_due(*failed, *dirty, *running) != *due)
        .map(|row| format!("{row:?}"))
        .collect();
    assert!(wrong.is_empty(), "wrong: {}", wrong.join(", "));
}
