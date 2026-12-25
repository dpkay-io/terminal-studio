//! Knows when the app has heard of every change to the files it watches.
//!
//! The system reports changes whenever it gets to it, but in order. So a
//! file with a name of its own (a mark) is made after the change: once the
//! app's watcher has heard of that, it has heard of all before it. The app
//! itself never sees a mark (`is_mark`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::LazyLock;
use std::time::SystemTime;

use parking_lot::Mutex;

const MARK_PREFIX: &str = ".ts-scenario-mark-";
/// In a repository the mark is made here, where `git status` can't see it.
const GIT_FOLDER: &str = ".git";

/// What the app's watcher makes of the events it is handed: one of the
/// [turns](super::turns).
pub(crate) const FILE_EVENTS: &str = "the changes to watched files";

/// The marks the app's watcher has heard of.
static HEARD_OF: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Default::default);

/// Whether `event` is about nothing but a mark, which is noted.
pub(crate) fn is_mark(event: &notify::Event) -> bool {
    let marks: Vec<PathBuf> = event.paths.iter().filter_map(|p| mark_name(p)).collect();
    let only_marks = !marks.is_empty() && marks.len() == event.paths.len();
    HEARD_OF.lock().extend(marks);
    only_marks
}

/// The file name of a mark; two spellings of its folder are one mark.
fn mark_name(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?;
    name.to_str()?.starts_with(MARK_PREFIX).then(|| name.into())
}

/// A file or folder: its path, time and size.
type Stamp = (PathBuf, Option<(SystemTime, u64)>);

#[derive(Default)]
pub(super) struct FileReports {
    /// What there was when the app had last heard of everything.
    heard: Vec<Stamp>,
    /// The marks it has not heard of yet, and what there was before them.
    marks: Vec<PathBuf>,
    before_marks: Vec<Stamp>,
}

impl FileReports {
    /// Whether anything under `watched` changed since the app last heard of
    /// everything.
    pub(super) fn is_due(&self, watched: &[PathBuf]) -> bool {
        stamps(watched) != self.heard
    }

    /// Makes a mark in every folder of `watched`. False if nothing changed
    /// there since the app last heard of everything, or nobody watches.
    pub(super) fn ask(&mut self, watched: &[PathBuf]) -> Result<bool, String> {
        let now = stamps(watched);
        if now == self.heard {
            return Ok(false);
        }
        if watched.is_empty() {
            self.heard = now;
            return Ok(false);
        }
        self.before_marks = now;
        for dir in watched {
            self.marks.push(make_mark(dir)?);
        }
        Ok(true)
    }

    /// Where changes have not been reported to the app yet, if anywhere.
    pub(super) fn open(&mut self) -> Option<String> {
        if self.marks.is_empty() {
            return None;
        }
        let heard_of = HEARD_OF.lock();
        self.marks.retain(|mark| {
            let heard = mark_name(mark).is_some_and(|name| heard_of.contains(&name));
            if heard {
                std::fs::remove_file(mark).ok();
            }
            !heard
        });
        if let Some(mark) = self.marks.first() {
            let dir = mark.parent().unwrap_or(mark);
            return Some(format!("changes in {} are not reported", dir.display()));
        }
        self.heard = std::mem::take(&mut self.before_marks);
        None
    }
}

fn make_mark(dir: &Path) -> Result<PathBuf, String> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let name = format!("{MARK_PREFIX}{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let git = dir.join(GIT_FOLDER);
    let mark = if git.is_dir() { git } else { dir.into() }.join(name);
    std::fs::write(&mark, "").map_err(|e| format!("{}: {e}", mark.display()))?;
    Ok(mark)
}

/// Everything in `folders`, whichever of them it is in.
fn stamps(folders: &[PathBuf]) -> Vec<Stamp> {
    let mut stamps = Vec::new();
    let mut folders = folders.to_vec();
    while let Some(folder) = folders.pop() {
        // Its own time changes with every mark.
        stamps.push((folder.clone(), None));
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            match entry.metadata() {
                Ok(meta) if meta.is_dir() => folders.push(path),
                Ok(meta) => stamps.push((path, meta.modified().ok().map(|at| (at, meta.len())))),
                Err(_) => {}
            }
        }
    }
    stamps.sort_unstable();
    stamps.dedup();
    stamps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(paths: &[&str]) -> notify::Event {
        let event = notify::Event::new(notify::EventKind::Any);
        paths
            .iter()
            .fold(event, |event, path| event.add_path(path.into()))
    }

    #[test]
    fn only_events_about_marks_are_kept_from_the_app() {
        assert!(is_mark(&event(&["/work/.ts-scenario-mark-900001"])));
        assert!(HEARD_OF
            .lock()
            .contains(Path::new(".ts-scenario-mark-900001")));
        assert!(!is_mark(&event(&["/work/notes.md"])));
        assert!(!is_mark(&event(&[
            "/work/a",
            "/work/.ts-scenario-mark-900002"
        ])));
        assert!(!is_mark(&event(&[])));
    }

    #[test]
    fn every_change_but_a_mark_left_no_trace_of_shows() {
        let temp = tempfile::tempdir().unwrap();
        let folders = [temp.path().to_path_buf()];
        let empty = stamps(&folders);
        let mark = temp.path().join(".ts-scenario-mark-900003");
        std::fs::write(&mark, "").unwrap();
        std::fs::remove_file(&mark).unwrap();
        assert_eq!(stamps(&folders), empty);

        std::fs::create_dir(temp.path().join("sub")).unwrap();
        let with_folder = stamps(&folders);
        assert_ne!(with_folder, empty);
        std::fs::write(temp.path().join("sub/file"), "one").unwrap();
        let with_file = stamps(&folders);
        assert_ne!(with_file, with_folder);
        std::fs::write(temp.path().join("sub/file"), "longer").unwrap();
        assert_ne!(stamps(&folders), with_file);
    }
}
