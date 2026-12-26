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
const CONTENTS: &str = "some of the saved terminal output";

/// The files of the output folder that no saved session has to name.
#[derive(Default)]
pub(super) struct KeptOutput {
    /// To be read by a thread; a file is in it once for each.
    held: Mutex<Vec<String>>,
    /// To be moved out of the folder with the next session write.
    pub(super) stuck: Mutex<Vec<String>>,
}

impl KeptOutput {
    /// Everything that must stay in the folder for now.
    pub(super) fn files(&self) -> Vec<String> {
        let mut files = self.held.lock().clone();
        files.extend(self.stuck.lock().iter().cloned());
        files
    }

    /// Whether a thread is still to read `file`.
    pub(super) fn is_held(&self, file: &str) -> bool {
        self.held.lock().iter().any(|held| held == file)
    }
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
    pub(super) fn read(self) -> Option<Vec<u8>> {
        let path = self.dir.join(&self.file);
        match unpack(&path) {
            Ok(output) => Some(output),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => {
                log::error!("can't read the output in {}: {e}", path.display());
                let mut stuck = self.kept.stuck.lock();
                if !stuck.contains(&self.file) {
                    stuck.push(self.file.clone());
                }
                app_files::note_lost_contents(CONTENTS.to_owned(), None);
                None
            }
        }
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
    fn output_that_is_not_there_is_nothing_to_keep() {
        let dir = tempfile::tempdir().unwrap();
        let kept = Arc::new(KeptOutput::default());
        assert_eq!(held(dir.path(), &kept, "gone.zst").read(), None);
        assert!(kept.files().is_empty());
    }
}
