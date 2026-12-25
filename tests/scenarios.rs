//! Runs the whole app in recorded scenarios (`src/app/testkit`):
//!
//! ```text
//! cargo test --features testkit --test scenarios -- [filter...] [--record] [--repeat N]
//! ```
//!
//! This one program is the runner, each scenario's process, and every shell
//! the app starts in one. See `tests/recordings/README.md`.

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let recordings = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/recordings");
    let work = Path::new(env!("CARGO_TARGET_TMPDIR"));
    terminal_studio_app::testkit::main(&recordings, work)
}
