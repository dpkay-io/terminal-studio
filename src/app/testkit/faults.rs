//! What can be wrong on the machine: no `git`, a data folder that can't be
//! written, shells that can't be run.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use super::harness::Harness;

static SHELLS_BROKEN: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "windows")]
pub(super) fn shells_are_broken() -> bool {
    SHELLS_BROKEN.load(Ordering::Acquire)
}

/// Takes the write rights from the data folder until it is dropped.
pub struct LockedFolder(PathBuf);

impl Harness {
    /// Before the start, after the repositories are made: from now on no
    /// `git` is found on `PATH`, as on a machine without it.
    pub fn without_git(&mut self) {
        let mut folders = vec![self.places.programs()];
        if cfg!(target_os = "windows") {
            let windows = std::env::var_os("SystemRoot").map(PathBuf::from);
            folders.extend(windows.map(|windows| windows.join("System32")));
        }
        let path = std::env::join_paths(folders).expect("folders without separators");
        // Also what every program the app starts from now on is found on.
        std::env::set_var("PATH", path);
        assert!(
            Command::new("git").arg("--version").output().is_err(),
            "git"
        );
    }

    /// From now on no shell can be started, as when its program is gone,
    /// until [`Harness::bring_back_shells`].
    pub fn break_shells(&mut self) {
        // A shell is looked for on `PATH`. On Windows the app is given the
        // test shell's full path instead, which `use_test_shell` then takes
        // away.
        let nowhere = self.places.data().join("no shells here");
        self.path_with_shells = std::env::var_os("PATH");
        std::env::set_var("PATH", &nowhere);
        SHELLS_BROKEN.store(true, Ordering::Release);
    }

    /// Undoes [`Harness::break_shells`].
    pub fn bring_back_shells(&mut self) {
        let path = self.path_with_shells.take().expect("broken before");
        std::env::set_var("PATH", path);
        SHELLS_BROKEN.store(false, Ordering::Release);
    }

    /// From now on the app can't tell where its data folder is: nothing in
    /// the environment names the home folder.
    pub fn lose_data_folder(&mut self) {
        for name in ["HOME", "XDG_CONFIG_HOME", "APPDATA"] {
            std::env::remove_var(name);
        }
    }

    /// Makes the app's data folder, and every folder in it, one that nothing
    /// can be written into.
    pub fn lock_data_folder(&mut self) -> LockedFolder {
        let data = self.places.data();
        #[cfg(windows)]
        windows_rights::go_by_access_lists();
        set_writable(&data, false);
        let probe = data.join("probe");
        assert!(
            std::fs::write(&probe, "").is_err() && std::fs::create_dir(&probe).is_err(),
            "the folder can still be written"
        );
        self.look_again();
        LockedFolder(data)
    }
}

impl Drop for LockedFolder {
    fn drop(&mut self) {
        set_writable(&self.0, true);
    }
}

fn folders_under(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let inner = entries
        .map(|entry| entry.path())
        .filter(|path| path.is_dir());
    let mut all = vec![folder.to_path_buf()];
    all.extend(inner.flat_map(|path| folders_under(&path)));
    all
}

#[cfg(unix)]
fn set_writable(folder: &Path, writable: bool) {
    use std::os::unix::fs::PermissionsExt as _;
    let mode = if writable { 0o700 } else { 0o500 };
    for folder in folders_under(folder) {
        let permissions = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(&folder, permissions).expect("its owner may");
    }
}

/// Windows goes by its access list: a folder marked read-only can still be
/// written into.
#[cfg(windows)]
fn set_writable(folder: &Path, writable: bool) {
    /// Everyone: no new files or folders, nothing deleted.
    const DENIED: &str = "*S-1-1-0:(OI)(CI)(WD,AD,DC,DE)";
    const EVERYONE: &str = "*S-1-1-0";
    for folder in folders_under(folder) {
        let mut icacls = Command::new("icacls");
        icacls.arg(&folder);
        if writable {
            icacls.args(["/remove:d", EVERYONE]);
        } else {
            icacls.args(["/deny", DENIED]);
        }
        let done = icacls.output().expect("icacls can be started");
        assert!(done.status.success(), "icacls: {done:?}");
    }
}

/// An administrator's program may have the rights to back up and to restore
/// switched on: Git Bash has, and hands them to what it starts. With them
/// folders are made, and files moved, whatever a folder's access list says.
#[cfg(windows)]
mod windows_rights {
    use std::ptr::{null, null_mut};

    use windows_sys::core::{w, PCWSTR};
    use windows_sys::Win32::Foundation::{CloseHandle, LUID};
    use windows_sys::Win32::Security::{
        AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, TOKEN_ADJUST_PRIVILEGES,
        TOKEN_PRIVILEGES,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    const PAST_ACCESS_LISTS: [PCWSTR; 2] = [w!("SeBackupPrivilege"), w!("SeRestorePrivilege")];
    const SWITCHED_OFF: u32 = 0;

    /// Switches those rights off for this process, and what it starts. One it
    /// does not have stays that way.
    pub(super) fn go_by_access_lists() {
        for right in PAST_ACCESS_LISTS {
            switch_off(right);
        }
    }

    fn switch_off(right: PCWSTR) {
        let mut id = LUID {
            LowPart: 0,
            HighPart: 0,
        };
        // SAFETY: `right` is a NUL-terminated constant; no name of a computer
        // means this one.
        let known = unsafe { LookupPrivilegeValueW(null(), right, &mut id) };
        assert_ne!(known, 0, "{}", std::io::Error::last_os_error());
        let off = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: id,
                Attributes: SWITCHED_OFF,
            }],
        };
        let mut token = 0;
        // SAFETY: the token is used only if it was opened, and closed once;
        // the old state is not asked for, so its buffer may be null.
        let done = unsafe {
            let own = GetCurrentProcess();
            OpenProcessToken(own, TOKEN_ADJUST_PRIVILEGES, &mut token) != 0 && {
                let done = AdjustTokenPrivileges(token, 0, &off, 0, null_mut(), null_mut());
                CloseHandle(token);
                done != 0
            }
        };
        assert!(done, "{}", std::io::Error::last_os_error());
    }
}
