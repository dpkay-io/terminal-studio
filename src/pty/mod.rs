pub(crate) mod bash_locator;
#[cfg(target_os = "windows")]
mod console_job;
pub mod foreground;
pub mod foreground_worker;
pub mod hangup;
#[cfg(target_os = "macos")]
mod macos_args;
#[cfg(any(target_os = "windows", test))]
mod process_tree;
pub mod reader;
pub mod shell_integration;

use crate::util::StartThread;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;

use egui::Context;
use parking_lot::RwLock;
use portable_pty::{native_pty_system, CommandBuilder, PtySize};

use crate::terminal::Session;

fn home_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var("USERPROFILE").ok().map(PathBuf::from)
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::env::var("HOME").ok().map(PathBuf::from)
    }
}

// ── Shell kind ────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub enum ShellKind {
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    PowerShell, // powershell.exe — Windows
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    Pwsh, // pwsh.exe — Windows (PowerShell Core)
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    Cmd, // cmd.exe — Windows
    Bash, // bash (Windows: Git Bash first, see `bash_locator`)
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    Wsl, // wsl.exe — Windows Subsystem for Linux
    #[cfg_attr(target_os = "windows", allow(dead_code))]
    Zsh, // zsh — Unix
    #[cfg_attr(target_os = "windows", allow(dead_code))]
    Fish, // fish — Unix
    #[cfg_attr(target_os = "windows", allow(dead_code))]
    Sh, // sh — Unix
}

impl ShellKind {
    pub fn display_name(&self) -> &str {
        match self {
            ShellKind::PowerShell => "PowerShell",
            ShellKind::Pwsh => "PowerShell Core (pwsh)",
            ShellKind::Cmd => "Command Prompt",
            ShellKind::Bash => "Bash",
            ShellKind::Wsl => "WSL",
            ShellKind::Zsh => "Zsh",
            ShellKind::Fish => "Fish",
            ShellKind::Sh => "Sh",
        }
    }

    pub fn name(&self) -> &str {
        match self {
            ShellKind::PowerShell => "powershell",
            ShellKind::Pwsh => "pwsh",
            ShellKind::Cmd => "cmd",
            ShellKind::Bash => "bash",
            ShellKind::Wsl => "wsl",
            ShellKind::Zsh => "zsh",
            ShellKind::Fish => "fish",
            ShellKind::Sh => "sh",
        }
    }

    pub fn from_name(name: &str) -> Self {
        match name {
            "powershell" => ShellKind::PowerShell,
            "pwsh" => ShellKind::Pwsh,
            "cmd" => ShellKind::Cmd,
            "bash" => ShellKind::Bash,
            "wsl" => ShellKind::Wsl,
            "zsh" => ShellKind::Zsh,
            "fish" => ShellKind::Fish,
            "sh" => ShellKind::Sh,
            _ => default_shell(),
        }
    }

    fn executable(&self) -> &str {
        match self {
            ShellKind::PowerShell => "powershell.exe",
            ShellKind::Pwsh => {
                if cfg!(target_os = "windows") {
                    "pwsh.exe"
                } else {
                    "pwsh"
                }
            }
            ShellKind::Cmd => "cmd.exe",
            ShellKind::Bash => "bash",
            ShellKind::Wsl => "wsl.exe",
            ShellKind::Zsh => "zsh",
            ShellKind::Fish => "fish",
            ShellKind::Sh => "sh",
        }
    }
}

fn find_in_path(name: &str) -> bool {
    #[cfg(not(target_os = "windows"))]
    {
        // Fast check: shells are almost always in /usr/bin or /bin.
        for dir in &["/usr/bin", "/bin", "/usr/local/bin"] {
            if std::path::Path::new(dir).join(name).exists() {
                return true;
            }
        }
    }
    let sep = if cfg!(target_os = "windows") {
        ';'
    } else {
        ':'
    };
    std::env::var("PATH").is_ok_and(|path_var| {
        path_var
            .split(sep)
            .any(|dir| std::path::Path::new(dir).join(name).exists())
    })
}

/// Returns the shells available on this system, in display order.
#[cfg(target_os = "windows")]
pub fn available_shells() -> Vec<ShellKind> {
    // Git Bash and WSL are looked for on the whole machine, not on PATH.
    #[cfg(feature = "testkit")]
    if crate::app::testkit::is_running() {
        return vec![
            ShellKind::PowerShell,
            ShellKind::Pwsh,
            ShellKind::Cmd,
            ShellKind::Bash,
        ];
    }
    let mut shells = vec![ShellKind::PowerShell]; // always present on Windows
    if find_in_path("pwsh.exe") {
        shells.push(ShellKind::Pwsh);
    }
    shells.push(ShellKind::Cmd); // always present on Windows

    // A bash that runs on Windows (Git Bash first); the WSL launcher's
    // bash.exe is WSL's, listed as WSL when a distro is there to open.
    if bash_locator::windows_sys_probe::bash().is_some_and(|b| b.is_windows_bash()) {
        shells.push(ShellKind::Bash);
    }
    if find_in_path("wsl.exe") && bash_locator::windows_sys_probe::wsl_has_distro() {
        shells.push(ShellKind::Wsl);
    }
    shells
}

#[cfg(not(target_os = "windows"))]
pub fn available_shells() -> Vec<ShellKind> {
    [
        ("bash", ShellKind::Bash),
        ("zsh", ShellKind::Zsh),
        ("fish", ShellKind::Fish),
        ("sh", ShellKind::Sh),
    ]
    .into_iter()
    .filter(|(name, _)| find_in_path(name))
    .map(|(_, kind)| kind)
    .collect()
}

/// Returns the most appropriate default shell for this system.
#[cfg(target_os = "windows")]
pub fn default_shell() -> ShellKind {
    ShellKind::PowerShell
}

#[cfg(not(target_os = "windows"))]
pub fn default_shell() -> ShellKind {
    if let Ok(shell) = std::env::var("SHELL") {
        let name = std::path::Path::new(&shell)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        match name {
            "bash" => return ShellKind::Bash,
            "zsh" => return ShellKind::Zsh,
            "fish" => return ShellKind::Fish,
            "sh" => return ShellKind::Sh,
            _ => {}
        }
    }
    if find_in_path("bash") {
        ShellKind::Bash
    } else {
        ShellKind::Sh
    }
}

/// Unix bash / sh: PROMPT_COMMAND runs before every prompt and reports the
/// folder (OSC 7).
fn posix_shell_command(exe: &str) -> CommandBuilder {
    let mut cmd = CommandBuilder::new(exe);
    cmd.env(
        PROMPT_COMMAND,
        r#"printf '\e]7;file://%s%s\a' "$HOSTNAME" "$PWD""#,
    );
    cmd
}

/// A Windows bash (Git Bash, MSYS2, Cygwin) at `exe`: a login shell kept in
/// its start folder, reporting Windows paths (`bash_locator`).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn msys_bash_command(exe: &std::path::Path) -> CommandBuilder {
    let mut cmd = CommandBuilder::new(exe);
    cmd.args(bash_locator::MSYS_ARGS);
    let (key, value) = bash_locator::CHERE_INVOKING;
    cmd.env(key, value);
    cmd.env(PROMPT_COMMAND, bash_locator::MSYS_OSC7_PROMPT_COMMAND);
    cmd
}

const PROMPT_COMMAND: &str = "PROMPT_COMMAND";

// ── Type alias ────────────────────────────────────────────────────────────────

type SpawnResult = (
    u32,
    Arc<RwLock<Session>>,
    Box<dyn portable_pty::MasterPty + Send>,
    mpsc::SyncSender<Vec<u8>>,
    u32,
    Arc<AtomicBool>,
    Arc<AtomicBool>, // is_active: true when this session is the focused pane
    usize,           // injected scrollback history lines (0 if none)
    hangup::ShellHangup,
);

pub struct SessionManager {
    ctx: Context,
    next_id: u32,
}

impl SessionManager {
    pub fn new(ctx: Context) -> Self {
        SessionManager { ctx, next_id: 1 }
    }

    /// Spawn a new shell session. Returns (session_id, Arc<RwLock<Session>>, master, writer, shell_pid, alive).
    ///
    /// If `pre_inject` is Some, the ANSI bytes are fed into the terminal's VTE
    /// processor BEFORE the PTY reader thread starts. This allows restoring
    /// scrollback history without racing against incoming shell output.
    #[expect(clippy::too_many_lines, reason = "restructure: Task 29")]
    pub fn spawn(
        &mut self,
        cols: u16,
        rows: u16,
        cwd: Option<std::path::PathBuf>,
        shell: &ShellKind,
        scrollback_lines: usize,
        pre_inject: Option<&[u8]>,
    ) -> anyhow::Result<SpawnResult> {
        let id = self.next_id;
        self.next_id += 1;

        // ConPTY rejects zero dimensions with E_INVALIDARG. Pane `last_size`
        // is initialized to (0, 0) as a "needs layout" sentinel, and several
        // call sites can forward that here before the first frame resizes
        // the pane. Fall back to standard 80x24 — the resize debounce will
        // bring it to the real geometry on the next layout pass.
        let cols = if cols == 0 { 80 } else { cols };
        let rows = if rows == 0 { 24 } else { rows };

        let pty_system = native_pty_system();
        let pty_pair = pty_system.openpty(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })?;

        let mut cmd = self.build_command(shell);
        // On Windows the shell is looked for on the PATH in the registry, not
        // this process's, so the test shell has to be named in full.
        #[cfg(all(feature = "testkit", target_os = "windows"))]
        crate::app::testkit::use_test_shell(cmd.get_argv_mut(), shell.name());
        cmd.env("TERM", "xterm-256color");
        // The folder of WSL's shells may be one of Linux's.
        let gone = cwd
            .as_deref()
            .filter(|dir| *shell != ShellKind::Wsl && crate::util::is_missing(dir))
            .map(std::path::Path::to_path_buf);
        let effective_cwd = cwd.filter(|_| gone.is_none()).or_else(home_dir);
        if let Some(ref dir) = effective_cwd {
            cmd.cwd(dir);
        }

        let mut child = pty_pair.slave.spawn_command(cmd)?;
        let shell_pid = child.process_id().unwrap_or(u32::MAX);
        let hangup = hangup::ShellHangup::new(child.clone_killer());

        let reader = pty_pair.master.try_clone_reader()?;

        // Create PTY writer channel (256 slots to avoid dropping PtyWrite responses)
        let (pty_tx, pty_rx) = mpsc::sync_channel::<Vec<u8>>(256);

        let alive = Arc::new(AtomicBool::new(true));

        // Spawn PTY writer thread
        let mut pty_writer = pty_pair.master.take_writer()?;
        let alive_for_writer = Arc::clone(&alive);
        thread::Builder::new()
            .name(format!("pty-writer-{}", id))
            .spawn_worker(move || {
                use std::io::Write;
                while let Ok(data) = pty_rx.recv() {
                    if pty_writer.write_all(&data).is_err() {
                        break;
                    }
                    let _ = pty_writer.flush();
                }
                alive_for_writer.store(false, std::sync::atomic::Ordering::Release);
            })?;

        // Create session with the context and pty_tx
        let session = Arc::new(RwLock::new(Session::new(
            id,
            cols,
            rows,
            effective_cwd,
            self.ctx.clone(),
            pty_tx.clone(),
            scrollback_lines,
        )));

        // Inject scrollback content before the reader thread starts reading,
        // so restored history doesn't race with incoming shell output.
        let mut injected_history_lines = 0usize;
        if let Some(ansi_bytes) = pre_inject {
            if !ansi_bytes.is_empty() {
                let mut s = session.write();
                injected_history_lines =
                    crate::app::scrollback_inject::inject_scrollback(&mut s.term, ansi_bytes);
                s.mark_content_changed();
            }
        }
        if let Some(gone) = gone {
            let mut s = session.write();
            crate::app::scrollback_inject::inject_notice(
                &mut s.term,
                &format!("{} no longer exists", gone.display()),
            );
            if injected_history_lines > 0 {
                injected_history_lines += 1;
            }
            s.mark_content_changed();
        }

        #[cfg(feature = "testkit")]
        crate::app::testkit::session_starts(id, &session.read());

        let alive_for_thread = Arc::clone(&alive);

        let is_active = Arc::new(AtomicBool::new(false));
        let is_active_for_thread = Arc::clone(&is_active);

        // Spawn the dedicated reader thread.
        // Wrap in catch_unwind so a panic sets `alive = false` instead of
        // silently leaving the session looking alive but receiving no data.
        let session_clone = Arc::clone(&session);
        let ctx_clone = self.ctx.clone();
        let alive_for_panic = Arc::clone(&alive);
        thread::Builder::new()
            .name(format!("pty-reader-{}", id))
            .spawn_worker(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    reader::reader_thread(
                        reader,
                        session_clone,
                        ctx_clone,
                        alive_for_thread,
                        is_active_for_thread,
                    )
                }));
                if let Err(e) = result {
                    let msg = if let Some(s) = e.downcast_ref::<&str>() {
                        s.to_string()
                    } else if let Some(s) = e.downcast_ref::<String>() {
                        s.clone()
                    } else {
                        "unknown panic".to_string()
                    };
                    log::error!("pty-reader-{id} panicked: {msg}");
                    alive_for_panic.store(false, std::sync::atomic::Ordering::SeqCst);
                }
            })?;

        // Spawn reaper thread: waits for the child process to exit, then
        // signals alive=false and requests a repaint. On Windows ConPTY the
        // reader may block indefinitely after the shell exits because the
        // pipe stays open, so this is the primary exit-detection path.
        let alive_for_reaper = Arc::clone(&alive);
        let ctx_for_reaper = self.ctx.clone();
        let hangup_for_reaper = hangup.clone();
        thread::Builder::new()
            .name(format!("pty-reaper-{}", id))
            .spawn_worker(move || {
                // Here, as it takes a moment and must not hold up the UI.
                #[cfg(target_os = "windows")]
                console_job::end_console_after(shell_pid);
                let _ = child.wait();
                hangup_for_reaper.disarm();
                #[cfg(feature = "testkit")]
                let _turn = crate::app::testkit::turn("a shell's end");
                alive_for_reaper.store(false, std::sync::atomic::Ordering::SeqCst);
                ctx_for_reaper.request_repaint();
                log::info!("Session {id} shell process exited");
            })?;

        Ok((
            id,
            session,
            pty_pair.master,
            pty_tx,
            shell_pid,
            alive,
            is_active,
            injected_history_lines,
            hangup,
        ))
    }

    #[allow(clippy::borrowed_box)]
    pub fn resize(master: &Box<dyn portable_pty::MasterPty + Send>, cols: u16, rows: u16) {
        let _ = master.resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        });
    }

    fn build_command(&self, shell: &ShellKind) -> CommandBuilder {
        match shell {
            ShellKind::PowerShell | ShellKind::Pwsh => {
                let mut cmd = CommandBuilder::new(shell.executable());
                // -NoExit keeps the shell alive; the prompt function emits OSC 7 CWD
                // notifications so the sidebar can track the working directory.
                cmd.args([
                    "-NoExit",
                    "-Command",
                    concat!(
                        "function prompt {",
                        r#"  "$([char]27)]7;file:///$($PWD.Path.Replace('\','/'))`a" +"#,
                        r#"  "PS $($PWD.Path)> ""#,
                        "}"
                    ),
                ]);
                cmd
            }
            ShellKind::Cmd => CommandBuilder::new("cmd.exe"),
            #[cfg(target_os = "windows")]
            ShellKind::Bash => match bash_locator::windows_sys_probe::bash() {
                Some(found) if found.is_windows_bash() => msys_bash_command(&found.path),
                // Linux through the WSL launcher: Windows' environment
                // (the prompt hook) does not reach it.
                Some(found) => CommandBuilder::new(&found.path),
                None => posix_shell_command(shell.executable()),
            },
            #[cfg(not(target_os = "windows"))]
            ShellKind::Bash => posix_shell_command(shell.executable()),
            ShellKind::Sh => posix_shell_command(shell.executable()),
            // Opens the default distro in the start folder (as /mnt/c/...).
            ShellKind::Wsl => CommandBuilder::new(shell.executable()),
            ShellKind::Zsh => {
                let mut cmd = CommandBuilder::new("zsh");
                if let Some(zdotdir) = shell_integration::ensure_zsh_integration() {
                    let orig = std::env::var("ZDOTDIR").unwrap_or_default();
                    cmd.env("_TS_ORIG_ZDOTDIR", orig);
                    cmd.env("ZDOTDIR", zdotdir);
                }
                cmd
            }
            ShellKind::Fish => {
                let mut cmd = CommandBuilder::new("fish");
                cmd.args([
                    "--init-command",
                    r"function __ts_osc7 --on-event fish_prompt; printf '\e]7;file://%s%s\a' $hostname $PWD; end",
                ]);
                cmd
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_SHELLS: [ShellKind; 8] = [
        ShellKind::PowerShell,
        ShellKind::Pwsh,
        ShellKind::Cmd,
        ShellKind::Bash,
        ShellKind::Wsl,
        ShellKind::Zsh,
        ShellKind::Fish,
        ShellKind::Sh,
    ];

    #[test]
    fn every_shell_name_round_trips() {
        for shell in &ALL_SHELLS {
            assert_eq!(&ShellKind::from_name(shell.name()), shell);
        }
    }

    /// Git Bash as its own shortcut starts it, kept in the start folder,
    /// reporting Windows paths.
    #[test]
    fn a_windows_bash_is_a_login_shell_in_its_start_folder() {
        let exe = std::path::Path::new("/Program Files/Git/bin/bash.exe");
        let cmd = msys_bash_command(exe);
        let argv: Vec<_> = cmd.get_argv().iter().map(|a| a.to_string_lossy()).collect();
        assert_eq!(argv, [exe.to_string_lossy(), "--login".into(), "-i".into()]);
        assert_eq!(
            cmd.get_env("CHERE_INVOKING").and_then(|v| v.to_str()),
            Some("1")
        );
        assert_eq!(
            cmd.get_env(PROMPT_COMMAND).and_then(|v| v.to_str()),
            Some(bash_locator::MSYS_OSC7_PROMPT_COMMAND)
        );
    }

    #[test]
    fn a_unix_bash_reports_its_folder_with_the_host() {
        let cmd = posix_shell_command("bash");
        let hook = cmd
            .get_env(PROMPT_COMMAND)
            .and_then(|v| v.to_str())
            .unwrap();
        assert!(
            hook.contains("$HOSTNAME") && hook.contains("$PWD"),
            "{hook}"
        );
        assert_eq!(cmd.get_env("CHERE_INVOKING"), None);
    }

    #[test]
    fn test_display_name_all_variants() {
        assert_eq!(ShellKind::PowerShell.display_name(), "PowerShell");
        assert_eq!(ShellKind::Pwsh.display_name(), "PowerShell Core (pwsh)");
        assert_eq!(ShellKind::Cmd.display_name(), "Command Prompt");
        assert_eq!(ShellKind::Bash.display_name(), "Bash");
        assert_eq!(ShellKind::Wsl.display_name(), "WSL");
        assert_eq!(ShellKind::Zsh.display_name(), "Zsh");
        assert_eq!(ShellKind::Fish.display_name(), "Fish");
        assert_eq!(ShellKind::Sh.display_name(), "Sh");
    }

    #[test]
    fn test_executable_all_variants() {
        assert_eq!(ShellKind::PowerShell.executable(), "powershell.exe");
        if cfg!(target_os = "windows") {
            assert_eq!(ShellKind::Pwsh.executable(), "pwsh.exe");
        } else {
            assert_eq!(ShellKind::Pwsh.executable(), "pwsh");
        }
        assert_eq!(ShellKind::Cmd.executable(), "cmd.exe");
        assert_eq!(ShellKind::Bash.executable(), "bash");
        assert_eq!(ShellKind::Wsl.executable(), "wsl.exe");
        assert_eq!(ShellKind::Zsh.executable(), "zsh");
        assert_eq!(ShellKind::Fish.executable(), "fish");
        assert_eq!(ShellKind::Sh.executable(), "sh");
    }

    #[test]
    fn test_display_name_not_empty() {
        for variant in &ALL_SHELLS {
            assert!(
                !variant.display_name().is_empty(),
                "{:?} has empty display_name",
                variant
            );
        }
    }

    #[test]
    fn test_default_shell_returns_known_variant() {
        let shell = default_shell();
        assert!(
            ALL_SHELLS.contains(&shell),
            "default_shell() returned unknown variant: {:?}",
            shell
        );
    }

    #[test]
    fn test_available_shells_not_empty() {
        let shells = available_shells();
        assert!(
            !shells.is_empty(),
            "available_shells() should return at least one shell"
        );
    }

    #[test]
    fn test_available_shells_no_duplicates() {
        let shells = available_shells();
        for (i, a) in shells.iter().enumerate() {
            for (j, b) in shells.iter().enumerate() {
                if i != j {
                    assert_ne!(a, b, "duplicate shell found at indices {} and {}", i, j);
                }
            }
        }
    }

    #[test]
    fn test_shellkind_clone_eq() {
        let a = ShellKind::Bash;
        let b = a.clone();
        assert_eq!(a, b);

        let c = ShellKind::Zsh;
        assert_ne!(a, c);
    }

    #[test]
    fn test_find_in_path_nonexistent() {
        assert!(
            !find_in_path("__this_shell_does_not_exist_xyz_42__"),
            "find_in_path should return false for a non-existent executable"
        );
    }
}
