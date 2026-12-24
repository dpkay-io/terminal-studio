//! Runs the whole app without a window and records what it does, so a change
//! that should not change anything can prove it (`tests/scenarios.rs`).
//!
//! `cargo test --features testkit --test scenarios` starts [`main`] as the
//! parent process ([`runner`]). It starts itself again once per scenario
//! ([`child`]) in a scratch folder of its own ([`scratch`]), and the app
//! starts it once more as every shell it opens ([`fake_shell`]).
//!
//! Inside a scenario, [`Harness`] plays eframe's and the desktop's part:
//! windows and input ([`windows`], [`input`]), clipboard and file pickers
//! ([`fake_desktop`]), and a clock that only moves when told to ([`rest`]
//! says when). [`Probe`] is the one place that reads the app's private state.
//! [`recorder`] writes down each step.

mod carets;
mod child;
mod console_screen;
mod diff;
mod drawing;
mod fake_desktop;
mod fake_shell;
mod file_reports;
mod files;
mod harness;
mod input;
mod mesh_pieces;
mod new_window;
#[cfg(any(windows, test))]
mod own_programs;
mod panics;
mod probe;
mod recorder;
mod repaints;
mod rest;
mod runner;
mod scenarios;
mod scratch;
mod set_up;
mod shell_link;
mod shells;
mod terminal_drawing;
mod terminal_screen;
mod turns;
mod under_way;
mod windows;

use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};

pub use harness::Harness;
#[cfg(windows)]
pub(crate) use own_programs::may_be_in_a_terminal;
pub use probe::{PaneInfo, Probe, SessionInfo, SplitInfo};
pub use shell_link::output_fed;
pub(crate) use turns::{asks_for, terminal_closes, terminal_turn, turn, turn_asked_for};
#[cfg(test)]
pub(crate) use under_way::count as work_under_way;
pub(crate) use {
    file_reports::{is_mark, FILE_EVENTS},
    under_way::under_way,
};

/// The part of the app a scenario is about: its recording's folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Smoke,
}

impl Area {
    pub fn folder(self) -> &'static str {
        match self {
            Area::Smoke => "smoke",
        }
    }
}

/// One recorded run of the app.
pub struct Scenario {
    pub name: &'static str,
    pub area: Area,
    pub run: fn(&mut Harness),
}

impl Scenario {
    /// `<area>/<name>`: what the command line filters by, and the
    /// recording's path without `.txt`.
    pub fn id(&self) -> String {
        format!("{}/{}", self.area.folder(), self.name)
    }
}

/// The folder recordings are kept in for this system.
const OS_FOLDER: &str = if cfg!(target_os = "macos") {
    "macos"
} else if cfg!(target_os = "windows") {
    "windows"
} else {
    "linux"
};

/// The test program: the parent, one scenario or a shell, by how it was
/// started. `recordings` is the checked-in folder, `work` one for this
/// build's own output.
pub fn main(recordings: &Path, work: &Path) -> ExitCode {
    if fake_shell::was_started_as_one() {
        fake_shell::run()
    } else if let Some(id) = child::scenario_asked_for() {
        child::run(&id)
    } else {
        runner::run(&recordings.join(OS_FOLDER), &work.join("scenarios"))
    }
}

// ── What the app itself asks ─────────────────────────────────────────────────

static RUNNING: AtomicBool = AtomicBool::new(false);

/// Whether this process is a scenario. False in unit tests, which are built
/// with the feature too.
pub(crate) fn is_running() -> bool {
    RUNNING.load(Ordering::Acquire)
}

/// A new terminal, with what was put into it before its shell can print.
pub(crate) fn session_starts(id: u32, session: &crate::terminal::Session) {
    if is_running() {
        console_screen::starts(id, session);
        turns::terminal_starts(id);
    }
}

/// The pointer as the OS would report it during a file drag.
pub(crate) fn pointer_on_screen() -> Option<(f64, f64, crate::os_cursor::ScreenUnit)> {
    windows::pointer_on_screen()
}

/// Makes `argv` start the test shell called `name`.
#[cfg(target_os = "windows")]
pub(crate) fn use_test_shell(argv: &mut [std::ffi::OsString], name: &str) {
    if let (true, Some(program)) = (is_running(), argv.first_mut()) {
        *program = scratch::shell_program(name).into_os_string();
    }
}
