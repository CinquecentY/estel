//! One answer from the writer's thread, which the window takes in one of
//! two ways: blocking until it comes, as a close does, or by looking now and
//! then without holding any thread while it waits.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

#[derive(Debug)]
struct Slot<T> {
    value: Option<T>,
    /// The sending side is gone, with or without an answer.
    closed: bool,
}

type Shared<T> = Arc<(Mutex<Slot<T>>, Condvar)>;

fn lock<T>(shared: &Shared<T>) -> MutexGuard<'_, Slot<T>> {
    shared.0.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where the answer goes; dropped without one, the waiting side hears
/// that none comes.
#[derive(Debug)]
pub struct Answer<T>(Shared<T>);

/// Where the answer is taken from.
#[derive(Debug)]
pub struct Reply<T>(Shared<T>);

/// What a look at a reply finds.
#[derive(Debug, PartialEq, Eq)]
pub enum Taken<T> {
    /// The answer.
    Came(T),
    /// No answer will come.
    Lost,
    /// Not yet.
    Waiting,
}

/// A new pair: the writer keeps the answer, the window the reply.
pub fn pair<T>() -> (Answer<T>, Reply<T>) {
    let shared: Shared<T> = Arc::new((
        Mutex::new(Slot {
            value: None,
            closed: false,
        }),
        Condvar::new(),
    ));
    (Answer(shared.clone()), Reply(shared))
}

impl<T> Answer<T> {
    pub fn send(self, value: T) {
        lock(&self.0).value = Some(value);
        // Dropping `self` closes the slot and wakes a blocked reader.
    }
}

impl<T> Drop for Answer<T> {
    fn drop(&mut self) {
        lock(&self.0).closed = true;
        self.0.1.notify_all();
    }
}

impl<T> Reply<T> {
    /// Blocks until the answer comes; `None` when none ever comes.
    pub fn recv(self) -> Option<T> {
        let mut slot = lock(&self.0);
        while !slot.closed {
            slot = self.0.1.wait(slot).unwrap_or_else(PoisonError::into_inner);
        }
        slot.value.take()
    }

    /// Takes the answer if it came, without waiting.
    pub fn take(&self) -> Taken<T> {
        let mut slot = lock(&self.0);
        match (slot.value.take(), slot.closed) {
            (Some(value), _) => Taken::Came(value),
            (None, true) => Taken::Lost,
            (None, false) => Taken::Waiting,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_sent_is_received_and_one_dropped_is_none() {
        let (answer, reply) = pair();
        std::thread::spawn(move || answer.send(7));
        assert_eq!(reply.recv(), Some(7));
        let (answer, reply) = pair::<u8>();
        drop(answer);
        assert_eq!(reply.recv(), None);
    }

    #[test]
    fn a_look_finds_nothing_yet_then_the_answer_or_that_none_comes() {
        let (answer, reply) = pair();
        assert_eq!(reply.take(), Taken::Waiting);
        answer.send("done");
        assert_eq!(reply.take(), Taken::Came("done"));
        let (answer, reply) = pair::<u8>();
        drop(answer);
        assert_eq!(reply.take(), Taken::Lost);
    }
}
