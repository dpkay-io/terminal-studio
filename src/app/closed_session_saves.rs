//! The threads that record closed terminals for Recently Closed, so that the
//! app's end waits for them.

use std::thread::JoinHandle;
use std::time::Duration;

use parking_lot::Mutex;

use crate::util::StartThread;

/// How often [`ClosedSessionSaves::finish`] looks whether they are done.
const POLL: Duration = Duration::from_millis(5);

#[derive(Default)]
pub(super) struct ClosedSessionSaves {
    running: Mutex<Vec<JoinHandle<()>>>,
}

impl ClosedSessionSaves {
    /// Runs `save` on a thread of its own.
    pub(super) fn start(&self, save: impl FnOnce() + Send + 'static) {
        let started = std::thread::Builder::new()
            .name("closed-session-save".into())
            .spawn_tracked(save);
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
            saves.start(move || {
                std::thread::sleep(Duration::from_millis(30));
                done.fetch_add(1, Ordering::SeqCst);
            });
        }
        saves.finish(Duration::from_secs(10));
        assert_eq!(done.load(Ordering::SeqCst), 3);

        let (hold, held) = std::sync::mpsc::channel::<()>();
        saves.start(move || {
            held.recv().ok();
        });
        saves.finish(Duration::from_millis(20));
        assert_eq!(saves.running.lock().len(), 1);
        drop(hold);
    }
}
