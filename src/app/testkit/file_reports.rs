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
use std::time::{Instant, SystemTime};

use parking_lot::Mutex;

use super::harness::POLL;

const MARK_PREFIX: &str = ".ts-scenario-mark-";
/// In a repository the mark is made here, where `git status` can't see it.
const GIT_FOLDER: &str = ".git";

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
}

impl FileReports {
    /// Whether anything under `watched` changed since the last wait.
    pub(super) fn is_due(&self, watched: &[PathBuf]) -> bool {
        stamps(watched) != self.heard
    }

    /// Waits until every change under `watched` has been reported to the
    /// app. False if there was none since the last call.
    pub(super) fn wait(&mut self, watched: &[PathBuf], deadline: Instant) -> Result<bool, String> {
        let now = stamps(watched);
        if now == self.heard {
            return Ok(false);
        }
        for dir in watched {
            wait_for_mark(dir, deadline)?;
        }
        self.heard = now;
        Ok(true)
    }
}

fn wait_for_mark(dir: &Path, deadline: Instant) -> Result<(), String> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let name = PathBuf::from(format!(
        "{MARK_PREFIX}{}",
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let git = dir.join(GIT_FOLDER);
    let mark = if git.is_dir() { git } else { dir.into() }.join(&name);
    std::fs::write(&mark, "").map_err(|e| format!("{}: {e}", mark.display()))?;
    let heard_of = loop {
        if HEARD_OF.lock().contains(&name) {
            break Ok(());
        }
        if Instant::now() >= deadline {
            break Err(format!("changes in {} are not reported", dir.display()));
        }
        std::thread::sleep(POLL);
    };
    std::fs::remove_file(&mark).ok();
    heard_of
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
