//! A clock tests hold still and move by hand. Test builds only.

use std::time::{Duration, Instant, SystemTime};

use parking_lot::RwLock;

/// The app's own: held for the whole process, so every thread that reads
/// `clock` agrees. A test that holds it needs a process to itself.
pub(super) static CLOCK: HeldClock = HeldClock::new();

/// Stops the app's clock: it reads `system` until [`advance`] moves it.
#[cfg(feature = "testkit")]
pub fn hold(system: SystemTime) {
    CLOCK.hold(system);
}

/// Moves the held clock on by `by`. Panics unless it is held.
#[cfg(feature = "testkit")]
pub fn advance(by: Duration) {
    CLOCK.advance(by);
}

/// The moment a held clock shows, on both kinds of clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct HeldTime {
    pub(super) instant: Instant,
    pub(super) system: SystemTime,
}

/// `None` inside: not held, the real clock is used.
pub(super) struct HeldClock(RwLock<Option<HeldTime>>);

impl HeldClock {
    pub(super) const fn new() -> Self {
        HeldClock(RwLock::new(None))
    }

    pub(super) fn read(&self) -> Option<HeldTime> {
        *self.0.read()
    }

    pub(super) fn hold(&self, system: SystemTime) {
        *self.0.write() = Some(HeldTime {
            instant: Instant::now(),
            system,
        });
    }

    pub(super) fn advance(&self, by: Duration) {
        let mut time = self.0.write();
        let held = time.as_mut().expect("the clock is not held");
        held.instant += by;
        held.system += by;
    }
}
