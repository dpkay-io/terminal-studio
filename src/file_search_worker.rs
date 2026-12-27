//! Fuzzy search for files by name, on one thread: the same words can be
//! searched for in several folders (each window's own).

use crate::util::StartThread;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;

use fuzzy_matcher::skim::SkimMatcherV2;
use fuzzy_matcher::FuzzyMatcher;
use parking_lot::Mutex;

/// How deep below the folder files are looked for.
const MAX_DEPTH: usize = 5;
/// The best matches kept.
const MAX_MATCHES: usize = 200;

#[derive(Clone, Debug)]
pub struct FileSearchMatch {
    pub path: PathBuf,
    score: i64,
}

/// What is known of the files asked for in a folder.
#[derive(Clone, Default)]
pub struct Found {
    /// The best match first. Those for the words before, while the new ones
    /// are searched for.
    pub matches: Arc<Vec<FileSearchMatch>>,
    /// Whether they are for the words asked for last.
    pub completed: bool,
    asked: bool,
}

#[derive(Default)]
struct Search {
    /// The words asked for last.
    words: String,
    /// By the folder searched.
    found: HashMap<PathBuf, Found>,
}

struct Job {
    words: String,
    root: PathBuf,
    generation: u64,
}

/// What the thread and the app share.
#[derive(Default)]
struct Shared {
    search: Mutex<Search>,
    /// Counts the words asked for: a job of an earlier count is given up.
    generation: AtomicU64,
}

impl Shared {
    fn is_current(&self, generation: u64) -> bool {
        self.generation.load(Ordering::Acquire) == generation
    }
}

pub struct FileSearchWorker {
    /// Dropped with this, which ends the thread.
    jobs: mpsc::Sender<Job>,
    shared: Arc<Shared>,
}

impl FileSearchWorker {
    pub fn spawn(ctx: egui::Context) -> Self {
        let (jobs, asked) = mpsc::channel::<Job>();
        let shared = Arc::<Shared>::default();
        let worker = Arc::clone(&shared);
        let started = thread::Builder::new()
            .name("file-search-worker".into())
            .spawn_worker(move || {
                let matcher = SkimMatcherV2::default().ignore_case();
                for job in asked {
                    let Some(matches) = find(&matcher, &job, &worker) else {
                        continue;
                    };
                    #[cfg(feature = "testkit")]
                    let _turn = crate::app::testkit::turn("a search");
                    let mut search = worker.search.lock();
                    if worker.is_current(job.generation) {
                        let found = search.found.entry(job.root).or_default();
                        (found.matches, found.completed) = (Arc::new(matches), true);
                        ctx.request_repaint();
                    }
                }
            });
        if let Err(e) = started {
            log::error!("failed to spawn file-search-worker thread: {e}");
        }
        FileSearchWorker { jobs, shared }
    }

    /// Searches for the files under `root` whose names match `words`, unless
    /// that was asked for already. Other words end the search before.
    pub fn search(&self, words: &str, root: &Path) {
        let mut search = self.shared.search.lock();
        if search.words != words {
            self.next_words(&mut search, words);
            for found in search.found.values_mut() {
                (found.asked, found.completed) = (false, false);
            }
        }
        let found = search.found.entry(root.to_path_buf()).or_default();
        if found.asked {
            return;
        }
        found.asked = true;
        let job = Job {
            words: words.to_owned(),
            root: root.to_path_buf(),
            generation: self.shared.generation.load(Ordering::Acquire),
        };
        // Without its thread there is nothing to wait for.
        found.completed = self.jobs.send(job).is_err();
    }

    #[cfg(feature = "testkit")]
    pub fn is_searching(&self) -> bool {
        let search = self.shared.search.lock();
        search.found.values().any(|f| f.asked && !f.completed)
    }

    pub fn found(&self, root: &Path) -> Found {
        let search = self.shared.search.lock();
        search.found.get(root).cloned().unwrap_or_default()
    }

    /// Ends the search. The same words asked for again are a new one.
    pub fn cancel(&self) {
        let mut search = self.shared.search.lock();
        self.next_words(&mut search, "");
        search.found.clear();
    }

    fn next_words(&self, search: &mut Search, words: &str) {
        self.shared.generation.fetch_add(1, Ordering::AcqRel);
        search.words = words.to_owned();
    }
}

impl Drop for FileSearchWorker {
    fn drop(&mut self) {
        // The thread gives up what it is searching for.
        self.shared.generation.fetch_add(1, Ordering::AcqRel);
    }
}

/// None once other words were asked for.
fn find(matcher: &SkimMatcherV2, job: &Job, shared: &Shared) -> Option<Vec<FileSearchMatch>> {
    let is_current = || shared.is_current(job.generation);
    let mut files = Vec::new();
    collect_files(&job.root, &mut files, MAX_DEPTH, &is_current);
    let mut matches: Vec<FileSearchMatch> = files
        .into_iter()
        .filter_map(|(name, path)| {
            let score = matcher.fuzzy_match(&name, &job.words)?;
            Some(FileSearchMatch { path, score })
        })
        .collect();
    // Equal ones by path: the disk gives them in any order.
    matches.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
    matches.truncate(MAX_MATCHES);
    is_current().then_some(matches)
}

fn collect_files(
    root: &Path,
    out: &mut Vec<(String, PathBuf)>,
    max_depth: usize,
    is_current: &impl Fn() -> bool,
) {
    if max_depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        if !is_current() {
            return;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, out, max_depth - 1, is_current);
        } else {
            out.push((name, path));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{Duration, Instant};

    fn folder_with(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for file in files {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        dir
    }

    /// The paths found, from `root`.
    fn found(worker: &FileSearchWorker, words: &str, root: &Path) -> Vec<String> {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            worker.search(words, root);
            let Found {
                matches, completed, ..
            } = worker.found(root);
            if completed {
                let path = |m: &FileSearchMatch| m.path.strip_prefix(root).unwrap().to_owned();
                let shown = |m| path(m).to_string_lossy().replace('\\', "/");
                return matches.iter().map(shown).collect();
            }
            assert!(Instant::now() < until, "never found");
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn worker() -> FileSearchWorker {
        FileSearchWorker::spawn(egui::Context::default())
    }

    #[test]
    fn finds_files_by_name_in_any_case_but_no_hidden_ones() {
        let dir = folder_with(&["myfile.txt", "other.rs", "README.md", ".hidden_file"]);
        let worker = worker();
        assert_eq!(found(&worker, "myfile", dir.path()), ["myfile.txt"]);
        assert_eq!(found(&worker, "Readme", dir.path()), ["README.md"]);
        assert_eq!(found(&worker, "file", dir.path()), ["myfile.txt"]);
        assert!(found(&worker, "nowhere", dir.path()).is_empty());
    }

    #[test]
    fn equal_matches_are_listed_by_path() {
        let files = ["b/same.txt", "c/same.txt", "a/same.txt", "d/same.txt"];
        let dir = folder_with(&files);
        let by_path = ["a/same.txt", "b/same.txt", "c/same.txt", "d/same.txt"];
        assert_eq!(found(&worker(), "same", dir.path()), by_path);
    }

    /// The bug: two windows on different folders ended each other's search
    /// in every frame, and neither showed anything.
    #[test]
    fn the_same_words_are_searched_for_in_several_folders() {
        let [one, two] = [folder_with(&["one.txt"]), folder_with(&["two.txt"])];
        let worker = worker();
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let both = [&one, &two].map(|dir| {
                worker.search("txt", dir.path());
                worker.found(dir.path())
            });
            if both.iter().all(|found| found.completed) {
                let paths = both.each_ref().map(|found| found.matches[0].path.clone());
                let [one, two] = [one.path().join("one.txt"), two.path().join("two.txt")];
                assert_eq!(paths, [one, two]);
                break;
            }
            assert!(Instant::now() < until, "never both");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn what_was_found_stays_while_other_words_are_searched_for() {
        let dir = folder_with(&["a.txt"]);
        let worker = worker();
        assert_eq!(found(&worker, "txt", dir.path()), ["a.txt"]);
        worker.search("nowhere", Path::new("/no/such/folder"));
        let before = worker.found(dir.path());
        assert!(!before.completed);
        assert_eq!(before.matches[0].path, dir.path().join("a.txt"));
    }

    #[test]
    fn a_cancelled_search_starts_anew() {
        let dir = folder_with(&["a.txt"]);
        let worker = worker();
        assert_eq!(found(&worker, "txt", dir.path()), ["a.txt"]);
        fs::write(dir.path().join("b.txt"), "").unwrap();
        assert_eq!(found(&worker, "txt", dir.path()), ["a.txt"]);
        worker.cancel();
        assert_eq!(found(&worker, "txt", dir.path()), ["a.txt", "b.txt"]);
    }

    #[test]
    fn a_thread_that_is_gone_is_not_waited_for() {
        let (jobs, _) = mpsc::channel();
        let shared = Arc::default();
        let worker = FileSearchWorker { jobs, shared };
        worker.search("txt", Path::new("/"));
        let found = worker.found(Path::new("/"));
        assert!(found.completed && found.matches.is_empty());
    }

    fn names_in(dir: &Path, is_current: bool) -> Vec<String> {
        let mut files = Vec::new();
        collect_files(dir, &mut files, MAX_DEPTH, &|| is_current);
        let mut names: Vec<String> = files.into_iter().map(|(name, _)| name).collect();
        names.sort();
        names
    }

    #[test]
    fn files_are_collected_from_folders_not_hidden_nor_too_deep() {
        let dir = folder_with(&[
            "a.txt",
            "sub/b.rs",
            ".hidden/inside.txt",
            "1/2/3/4/deepest.txt",
            "1/2/3/4/5/too_deep.txt",
        ]);
        assert_eq!(names_in(dir.path(), true), ["a.txt", "b.rs", "deepest.txt"]);
        assert!(names_in(dir.path(), false).is_empty(), "given up");
        assert!(names_in(&dir.path().join("missing"), true).is_empty());
    }
}
