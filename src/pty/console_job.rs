//! No hidden console stays behind when the app ends abruptly (Windows).
//!
//! Windows starts a `conhost.exe` for every terminal. The app closes it with
//! the terminal, but can't when it crashes, is ended from outside or restarts
//! into an update (which exits at once). The console then ends the programs
//! in it, but often stays behind itself: always when a program was running,
//! on Windows 11 23H2.
//!
//! So the consoles are put in a job, which ends what is in it when its last
//! handle is closed, and Windows closes a process's handles with it. Each
//! shell gets a handle too, not only the app: a console that ended with the
//! app would leave the programs in it running. The shell is the last one the
//! console ends; when it is gone, the console has nothing left to do.
//!
//! The shells themselves are not in the job: what a shell starts would be in
//! it too, and a window opened from a terminal has to outlive the app.

use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{CloseHandle, DuplicateHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, PROCESS_DUP_HANDLE, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
};

use super::foreground::process_tree;

/// Windows' own console host, and the one Windows Terminal brings along.
const CONSOLE_HOSTS: &[&str] = &["conhost.exe", "openconsole.exe"];

/// Have the console of a new terminal end once the app and `shell` are gone.
/// Looks at all processes, so not for the UI thread.
pub(super) fn end_console_after(shell: u32) {
    // One for all terminals, as they end together. Never closed by the app:
    // Windows does it when the app is gone.
    static JOB: OnceLock<Option<Job>> = OnceLock::new();
    let Some(job) = JOB.get_or_init(Job::new) else {
        return;
    };
    // First, or the job would end the consoles with the app alone.
    if !job.give_to(shell) {
        return;
    }
    // One that is in the job already just stays in it.
    for console in own_consoles() {
        job.add(console);
    }
}

fn own_consoles() -> Vec<u32> {
    process_tree()
        .children(std::process::id())
        .into_iter()
        .filter(|process| {
            CONSOLE_HOSTS
                .iter()
                .any(|host| process.name.eq_ignore_ascii_case(host))
        })
        .map(|process| process.pid)
        .collect()
}

/// Ends the processes in it when its handle is closed.
struct Job(HANDLE);

impl Job {
    fn new() -> Option<Self> {
        // SAFETY: a plain structure of numbers, for which zeros mean "no
        // limit"; the size given is its own. The handle isn't inherited, so
        // no other process keeps the job open.
        unsafe {
            let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if handle == 0 {
                log::warn!("no job for the consoles: {}", last_error());
                return None;
            }
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let set = SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if set == 0 {
                log::warn!("the consoles' job can't end them: {}", last_error());
                CloseHandle(handle);
                return None;
            }
            Some(Self(handle))
        }
    }

    /// Gives process `pid` a handle of its own, which keeps the job open
    /// until that process ends.
    fn give_to(&self, pid: u32) -> bool {
        const NO_RIGHTS_ON_THE_JOB_NEEDED: u32 = 0;
        // SAFETY: the process handle is checked and closed; the new handle
        // belongs to the other process, so there is none to close here.
        unsafe {
            let process = OpenProcess(PROCESS_DUP_HANDLE, 0, pid);
            if process == 0 {
                return false;
            }
            let mut theirs: HANDLE = 0;
            let given = DuplicateHandle(
                GetCurrentProcess(),
                self.0,
                process,
                &mut theirs,
                NO_RIGHTS_ON_THE_JOB_NEEDED,
                0,
                0,
            ) != 0;
            if !given {
                log::warn!(
                    "shell {pid} got no hold of the consoles' job: {}",
                    last_error()
                );
            }
            CloseHandle(process);
            given
        }
    }

    fn add(&self, pid: u32) {
        // SAFETY: the process handle is checked and closed.
        unsafe {
            let process = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
            // It may have ended since the snapshot.
            if process == 0 {
                return;
            }
            if AssignProcessToJobObject(self.0, process) == 0 {
                log::debug!("console {pid} is not in the job: {}", last_error());
            }
            CloseHandle(process);
        }
    }
}

fn last_error() -> std::io::Error {
    std::io::Error::last_os_error()
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use portable_pty::{native_pty_system, CommandBuilder, PtySize};

    use super::*;
    use crate::pty::foreground::snapshot_processes;

    const AN_APP: &str = "pty::console_job::tests::an_app_with_a_program_in_a_terminal";
    const READY: &str = "ready";

    /// `(id, name)` of the processes below `pid`. Asked of the app's own tree:
    /// by the parent's id alone, Windows' `winlogon.exe` would be below the
    /// app that got the id of its long gone parent.
    fn below(pid: u32) -> Vec<(u32, String)> {
        let tree = process_tree();
        let mut found: Vec<(u32, String)> = Vec::new();
        let mut parents = vec![pid];
        while let Some(parent) = parents.pop() {
            for process in tree.children(parent) {
                if !found.iter().any(|(known, _)| *known == process.pid) {
                    found.push((process.pid, process.name.to_ascii_lowercase()));
                    parents.push(process.pid);
                }
            }
        }
        found
    }

    /// Not a test: what the test below starts, and ends by force.
    #[test]
    #[ignore = "started by the test below"]
    fn an_app_with_a_program_in_a_terminal() {
        let pty = native_pty_system().openpty(PtySize::default()).unwrap();
        let mut shell = CommandBuilder::new("cmd.exe");
        shell.args(["/c", "ping -n 60 127.0.0.1"]);
        let shell = pty.slave.spawn_command(shell).unwrap();
        // The console waits for an answer about its cursor before it goes on.
        let mut output = pty.master.try_clone_reader().unwrap();
        let mut input = pty.master.take_writer().unwrap();
        std::io::Write::write_all(&mut input, b"\x1b[1;1R").unwrap();
        #[expect(clippy::disallowed_methods, reason = "a test's own thread")]
        std::thread::spawn(move || std::io::copy(&mut output, &mut std::io::sink()));
        end_console_after(shell.process_id().unwrap());
        let deadline = Instant::now() + Duration::from_secs(20);
        while !below(std::process::id())
            .iter()
            .any(|(_, name)| name == "ping.exe")
        {
            assert!(Instant::now() < deadline, "ping never started");
            std::thread::sleep(Duration::from_millis(50));
        }
        println!("\n{READY}");
        std::thread::sleep(Duration::from_secs(60));
    }

    #[test]
    fn nothing_is_left_of_an_app_ended_by_force() {
        let mut app = Command::new(std::env::current_exe().unwrap())
            .args([AN_APP, "--exact", "--ignored", "--nocapture"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(app.stdout.take().unwrap()).lines();
        let ready = lines.map_while(Result::ok).any(|line| line == READY);
        let started = below(app.id());
        app.kill().unwrap();
        app.wait().unwrap();
        assert!(ready);
        for program in ["conhost.exe", "cmd.exe", "ping.exe"] {
            assert!(
                started.iter().any(|(_, name)| name == program),
                "{program} is not in {started:?}"
            );
        }

        // The console gives each program a few seconds to end.
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let left: Vec<(u32, String)> = snapshot_processes()
                .into_iter()
                .map(|p| (p.pid, p.name.to_ascii_lowercase()))
                .filter(|process| started.contains(process))
                .collect();
            if left.is_empty() {
                break;
            }
            assert!(Instant::now() < deadline, "still running: {left:?}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}
