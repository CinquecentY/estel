use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, Wake};
use std::time::Duration;

use super::*;

/// An absolute path on this system, under its root.
fn absolute(rest: &str) -> PathBuf {
    let root = if cfg!(windows) { "C:\\" } else { "/" };
    Path::new(root).join(rest)
}

/// The message for `body`, a path's bytes in the system's own units.
fn framed(body: &[u8]) -> Vec<u8> {
    let mut message = (body.len() as u32).to_le_bytes().to_vec();
    message.extend_from_slice(body);
    message
}

/// The bytes of `text` in the system's own units: UTF-16 little-endian on
/// Windows, UTF-8 elsewhere.
fn units(text: &str) -> Vec<u8> {
    if cfg!(windows) {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    } else {
        text.as_bytes().to_vec()
    }
}

/// The longest path the bound lets through on this system.
fn longest() -> PathBuf {
    let root = absolute("");
    let unit = if cfg!(windows) { 2 } else { 1 };
    let room = MOST_BYTES / unit - root.as_os_str().len();
    let mut path = root.into_os_string();
    path.push("a".repeat(if cfg!(windows) { room - 1 } else { room }));
    PathBuf::from(path)
}

#[test]
fn a_message_carries_exactly_a_path_or_none_and_refuses_anything_else() {
    let spaced = absolute("Stories/The Iron Road");
    let lettered = absolute("Geschichten/Ærøskøbing – Ölçü/Ἑλλάς");
    let long = longest();
    // Valid messages: they come back as they went, both ways.
    for folder in [None, Some(&spaced), Some(&lettered), Some(&long)] {
        let message = encode(folder.map(PathBuf::as_path));
        assert_eq!(decode(&message), Ok(folder.cloned()), "{folder:?}");
    }
    // The byte order is fixed: a known byte string is a known path.
    let known = absolute("Ab");
    let body = units(&known.display().to_string());
    assert_eq!(encode(Some(&known)), framed(&body));
    assert_eq!(decode(&framed(&body)), Ok(Some(known.clone())));
    assert_eq!(decode(&[0, 0, 0, 0]), Ok(None));
    assert_eq!(encode(None), vec![0, 0, 0, 0]);
    // Refused messages.
    let whole = encode(Some(&spaced));
    let over = framed(&vec![b'a'; MOST_BYTES + 2]);
    let mut extra = whole.clone();
    extra.push(b'x');
    let mut nul = units(&absolute("a").display().to_string());
    nul.extend(units("\0b"));
    let relative = framed(&units("Stories/Iron"));
    let mut refused: Vec<(&str, Vec<u8>, Refused)> = vec![
        ("empty", Vec::new(), Refused::Length),
        ("three bytes", whole[..3].to_vec(), Refused::Length),
        ("only the length", whole[..4].to_vec(), Refused::Length),
        (
            "cut off",
            whole[..whole.len() - 1].to_vec(),
            Refused::Length,
        ),
        ("extra byte", extra, Refused::Length),
        ("over the bound", over, Refused::Length),
        ("a NUL inside", framed(&nul), Refused::NotAPath),
        ("relative", relative, Refused::NotAPath),
    ];
    if cfg!(windows) {
        refused.push(("odd length", framed(&[b'C', 0, b':']), Refused::NotAPath));
    }
    for (what, message, why) in refused {
        assert_eq!(decode(&message), Err(why), "{what}");
    }
}

#[test]
fn a_start_ends_retries_or_goes_on_and_stops_retrying_at_the_bound() {
    let soon = Duration::ZERO;
    let last = RETRY_FOR - STEP;
    let late = RETRY_FOR;
    let cases = [
        (Found::Answered { taken: true }, soon, Step::End),
        (Found::Answered { taken: true }, late, Step::End),
        (Found::Answered { taken: false }, soon, Step::Retry),
        (Found::Answered { taken: false }, last, Step::Retry),
        (Found::Answered { taken: false }, late, Step::GoOn),
        (Found::NoAnswer, soon, Step::GoOn),
        (Found::Closed, soon, Step::Retry),
        (Found::Closed, last, Step::Retry),
        (Found::Closed, late, Step::GoOn),
        (Found::Busy, soon, Step::Retry),
        (Found::Busy, last, Step::Retry),
        (Found::Busy, late, Step::GoOn),
        (Found::NotOurs, soon, Step::GoOn),
    ];
    for (found, waited, step) in cases {
        assert_eq!(next(found, waited), step, "{found:?} after {waited:?}");
    }
}

#[test]
fn two_spellings_of_one_settings_folder_are_one_channel() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config");
    std::fs::create_dir(&config).unwrap();
    let other = root.path().join("other");
    assert_eq!(
        Channel::of(&config),
        Channel::of(&root.path().join(".").join("config"))
    );
    assert_ne!(Channel::of(&config), Channel::of(&other));
    // A folder made after the first start still names the same channel.
    let later = root.path().join("later");
    let before = Channel::of(&later);
    std::fs::create_dir(&later).unwrap();
    assert_eq!(before, Channel::of(&later));
}

struct Count(AtomicUsize);

impl Wake for Count {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

fn handed(name: &str) -> Handed {
    let (answer, _) = std::sync::mpsc::channel();
    Handed {
        folder: Some(absolute(name)),
        received: std::time::Instant::now(),
        answer,
    }
}

#[test]
fn the_inbox_gives_what_came_first_at_once_wakes_a_waiter_once_and_keeps_order() {
    let count = Arc::new(Count(AtomicUsize::new(0)));
    let waker = count.clone().into();
    let mut cx = Context::from_waker(&waker);
    // Pushed before the first poll: ready at once.
    let inbox = Inbox::default();
    inbox.push(handed("one"));
    let mut next = std::pin::pin!(inbox.next());
    match next.as_mut().poll(&mut cx) {
        Poll::Ready(got) => assert_eq!(got.folder, Some(absolute("one"))),
        Poll::Pending => panic!("a message already there is given at once"),
    }
    // Pushed after a poll that waits: it wakes once and is given.
    let mut next = std::pin::pin!(inbox.next());
    assert!(next.as_mut().poll(&mut cx).is_pending());
    inbox.push(handed("two"));
    inbox.push(handed("three"));
    assert_eq!(count.0.load(Ordering::SeqCst), 1);
    match next.as_mut().poll(&mut cx) {
        Poll::Ready(got) => assert_eq!(got.folder, Some(absolute("two"))),
        Poll::Pending => panic!("a woken waiter is given the message"),
    }
    let mut next = std::pin::pin!(inbox.next());
    match next.as_mut().poll(&mut cx) {
        Poll::Ready(got) => assert_eq!(got.folder, Some(absolute("three"))),
        Poll::Pending => panic!("the second message follows the first"),
    }
}

struct Unpark(std::thread::Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

fn block_on<F: Future>(future: F) -> F::Output {
    let waker = Arc::new(Unpark(std::thread::current())).into();
    let mut cx = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
        std::thread::park();
    }
}

/// How long a test waits for anything before it fails.
const BOUND: Duration = Duration::from_secs(10);

/// The next thing handed to `inbox`, within the bound.
fn taken_from(inbox: &Inbox) -> Handed {
    let (sent, got) = std::sync::mpsc::channel();
    let inbox = inbox.clone();
    std::thread::spawn(move || {
        let _ = sent.send(block_on(inbox.next()));
    });
    got.recv_timeout(BOUND)
        .expect("something is handed over in time")
}

/// A start on `channel` handing over `folder`, on a thread; its outcome
/// comes on the receiver.
fn start(channel: &Channel, folder: Option<PathBuf>) -> std::sync::mpsc::Receiver<Start> {
    let (sent, got) = std::sync::mpsc::channel();
    let channel = channel.clone();
    std::thread::spawn(move || {
        let _ = sent.send(hand_over_or_listen(&channel, folder.as_deref()));
    });
    got
}

/// The running side of a test channel, or `None` where the system gives
/// no private place for one (a Linux machine without a runtime folder).
fn running(name: &str) -> Option<(tempfile::TempDir, Channel, Inbox)> {
    let config = tempfile::tempdir().unwrap();
    let channel = Channel::of(&config.path().join(name));
    match hand_over_or_listen(&channel, None) {
        Start::Listening(inbox) => Some((config, channel, inbox)),
        Start::Alone(why) => {
            if cfg!(windows) {
                panic!("Windows always offers the channel: {why}");
            }
            eprintln!("skipped: no private runtime folder ({why})");
            None
        }
        Start::HandedOver => panic!("nobody was running"),
    }
}

/// A raw connection to `channel`, asking again while every instance is
/// taken, as a start does.
fn connected(channel: &Channel) -> sys::Connection {
    for _ in 0..BOUND.as_millis() / STEP.as_millis() {
        match sys::connect(&channel.key) {
            Ok(connection) => return connection,
            Err(sys::Reach::Busy) => std::thread::sleep(STEP),
            Err(other) => panic!("{other:?}"),
        }
    }
    panic!("no connection within the bound");
}

#[test]
fn a_start_hands_over_past_a_silent_start_and_one_that_died_midway() {
    let Some((_config, channel, inbox)) = running("silent") else {
        return;
    };
    let _silent = connected(&channel);
    let mut dying = connected(&channel);
    dying.write_all(&[9, 0]).unwrap();
    drop(dying);
    let folder = absolute("Stories/Iron Road");
    let outcome = start(&channel, Some(folder.clone()));
    let handed = taken_from(&inbox);
    assert_eq!(handed.folder, Some(folder));
    handed.answer(true);
    let outcome = outcome.recv_timeout(BOUND).expect("the start ends in time");
    assert!(matches!(outcome, Start::HandedOver), "{outcome:?}");
}

#[test]
fn a_start_told_not_taken_asks_again_then_goes_on_and_leaves_the_channel() {
    let Some((_config, channel, inbox)) = running("ending") else {
        return;
    };
    std::thread::spawn(move || {
        loop {
            block_on(inbox.next()).answer(false);
        }
    });
    let outcome = start(&channel, None)
        .recv_timeout(BOUND)
        .expect("the start goes on in time");
    assert!(matches!(outcome, Start::Alone(_)), "{outcome:?}");
    assert!(
        matches!(sys::Server::make(&channel.key), Err(sys::Reach::Busy)),
        "the running program keeps its channel"
    );
}

#[test]
fn a_start_that_gets_no_answer_goes_on_without_the_channel() {
    let Some((_config, channel, inbox)) = running("hung") else {
        return;
    };
    let kept = Arc::new(Mutex::new(Vec::new()));
    let keep = kept.clone();
    std::thread::spawn(move || {
        loop {
            let handed = block_on(inbox.next());
            keep.lock().unwrap().push(handed);
        }
    });
    let outcome = start(&channel, None)
        .recv_timeout(BOUND)
        .expect("the start goes on in time");
    assert!(matches!(outcome, Start::Alone(_)), "{outcome:?}");
    assert_eq!(kept.lock().unwrap().len(), 1, "asked once, then went on");
}

#[test]
fn a_start_is_taken_after_many_that_connected_and_closed_at_once() {
    let Some((_config, channel, inbox)) = running("closed") else {
        return;
    };
    for _ in 0..300 {
        if let Ok(connection) = sys::connect(&channel.key) {
            drop(connection);
        }
    }
    let folder = absolute("Stories/Glass");
    let outcome = start(&channel, Some(folder.clone()));
    let handed = taken_from(&inbox);
    assert_eq!(handed.folder, Some(folder));
    handed.answer(true);
    let outcome = outcome.recv_timeout(BOUND).expect("the start ends in time");
    assert!(matches!(outcome, Start::HandedOver), "{outcome:?}");
}

/// The start stopped waiting (its reply thread let go of the answer): an
/// answer that comes after that is dropped without a word.
#[test]
fn an_answer_after_its_start_stopped_waiting_is_let_go() {
    handed("late").answer(true);
    handed("late").answer(false);
}
