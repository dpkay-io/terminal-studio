//! What can be wrong on the machine: no `git`, a data folder that can't be
//! written, shells that can't be run.

use std::ffi::OsString;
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
        set_writable(&data, false);
        assert!(
            std::fs::write(data.join("probe"), "").is_err(),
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
