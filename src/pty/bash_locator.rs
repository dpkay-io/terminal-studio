//! Which `bash.exe` "Bash" starts on Windows.
//!
//! Git for Windows puts only `Git\cmd` on PATH by default, so the first
//! `bash.exe` on PATH is usually the WSL launcher (`System32\bash.exe` or
//! `Microsoft\WindowsApps\bash.exe`): "Bash" opened Linux instead of the
//! Git Bash people expect. Git Bash comes first now, then any other Windows
//! bash on PATH (MSYS2, Cygwin), and the WSL launcher only as a last resort
//! (WSL has its own entry, `ShellKind::Wsl`).
//!
//! The rules here are pure (paths and an `is_file` probe in, a choice out),
//! so they are tested on every platform; `windows_sys` below feeds them.

// Used on Windows only; the rules are tested everywhere.

#![cfg_attr(
    not(target_os = "windows"),
    allow(dead_code, reason = "Windows' bash; its rules are tested everywhere")
)]

use std::path::{Path, PathBuf};

/// Git's own bash, relative to a Git for Windows install root. It sets up
/// PATH for the Unix tools (`usr\bin\bash.exe` alone does not).
const GIT_BASH_IN_ROOT: [&str; 2] = ["bin", "bash.exe"];
const BASH_EXE: &str = "bash.exe";
const GIT_EXE: &str = "git.exe";
/// Folders under a Git install root that hold `git.exe` or Unix tools, as
/// the installer adds them to PATH (deepest first).
const GIT_ROOT_SUBDIRS: [&[&str]; 6] = [
    &["mingw64", "bin"],
    &["mingw32", "bin"],
    &["clangarm64", "bin"],
    &["usr", "bin"],
    &["cmd"],
    &["bin"],
];
/// Folders whose `bash.exe` is the WSL launcher.
const WSL_LAUNCHER_DIRS: [&[&str]; 2] = [&["system32"], &["microsoft", "windowsapps"]];

/// What kind of bash was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BashFlavor {
    /// Git for Windows' `bin\bash.exe`.
    GitBash,
    /// Another Windows bash on PATH (MSYS2, Cygwin): MSYS-style, like Git's.
    Msys,
    /// The WSL launcher: Linux, not a Windows bash.
    WslLauncher,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FoundBash {
    pub(crate) path: PathBuf,
    pub(crate) flavor: BashFlavor,
}

impl FoundBash {
    /// A bash that runs on Windows itself (shown as "Bash"); the WSL
    /// launcher is not one.
    pub(crate) fn is_windows_bash(&self) -> bool {
        self.flavor != BashFlavor::WslLauncher
    }
}

/// Whether `path` ends with `tail`, compared without case (Windows paths).
fn ends_with_ignore_case(path: &Path, tail: &[&str]) -> bool {
    let parts: Vec<_> = path.components().rev().take(tail.len()).collect();
    parts.len() == tail.len()
        && parts.iter().zip(tail.iter().rev()).all(|(part, want)| {
            part.as_os_str()
                .to_string_lossy()
                .eq_ignore_ascii_case(want)
        })
}

/// `path` without its last `n` components.
fn ancestor(path: &Path, n: usize) -> Option<PathBuf> {
    path.ancestors().nth(n).map(Path::to_path_buf)
}

/// Whether a `bash.exe` in `dir` is the WSL launcher.
pub(crate) fn is_wsl_launcher_dir(dir: &Path) -> bool {
    WSL_LAUNCHER_DIRS
        .iter()
        .any(|tail| ends_with_ignore_case(dir, tail))
}

/// The Git install root a PATH folder belongs to (`Git\cmd` → `Git`), if it
/// is one of the folders the Git installer adds.
fn git_root_of(dir: &Path) -> Option<PathBuf> {
    GIT_ROOT_SUBDIRS
        .iter()
        .find(|tail| ends_with_ignore_case(dir, tail))
        .and_then(|tail| ancestor(dir, tail.len()))
}

/// Git install roots implied by PATH: each folder holding `git.exe`, or a
/// Unix-tools folder under a Git root, mapped back to that root.
pub(crate) fn git_roots_on_path(
    path_dirs: &[PathBuf],
    is_file: &impl Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    path_dirs
        .iter()
        .filter(|dir| is_file(&dir.join(GIT_EXE)) || is_file(&dir.join(BASH_EXE)))
        .filter_map(|dir| git_root_of(dir))
        .collect()
}

/// Where Git for Windows installed at `root` keeps its bash.
fn git_bash_in(root: &Path) -> PathBuf {
    GIT_BASH_IN_ROOT
        .iter()
        .fold(root.to_path_buf(), |p, part| p.join(part))
}

/// The bash "Bash" starts. In order: Git Bash in the first of `git_roots`
/// that has it, then the first non-WSL `bash.exe` on PATH, then the WSL
/// launcher. `None` when there is no bash at all.
pub(crate) fn locate_bash(
    git_roots: &[PathBuf],
    path_dirs: &[PathBuf],
    is_file: &impl Fn(&Path) -> bool,
) -> Option<FoundBash> {
    let git_bash = git_roots
        .iter()
        .map(|root| git_bash_in(root))
        .find(|path| is_file(path))
        .map(|path| FoundBash {
            path,
            flavor: BashFlavor::GitBash,
        });
    let on_path = || {
        let mut wsl = None;
        for dir in path_dirs {
            let path = dir.join(BASH_EXE);
            if !is_file(&path) {
                continue;
            }
            if !is_wsl_launcher_dir(dir) {
                return Some(FoundBash {
                    path,
                    flavor: BashFlavor::Msys,
                });
            }
            wsl.get_or_insert(FoundBash {
                path,
                flavor: BashFlavor::WslLauncher,
            });
        }
        wsl
    };
    git_bash.or_else(on_path)
}

/// Every place Git for Windows may be installed, most specific first:
/// where its installer says it put Git (registry), the roots PATH implies,
/// then the default install folders.
pub(crate) fn git_root_candidates(
    registry_roots: Vec<PathBuf>,
    path_dirs: &[PathBuf],
    default_roots: Vec<PathBuf>,
    is_file: &impl Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    let mut roots = registry_roots;
    roots.extend(git_roots_on_path(path_dirs, is_file));
    roots.extend(default_roots);
    let mut seen = Vec::with_capacity(roots.len());
    roots.retain(|root| {
        let key = root.to_string_lossy().to_ascii_lowercase();
        let new = !seen.contains(&key);
        seen.push(key);
        new
    });
    roots
}

/// Bash's prompt hook on Windows: OSC 7 with a Windows path
/// (`file:///C:/Users/me`), which the reader turns into `C:\Users\me`. An
/// MSYS path (`/c/Users/me`) would become `\c\Users\me`, a folder that does
/// not exist, and new terminals started there would fail. Drive paths are
/// converted in bash itself (no process per prompt); others (`/usr/bin`,
/// Cygwin's `/cygdrive/c`) through `cygpath`. Its variables are unset after.
pub(crate) const MSYS_OSC7_PROMPT_COMMAND: &str = concat!(
    r#"__ts_p=$PWD; case $__ts_p in "#,
    r#"/[a-zA-Z]|/[a-zA-Z]/*) __ts_d=${__ts_p:1:1}; __ts_r=${__ts_p:2}; __ts_p=${__ts_d^^}:${__ts_r:-/};; "#,
    r#"*) __ts_p=$(cygpath -m "$__ts_p");; esac; "#,
    r#"printf '\e]7;file:///%s\a' "$__ts_p"; unset __ts_p __ts_d __ts_r"#
);

/// Arguments for an MSYS-style bash: a login shell, as Git Bash's own
/// shortcut starts it (profile, prompt and PATH set up).
pub(crate) const MSYS_ARGS: [&str; 2] = ["--login", "-i"];
/// Keeps a login shell in the folder it was started in (MSYS2's and Git's
/// `/etc/profile` go to `$HOME` without it).
pub(crate) const CHERE_INVOKING: (&str, &str) = ("CHERE_INVOKING", "1");

#[cfg(target_os = "windows")]
pub(crate) mod windows_sys_probe {
    //! Feeds the rules above from this machine, once per run.
    use super::*;
    use std::sync::OnceLock;

    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegGetValueW, RegOpenKeyExW, RegQueryInfoKeyW, HKEY, HKEY_CURRENT_USER,
        HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ,
    };

    const GIT_KEY: &str = r"SOFTWARE\GitForWindows";
    const GIT_INSTALL_PATH: &str = "InstallPath";
    /// One subkey per installed WSL distro.
    const WSL_DISTROS_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Lxss";
    /// Longest registry string read (UTF-16 units), a Windows path's worth.
    const MAX_REG_STRING: usize = 32 * 1024;
    /// Default Git install roots, by environment variable + folder.
    const DEFAULT_ROOT_VARS: [(&str, &str); 4] = [
        ("ProgramW6432", "Git"),
        ("ProgramFiles", "Git"),
        ("ProgramFiles(x86)", "Git"),
        ("LOCALAPPDATA", r"Programs\Git"),
    ];

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn reg_string(root: HKEY, key: &str, value: &str) -> Option<String> {
        let (key, value) = (wide(key), wide(value));
        let mut len_bytes: u32 = 0;
        // SAFETY: valid NUL-terminated strings; a null buffer asks for the size.
        let status = unsafe {
            RegGetValueW(
                root,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut len_bytes,
            )
        };
        let units = len_bytes as usize / 2;
        if status != ERROR_SUCCESS || units == 0 || units > MAX_REG_STRING {
            return None;
        }
        let mut buf = vec![0u16; units];
        // SAFETY: `buf` holds `len_bytes` bytes.
        let status = unsafe {
            RegGetValueW(
                root,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut len_bytes,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let text = String::from_utf16_lossy(&buf[..end]);
        (!text.trim().is_empty()).then_some(text)
    }

    fn reg_subkey_count(root: HKEY, key: &str) -> Option<u32> {
        let key = wide(key);
        // windows-sys 0.52: a handle is an `isize`, 0 until opened.
        let mut handle: HKEY = 0;
        // SAFETY: valid NUL-terminated key name and out pointer.
        if unsafe { RegOpenKeyExW(root, key.as_ptr(), 0, KEY_READ, &mut handle) } != ERROR_SUCCESS {
            return None;
        }
        let mut subkeys: u32 = 0;
        // SAFETY: `handle` is open; unwanted outputs are null.
        let status = unsafe {
            RegQueryInfoKeyW(
                handle,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
                &mut subkeys,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        // SAFETY: opened above, closed once.
        unsafe { RegCloseKey(handle) };
        (status == ERROR_SUCCESS).then_some(subkeys)
    }

    fn path_dirs() -> Vec<PathBuf> {
        std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default()
    }

    fn is_file(path: &Path) -> bool {
        path.is_file()
    }

    /// Git for Windows' install folders the registry names (machine, then user).
    fn registry_roots() -> Vec<PathBuf> {
        [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER]
            .into_iter()
            .filter_map(|root| reg_string(root, GIT_KEY, GIT_INSTALL_PATH))
            .map(PathBuf::from)
            .collect()
    }

    fn find() -> Option<FoundBash> {
        let registry_roots = registry_roots();
        let default_roots = DEFAULT_ROOT_VARS
            .iter()
            .filter_map(|(var, dir)| {
                std::env::var_os(var).map(|base| PathBuf::from(base).join(dir))
            })
            .collect();
        let dirs = path_dirs();
        let roots = git_root_candidates(registry_roots, &dirs, default_roots, &is_file);
        let found = locate_bash(&roots, &dirs, &is_file);
        log::info!("Bash for new terminals: {found:?}");
        found
    }

    /// The bash "Bash" starts, looked up once.
    pub(crate) fn bash() -> Option<&'static FoundBash> {
        static FOUND: OnceLock<Option<FoundBash>> = OnceLock::new();
        FOUND.get_or_init(find).as_ref()
    }

    /// Whether WSL has a Linux distro to open (the launcher alone, with
    /// none installed, only prints how to install one and exits).
    pub(crate) fn wsl_has_distro() -> bool {
        static HAS: OnceLock<bool> = OnceLock::new();
        *HAS.get_or_init(|| {
            reg_subkey_count(HKEY_CURRENT_USER, WSL_DISTROS_KEY).is_some_and(|n| n > 0)
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// On this machine, read from its registry: with Git for Windows
        /// installed, "Bash" is its bash, whatever PATH lists first (the
        /// WSL launcher, on a default install).
        #[test]
        fn this_machines_git_bash_is_chosen() {
            let Some(expected) = registry_roots()
                .iter()
                .map(|root| git_bash_in(root))
                .find(|path| path.is_file())
            else {
                eprintln!("Git for Windows not registered here; skipped");
                return;
            };
            let found = bash().expect("Git Bash is installed, so a bash is found");
            assert_eq!(found.flavor, BashFlavor::GitBash, "{found:?}");
            assert!(found.is_windows_bash());
            assert_eq!(
                found.path.to_string_lossy().to_lowercase(),
                expected.to_string_lossy().to_lowercase()
            );
        }

        /// The registry read of WSL's distros agrees with WSL itself
        /// (`wsl.exe --list --quiet` prints one distro per line, in UTF-16).
        #[test]
        fn the_wsl_distro_lookup_agrees_with_wsl() {
            let Ok(out) = std::process::Command::new("wsl.exe")
                .args(["--list", "--quiet"])
                .output()
            else {
                eprintln!("no wsl.exe here; skipped");
                return;
            };
            let units: Vec<u16> = out
                .stdout
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            let listed = out.status.success()
                && String::from_utf16_lossy(&units)
                    .lines()
                    .any(|line| !line.trim_matches(['\0', ' ', '\r']).is_empty());
            assert_eq!(wsl_has_distro(), listed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// A fake file system: the files that exist.
    fn fs(files: &[&str]) -> impl Fn(&Path) -> bool {
        let files: HashSet<PathBuf> = files.iter().map(PathBuf::from).collect();
        move |p: &Path| files.contains(p)
    }

    fn dirs(list: &[&str]) -> Vec<PathBuf> {
        list.iter().map(PathBuf::from).collect()
    }

    const GIT_BASH: &str = "/Program Files/Git/bin/bash.exe";
    const WSL_SYS32: &str = "/Windows/System32/bash.exe";
    const WSL_APPS: &str = "/Users/me/AppData/Local/Microsoft/WindowsApps/bash.exe";

    /// The reported bug: Git's default install (only `Git\cmd` on PATH)
    /// and the WSL launcher on PATH. "Bash" must be Git Bash.
    #[test]
    fn git_bash_wins_over_the_wsl_launcher_with_git_cmd_on_path() {
        let is_file = fs(&[
            GIT_BASH,
            "/Program Files/Git/cmd/git.exe",
            WSL_SYS32,
            WSL_APPS,
        ]);
        let path = dirs(&[
            "/Windows/System32",
            "/Program Files/Git/cmd",
            "/Users/me/AppData/Local/Microsoft/WindowsApps",
        ]);
        let roots = git_root_candidates(vec![], &path, vec![], &is_file);
        let found = locate_bash(&roots, &path, &is_file).unwrap();
        assert_eq!(found.path, PathBuf::from(GIT_BASH));
        assert_eq!(found.flavor, BashFlavor::GitBash);
        assert!(found.is_windows_bash());
    }

    #[test]
    fn git_bash_is_found_from_the_registry_without_git_on_path() {
        let is_file = fs(&["/Tools/Git/bin/bash.exe", WSL_SYS32]);
        let path = dirs(&["/Windows/System32"]);
        let roots = git_root_candidates(dirs(&["/Tools/Git"]), &path, vec![], &is_file);
        let found = locate_bash(&roots, &path, &is_file).unwrap();
        assert_eq!(found.path, PathBuf::from("/Tools/Git/bin/bash.exe"));
    }

    #[test]
    fn git_bash_is_found_in_a_default_folder_without_registry_or_path() {
        let is_file = fs(&[GIT_BASH]);
        let roots = git_root_candidates(vec![], &[], dirs(&["/Program Files/Git"]), &is_file);
        let found = locate_bash(&roots, &[], &is_file).unwrap();
        assert_eq!(found.flavor, BashFlavor::GitBash);
    }

    #[test]
    fn every_installer_path_folder_maps_back_to_the_git_root() {
        for dir in [
            "cmd",
            "bin",
            "mingw64/bin",
            "mingw32/bin",
            "clangarm64/bin",
            "usr/bin",
        ] {
            let dir = format!("/Program Files/Git/{dir}");
            let tool = if dir.ends_with("usr/bin") {
                "bash.exe"
            } else {
                "git.exe"
            };
            let is_file = fs(&[&format!("{dir}/{tool}")]);
            assert_eq!(
                git_roots_on_path(&dirs(&[&dir]), &is_file),
                dirs(&["/Program Files/Git"]),
                "{dir}"
            );
        }
    }

    #[test]
    fn git_usr_bin_on_path_still_starts_git_bash_not_its_bare_bash() {
        let usr_bin_bash = "/Program Files/Git/usr/bin/bash.exe";
        let is_file = fs(&[GIT_BASH, usr_bin_bash]);
        let path = dirs(&["/Program Files/Git/usr/bin"]);
        let roots = git_root_candidates(vec![], &path, vec![], &is_file);
        assert_eq!(
            locate_bash(&roots, &path, &is_file).unwrap().path,
            PathBuf::from(GIT_BASH)
        );
    }

    #[test]
    fn another_windows_bash_on_path_beats_the_wsl_launcher() {
        let msys = "/msys64/usr/bin/bash.exe";
        let is_file = fs(&[WSL_SYS32, msys]);
        let path = dirs(&["/Windows/System32", "/msys64/usr/bin"]);
        let roots = git_root_candidates(vec![], &path, vec![], &is_file);
        let found = locate_bash(&roots, &path, &is_file).unwrap();
        assert_eq!(
            (found.path, found.flavor),
            (PathBuf::from(msys), BashFlavor::Msys)
        );
    }

    #[test]
    fn only_the_wsl_launcher_is_a_last_resort_not_a_windows_bash() {
        let is_file = fs(&[WSL_APPS]);
        let path = dirs(&["/Users/me/AppData/Local/Microsoft/WindowsApps"]);
        let found = locate_bash(&[], &path, &is_file).unwrap();
        assert_eq!(found.flavor, BashFlavor::WslLauncher);
        assert!(!found.is_windows_bash());
    }

    #[test]
    fn no_bash_anywhere_finds_none() {
        let is_file = fs(&[]);
        let path = dirs(&["/Windows/System32"]);
        let roots = git_root_candidates(
            dirs(&["/Git"]),
            &path,
            dirs(&["/Program Files/Git"]),
            &is_file,
        );
        assert_eq!(locate_bash(&roots, &path, &is_file), None);
    }

    #[test]
    fn a_git_root_without_bash_is_skipped_for_the_next() {
        let is_file = fs(&["/Second/Git/bin/bash.exe"]);
        let roots = dirs(&["/First/Git", "/Second/Git"]);
        assert_eq!(
            locate_bash(&roots, &[], &is_file).unwrap().path,
            PathBuf::from("/Second/Git/bin/bash.exe")
        );
    }

    #[test]
    fn wsl_launcher_folders_match_without_case() {
        assert!(is_wsl_launcher_dir(Path::new("/WINDOWS/system32")));
        assert!(is_wsl_launcher_dir(Path::new(
            "/u/AppData/Local/microsoft/WINDOWSAPPS"
        )));
        assert!(!is_wsl_launcher_dir(Path::new("/msys64/usr/bin")));
        assert!(!is_wsl_launcher_dir(Path::new("/WindowsApps")));
    }

    #[test]
    fn candidates_keep_order_and_drop_repeats_without_case() {
        let is_file = fs(&["/Program Files/Git/cmd/git.exe"]);
        let roots = git_root_candidates(
            dirs(&["/Program Files/Git"]),
            &dirs(&["/Program Files/Git/cmd"]),
            dirs(&["/PROGRAM FILES/GIT", "/Other/Git"]),
            &is_file,
        );
        assert_eq!(roots, dirs(&["/Program Files/Git", "/Other/Git"]));
    }

    /// Every Windows bash is 4.4 or newer; the hook upper-cases the drive
    /// letter with bash 4's `${x^^}`, as PowerShell reports it (`C:`).
    const HOOK_MIN_BASH: &str = "4";

    /// The bash the hook test runs: on Windows the one "Bash" starts (Git
    /// Bash; plain `bash` there is the WSL launcher), elsewhere PATH's.
    fn hook_test_bash() -> Option<PathBuf> {
        #[cfg(target_os = "windows")]
        let bash = windows_sys_probe::bash()
            .filter(|found| found.is_windows_bash())
            .map(|found| found.path.clone());
        #[cfg(not(target_os = "windows"))]
        let bash = Some(PathBuf::from("bash"));
        bash
    }

    /// The prompt hook as bash runs it, on this machine's bash (drive paths
    /// need no `cygpath`, so this runs anywhere a bash 4+ does: Linux, Git
    /// Bash on Windows; macOS's own bash 3.2 is skipped).
    #[test]
    fn the_prompt_hook_reports_windows_paths_and_leaves_no_variables() {
        let Some(bash) = hook_test_bash() else {
            eprintln!("no Windows bash here; skipped");
            return;
        };
        let Ok(out) = std::process::Command::new(bash)
            .args(["--norc", "--noprofile", "-c"])
            .arg(format!(
                "[ \"${{BASH_VERSINFO[0]}}\" -ge {HOOK_MIN_BASH} ] || {{ echo OLD_BASH; exit; }}; \
                 for d in /c /c/Users/me '/d/My Files'; do PWD=$d; {MSYS_OSC7_PROMPT_COMMAND}; \
                 echo; done; echo \"left:${{__ts_p-}}${{__ts_d-}}${{__ts_r-}}\""
            ))
            .output()
        else {
            eprintln!("no bash here; skipped");
            return;
        };
        if String::from_utf8_lossy(&out.stdout).trim() == "OLD_BASH" {
            eprintln!("bash older than {HOOK_MIN_BASH}; skipped");
            return;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let want = [
            "\x1b]7;file:///C:/\x07",
            "\x1b]7;file:///C:/Users/me\x07",
            "\x1b]7;file:///D:/My Files\x07",
            "left:",
        ];
        assert_eq!(
            text.lines().collect::<Vec<_>>(),
            want,
            "stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
