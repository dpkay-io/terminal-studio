//! Running git, off the UI thread only: with a time limit, never asking
//! anything, and with the reason when it gives no answer.

use std::io::{ErrorKind, Read};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// How long git may take, by what it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Patience {
    /// Reads the state of a repository.
    Read,
    /// Changes the index or a few files.
    Change,
    /// Talks to a server or runs hooks, which may run a whole test suite.
    Long,
}

impl Patience {
    fn limit(self) -> Duration {
        Duration::from_secs(match self {
            Patience::Read | Patience::Change => 30,
            Patience::Long => 60 * 60,
        })
    }
}

/// The most bytes of file names given to one git command: Windows takes
/// 32,767 characters in all.
pub(super) const NAMES_PER_COMMAND: usize = 16 * 1024;

/// `names` in as many parts as it takes to give them to git.
pub(super) fn in_parts<S: AsRef<str>>(names: &[S]) -> impl Iterator<Item = &[S]> {
    let mut rest = names;
    std::iter::from_fn(move || {
        let mut bytes = 0;
        let fitting = rest.iter().take_while(|name| {
            bytes += name.as_ref().len() + 1;
            bytes <= NAMES_PER_COMMAND
        });
        let (now, later) = rest.split_at(fitting.count().max(1).min(rest.len()));
        rest = later;
        (!now.is_empty()).then_some(now)
    })
}

/// How a file is named to a command that takes patterns, where `a*.txt` is
/// every file that starts with an a. Not by git's option for it: hooks would
/// inherit that, and their own patterns match nothing.
pub(super) fn by_name(path: &str) -> String {
    format!(":(literal){path}")
}

const NOT_FOUND: &str = "Git can't be found. Install it, or add it to your PATH.";

/// The first and the longest wait between two looks at whether git is done.
const FIRST_LOOK: Duration = Duration::from_millis(1);
const LONGEST_LOOK: Duration = Duration::from_millis(50);

/// What git prints about the repository around `dir`; `None` when it fails.
pub(super) fn git_output(args: &[&str], dir: &Path) -> Option<String> {
    git_text(args, dir).ok()
}

/// [`git_output`], or why there is none. Bytes that are no text show as such.
pub(super) fn git_text(args: &[&str], dir: &Path) -> Result<String, String> {
    let bytes = git(args, dir, Patience::Read)?;
    Ok(String::from_utf8(bytes)
        .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
}

/// Runs git in `dir`: what it printed, or what it said about why it failed.
/// The files among `args` are named with [`by_name`].
pub(super) fn git(args: &[&str], dir: &Path, patience: Patience) -> Result<Vec<u8>, String> {
    run_git(args, dir, patience, patience.limit())
}

fn run_git(
    args: &[&str],
    dir: &Path,
    patience: Patience,
    limit: Duration,
) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("git");
    cmd.args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("GIT_EDITOR", "true")
        .env("GIT_TERMINAL_PROMPT", "0");
    if patience == Patience::Read {
        // Else a look at the status holds the index against a command the
        // user runs at that moment.
        cmd.env("GIT_OPTIONAL_LOCKS", "0");
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd.spawn().map_err(|e| {
        // A missing folder is reported the same way as a missing program.
        if !dir.is_dir() {
            format!("This folder is gone: {}", dir.display())
        } else if e.kind() == ErrorKind::NotFound {
            NOT_FOUND.to_string()
        } else {
            format!("Git can't be started: {e}")
        }
    })?;
    let stdout = read_apart(child.stdout.take());
    let stderr = read_apart(child.stderr.take());
    let status = wait(&mut child, limit).map_err(|why| {
        log::warn!("git {args:?}: {why}");
        why
    })?;
    let stdout = stdout.join().unwrap_or_default();
    let stderr = stderr.join().unwrap_or_default();
    if status.success() {
        return Ok(stdout);
    }
    // Most of what git says is on stderr; "nothing to commit" is on stdout.
    let said = [stderr, stdout]
        .into_iter()
        .map(|said| String::from_utf8_lossy(&said).into_owned())
        .find(|said| !said.trim().is_empty());
    Err(said.unwrap_or_default())
}

/// Reads a pipe on a thread of its own, so that git never waits for it.
fn read_apart(pipe: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> {
    #[expect(clippy::disallowed_methods, reason = "the caller waits for it")]
    std::thread::spawn(move || {
        let mut read = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut read);
        }
        read
    })
}

fn wait(child: &mut Child, limit: Duration) -> Result<ExitStatus, String> {
    let start = Instant::now();
    let mut pause = FIRST_LOOK;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if start.elapsed() < limit => {
                std::thread::sleep(pause);
                pause = (pause * 2).min(LONGEST_LOOK);
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "Git took longer than {} seconds and was stopped.",
                    limit.as_secs()
                ));
            }
            Err(e) => return Err(format!("Git can't be waited for: {e}")),
        }
    }
}

#[cfg(test)]
/// Whether git did what `args` say.
pub(super) fn git_ok(args: &[&str], dir: &Path) -> bool {
    git(args, dir, Patience::Change).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_git_prints_is_the_answer() {
        let repo = tempfile::tempdir().unwrap();
        assert!(git_ok(&["init", "-q", "-b", "trunk"], repo.path()));
        let branch = git_output(&["symbolic-ref", "--short", "HEAD"], repo.path());
        assert_eq!(branch.as_deref(), Some("trunk\n"));
    }

    #[test]
    fn a_failure_has_gits_own_words() {
        let nowhere = tempfile::tempdir().unwrap();
        let args = ["rev-parse", "--verify", "nothing-like-this"];
        assert_eq!(git_output(&args, nowhere.path()), None);
        let why = git_text(&args, nowhere.path()).unwrap_err();
        assert!(!why.trim().is_empty());
    }

    #[test]
    fn a_folder_that_is_gone_is_said_to_be() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("gone");
        let why = git_text(&["status"], &gone).unwrap_err();
        assert!(why.starts_with("This folder is gone"), "{why}");
    }

    #[test]
    fn a_command_past_its_limit_is_stopped_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        // Runs for as long as it is let.
        let args = ["-c", "alias.wait=!sleep 30", "wait"];
        let start = Instant::now();
        let limit = Duration::from_secs(1);
        let why = run_git(&args, dir.path(), Patience::Read, limit).unwrap_err();
        assert_eq!(why, "Git took longer than 1 seconds and was stopped.");
        assert!(start.elapsed() < Duration::from_secs(20));
    }
}
