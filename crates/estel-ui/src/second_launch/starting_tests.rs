//! A start that comes while the running program is still starting, before
//! its first window is open.

use std::sync::mpsc;
use std::time::Duration;

use estel_io::single_instance::{self, Channel, Start};
use gpui_kit::TestAppContext;

use super::listen;

/// How long the test waits for the start before it fails.
const BOUND: Duration = Duration::from_secs(20);

#[gpui_kit::test]
async fn a_start_before_the_first_window_is_not_sent_off_as_by_an_ending_program(
    cx: &mut TestAppContext,
) {
    let config = tempfile::tempdir().unwrap();
    let channel = Channel::of(config.path());
    let inbox = match single_instance::hand_over_or_listen(&channel, None) {
        Start::Listening(inbox) => inbox,
        Start::Alone(why) if cfg!(unix) => {
            eprintln!("skipped: {why}");
            return;
        }
        other => panic!("nothing else runs for this folder: {other:?}"),
    };
    // The first window never opens here: the program is still starting.
    let first = cx.update(|cx| cx.spawn(async |_| std::future::pending::<()>().await));
    let _first = cx.update(|cx| listen(Ok(inbox), None, first, cx));
    let (sent, got) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sent.send(single_instance::hand_over_or_listen(&channel, None));
    });
    let mut found = None;
    for _ in 0..BOUND.as_millis() / 10 {
        cx.run_until_parked();
        if let Ok(start) = got.try_recv() {
            found = Some(start);
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // Told "not taken", the start would ask again for a second and then
    // meet the project's lock; unanswered, it waits as for a busy program.
    match found {
        Some(Start::Alone(why)) => assert!(why.starts_with("NoAnswer"), "{why}"),
        other => panic!("the start waited for an answer and went on: {other:?}"),
    }
}
