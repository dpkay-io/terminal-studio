//! The programs in the terminals: what a scenario has them print, and how
//! they end.

use std::path::Path;
use std::time::Instant;

use egui::{Key, Modifiers};

use super::fake_shell::ToShell;
use super::harness::Harness;
use super::probe;
use super::rest::{PATIENCE, POLL};
use super::shell_link::{self, HAS_CONSOLE};
use super::turns;

impl Harness {
    /// Prints `bytes` in the terminal of `session`, as a program would.
    pub fn shell_prints(&mut self, session: u32, bytes: &[u8]) {
        let pid = self.shell_of(session);
        self.shells.print(pid, bytes);
        self.look_again();
    }

    /// Lets output in until the terminals show all that their shells were
    /// told to print, without drawing. Far quicker than coming to rest, for a
    /// scenario that only waits for that (the frame benchmark).
    pub(super) fn let_output_arrive(&mut self) {
        let deadline = Instant::now() + PATIENCE;
        while let Some(why) = self.app.as_ref().and_then(|app| {
            let sessions = &app.session_state.sessions;
            sessions.iter().find_map(|s| probe::busy(s, &self.shells))
        }) {
            assert!(Instant::now() < deadline, "the output is stuck: {why}");
            turns::let_one_work(POLL, deadline).expect("the output is stuck");
        }
        self.look_again();
    }

    /// Waits for the shell of `session` to start; no frame is drawn and no
    /// output let in meanwhile. Until then the terminal itself echoes what is
    /// typed, so whether that shows would hang on how fast the shell starts.
    ///
    /// Not for a Windows console: it lets no shell start before the app has
    /// answered its first question, which is output this would hold back. An
    /// early key has never been seen to show there.
    pub(super) fn wait_for_shell(&self, session: u32) {
        if HAS_CONSOLE {
            return;
        }
        let deadline = Instant::now() + PATIENCE;
        let started = |pid| self.shells.has_started(pid);
        while !self.pid_of(session).is_some_and(started) {
            assert!(Instant::now() < deadline, "session {session} has no shell");
            std::thread::sleep(POLL);
        }
    }

    /// The shell of `session` moves to `folder` and says so, as `cd` does.
    pub fn change_folder(&mut self, session: u32, folder: &Path) {
        let report = shell_link::folder_report(&folder.to_string_lossy());
        self.shell_prints(session, report.as_bytes());
    }

    /// The shell of `session` runs a program called `name`, which does
    /// nothing until [`Harness::program_ends`]. Unix only.
    pub fn program_runs(&mut self, session: u32, name: &str) {
        let pid = self.shell_of(session);
        self.shells.tell(pid, ToShell::Run(name.into()));
        self.look_again();
    }

    pub fn program_ends(&mut self, session: u32) {
        let pid = self.shell_of(session);
        self.shells.tell(pid, ToShell::Stop);
        self.look_again();
    }

    /// Ends the shell of `session`, as `exit` does.
    pub fn shell_exits(&mut self, session: u32) {
        let pid = self.shell_of(session);
        self.note_shells();
        self.shells.exit(pid, 0);
        self.look_again();
    }

    /// Types `command` into the focused terminal, which is that of
    /// `session`, runs it with Enter, and answers with `output` and a new
    /// prompt. The shell shows the command, as real ones do.
    pub fn run_command(&mut self, session: u32, command: &str, output: &str) {
        self.type_text(command);
        self.key(Modifiers::NONE, Key::Enter);
        self.rest();
        let pid = self.shell_of(session);
        let prompt = self.shells.prompt(pid);
        let mut printed = format!("{command}\r\n{output}").into_bytes();
        printed.extend(prompt);
        self.shell_prints(session, &printed);
    }

    /// Keeps the names of the shells running now, so that what they
    /// received is still written down once they are closed.
    pub(super) fn note_shells(&mut self) {
        let Some(app) = &self.app else {
            return;
        };
        for (session, pid) in probe::shells(app) {
            if self.known_shells.iter().any(|(known, _)| *known == pid) {
                continue;
            }
            let shell = self.shells.name(pid).unwrap_or_default();
            let mut name = format!("session {session} {shell}");
            if self.starts > 1 {
                // Sessions are numbered from 1 again.
                name += &format!(" of start {}", self.starts);
            }
            self.known_shells.push((pid, name));
        }
    }

    /// Wipes the screen of a terminal that was typed into before its shell
    /// ran, so that it can be recorded: until the shell takes over, the
    /// terminal echoes by itself, and how much hangs on how fast it starts.
    pub fn wipe_early_echo(&mut self, session: u32) {
        self.shell_prints(session, b"\x1b[H\x1b[2J\x1b[3Jall received\r\n");
    }

    /// Every byte the shell of `session` has received since the last call,
    /// once at rest. The recording is not affected.
    pub fn typed(&mut self, session: u32) -> Vec<u8> {
        self.rest();
        let pid = self.shell_of(session);
        self.shells.take_unchecked(pid)
    }

    fn shell_of(&mut self, session: u32) -> u32 {
        self.rest_if_starting(session);
        let pid = self.pid_of(session);
        pid.unwrap_or_else(|| panic!("no session {session}"))
    }

    /// A shell can only be told to print once it has started, and its prompt
    /// comes first.
    fn rest_if_starting(&mut self, session: u32) {
        let ready = |pid| self.shells.is_ready(pid);
        if !self.pid_of(session).is_some_and(ready) {
            self.rest();
        }
    }

    fn pid_of(&self, session: u32) -> Option<u32> {
        let app = self.app.as_ref().expect("the app has quit");
        let mut shells = probe::shells(app).into_iter();
        Some(shells.find(|(id, _)| *id == session)?.1)
    }
}
