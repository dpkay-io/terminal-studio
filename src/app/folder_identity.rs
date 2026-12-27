//! Which folder is behind a path: one deleted and made again, or another
//! moved to its name, is a different one.

use std::path::Path;
use std::time::SystemTime;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FolderIdentity {
    volume: u64,
    number: u64,
    /// A file system may give the number of a deleted folder to the next one.
    created: Option<SystemTime>,
}

impl FolderIdentity {
    /// None when nothing is there or it can't be told.
    #[cfg(unix)]
    pub(super) fn of(folder: &Path) -> Option<Self> {
        use std::os::unix::fs::MetadataExt;
        let found = std::fs::metadata(folder).ok()?;
        Some(Self {
            volume: found.dev(),
            number: found.ino(),
            created: found.created().ok(),
        })
    }

    #[cfg(windows)]
    pub(super) fn of(folder: &Path) -> Option<Self> {
        use std::os::windows::fs::OpenOptionsExt;
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS,
        };
        // No access asked for: enough to be told what it is, and it can be
        // renamed or deleted meanwhile.
        let opened = std::fs::OpenOptions::new()
            .access_mode(0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(folder)
            .ok()?;
        // SAFETY: the handle is open until the end of this function, and the
        // structure is plain numbers the call fills in.
        let info = unsafe {
            let mut info: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
            if GetFileInformationByHandle(opened.as_raw_handle() as _, &mut info) == 0 {
                return None;
            }
            info
        };
        Some(Self {
            volume: info.dwVolumeSerialNumber.into(),
            number: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
            created: opened
                .metadata()
                .ok()
                .and_then(|found| found.created().ok()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_stays_itself_until_another_is_in_its_place() {
        let parent = tempfile::tempdir().unwrap();
        let folder = parent.path().join("project");
        assert_eq!(FolderIdentity::of(&folder), None);

        std::fs::create_dir(&folder).unwrap();
        let first = FolderIdentity::of(&folder);
        assert!(first.is_some());
        std::fs::write(folder.join("a.txt"), "").unwrap();
        assert_eq!(FolderIdentity::of(&folder), first);

        let moved = parent.path().join("old");
        std::fs::rename(&folder, &moved).unwrap();
        std::fs::create_dir(&folder).unwrap();
        assert_eq!(FolderIdentity::of(&moved), first);
        assert_ne!(FolderIdentity::of(&folder), first);
    }
}
