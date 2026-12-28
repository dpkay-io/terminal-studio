//! Times whole frames of the app in a few situations (`src/app/testkit/bench`):
//!
//! ```text
//! cargo test --release --features testkit --test frame_bench -- --bench [case...]
//! ```
//!
//! Without `--bench` each case runs a few frames: a check that the cases work.
//! `scripts/compare-bench.sh <ref>` compares two builds with it.
//!
//! This program counts its main thread's allocations: the allocator for that
//! is here, so neither the app nor the scenarios have it.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::Path;
use std::process::ExitCode;

use terminal_studio_app::testkit::{AllocationCounter, Allocations};

thread_local! {
    /// What this thread has allocated since it began to count; `None` while
    /// it doesn't. No initialiser to run: the allocator may read it.
    static COUNTED: Cell<Option<Allocations>> = const { Cell::new(None) };
}

struct Counting;

fn note(bytes: usize) {
    if let Some(mut counted) = COUNTED.get() {
        counted.count += 1;
        counted.bytes += bytes as u64;
        COUNTED.set(Some(counted));
    }
}

// SAFETY: every request goes to the system's allocator as it came; the
// counting allocates nothing.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note(layout.size());
        System.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note(layout.size());
        System.alloc_zeroed(layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note(new_size);
        System.realloc(ptr, layout, new_size)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout);
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn main() -> ExitCode {
    let work = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let counter = AllocationCounter {
        start: || COUNTED.set(Some(Allocations::default())),
        stop: || COUNTED.take().unwrap_or_default(),
    };
    terminal_studio_app::testkit::frame_bench(work, counter)
}
