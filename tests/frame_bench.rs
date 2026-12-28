//! Times whole frames of the app in a few situations (`src/app/testkit/bench`):
//!
//! ```text
//! cargo test --release --features testkit --test frame_bench -- --bench [case...]
//! ```
//!
//! Without `--bench` each case plays a few frames only, as a check that it
//! still works. `scripts/compare-bench.sh <ref>` compares two builds.

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let work = Path::new(env!("CARGO_TARGET_TMPDIR"));
    terminal_studio_app::testkit::frame_bench(work)
}
