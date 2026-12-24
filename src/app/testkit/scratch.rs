//! The folder a scenario lives in. Everything the app reads or writes is
//! under it, so the config folder of the person running the tests, and a
//! Terminal Studio they have open, are out of reach.
//!
//! The parent process makes it and holds its lock while the scenario runs
//! ([`Scratch::prepare`]); the scenario's process refuses to start anywhere
//! else ([`verify`]).

use std::ffi::OsString;
use std::fs::File;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::time::Duration;

/// In every folder made here. One without it is never deleted.
const MARKER: &str = ".made-by-terminal-studio-scenarios";

/// The variables that lead the app, git or a library to somebody's files.
/// Each names a folder inside the scratch folder.
const FOLDER_VARS: [(&str, &str); 11] = [
    ("HOME", "home"),
    ("USERPROFILE", "home"),
    ("XDG_CONFIG_HOME", CONFIG),
    ("APPDATA", CONFIG),
    ("LOCALAPPDATA", "local"),
    ("XDG_DATA_HOME", "local"),
    ("XDG_STATE_HOME", "local"),
    ("XDG_CACHE_HOME", "local"),
    ("TMPDIR", "tmp"),
    ("TEMP", "tmp"),
    ("TMP", "tmp"),
];
const CONFIG: &str = "config";
const BIN: &str = "bin";
const WORK: &str = "work";
const GIT_CONFIG: &str = "gitconfig";

/// Passed on from the parent when set: what Windows needs to start a
/// program at all, where coverage data goes, and backtraces.
const PASSED_ON: [&str; 11] = [
    "SystemRoot",
    "SystemDrive",
    "windir",
    "ComSpec",
    "PATHEXT",
    "ProgramData",
    "ProgramFiles",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "LLVM_PROFILE_FILE",
    "RUST_BACKTRACE",
];

/// Nothing listens there, so a request that should not happen fails at once
/// instead of reaching the network.
const NO_NETWORK: &str = "http://127.0.0.1:9";

const GIT_DATE: &str = "2026-01-02T03:04:05+00:00";
const GIT_CONFIG_TEXT: &str = "\
[user]
\tname = Test Person
\temail = test@example.invalid
[init]
\tdefaultBranch = main
[core]
\tautocrlf = false
[commit]
\tgpgsign = false
[gc]
\tauto = 0
[maintenance]
\tauto = false
";

/// The shells the app can open here, each played by the test program.
pub(super) const SHELLS: &[&str] = if cfg!(target_os = "windows") {
    &["powershell", "pwsh", "cmd", "bash"]
} else {
    &["zsh", "bash", "fish", "sh"]
};
const DEFAULT_SHELL: &str = "zsh";

/// A scenario's folder and the lock on it, held until this is dropped.
pub(super) struct Scratch {
    dir: PathBuf,
    _lock: File,
}

impl Scratch {
    /// An empty folder for the scenario called `name`, with `program` as
    /// every shell. Waits while another run (of another checkout) uses it.
    pub(super) fn prepare(name: &str, program: &Path) -> std::io::Result<Scratch> {
        let root = root()?;
        std::fs::create_dir_all(&root)?;
        let lock = File::create(root.join(format!("{name}.lock")))?;
        lock.lock()?;

        let dir = root.join(name);
        remove_own(&dir)?;
        std::fs::create_dir(&dir)?;
        std::fs::write(dir.join(MARKER), "")?;
        for (_, folder) in FOLDER_VARS {
            std::fs::create_dir_all(dir.join(folder))?;
        }
        std::fs::create_dir(dir.join(WORK))?;
        std::fs::create_dir(dir.join(BIN))?;
        std::fs::write(dir.join(GIT_CONFIG), GIT_CONFIG_TEXT)?;
        for shell in SHELLS {
            place_program(program, &program_in(&dir, shell), &root)?;
        }
        Ok(Scratch { dir, _lock: lock })
    }

    /// Deletes the folder: nothing went wrong that is worth a look.
    pub(super) fn remove(self) -> std::io::Result<()> {
        remove_own(&self.dir)
    }

    pub(super) fn dir(&self) -> &Path {
        &self.dir
    }

    /// The scenario process's whole environment.
    pub(super) fn env(&self) -> Vec<(OsString, OsString)> {
        let mut env: Vec<(OsString, OsString)> = PASSED_ON
            .iter()
            .filter_map(|name| Some((OsString::from(name), std::env::var_os(name)?)))
            .collect();
        let mut set = |name: &str, value: OsString| env.push((name.into(), value));
        for (name, folder) in FOLDER_VARS {
            set(name, self.dir.join(folder).into());
        }
        set("PATH", self.path_var());
        set("SHELL", program_in(&self.dir, DEFAULT_SHELL).into());
        set("GIT_CONFIG_GLOBAL", self.dir.join(GIT_CONFIG).into());
        for (name, value) in [
            ("GIT_CONFIG_NOSYSTEM", "1"),
            ("GIT_AUTHOR_DATE", GIT_DATE),
            ("GIT_COMMITTER_DATE", GIT_DATE),
            ("LANG", "C.UTF-8"),
            ("TZ", "UTC"),
            ("HTTP_PROXY", NO_NETWORK),
            ("HTTPS_PROXY", NO_NETWORK),
            ("http_proxy", NO_NETWORK),
            ("https_proxy", NO_NETWORK),
        ] {
            set(name, value.into());
        }
        env
    }

    /// The test shells first, then where git is, then the system's folders.
    fn path_var(&self) -> OsString {
        let system: Vec<PathBuf> = if cfg!(target_os = "windows") {
            std::env::var_os("SystemRoot")
                .map(PathBuf::from)
                .map(|windows| vec![windows.join("System32"), windows])
                .unwrap_or_default()
        } else {
            ["/usr/bin", "/bin", "/usr/sbin", "/sbin"]
                .map(PathBuf::from)
                .to_vec()
        };
        let folders = std::iter::once(self.dir.join(BIN))
            .chain(git_folder())
            .chain(system);
        std::env::join_paths(folders).unwrap_or_default()
    }
}

/// The folder every scenario's folder is in. In its resolved form (macOS'
/// `/tmp` is a link), since the app resolves some of the paths it shows.
fn root() -> std::io::Result<PathBuf> {
    let parent = if cfg!(target_os = "windows") {
        PathBuf::from("C:\\")
    } else {
        Path::new("/tmp").canonicalize()?
    };
    Ok(parent.join("ts-scenarios"))
}

/// Deletes `dir` if it was made here; an error if it is somebody else's.
fn remove_own(dir: &Path) -> std::io::Result<()> {
    let mut entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    // Empty: a run was stopped before it could leave its marker.
    if !dir.join(MARKER).is_file() && entries.next().is_some() {
        return Err(std::io::Error::other(format!(
            "{} was not made by the scenario tests; move it away first",
            dir.display()
        )));
    }
    delete(dir)
}

#[cfg(not(target_os = "windows"))]
fn delete(dir: &Path) -> std::io::Result<()> {
    std::fs::remove_dir_all(dir)
}

/// Windows keeps a program's file until it has ended, and the scenario's
/// shells end a moment after the scenario.
#[cfg(target_os = "windows")]
fn delete(dir: &Path) -> std::io::Result<()> {
    const PATIENCE: Duration = Duration::from_secs(20);
    const LOOK_AGAIN: Duration = Duration::from_millis(20);
    let give_up = std::time::Instant::now() + PATIENCE;
    loop {
        match std::fs::remove_dir_all(dir) {
            Err(_) if dir.exists() && std::time::Instant::now() < give_up => {
                std::thread::sleep(LOOK_AGAIN);
            }
            result => return result,
        }
    }
}

fn git_folder() -> Option<PathBuf> {
    let git = if cfg!(target_os = "windows") {
        "git.exe"
    } else {
        "git"
    };
    std::env::split_paths(&std::env::var_os("PATH")?).find(|dir| dir.join(git).is_file())
}

fn program_in(scratch: &Path, shell: &str) -> PathBuf {
    let name = format!("{shell}{}", std::env::consts::EXE_SUFFIX);
    scratch.join(BIN).join(name)
}

/// The program playing `shell` for this scenario process.
#[cfg(target_os = "windows")]
pub(super) fn shell_program(shell: &str) -> PathBuf {
    program_in(&dir_from_env().unwrap_or_default(), shell)
}

/// Puts `program` at `target` under another name. By a symbolic link: a hard
/// link changes the program's own file, and while another scenario did that,
/// macOS now and then held back a shell that had just started, for good.
#[cfg(unix)]
fn place_program(program: &Path, target: &Path, _root: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(program, target)
}

/// Copies left by other builds are deleted once this old.
#[cfg(windows)]
const OLD_COPY: Duration = Duration::from_secs(24 * 60 * 60);

/// Puts `program` at `target` without copying it when it can: it is over
/// 100 MB, and each scenario needs it under several names. A hard link only
/// works on the same drive; for others one copy per build is kept in `root`.
/// (Symbolic links need rights most accounts lack.)
#[cfg(windows)]
fn place_program(program: &Path, target: &Path, root: &Path) -> std::io::Result<()> {
    if std::fs::hard_link(program, target).is_ok() {
        return Ok(());
    }
    let copies = root.join("programs");
    std::fs::create_dir_all(&copies)?;
    let meta = program.metadata()?;
    let made = meta
        .modified()?
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let copy = copies.join(format!("{}-{}", meta.len(), made.as_nanos()));
    if !copy.is_file() {
        remove_old_copies(&copies);
        // Renamed into place whole: other scenarios are looking for it.
        let unfinished = tempfile_name(&copies);
        std::fs::copy(program, &unfinished)?;
        if std::fs::rename(&unfinished, &copy).is_err() && !copy.is_file() {
            return Err(std::io::Error::other("could not put the copy in place"));
        }
    }
    std::fs::hard_link(&copy, target).or_else(|_| std::fs::copy(&copy, target).map(|_| ()))
}

#[cfg(windows)]
fn tempfile_name(dir: &Path) -> PathBuf {
    let thread = format!("{:?}", std::thread::current().id());
    let thread: String = thread.chars().filter(char::is_ascii_digit).collect();
    dir.join(format!("unfinished-{}-{thread}", std::process::id()))
}

#[cfg(windows)]
fn remove_old_copies(copies: &Path) {
    for entry in std::fs::read_dir(copies).into_iter().flatten().flatten() {
        let age = entry
            .metadata()
            .and_then(|m| m.modified())
            .map(|made| made.elapsed().unwrap_or_default());
        if age.is_ok_and(|age| age > OLD_COPY) {
            std::fs::remove_file(entry.path()).ok();
        }
    }
}

/// The places a scenario works with, inside its scratch folder.
pub(super) struct Places {
    pub(super) scratch: PathBuf,
}

impl Places {
    /// The app's own data folder.
    pub(super) fn data(&self) -> PathBuf {
        self.scratch.join(CONFIG).join("terminal-studio")
    }

    /// Where a scenario keeps the folders and files it opens.
    pub(super) fn work(&self) -> PathBuf {
        self.scratch.join(WORK)
    }

    /// The test program under its shells' names.
    pub(super) fn programs(&self) -> PathBuf {
        self.scratch.join(BIN)
    }
}

/// This scenario's folder of programs.
#[cfg(windows)]
pub(super) fn programs_from_env() -> Option<PathBuf> {
    dir_from_env().map(|scratch| scratch.join(BIN))
}

/// `HOME` is `<scratch>/home`.
fn dir_from_env() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    home.parent().map(Path::to_path_buf)
}

/// Checks that this process can only reach its own scratch folder.
pub(super) fn verify() -> Result<Places, String> {
    let scratch = dir_from_env().ok_or("HOME is not set")?;
    let root = root().map_err(|e| format!("no scratch root: {e}"))?;
    let data_dir = crate::util::data_dir();
    verify_in(&root, &scratch, data_dir, |name| std::env::var_os(name))?;
    Ok(Places { scratch })
}

fn verify_in(
    root: &Path,
    scratch: &Path,
    data_dir: Option<PathBuf>,
    var: impl Fn(&str) -> Option<OsString>,
) -> Result<(), String> {
    if scratch.parent() != Some(root) || !scratch.join(MARKER).is_file() {
        return Err(format!("{} is not a scratch folder", scratch.display()));
    }
    for (name, _) in FOLDER_VARS {
        let value = var(name).ok_or(format!("{name} is not set"))?;
        // Resolved, so a link can't lead out of the folder either.
        let resolved = resolve(Path::new(&value)).map_err(|e| format!("{name}: {e}"))?;
        if !resolved.starts_with(scratch) {
            return Err(format!("{name} is outside the scratch folder: {value:?}"));
        }
    }
    let data_dir = data_dir.ok_or("the app has no data folder")?;
    let parent = data_dir.parent().ok_or("the data folder has no parent")?;
    let resolved = resolve(parent).map_err(|e| format!("data folder: {e}"))?;
    if !resolved.starts_with(scratch) {
        return Err(format!(
            "the app's data folder is outside the scratch folder: {}",
            data_dir.display()
        ));
    }
    Ok(())
}

/// `path` with links resolved, in the form `root` has.
fn resolve(path: &Path) -> std::io::Result<PathBuf> {
    let resolved = path.canonicalize()?;
    // Windows' own long form, which no other path here has.
    let plain = resolved
        .to_str()
        .and_then(|p| p.strip_prefix(r"\\?\"))
        .map(PathBuf::from);
    Ok(plain.unwrap_or(resolved))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch folder as `prepare` leaves it, in a root of its own.
    fn made_in(root: &Path) -> PathBuf {
        let scratch = root.join("one");
        for (_, folder) in FOLDER_VARS {
            std::fs::create_dir_all(scratch.join(folder)).unwrap();
        }
        std::fs::write(scratch.join(MARKER), "").unwrap();
        scratch
    }

    #[test]
    fn refuses_to_start_outside_its_scratch_folder() {
        let temp = tempfile::tempdir().unwrap();
        let root = resolve(temp.path()).unwrap();
        let scratch = made_in(&root);
        let outside = root.join("somebody");
        std::fs::create_dir(&outside).unwrap();
        let inside = |name: &str| {
            let (_, folder) = FOLDER_VARS.iter().find(|(n, _)| *n == name)?;
            Some(OsString::from(scratch.join(folder)))
        };
        let data = || Some(scratch.join(CONFIG).join("terminal-studio"));

        assert_eq!(verify_in(&root, &scratch, data(), inside), Ok(()));

        for (wrong, _) in FOLDER_VARS {
            let elsewhere = |name: &str| {
                if name == wrong {
                    Some(outside.clone().into())
                } else {
                    inside(name)
                }
            };
            let refused = verify_in(&root, &scratch, data(), elsewhere).unwrap_err();
            assert!(refused.contains(wrong), "{refused}");
            let unset = |name: &str| (name != wrong).then(|| inside(name)).flatten();
            assert!(verify_in(&root, &scratch, data(), unset).is_err());
        }

        let real_config = Some(outside.join("terminal-studio"));
        assert!(verify_in(&root, &scratch, real_config, inside).is_err());
        assert!(verify_in(&root, &scratch, None, inside).is_err());
        assert!(verify_in(&root, &outside, data(), inside).is_err());
        assert!(verify_in(&outside, &scratch, data(), inside).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_scratch_folder_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let root = resolve(temp.path()).unwrap();
        let scratch = made_in(&root);
        let outside = root.join("somebody");
        std::fs::create_dir(&outside).unwrap();
        let link = scratch.join("link");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        let data = Some(scratch.join(CONFIG).join("terminal-studio"));
        let through_link = |_: &str| Some(link.clone().into());
        assert!(verify_in(&root, &scratch, data, through_link).is_err());
    }

    #[test]
    fn only_folders_made_here_are_deleted() {
        let temp = tempfile::tempdir().unwrap();
        let somebodys = temp.path().join("somebodys");
        std::fs::create_dir(&somebodys).unwrap();
        std::fs::write(somebodys.join("work.txt"), "mine").unwrap();
        assert!(remove_own(&somebodys).is_err());
        assert!(somebodys.join("work.txt").is_file());

        let ours = made_in(temp.path());
        remove_own(&ours).unwrap();
        assert!(!ours.exists());
        remove_own(&ours).unwrap(); // already gone
    }
}
