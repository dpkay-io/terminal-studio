//! What a piece of work cost: its time and, in a program that counts them
//! (`tests/frame_bench.rs`, which has the allocator for it), its
//! allocations.

use std::ops::Add;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Allocations {
    pub count: u64,
    pub bytes: u64,
}

/// Counts the allocations of the thread that calls it, from `start` to
/// `stop`. Only a program with an allocator of its own can.
#[derive(Clone, Copy)]
pub struct AllocationCounter {
    pub start: fn(),
    pub stop: fn() -> Allocations,
}

static COUNTER: OnceLock<AllocationCounter> = OnceLock::new();

pub(super) fn count_with(counter: AllocationCounter) {
    // Set once, as the program starts; a second time changes nothing.
    let _ = COUNTER.set(counter);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Cost {
    pub(super) time: Duration,
    pub(super) allocations: Allocations,
}

impl Add for Cost {
    type Output = Cost;

    fn add(self, other: Cost) -> Cost {
        Cost {
            time: self.time + other.time,
            allocations: Allocations {
                count: self.allocations.count + other.allocations.count,
                bytes: self.allocations.bytes + other.allocations.bytes,
            },
        }
    }
}

/// Runs `work` and says what it cost.
pub(super) fn measure<T>(work: impl FnOnce() -> T) -> (T, Cost) {
    let counter = COUNTER.get();
    if let Some(counter) = counter {
        (counter.start)();
    }
    let started = Instant::now();
    let done = work();
    let time = started.elapsed();
    let allocations = counter.map(|counter| (counter.stop)()).unwrap_or_default();
    (done, Cost { time, allocations })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn costs_add_up_and_work_is_done_once() {
        let mut times = 0;
        let (done, cost) = measure(|| {
            times += 1;
            "done"
        });
        assert_eq!((done, times), ("done", 1));
        let other = Cost {
            time: Duration::from_millis(2),
            allocations: Allocations { count: 3, bytes: 4 },
        };
        let both = cost + other + other;
        assert_eq!(both.time, cost.time + Duration::from_millis(4));
        assert_eq!(both.allocations.count, cost.allocations.count + 6);
        assert_eq!(both.allocations.bytes, cost.allocations.bytes + 8);
    }
}
