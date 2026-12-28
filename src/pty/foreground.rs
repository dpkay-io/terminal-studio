/// A foreground process (non-shell child) detected under a given shell PID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForegroundProcess {
    /// Short executable name, e.g. "ssh" or "vim".
    pub name: String,
    /// Full command-line arguments as parsed from the OS.  May be just [name]
    /// on platforms where arg retrieval is unavailable.
    pub cmdline: Vec<String>,
    /// `cmdline` is exactly what the program was started with. If not (the
    /// system doesn't tell it of a program with other rights, such as `sudo`
    /// on macOS or one run as administrator on Windows, or see [`Arguments`]),
    /// it is only good for showing, never for running it again.
    pub args_known: bool,
    /// OS process ID of the foreground process, if available.
    pub pid: Option<u32>,
}

/// A program's arguments, as the system gave them.
#[cfg_attr(
    not(any(target_os = "windows", target_os = "linux", target_os = "macos")),
    expect(dead_code, reason = "no arguments are read on other systems")
)]
#[derive(Debug, PartialEq)]
pub(super) struct Arguments {
    /// Without the empty ones: a program that gives itself a new title
    /// (`claude` does) leaves those where its arguments were.
    pub shown: Vec<String>,
    /// `shown` is what the program was started with: nothing was left out, and
    /// all of it was text.
    pub are_all: bool,
}

impl Arguments {
    pub fn new(words: impl Iterator<Item = String>) -> Self {
        let mut are_all = true;
        let shown = words
            .filter(|word| {
                are_all &= !word.is_empty() && !word.contains(char::REPLACEMENT_CHARACTER);
                !word.is_empty()
            })
            .collect();
        Self { shown, are_all }
    }
}

/// Detect the first non-shell foreground child of `shell_pid`.
/// Returns `None` when the shell is at a prompt (no children) or detection fails.
/// This is called on a ~500 ms cached basis, so it may do file-system reads.
pub fn detect_child(shell_pid: u32) -> Option<ForegroundProcess> {
    platform::detect_child(shell_pid)
}

/// Returns all descendant PIDs of `pid` by walking the process tree.
/// Used as a fallback when a detected Claude process is a wrapper whose PID
/// doesn't match the inner Node.js process that wrote the session file.
pub fn find_descendant_pids(pid: u32) -> Vec<u32> {
    platform::find_descendant_pids(pid)
}

#[cfg(target_os = "windows")]
pub(super) use platform::process_tree;
#[cfg(all(test, target_os = "windows"))]
pub(super) use platform::snapshot_processes;

// ── Windows ───────────────────────────────────────────────────────────────────

#[cfg(target_os = "windows")]
mod platform {
    use super::{Arguments, ForegroundProcess};
    use crate::pty::process_tree::{ProcessSnap, ProcessTree};
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    /// Every process there is.
    pub fn snapshot_processes() -> Vec<ProcessSnap> {
        let mut result = Vec::new();
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return result;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    result.push(ProcessSnap {
                        pid: entry.th32ProcessID,
                        parent_pid: entry.th32ParentProcessID,
                        name: wide_to_string(&entry.szExeFile),
                    });
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
        result
    }

    /// When a process started (100 ns steps), if this user may know.
    fn start_time(pid: u32) -> Option<u64> {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::{
            GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };

        const NEVER: FILETIME = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut started, mut ended, mut kernel, mut user) = (NEVER, NEVER, NEVER, NEVER);
        // SAFETY: the handle is checked and closed, the four times outlive the call.
        let known = unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle == 0 {
                return None;
            }
            let known =
                GetProcessTimes(handle, &mut started, &mut ended, &mut kernel, &mut user) != 0;
            CloseHandle(handle);
            known
        };
        known.then(|| (u64::from(started.dwHighDateTime) << 32) | u64::from(started.dwLowDateTime))
    }

    pub fn process_tree() -> ProcessTree<impl Fn(u32) -> Option<u64>> {
        ProcessTree::new(snapshot_processes(), start_time)
    }

    pub fn detect_child(shell_pid: u32) -> Option<ForegroundProcess> {
        let (child_pid, name) = process_tree().foreground_of(shell_pid)?;
        let arguments = get_process_cmdline(child_pid).unwrap_or_else(|| Arguments {
            shown: vec![name.clone()],
            are_all: false,
        });
        Some(ForegroundProcess {
            cmdline: arguments.shown,
            args_known: arguments.are_all,
            name,
            pid: Some(child_pid),
        })
    }

    pub fn find_descendant_pids(pid: u32) -> Vec<u32> {
        process_tree().descendants(pid)
    }

    #[expect(clippy::too_many_lines, reason = "restructure: Task 29")]
    fn get_process_cmdline(pid: u32) -> Option<Arguments> {
        use std::mem;
        use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
        };

        #[repr(C)]
        struct ProcessBasicInfo {
            exit_status: i32,
            peb_base_address: usize,
            affinity_mask: usize,
            base_priority: i32,
            unique_process_id: usize,
            inherited_from: usize,
        }

        #[link(name = "ntdll")]
        extern "system" {
            fn NtQueryInformationProcess(
                handle: isize,
                class: u32,
                info: *mut std::ffi::c_void,
                info_len: u32,
                ret_len: *mut u32,
            ) -> i32;
        }

        const PEB_PARAMS_OFFSET: usize = if mem::size_of::<usize>() == 8 {
            0x20
        } else {
            0x10
        };
        const CMDLINE_OFFSET: usize = if mem::size_of::<usize>() == 8 {
            0x70
        } else {
            0x40
        };
        const US_SIZE: usize = if mem::size_of::<usize>() == 8 { 16 } else { 8 };
        const PTR_OFFSET_IN_US: usize = if mem::size_of::<usize>() == 8 { 8 } else { 4 };

        unsafe fn read_mem<T>(handle: isize, addr: usize, buf: *mut T, len: usize) -> bool {
            let mut read: usize = 0;
            ReadProcessMemory(handle, addr as *const _, buf as *mut _, len, &mut read) != 0
                && read == len
        }

        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
            if handle == 0 {
                return None;
            }

            let result = (|| -> Option<Arguments> {
                let mut pbi: ProcessBasicInfo = mem::zeroed();
                if NtQueryInformationProcess(
                    handle,
                    0,
                    &mut pbi as *mut _ as *mut _,
                    mem::size_of::<ProcessBasicInfo>() as u32,
                    std::ptr::null_mut(),
                ) != 0
                {
                    return None;
                }

                let mut params_ptr: usize = 0;
                if !read_mem(
                    handle,
                    pbi.peb_base_address + PEB_PARAMS_OFFSET,
                    &mut params_ptr,
                    mem::size_of::<usize>(),
                ) {
                    return None;
                }

                let mut us_buf = [0u8; 16];
                if !read_mem(
                    handle,
                    params_ptr + CMDLINE_OFFSET,
                    us_buf.as_mut_ptr(),
                    US_SIZE,
                ) {
                    return None;
                }

                let length = u16::from_le_bytes([us_buf[0], us_buf[1]]) as usize;
                let buf_addr = if mem::size_of::<usize>() == 8 {
                    usize::from_le_bytes(
                        us_buf[PTR_OFFSET_IN_US..PTR_OFFSET_IN_US + 8]
                            .try_into()
                            .ok()?,
                    )
                } else {
                    u32::from_le_bytes(
                        us_buf[PTR_OFFSET_IN_US..PTR_OFFSET_IN_US + 4]
                            .try_into()
                            .ok()?,
                    ) as usize
                };

                if length == 0 || buf_addr == 0 {
                    return None;
                }

                let mut wchars = vec![0u16; length / 2];
                if !read_mem(handle, buf_addr, wchars.as_mut_ptr(), length) {
                    return None;
                }

                let raw = String::from_utf16_lossy(&wchars);
                let raw = raw.trim();
                if raw.is_empty() {
                    return None;
                }
                Some(Arguments::new(parse_cmdline(raw).into_iter()))
            })();

            CloseHandle(handle);
            result
        }
    }

    /// Parses a Windows command line using the same rules as `CommandLineToArgvW`:
    /// - 2n backslashes + `"` → n backslashes, quote toggles
    /// - 2n+1 backslashes + `"` → n backslashes, literal `"`
    /// - n backslashes not followed by `"` → n literal backslashes
    pub(super) fn parse_cmdline(raw: &str) -> Vec<String> {
        let mut args = Vec::new();
        let mut current = String::new();
        let mut in_quotes = false;
        // `""` is an argument too.
        let mut has_begun = false;
        let chars: Vec<char> = raw.chars().collect();
        let len = chars.len();
        let mut i = 0;

        while i < len {
            let ch = chars[i];
            has_begun |= ch != ' ';
            if ch == '\\' {
                let mut num_backslashes = 0;
                while i < len && chars[i] == '\\' {
                    num_backslashes += 1;
                    i += 1;
                }
                if i < len && chars[i] == '"' {
                    for _ in 0..num_backslashes / 2 {
                        current.push('\\');
                    }
                    if num_backslashes % 2 == 1 {
                        current.push('"');
                    } else {
                        in_quotes = !in_quotes;
                    }
                    i += 1;
                } else {
                    for _ in 0..num_backslashes {
                        current.push('\\');
                    }
                }
            } else if in_quotes && ch == '"' && chars.get(i + 1) == Some(&'"') {
                current.push('"');
                i += 2;
            } else if ch == '"' {
                in_quotes = !in_quotes;
                i += 1;
            } else if ch == ' ' && !in_quotes {
                if std::mem::take(&mut has_begun) {
                    args.push(std::mem::take(&mut current));
                }
                i += 1;
            } else {
                current.push(ch);
                i += 1;
            }
        }
        if has_begun {
            args.push(current);
        }
        args
    }

    fn wide_to_string(buf: &[u16; 260]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(260);
        String::from_utf16_lossy(&buf[..len])
    }
}

// ── Linux ─────────────────────────────────────────────────────────────────────

#[cfg(target_os = "linux")]
mod platform {
    use super::{Arguments, ForegroundProcess};

    const SHELL_NAMES: &[&str] = &["bash", "sh", "zsh", "fish", "dash", "ksh", "csh", "tcsh"];

    pub fn find_descendant_pids(pid: u32) -> Vec<u32> {
        let mut result = Vec::new();
        let mut stack = vec![pid];
        while let Some(current) = stack.pop() {
            let entries = match std::fs::read_dir("/proc") {
                Ok(e) => e,
                Err(_) => continue,
            };
            let current_str = current.to_string();
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                let Ok(child_pid) = name_str.parse::<u32>() else {
                    continue;
                };
                if child_pid == current {
                    continue;
                }
                let Ok(stat) = std::fs::read_to_string(format!("/proc/{child_pid}/stat")) else {
                    continue;
                };
                if ppid_from_stat(&stat) == Some(current_str.as_str()) {
                    result.push(child_pid);
                    stack.push(child_pid);
                }
            }
        }
        result
    }

    pub fn detect_child(shell_pid: u32) -> Option<ForegroundProcess> {
        if let Some(proc) = detect_via_tpgid(shell_pid) {
            return Some(proc);
        }
        // WSL interop processes don't update the terminal's tpgid.
        // Fall back to scanning /proc for direct children of the shell.
        detect_via_child_scan(shell_pid)
    }

    fn detect_via_tpgid(shell_pid: u32) -> Option<ForegroundProcess> {
        let fg_pid = find_foreground_pid(shell_pid)?;
        proc_from_pid(fg_pid)
    }

    fn proc_from_pid(pid: u32) -> Option<ForegroundProcess> {
        let cmdline_bytes = std::fs::read(format!("/proc/{}/cmdline", pid)).ok()?;
        if cmdline_bytes.is_empty() {
            return None;
        }
        // Each ends in a zero.
        let words = cmdline_bytes.strip_suffix(&[0]).unwrap_or(&cmdline_bytes);
        let words = words.split(|&byte| byte == 0);
        let arguments = Arguments::new(words.map(|w| String::from_utf8_lossy(w).into_owned()));
        let program = arguments.shown.first()?;
        let name = program.rsplit('/').next().unwrap_or(program).to_string();
        Some(ForegroundProcess {
            name,
            cmdline: arguments.shown,
            args_known: arguments.are_all,
            pid: Some(pid),
        })
    }

    /// Scan /proc for direct children of `shell_pid`, skipping known shells
    /// and infrastructure processes. Returns the first non-shell child found.
    fn detect_via_child_scan(shell_pid: u32) -> Option<ForegroundProcess> {
        let entries = std::fs::read_dir("/proc").ok()?;
        let shell_pid_str = shell_pid.to_string();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            let Ok(pid) = name_str.parse::<u32>() else {
                continue;
            };
            if pid == shell_pid {
                continue;
            }
            let Ok(stat) = std::fs::read_to_string(format!("/proc/{}/stat", pid)) else {
                continue;
            };
            if ppid_from_stat(&stat) != Some(shell_pid_str.as_str()) {
                continue;
            }
            let comm = std::fs::read_to_string(format!("/proc/{}/comm", pid))
                .unwrap_or_default()
                .trim()
                .to_string();
            if SHELL_NAMES.iter().any(|&s| comm == s) || comm == "init" {
                continue;
            }
            if let Some(proc) = proc_from_pid(pid) {
                return Some(proc);
            }
        }
        None
    }

    /// Extract ppid (as string) from a /proc/PID/stat line.
    fn ppid_from_stat(stat: &str) -> Option<&str> {
        let after = stat.rfind(')')?.checked_add(2)?;
        let rest = stat.get(after..)?;
        let mut parts = rest.split_whitespace();
        parts.next()?; // state
        parts.next() // ppid
    }

    fn find_foreground_pid(shell_pid: u32) -> Option<u32> {
        let stat = std::fs::read_to_string(format!("/proc/{}/stat", shell_pid)).ok()?;
        let tpgid = tpgid_from_stat(&stat)?;
        if tpgid == shell_pid || tpgid == 0 {
            return None;
        }
        Some(tpgid)
    }

    /// Parse the tpgid (foreground process group ID) from `/proc/<pid>/stat`.
    /// Format: `pid (comm) state ppid pgrp session tty_nr tpgid ...`
    /// Fields after `)`: state(0) ppid(1) pgrp(2) session(3) tty_nr(4) tpgid(5)
    fn tpgid_from_stat(stat: &str) -> Option<u32> {
        let after = stat.rfind(')')?.checked_add(2)?;
        let rest = stat.get(after..)?;
        let mut parts = rest.split_whitespace();
        parts.next()?; // state
        parts.next()?; // ppid
        parts.next()?; // pgrp
        parts.next()?; // session
        parts.next()?; // tty_nr
        parts.next()?.parse().ok() // tpgid
    }
}

// ── macOS ─────────────────────────────────────────────────────────────────────

#[cfg(target_os = "macos")]
mod platform {
    use super::ForegroundProcess;
    use crate::pty::macos_args::arguments;

    pub fn find_descendant_pids(_pid: u32) -> Vec<u32> {
        Vec::new()
    }

    pub fn detect_child(shell_pid: u32) -> Option<ForegroundProcess> {
        let out = std::process::Command::new("ps")
            .args(["-eo", "ppid=,pid=,command="])
            .output()
            .ok()?;
        if !out.status.success() {
            log::warn!("ps exited with status {}", out.status);
            return None;
        }
        let (pid, line) = child_of(shell_pid, &String::from_utf8_lossy(&out.stdout))?;
        let (cmdline, args_known) = match arguments(pid) {
            Some(arguments) => (arguments.shown, arguments.are_all),
            None => (line.split_whitespace().map(String::from).collect(), false),
        };
        let program = cmdline.first()?;
        let name = program.rsplit('/').next().unwrap_or(program).to_string();
        Some(ForegroundProcess {
            name,
            cmdline,
            args_known,
            pid: Some(pid),
        })
    }

    /// The first child of `parent` in what `ps` printed: its id, and its
    /// command line as one text.
    pub(super) fn child_of(parent: u32, processes: &str) -> Option<(u32, String)> {
        processes.lines().find_map(|line| {
            let (parent_pid, rest) = line.trim_start().split_once(' ')?;
            if parent_pid.parse() != Ok(parent) {
                return None;
            }
            let (pid, command) = rest.trim_start().split_once(' ')?;
            let command = command.trim();
            let pid = pid.parse().ok()?;
            (!command.is_empty()).then(|| (pid, command.to_string()))
        })
    }
}

// ── Fallback (other platforms) ────────────────────────────────────────────────

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
mod platform {
    use super::ForegroundProcess;
    pub fn detect_child(_shell_pid: u32) -> Option<ForegroundProcess> {
        None
    }
    pub fn find_descendant_pids(_pid: u32) -> Vec<u32> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_foreground_process_with_pid() {
        let proc = ForegroundProcess {
            name: "claude".into(),
            cmdline: vec!["claude".into()],
            args_known: true,
            pid: Some(12345),
        };
        assert_eq!(proc.pid, Some(12345));
        assert_eq!(proc.name, "claude");
    }

    #[test]
    fn test_foreground_process_without_pid() {
        let proc = ForegroundProcess {
            name: "vim".into(),
            cmdline: vec!["vim".into()],
            args_known: true,
            pid: None,
        };
        assert_eq!(proc.pid, None);
    }

    #[test]
    fn test_foreground_process_clone() {
        let original = ForegroundProcess {
            name: "ssh".into(),
            cmdline: vec!["ssh".into(), "user@host".into()],
            args_known: true,
            pid: Some(42),
        };
        let cloned = original.clone();
        assert_eq!(cloned.name, original.name);
        assert_eq!(cloned.cmdline, original.cmdline);
        assert_eq!(cloned.pid, original.pid);
    }

    #[test]
    fn arguments_that_can_not_be_given_again_are_not_known() {
        let words = |words: &[&str]| Arguments::new(words.iter().map(|w| w.to_string()));
        let known = words(&["git", "log", "-5"]);
        assert_eq!((known.shown.len(), known.are_all), (3, true));
        let empty = words(&["serve", "--token", "", "8000"]);
        assert_eq!(empty.shown, ["serve", "--token", "8000"]);
        assert!(!empty.are_all);
        assert!(!words(&["cat", "caf\u{fffd}"]).are_all, "not text");
    }

    /// Exactly the arguments the shell gave it, whatever is in them.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_programs_arguments_are_kept_apart() {
        use std::process::Command;
        use std::time::{Duration, Instant};

        // The inner shell stays a shell: it has a second command to run.
        let mut shell = Command::new("/bin/sh")
            .args(["-c", "/bin/sh -c 'sleep 20; :' 'two words' -5; :"])
            .spawn()
            .expect("sh starts");
        let deadline = Instant::now() + Duration::from_secs(10);
        let found = loop {
            let found = detect_child(shell.id());
            // Between fork and exec it is still a copy of the outer shell.
            let is_inner = found.as_ref().is_some_and(|p| p.cmdline.len() == 5);
            if is_inner || Instant::now() > deadline {
                break found;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let below = Command::new("pkill")
            .args([
                "-P",
                &found.as_ref().and_then(|p| p.pid).unwrap_or(0).to_string(),
            ])
            .status();
        shell.kill().ok();
        shell.wait().ok();
        let found = found.expect("the inner shell is found");
        assert_eq!(found.name, "sh");
        assert_eq!(
            found.cmdline,
            ["/bin/sh", "-c", "sleep 20; :", "two words", "-5"]
        );
        assert!(found.args_known);
        assert!(below.is_ok_and(|status| status.success()));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_child_is_found_in_what_ps_prints() {
        let processes = "    1   200 /sbin/launchd x\n  640   641 -zsh\n 6400  9 vim a\n  64 700 git log -5\n   64   701 less\n";
        assert_eq!(
            platform::child_of(64, processes),
            Some((700, "git log -5".to_string()))
        );
        assert_eq!(
            platform::child_of(640, processes),
            Some((641, "-zsh".to_string()))
        );
        assert_eq!(platform::child_of(7, processes), None);
    }

    /// Real processes: a program started by a shell is found, with its
    /// command line.
    #[cfg(target_os = "windows")]
    #[test]
    fn a_program_started_by_a_shell_is_detected() {
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};

        let mut shell = Command::new("cmd.exe")
            .args(["/d", "/c", "ping -n 60 127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .expect("cmd.exe starts");
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut found = None;
        while found.is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
            // Its command line can be read only once it has fully started.
            found = detect_child(shell.id()).filter(|f| f.cmdline.len() > 1);
        }
        let below = find_descendant_pids(shell.id());
        if let Some(pid) = found.as_ref().and_then(|f| f.pid) {
            let _ = Command::new("taskkill")
                .args(["/f", "/pid", &pid.to_string()])
                .output();
        }
        let _ = shell.kill();
        let _ = shell.wait();

        let found = found.expect("ping is found below cmd");
        assert_eq!(found.name.to_ascii_lowercase(), "ping.exe");
        assert!(found.cmdline.iter().any(|a| a == "127.0.0.1"), "{found:?}");
        assert!(below.contains(&found.pid.unwrap()));
    }

    /// Git's `bash.exe` starts the real one, which is no program of the user's.
    #[cfg(target_os = "windows")]
    #[test]
    fn git_bash_at_its_prompt_runs_nothing() {
        use std::io::{BufRead, BufReader, Write};
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};

        use crate::pty::bash_locator::windows_sys_probe::bash;
        let Some(git_bash) = bash().filter(|found| found.is_windows_bash()) else {
            eprintln!("skipped: no Git Bash here");
            return;
        };
        let mut shell = Command::new(&git_bash.path)
            .args(["--noprofile", "--norc", "-i"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("Git Bash starts");
        let mut input = shell.stdin.take().unwrap();
        let output = BufReader::new(shell.stdout.take().unwrap());
        writeln!(input, "echo ready").unwrap();
        let is_ready = output
            .lines()
            .map_while(Result::ok)
            .any(|line| line == "ready");
        let below = find_descendant_pids(shell.id());
        let at_prompt = detect_child(shell.id());

        writeln!(input, "ping -n 60 127.0.0.1 > /dev/null").unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut running = None;
        while running.is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
            running = detect_child(shell.id());
        }
        // The whole tree: the real bash outlives the one that started it.
        let _ = Command::new("taskkill")
            .args(["/f", "/t", "/pid", &shell.id().to_string()])
            .output();
        let _ = shell.wait();

        assert!(is_ready);
        assert!(!below.is_empty(), "there is a second bash");
        assert!(at_prompt.is_none(), "{at_prompt:?}");
        let running = running.expect("ping is found below both");
        assert_eq!(running.name.to_ascii_lowercase(), "ping.exe");
    }

    #[cfg(target_os = "windows")]
    mod windows_cmdline {
        use super::super::platform::parse_cmdline;

        #[test]
        fn simple_args() {
            assert_eq!(parse_cmdline("node.exe app.js"), vec!["node.exe", "app.js"]);
        }

        #[test]
        fn quoted_args() {
            assert_eq!(
                parse_cmdline(r#""C:\Program Files\node.exe" "C:\app dir\cli.js""#),
                vec![r"C:\Program Files\node.exe", r"C:\app dir\cli.js"]
            );
        }

        #[test]
        fn mixed_quoted_and_plain() {
            assert_eq!(
                parse_cmdline(r#"node.exe "C:\Users\me\.npm\claude\cli.js" --resume"#),
                vec!["node.exe", r"C:\Users\me\.npm\claude\cli.js", "--resume"]
            );
        }

        #[test]
        fn empty_string() {
            let result: Vec<String> = parse_cmdline("");
            assert!(result.is_empty());
        }

        #[test]
        fn a_doubled_quote_inside_quotes_is_one_quote() {
            assert_eq!(
                parse_cmdline(r#"findstr "say ""hi""" f"#),
                vec!["findstr", r#"say "hi""#, "f"]
            );
        }

        #[test]
        fn empty_arguments_are_kept() {
            assert_eq!(
                parse_cmdline(r#"serve.exe  --token "" 8000 """#),
                vec!["serve.exe", "--token", "", "8000", ""]
            );
        }

        #[test]
        fn single_arg() {
            assert_eq!(parse_cmdline("claude.exe"), vec!["claude.exe"]);
        }

        #[test]
        fn escaped_quote_in_arg() {
            assert_eq!(
                parse_cmdline(r#"app.exe "say \"hello\"""#),
                vec!["app.exe", r#"say "hello""#]
            );
        }

        #[test]
        fn backslashes_before_quote() {
            // 2 backslashes + quote → 1 literal backslash, quote toggles
            assert_eq!(
                parse_cmdline(r#"app.exe "path\\" next"#),
                vec!["app.exe", r"path\", "next"]
            );
        }

        #[test]
        fn backslashes_not_before_quote() {
            // Backslashes not preceding a quote are literal
            assert_eq!(
                parse_cmdline(r"C:\Users\dpk\app.exe"),
                vec![r"C:\Users\dpk\app.exe"]
            );
        }

        #[test]
        fn triple_backslash_before_quote() {
            // 3 backslashes + quote → 1 backslash + literal quote
            assert_eq!(
                parse_cmdline(r#"app.exe "a\\\"b""#),
                vec!["app.exe", r#"a\"b"#]
            );
        }
    }
}
