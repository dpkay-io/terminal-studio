//! The threads that record closed terminals for Recently Closed, so that the
//! app's end waits for them.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use parking_lot::Mutex;

use crate::util::StartThread;

/// How often [`ClosedSessionSaves::finish`] looks whether they are done.
const POLL: Duration = Duration::from_millis(5);

#[derive(Default)]
pub(super) struct ClosedSessionSaves {
    running: Mutex<Vec<JoinHandle<()>>>,
    /// Tells when the terminal closed last is recorded.
    last: Mutex<Option<Receiver<()>>>,
}

/// A closed terminal's place among those closing: each is read on a thread
/// of its own, but they are recorded in the order they were closed.
pub(super) struct Turn {
    before: Option<Receiver<()>>,
    /// Dropped with the turn, however its save ends: the next one's sign.
    _recorded: Sender<()>,
}

impl Turn {
    /// Waits until those closed before are recorded.
    pub(super) fn wait(&self) {
        if let Some(before) = &self.before {
            // An error is the sign: nothing is ever sent.
            let _ = before.recv();
        }
    }
}

impl ClosedSessionSaves {
    /// Runs `save` on a thread of its own. It waits for its [`Turn`] before
    /// it records.
    pub(super) fn start(&self, save: impl FnOnce(&Turn) + Send + 'static) {
        let (recorded, next) = channel();
        let turn = Turn {
            before: self.last.lock().replace(next),
            _recorded: recorded,
        };
        #[cfg(feature = "testkit")]
        let under_way = super::testkit::under_way();
        let started = std::thread::Builder::new()
            .name("closed-session-save".into())
            .spawn_worker(move || {
                // In a scenario one piece of work is done at a time, so this
                // waits before it begins, not in the middle.
                #[cfg(feature = "testkit")]
                turn.wait();
                #[cfg(feature = "testkit")]
                let _turn = super::testkit::turn("a closed terminal's save");
                save(&turn);
                #[cfg(feature = "testkit")]
                drop(under_way);
            });
        let mut running = self.running.lock();
        running.retain(|save| !save.is_finished());
        match started {
            Ok(save) => running.push(save),
            Err(e) => log::warn!("failed to start the closed-session save: {e}"),
        }
    }

    /// Waits for those under way, at most about `timeout`.
    pub(super) fn finish(&self, timeout: Duration) {
        let polls = timeout.as_millis() / POLL.as_millis();
        for _ in 0..polls {
            let mut running = self.running.lock();
            running.retain(|save| !save.is_finished());
            if running.is_empty() {
                return;
            }
            drop(running);
            std::thread::sleep(POLL);
        }
        log::warn!("closed terminals were not recorded in time");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    #[test]
    fn the_end_waits_for_every_save_but_not_for_ever() {
        let saves = ClosedSessionSaves::default();
        saves.finish(Duration::ZERO);
        let done = Arc::new(AtomicU32::new(0));
        for _ in 0..3 {
            let done = Arc::clone(&done);
            saves.start(move |_| {
                std::thread::sleep(Duration::from_millis(30));
                done.fetch_add(1, Ordering::SeqCst);
            });
        }
        saves.finish(Duration::from_secs(10));
        assert_eq!(done.load(Ordering::SeqCst), 3);

        let (hold, held) = std::sync::mpsc::channel::<()>();
        saves.start(move |_| {
            held.recv().ok();
        });
        saves.finish(Duration::from_millis(20));
        assert_eq!(saves.running.lock().len(), 1);
        drop(hold);
    }

    /// Close All listed the tabs in the order their threads got to it, so
    /// another one from run to run.
    #[test]
    fn terminals_are_recorded_in_the_order_they_were_closed() {
        const CLOSED: u64 = 6;
        let saves = ClosedSessionSaves::default();
        let recorded = Arc::new(Mutex::new(Vec::new()));
        for n in 0..CLOSED {
            let recorded = Arc::clone(&recorded);
            saves.start(move |turn| {
                // The one closed first takes longest to read.
                std::thread::sleep(Duration::from_millis((CLOSED - n) * 5));
                turn.wait();
                recorded.lock().push(n);
            });
        }
        saves.finish(Duration::from_secs(10));
        assert_eq!(*recorded.lock(), (0..CLOSED).collect::<Vec<_>>());
    }

    #[test]
    fn a_save_that_fails_holds_up_no_other() {
        let saves = ClosedSessionSaves::default();
        // Never waits for its turn, as one that panicked would not.
        saves.start(|_| {});
        let done = Arc::new(AtomicU32::new(0));
        let next = Arc::clone(&done);
        saves.start(move |turn| {
            turn.wait();
            next.fetch_add(1, Ordering::SeqCst);
        });
        saves.finish(Duration::from_secs(10));
        assert_eq!(done.load(Ordering::SeqCst), 1);
    }
}
