//! One running Estel per user and settings folder. A start that finds one
//! running hands it the folder it was given, or none, and ends; the
//! running program brings the window forward or opens the folder.
//!
//! The channel is open to the current user only. What passes is data: a
//! length and a path in the system's own units, never a command. The start
//! that hands over opens no project and writes nothing.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Poll, Waker};
use std::time::{Duration, Instant};

#[cfg(unix)]
#[path = "single_instance/unix.rs"]
mod sys;
#[cfg(windows)]
#[path = "single_instance/windows.rs"]
mod sys;

/// How long a start waits for the running program's answer, from
/// connecting. Without one in time the running program counts as hung.
pub const ANSWER_WITHIN: Duration = Duration::from_secs(3);
/// The pause before a start asks again.
pub const STEP: Duration = Duration::from_millis(50);
/// How long in all a start keeps asking a program that is just starting or
/// ending, before it goes on without a channel.
pub const RETRY_FOR: Duration = Duration::from_secs(1);
/// The longest path a message carries, in bytes: Windows' longest path is
/// 32,767 UTF-16 units, 65,534 bytes.
pub const MOST_BYTES: usize = 65_536;

/// The channel of one settings folder: two spellings of one folder give
/// one channel, two folders two.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    key: String,
}

impl Channel {
    /// The channel of the settings folder `config`.
    pub fn of(config: &Path) -> Self {
        let resolved = crate::fs::resolved(config);
        Self {
            key: crate::hash::hex16(resolved.as_os_str().as_encoded_bytes()),
        }
    }
}

/// The message for `folder`, or for no folder.
pub fn encode(folder: Option<&Path>) -> Vec<u8> {
    let body = folder.map(units).unwrap_or_default();
    let mut message = (body.len() as u32).to_le_bytes().to_vec();
    message.extend(body);
    message
}

/// The path's units as bytes: UTF-16 little-endian on Windows, the bytes
/// the system holds elsewhere.
#[cfg(windows)]
fn units(path: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str()
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect()
}

#[cfg(unix)]
fn units(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().to_vec()
}

/// The path that `bytes` spell in the system's own units.
#[cfg(windows)]
fn path_of(bytes: &[u8]) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let (pairs, rest) = bytes.as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    let wide: Vec<u16> = pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    (!wide.contains(&0)).then(|| PathBuf::from(std::ffi::OsString::from_wide(&wide)))
}

#[cfg(unix)]
fn path_of(bytes: &[u8]) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    (!bytes.contains(&0)).then(|| PathBuf::from(std::ffi::OsStr::from_bytes(bytes)))
}

/// Why a message was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Its length is over the bound, does not match, or is cut off.
    Length,
    /// It holds no path a person could have given: a NUL inside, a
    /// relative path, or units that do not make a path.
    NotAPath,
}

/// The folder a whole message names, or none.
pub fn decode(message: &[u8]) -> Result<Option<PathBuf>, Refused> {
    let (length, body) = message.split_first_chunk::<4>().ok_or(Refused::Length)?;
    let size = u32::from_le_bytes(*length) as usize;
    if size > MOST_BYTES || size != body.len() {
        return Err(Refused::Length);
    }
    if body.is_empty() {
        return Ok(None);
    }
    let path = path_of(body).ok_or(Refused::NotAPath)?;
    if !path.is_absolute() {
        return Err(Refused::NotAPath);
    }
    Ok(Some(path))
}

/// What a start found when it asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// The running program answered: it took the message, or it did not
    /// (it is ending).
    Answered { taken: bool },
    /// Connected, and no answer came within [`ANSWER_WITHIN`] while the
    /// connection stayed open: the program is hung.
    NoAnswer,
    /// The connection broke, or the other side closed it before it
    /// answered: the program is ending.
    Closed,
    /// Nobody holds the channel and this start made it.
    Made,
    /// The channel can be neither reached nor made now: a program is just
    /// starting or ending.
    Busy,
    /// The channel belongs to someone else, or the system offers none.
    NotOurs,
}

/// What a start does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The running program has it: the start ends.
    End,
    /// Ask again after [`STEP`].
    Retry,
    /// This start runs the program and listens.
    Listen,
    /// Start as before without a channel.
    GoOn,
}

/// What comes after `found`, when the start has been asking for `waited`.
pub fn next(found: Found, waited: Duration) -> Step {
    let again = if waited + STEP <= RETRY_FOR {
        Step::Retry
    } else {
        Step::GoOn
    };
    match found {
        Found::Answered { taken: true } => Step::End,
        Found::Answered { taken: false } | Found::Closed | Found::Busy => again,
        Found::Made => Step::Listen,
        Found::NoAnswer | Found::NotOurs => Step::GoOn,
    }
}

/// A folder handed over by another start, and the answer it waits for.
#[derive(Debug)]
pub struct Handed {
    /// The folder named, made absolute by the start; `None` for none.
    pub folder: Option<PathBuf>,
    /// When the listener took the connection: the start's bound runs out
    /// [`ANSWER_WITHIN`] after it at the latest.
    pub received: Instant,
    answer: Sender<bool>,
}

impl Handed {
    /// Tells the start whether the program took it: `false` while the
    /// program is ending, so the start tries again.
    pub fn answer(self, taken: bool) {
        let _ = self.answer.send(taken);
    }
}

#[derive(Debug, Default)]
struct Queue {
    waiting: VecDeque<Handed>,
    waker: Option<Waker>,
}

/// Where the listener leaves what it was handed, for the window thread to
/// take one at a time without ever waiting on the channel.
#[derive(Debug, Clone, Default)]
pub struct Inbox(Arc<Mutex<Queue>>);

impl Inbox {
    fn push(&self, handed: Handed) {
        let waker = {
            let mut queue = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            queue.waiting.push_back(handed);
            queue.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    /// The next thing handed over, in the order it came.
    pub async fn next(&self) -> Handed {
        std::future::poll_fn(|cx| {
            let mut queue = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            match queue.waiting.pop_front() {
                Some(handed) => Poll::Ready(handed),
                None => {
                    queue.waker = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
        })
        .await
    }
}

/// What a start does about the running program.
#[derive(Debug)]
pub enum Start {
    /// The running program took the folder: this start ends.
    HandedOver,
    /// No program runs: this one listens and takes what later starts hand
    /// over from the inbox.
    Listening(Inbox),
    /// This start goes on without a channel, for the reason given.
    Alone(String),
}

/// Hands `folder` (absolute, or none) to the program running for
/// `channel`, or makes the channel when none runs. Touches no project and
/// no file of the settings folder.
pub fn hand_over_or_listen(channel: &Channel, folder: Option<&Path>) -> Start {
    let message = encode(folder);
    let began = Instant::now();
    loop {
        let (found, made) = ask(channel, &message);
        let waited = began.elapsed();
        match next(found, waited) {
            Step::End => return Start::HandedOver,
            Step::Listen => match made {
                Some(server) => return Start::Listening(listen(server)),
                None => return Start::Alone("the channel was not kept".into()),
            },
            Step::GoOn => return Start::Alone(format!("{found:?} after {waited:?}")),
            Step::Retry => std::thread::sleep(STEP),
        }
    }
}

/// One try: hand the message over, or make the channel.
fn ask(channel: &Channel, message: &[u8]) -> (Found, Option<sys::Server>) {
    match sys::connect(&channel.key) {
        Ok(connection) => (exchange(connection, message.to_vec()), None),
        Err(sys::Reach::Busy) => (Found::Busy, None),
        Err(sys::Reach::NotOurs) => (Found::NotOurs, None),
        Err(sys::Reach::Missing) => match sys::Server::make(&channel.key) {
            Ok(server) => (Found::Made, Some(server)),
            Err(sys::Reach::NotOurs) => (Found::NotOurs, None),
            Err(_) => (Found::Busy, None),
        },
    }
}

/// Sends `message` and waits for the answer, at most [`ANSWER_WITHIN`];
/// a hung program keeps only the helper thread.
fn exchange(mut connection: sys::Connection, message: Vec<u8>) -> Found {
    let (sent, answer) = channel();
    let helper = std::thread::Builder::new()
        .name("estel-hand-over-send".into())
        .spawn(move || {
            let mut byte = [0u8; 1];
            let got = connection
                .write_all(&message)
                .and_then(|()| connection.read_exact(&mut byte));
            let _ = sent.send(got.map(|()| byte[0]));
        });
    if helper.is_err() {
        return Found::NoAnswer;
    }
    match answer.recv_timeout(ANSWER_WITHIN) {
        Ok(Ok(1)) => Found::Answered { taken: true },
        Ok(Ok(0)) => Found::Answered { taken: false },
        Ok(Err(_)) => Found::Closed,
        _ => Found::NoAnswer,
    }
}

/// Starts the listener thread on `server`.
fn listen(mut server: sys::Server) -> Inbox {
    let inbox = Inbox::default();
    let taken = inbox.clone();
    let started = std::thread::Builder::new()
        .name("estel-hand-over".into())
        .spawn(move || {
            loop {
                match server.accept() {
                    Ok(Some(connection)) => serve(connection, Instant::now(), taken.clone()),
                    // That start broke off; the next one may still come.
                    Ok(None) => {}
                    Err(error) => {
                        eprintln!("estel: a second start can no longer be taken: {error}");
                        return;
                    }
                }
            }
        });
    if let Err(error) = started {
        eprintln!("estel: a second start cannot be taken: {error}");
    }
    inbox
}

/// Reads one message on a thread of its own, so a silent or dying start
/// never holds up the next; passes it on and writes the answer.
fn serve(mut connection: sys::Connection, received: Instant, inbox: Inbox) {
    let _ = std::thread::Builder::new()
        .name("estel-hand-over-reply".into())
        .spawn(move || {
            let Ok(message) = read_message(&mut connection) else {
                return;
            };
            let Ok(folder) = decode(&message) else {
                return;
            };
            let (answer, answered) = channel();
            inbox.push(Handed {
                folder,
                received,
                answer,
            });
            if let Ok(taken) = answered.recv_timeout(ANSWER_WITHIN) {
                let _ = connection.write_all(&[u8::from(taken)]);
            }
        });
}

/// One whole message: its length, checked against the bound before any of
/// it is read, then that many bytes.
fn read_message(reader: &mut impl Read) -> std::io::Result<Vec<u8>> {
    let mut length = [0u8; 4];
    reader.read_exact(&mut length)?;
    let size = u32::from_le_bytes(length) as usize;
    if size > MOST_BYTES {
        return Err(std::io::Error::other("a message over the bound"));
    }
    let mut message = length.to_vec();
    message.resize(4 + size, 0);
    reader.read_exact(&mut message[4..])?;
    Ok(message)
}

#[cfg(test)]
#[path = "single_instance/tests.rs"]
mod tests;
