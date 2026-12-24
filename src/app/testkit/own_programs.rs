//! Which processes belong to a scenario (Windows).
//!
//! The app finds the program in a terminal by its parent's process id only,
//! and Windows gives the ids of ended processes out again. So a process of
//! the system whose parent ended long ago can look like a child of a shell
//! that was given that id (`docs/restructure/bugs.md`): whether one does is
//! a matter of luck, and would differ from run to run.

use std::path::Path;

/// Whether the app may take process `pid` for one in a terminal: in a
/// scenario only what runs from its own folder of programs.
#[cfg(windows)]
pub(crate) fn may_be_in_a_terminal(pid: u32) -> bool {
    !super::is_running()
        || super::scratch::programs_from_env()
            .zip(program_of(pid))
            .is_some_and(|(folder, program)| is_in(&folder, &program))
}

/// Whether `program` lies in `folder` itself.
fn is_in(folder: &Path, program: &Path) -> bool {
    program.parent() == Some(folder)
}

/// The file process `pid` runs; `None` for one that has ended, or that the
/// system keeps to itself.
#[cfg(windows)]
fn program_of(pid: u32) -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    /// A scenario's own paths are far shorter.
    const LONGEST_PATH: usize = 1024;

    let mut path = [0u16; LONGEST_PATH];
    let mut length = LONGEST_PATH as u32;
    // SAFETY: `length` is how many units `path` holds, and the handle is
    // closed once, right after its only use.
    let found = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process == 0 {
            return None;
        }
        let name = path.as_mut_ptr();
        let found = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, name, &mut length);
        CloseHandle(process);
        found != 0
    };
    found.then(|| std::ffi::OsString::from_wide(&path[..length as usize]).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_programs_in_the_scenarios_own_folder_count() {
        let bin = Path::new("/ts-scenarios/one/bin");
        assert!(is_in(bin, &bin.join("vim")));
        for foreign in [
            "/windows/system32/wininit",
            "/ts-scenarios/two/bin/vim",
            "/ts-scenarios/one/vim",
            "/ts-scenarios/one/bin/deeper/vim",
            "vim",
        ] {
            assert!(!is_in(bin, Path::new(foreign)), "{foreign}");
        }
    }

    /// Asked of the system, about this very process.
    #[cfg(windows)]
    #[test]
    fn the_program_of_a_process_is_found() {
        let this = std::env::current_exe().unwrap();
        assert_eq!(program_of(std::process::id()), Some(this));
        assert_eq!(program_of(0), None, "the system's own idle process");
    }
}
