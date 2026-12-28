//! Reading a terminal's saved output back. The saver deletes the files the
//! saved session no longer names: one that is still to be read is held until
//! it is, and one that can't be read is moved to a folder beside the others
//! instead, since it may be whole.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;

use crate::{app_files, util};

/// What the notice calls a file of saved output.
const CONTENTS: &str = "saved terminal output";

/// The files of the output folder that no saved session has to name.
#[derive(Default)]
pub(super) struct KeptOutput {
    /// To be read by a thread; a file is in it once for each.
    held: Mutex<Vec<String>>,
    /// To be moved out of the folder with the next session write.
    stuck: Mutex<Vec<Stuck>>,
}

struct Stuck {
    file: String,
    /// It could not be read, or nothing tells what it is of: said so once it
    /// is moved.
    is_unread: bool,
}

impl KeptOutput {
    /// Everything that must stay in the folder for now.
    pub(super) fn files(&self) -> Vec<String> {
        let mut files = self.held.lock().clone();
        files.extend(self.stuck.lock().iter().map(|stuck| stuck.file.clone()));
        files
    }

    /// `files`, which can't be read, stay until they can be moved out of the
    /// folder.
    pub(super) fn stick(&self, files: Vec<String>) {
        for file in files {
            self.stick_one(file, true);
        }
    }

    fn stick_one(&self, file: String, is_unread: bool) {
        let mut stuck = self.stuck.lock();
        match stuck.iter_mut().find(|known| known.file == file) {
            Some(known) => known.is_unread |= is_unread,
            None => stuck.push(Stuck { file, is_unread }),
        }
    }

    /// Moves the files that are stuck from `dir` to a folder beside it, and
    /// says so; those that can't be moved now, or are still to be read, stay
    /// in the list.
    pub(super) fn move_out(&self, dir: &Path) {
        if let Some(moved) = self.move_stuck(dir) {
            if moved.unread {
                app_files::note_lost_contents(CONTENTS.to_owned(), Some(&moved.to));
            }
            if moved.unrecorded {
                app_files::note_dropped_output_kept(&moved.to);
            }
        }
    }

    /// What `move_out` did, when anything was moved.
    fn move_stuck(&self, dir: &Path) -> Option<Moved> {
        let mut files = self.stuck.lock();
        if files.iter().all(|stuck| self.is_held(&stuck.file)) {
            return None;
        }
        let to = util::free_backup_path(dir);
        if let Err(e) = std::fs::create_dir_all(&to) {
            log::error!("can't make {}: {e}", to.display());
            return None;
        }
        let (mut unread, mut unrecorded) = (false, false);
        files.retain(|stuck| {
            if self.is_held(&stuck.file) {
                return true;
            }
            let from = dir.join(&stuck.file);
            let kept_as = to.join(&stuck.file);
            let moved = util::persistently(|| std::fs::rename(&from, &kept_as));
            if let Err(e) = &moved {
                log::warn!("can't move {} yet: {e}", from.display());
            }
            unread |= moved.is_ok() && stuck.is_unread;
            unrecorded |= moved.is_ok() && !stuck.is_unread;
            // One that can't be looked at counts as there.
            moved.is_err() && from.try_exists().unwrap_or(true)
        });
        // Works only if nothing could be moved there.
        if std::fs::remove_dir(&to).is_ok() {
            return None;
        }
        log::warn!("kept saved output of {} in {}", dir.display(), to.display());
        Some(Moved {
            to,
            unread,
            unrecorded,
        })
    }

    /// Whether a thread is still to read `file`.
    pub(super) fn is_held(&self, file: &str) -> bool {
        self.held.lock().iter().any(|held| held == file)
    }
}

/// Saved output that was moved out of its folder.
#[derive(Debug, PartialEq, Eq)]
struct Moved {
    to: PathBuf,
    /// Some of it could not be read.
    unread: bool,
    /// Some of it was read and could not be recorded.
    unrecorded: bool,
}

/// A file of saved output that stays where it is until this is dropped.
pub(super) struct HeldOutput {
    dir: PathBuf,
    file: String,
    kept: Arc<KeptOutput>,
}

impl HeldOutput {
    pub(super) fn new(dir: PathBuf, file: String, kept: Arc<KeptOutput>) -> Self {
        kept.held.lock().push(file.clone());
        Self { dir, file, kept }
    }

    /// The output, or `None` when there is none, or it can't be read.
    pub(super) fn read(&self) -> Option<Vec<u8>> {
        let path = self.dir.join(&self.file);
        match unpack(&path) {
            Ok(output) => Some(output),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => {
                log::error!("can't read the output in {}: {e}", path.display());
                self.kept.stick(vec![self.file.clone()]);
                app_files::note_lost_contents(CONTENTS.to_owned(), None);
                None
            }
        }
    }

    /// Nothing else holds the output now: the file stays. One that was read
    /// is not reported as unreadable.
    pub(super) fn keep(self) {
        self.kept.stick_one(self.file.clone(), false);
    }
}

impl Drop for HeldOutput {
    fn drop(&mut self) {
        let mut held = self.kept.held.lock();
        if let Some(at) = held.iter().position(|file| *file == self.file) {
            held.swap_remove(at);
        }
    }
}

fn unpack(path: &Path) -> std::io::Result<Vec<u8>> {
    let packed = util::persistently(|| std::fs::read(path))?;
    zstd::decode_all(packed.as_slice())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(dir: &Path, kept: &Arc<KeptOutput>, file: &str) -> HeldOutput {
        HeldOutput::new(dir.to_owned(), file.to_owned(), Arc::clone(kept))
    }

    #[test]
    fn output_is_read_back_and_held_until_then() {
        let dir = tempfile::tempdir().unwrap();
        let packed = zstd::encode_all(&b"hello"[..], 1).unwrap();
        std::fs::write(dir.path().join("a.zst"), packed).unwrap();
        let kept = Arc::new(KeptOutput::default());
        let (first, second) = (
            held(dir.path(), &kept, "a.zst"),
            held(dir.path(), &kept, "a.zst"),
        );
        assert_eq!(first.read().as_deref(), Some(&b"hello"[..]));
        drop(first);
        assert!(kept.is_held("a.zst"), "the other is still to read it");
        assert_eq!(kept.files(), ["a.zst"]);
        drop(second);
        assert!(!kept.is_held("a.zst") && kept.files().is_empty());
    }

    #[test]
    fn output_that_cannot_be_read_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("odd.zst"), "not packed").unwrap();
        // A folder can't be read as a file.
        std::fs::create_dir(dir.path().join("folder.zst")).unwrap();
        let kept = Arc::new(KeptOutput::default());
        for file in ["odd.zst", "folder.zst", "odd.zst"] {
            assert_eq!(held(dir.path(), &kept, file).read(), None);
        }
        assert_eq!(kept.files(), ["odd.zst", "folder.zst"], "each once");
    }

    #[test]
    fn output_nothing_else_holds_is_moved_out_once_nobody_reads_it() {
        let parent = tempfile::tempdir().unwrap();
        let dir = parent.path().join("output");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("a.zst"), "").unwrap();
        let kept = Arc::new(KeptOutput::default());
        let reading = held(&dir, &kept, "a.zst");
        held(&dir, &kept, "a.zst").keep();
        kept.move_out(&dir);
        assert!(dir.join("a.zst").exists(), "still read");
        drop(reading);
        kept.move_out(&dir);
        assert!(parent.path().join("output.bak/a.zst").exists());
        assert!(kept.files().is_empty());
    }

    /// The bug: output that was read, and only could not be recorded, was
    /// reported as unreadable.
    #[test]
    fn output_that_was_read_is_not_said_to_be_unreadable() {
        let parent = tempfile::tempdir().unwrap();
        let dir = parent.path().join("output");
        std::fs::create_dir(&dir).unwrap();
        let packed = zstd::encode_all(&b"hello"[..], 1).unwrap();
        std::fs::write(dir.join("a.zst"), packed).unwrap();
        let kept = Arc::new(KeptOutput::default());
        let output = held(&dir, &kept, "a.zst");
        assert!(output.read().is_some());
        output.keep();
        let to = parent.path().join("output.bak");
        let moved = kept.move_stuck(&dir).expect("moved");
        assert_eq!((moved.unread, moved.unrecorded), (false, true));
        assert_eq!(moved.to, to);
        assert!(to.join("a.zst").exists(), "kept");

        std::fs::write(dir.join("odd.zst"), "not packed").unwrap();
        assert_eq!(held(&dir, &kept, "odd.zst").read(), None);
        let moved = kept.move_stuck(&dir).expect("moved");
        assert_eq!((moved.unread, moved.unrecorded), (true, false));
        assert_eq!(kept.move_stuck(&dir), None, "nothing left to move");
    }

    #[test]
    fn output_that_is_not_there_is_nothing_to_keep() {
        let dir = tempfile::tempdir().unwrap();
        let kept = Arc::new(KeptOutput::default());
        assert_eq!(held(dir.path(), &kept, "gone.zst").read(), None);
        assert!(kept.files().is_empty());
    }
}
