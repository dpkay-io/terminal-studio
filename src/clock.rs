//! The time as the UI thread sees it: the real clock, which tests can stop
//! and move by hand (`hold`, `advance`; only with the `testkit` feature). Worker threads
//! read the real clock themselves, except where what they stamp is compared
//! with a time the UI reads here.

#[cfg(any(test, feature = "testkit"))]
mod held;

use std::time::{Duration, Instant, SystemTime};

#[cfg(feature = "testkit")]
pub use held::{advance, hold};

/// `Instant::now()`, or the held time.
#[inline]
pub fn now() -> Instant {
    #[cfg(any(test, feature = "testkit"))]
    if let Some(held) = held::CLOCK.read() {
        return held.instant;
    }
    Instant::now()
}

/// `SystemTime::now()`, or the held time.
#[inline]
pub fn system_now() -> SystemTime {
    #[cfg(any(test, feature = "testkit"))]
    if let Some(held) = held::CLOCK.read() {
        return held.system;
    }
    SystemTime::now()
}

/// `since.elapsed()` by this clock: zero for a time still to come.
#[inline]
pub fn elapsed(since: Instant) -> Duration {
    now().saturating_duration_since(since)
}

#[cfg(test)]
mod tests {
    use super::held::HeldClock;
    use super::*;

    /// Two reads in a row are never this far apart.
    const READS_APART: Duration = Duration::from_secs(1);

    #[test]
    fn clock_now_follows_the_real_clock_until_replaced() {
        let (real, system) = (Instant::now(), SystemTime::now());
        assert!(now().duration_since(real) < READS_APART);
        let system_apart = system_now().duration_since(system).unwrap();
        assert!(system_apart < READS_APART);
        assert!(elapsed(real) < READS_APART);

        // A clock of its own: holding the app's would stop it for every
        // other test in this process.
        let clock = HeldClock::new();
        assert_eq!(clock.read(), None, "nothing held: the real clock is used");
        let date = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        clock.hold(date);
        let held = clock.read().unwrap();
        assert_eq!(held.system, date);
        assert!(held.instant.duration_since(real) < READS_APART);
        assert_eq!(clock.read(), Some(held), "a held clock stands still");
    }

    #[test]
    fn a_held_clock_moves_only_when_advanced() {
        let clock = HeldClock::new();
        clock.hold(SystemTime::UNIX_EPOCH);
        let before = clock.read().unwrap();
        let step = Duration::from_secs(90);
        clock.advance(step);
        let after = clock.read().unwrap();
        assert_eq!(after.instant.duration_since(before.instant), step);
        assert_eq!(after.system.duration_since(before.system).unwrap(), step);
    }

    #[test]
    #[should_panic(expected = "not held")]
    fn advancing_the_real_clock_is_refused() {
        HeldClock::new().advance(Duration::from_secs(1));
    }

    #[test]
    fn elapsed_is_zero_for_a_time_still_to_come() {
        // As `Instant::elapsed` is.
        assert_eq!(elapsed(Instant::now() + READS_APART * 60), Duration::ZERO);
    }
}
