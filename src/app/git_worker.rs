//! The threads git runs on: one that reads and makes quick changes, in the
//! order they were asked for, and one for each change that may take long (a
//! push, a commit's hooks). After every change the repository is read again,
//! also when git refused, so the panel shows what is there.

use crate::util::StartThread;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

use parking_lot::Mutex;

use super::commit_dialog::{Amend, FailedCommit, LastCommit};
use super::git_change::{Change, Outcome};
use super::git_commits::{commit, last_commit, unpushed, CommitLine};
use super::git_file_diff::FileDiff;
use super::git_state::GitState;

/// How often the thread looks whether the app is gone.
const ALIVE_CHECK: Duration = Duration::from_secs(1);
const CRASHED: &str = "The app ran into a problem of its own.";

/// Where a change is made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct GitPlace {
    /// The folder of the tab it was asked from: its panel is brought up to
    /// date.
    pub(super) cwd: PathBuf,
    /// The repository's top folder, which git's paths are from.
    pub(super) root: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Read {
    State(PathBuf),
    Unpushed(PathBuf),
    /// The changes to one file (absolute path).
    Diff(PathBuf),
}

enum Job {
    Read(Read),
    Change(GitPlace, Change),
    Commit {
        cwd: PathBuf,
        message: String,
        amend: Amend,
    },
    LastCommit(PathBuf, mpsc::Sender<Option<LastCommit>>),
    /// Answer once every job before it is done.
    #[cfg(feature = "testkit")]
    Answer(mpsc::Sender<()>),
}

/// How a change ended.
#[derive(Debug, PartialEq)]
pub(super) struct Changed {
    pub(super) place: GitPlace,
    pub(super) change: Change,
    pub(super) outcome: Result<Outcome, String>,
}

/// What the threads found out since the app last asked.
#[derive(Default)]
pub(super) struct GitResults {
    pub(super) states: HashMap<PathBuf, Result<GitState, String>>,
    pub(super) unpushed: HashMap<PathBuf, Vec<CommitLine>>,
    pub(super) diffs: HashMap<PathBuf, FileDiff>,
    pub(super) changes: Vec<Changed>,
    pub(super) commits: Vec<Result<(), FailedCommit>>,
}

struct Shared {
    tx: mpsc::Sender<Job>,
    results: Mutex<GitResults>,
    /// Asked for and not begun: asking again changes nothing.
    queued: Mutex<HashSet<Read>>,
    /// The folders the user asked to read again.
    refreshing: Mutex<HashSet<PathBuf>>,
    /// Stagings asked for whose result is not there yet.
    staging: AtomicUsize,
    /// Changes that take long, by repository.
    under_way: Mutex<Vec<(PathBuf, Change)>>,
    alive: AtomicBool,
    ctx: egui::Context,
}

impl Shared {
    fn ask(&self, read: Read) {
        if self.queued.lock().insert(read.clone()) {
            let _ = self.tx.send(Job::Read(read));
        }
    }

    fn read(&self, read: &Read) {
        // From here on what changes may be missed: asking again counts.
        self.queued.lock().remove(read);
        match read {
            Read::State(cwd) => {
                let state = GitState::read(cwd);
                self.results.lock().states.insert(cwd.clone(), state);
                self.refreshing.lock().remove(cwd);
            }
            Read::Unpushed(cwd) => {
                let commits = unpushed(cwd);
                self.results.lock().unpushed.insert(cwd.clone(), commits);
            }
            Read::Diff(file) => {
                let diff = FileDiff::read(file);
                self.results.lock().diffs.insert(file.clone(), diff);
            }
        }
    }

    fn make(&self, place: GitPlace, change: Change) {
        let made = std::panic::AssertUnwindSafe(|| change.make(&place.root));
        let outcome = std::panic::catch_unwind(made).unwrap_or_else(|_| Err(CRASHED.into()));
        if change.moves_head() {
            self.ask(Read::Unpushed(place.cwd.clone()));
        }
        self.results.lock().changes.push(Changed {
            place,
            change,
            outcome,
        });
    }

    fn commit(&self, cwd: &Path, message: String, amend: Amend) {
        let result = commit(cwd, message, amend);
        self.ask(Read::State(cwd.to_path_buf()));
        self.ask(Read::Unpushed(cwd.to_path_buf()));
        self.results.lock().commits.push(result);
    }

    fn run(self: &Arc<Self>, job: Job) {
        match job {
            Job::Read(read) => self.read(&read),
            Job::Change(place, change) if change.takes_long() => {
                let under_way = UnderWay {
                    shared: Arc::clone(self),
                    entry: (place.root.clone(), change.clone()),
                };
                self.apart(move || {
                    let cwd = place.cwd.clone();
                    under_way.shared.make(place, change);
                    under_way.shared.ask(Read::State(cwd));
                });
            }
            Job::Change(place, change) => {
                let cwd = place.cwd.clone();
                let staged = change.is_staging().then(|| Staged(self));
                self.make(place, change);
                let state = GitState::read(&cwd);
                // In one: the app takes this state and asks right after
                // whether more stagings are to come.
                let mut results = self.results.lock();
                results.states.insert(cwd.clone(), state);
                drop(staged);
                drop(results);
                self.refreshing.lock().remove(&cwd);
            }
            Job::Commit {
                cwd,
                message,
                amend,
            } => {
                let shared = Arc::clone(self);
                self.apart(move || shared.commit(&cwd, message, amend));
            }
            Job::LastCommit(cwd, answer) => {
                // The dialog may be closed by now.
                let _ = answer.send(last_commit(&cwd));
            }
            #[cfg(feature = "testkit")]
            Job::Answer(_) => {} // answered before
        }
    }

    /// Runs `work` on a thread of its own, so that reading goes on; here
    /// when the system has no thread to give.
    fn apart(&self, work: impl FnOnce() + Send + 'static) {
        let work = Arc::new(Mutex::new(Some(work)));
        let (theirs, ctx) = (Arc::clone(&work), self.ctx.clone());
        let started = thread::Builder::new()
            .name("git-long-change".into())
            .spawn_tracked(move || {
                let work = theirs.lock().take();
                if let Some(work) = work {
                    work();
                }
                ctx.request_repaint();
            });
        if let Err(e) = started {
            log::error!("failed to spawn a git thread: {e}");
            let work = work.lock().take();
            if let Some(work) = work {
                work();
            }
        }
    }
}

/// Counts a staging as done, however it ends.
struct Staged<'a>(&'a Shared);

impl Drop for Staged<'_> {
    fn drop(&mut self) {
        self.0.staging.fetch_sub(1, Ordering::Release);
    }
}

/// Takes a long change off the list of those under way, however it ends.
struct UnderWay {
    shared: Arc<Shared>,
    entry: (PathBuf, Change),
}

impl Drop for UnderWay {
    fn drop(&mut self) {
        let mut under_way = self.shared.under_way.lock();
        if let Some(at) = under_way.iter().position(|entry| *entry == self.entry) {
            under_way.remove(at);
        }
    }
}

pub(super) struct GitWorker(Arc<Shared>);

impl GitWorker {
    pub(super) fn spawn(ctx: egui::Context) -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        let shared = Arc::new(Shared {
            tx,
            results: Mutex::default(),
            queued: Mutex::default(),
            refreshing: Mutex::default(),
            staging: AtomicUsize::new(0),
            under_way: Mutex::default(),
            alive: AtomicBool::new(true),
            ctx,
        });
        let working = Arc::clone(&shared);
        let started = thread::Builder::new()
            .name("git-worker".into())
            .spawn_worker(move || {
                while working.alive.load(Ordering::Acquire) {
                    let Ok(job) = rx.recv_timeout(ALIVE_CHECK) else {
                        continue;
                    };
                    #[cfg(feature = "testkit")]
                    if let Job::Answer(done) = &job {
                        done.send(()).ok();
                        continue; // nothing to draw
                    }
                    #[cfg(feature = "testkit")]
                    let _turn = super::testkit::turn("the git worker");
                    let run = std::panic::AssertUnwindSafe(|| working.run(job));
                    if std::panic::catch_unwind(run).is_err() {
                        log::error!("panic in git-worker job processing");
                        working.refreshing.lock().clear();
                    }
                    working.ctx.request_repaint();
                }
            });
        if let Err(e) = started {
            log::error!("failed to spawn git-worker thread: {e}");
        }
        Self(shared)
    }

    /// Asks for the state of the repository around `cwd`, and its commits to
    /// push.
    pub(super) fn read(&self, cwd: &Path) {
        self.0.ask(Read::State(cwd.to_path_buf()));
        self.0.ask(Read::Unpushed(cwd.to_path_buf()));
    }

    /// [`GitWorker::read`] because the user asked: it shows as going on.
    pub(super) fn refresh(&self, cwd: &Path) {
        self.0.refreshing.lock().insert(cwd.to_path_buf());
        self.read(cwd);
    }

    pub(super) fn is_refreshing(&self, cwd: &Path) -> bool {
        self.0.refreshing.lock().contains(cwd)
    }

    /// Asks for the changes to `file` (absolute).
    pub(super) fn diff(&self, file: &Path) {
        self.0.ask(Read::Diff(file.to_path_buf()));
    }

    pub(super) fn change(&self, place: GitPlace, change: Change) {
        if change.is_staging() {
            self.0.staging.fetch_add(1, Ordering::Release);
        }
        if change.takes_long() {
            let entry = (place.root.clone(), change.clone());
            self.0.under_way.lock().push(entry);
        }
        let _ = self.0.tx.send(Job::Change(place, change));
    }

    pub(super) fn is_staging(&self) -> bool {
        self.0.staging.load(Ordering::Acquire) > 0
    }

    /// The changes to the repository `root` that take long and are not done.
    pub(super) fn under_way(&self, root: &Path) -> Vec<Change> {
        let under_way = self.0.under_way.lock();
        let here = under_way.iter().filter(|(place, _)| place == root);
        here.map(|(_, change)| change.clone()).collect()
    }

    pub(super) fn commit(&self, cwd: &Path, message: String, amend: Amend) {
        let _ = self.0.tx.send(Job::Commit {
            cwd: cwd.to_path_buf(),
            message,
            amend,
        });
    }

    /// Asks for the last commit as it is now. The answer is `None` when
    /// there is no commit yet.
    pub(super) fn ask_last_commit(&self, cwd: &Path) -> mpsc::Receiver<Option<LastCommit>> {
        let (answer, receiver) = mpsc::channel();
        let _ = self.0.tx.send(Job::LastCommit(cwd.to_path_buf(), answer));
        receiver
    }

    /// The worker answers once every job so far is done.
    #[cfg(feature = "testkit")]
    pub(super) fn ask_worker(&self) -> mpsc::Receiver<()> {
        let (done, answer) = mpsc::channel();
        self.0.tx.send(Job::Answer(done)).ok();
        answer
    }

    /// Whether any long change is not done.
    #[cfg(feature = "testkit")]
    pub(super) fn is_at_a_long_change(&self) -> bool {
        !self.0.under_way.lock().is_empty()
    }

    pub(super) fn take_results(&self) -> GitResults {
        std::mem::take(&mut *self.0.results.lock())
    }
}

impl Drop for GitWorker {
    fn drop(&mut self) {
        self.0.alive.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::git_test_repo::TestRepo;

    const PATIENCE: Duration = Duration::from_secs(10);

    fn worker() -> GitWorker {
        GitWorker::spawn(egui::Context::default())
    }

    /// Waits until `done`, given the results so far.
    fn wait_for(worker: &GitWorker, done: impl Fn(&GitResults) -> bool) -> GitResults {
        let start = std::time::Instant::now();
        loop {
            let results = worker.0.results.lock();
            if done(&results) {
                drop(results);
                return worker.take_results();
            }
            drop(results);
            assert!(start.elapsed() < PATIENCE, "it takes too long");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn place(repo: &TestRepo, folder: &str) -> GitPlace {
        GitPlace {
            cwd: repo.root().join(folder),
            root: repo.root().to_path_buf(),
        }
    }

    fn files_of(results: &GitResults, cwd: &Path) -> Vec<(String, bool)> {
        let state = results.states[cwd].as_ref().expect("git reads it");
        let files = state.files.iter();
        files.map(|f| (f.path.clone(), f.staged)).collect()
    }

    #[test]
    fn a_repository_is_read_and_a_folder_git_cant_read_says_why() {
        let repo = TestRepo::empty();
        repo.write("a.txt", "a\n");
        let nowhere = tempfile::tempdir().unwrap();
        let worker = worker();
        worker.refresh(repo.root());
        worker.read(nowhere.path());
        let results = wait_for(&worker, |r| r.states.len() == 2 && r.unpushed.len() == 2);
        assert_eq!(files_of(&results, repo.root()), [("a.txt".into(), false)]);
        assert!(results.states[nowhere.path()].is_err());
        assert!(!worker.is_refreshing(repo.root()));
    }

    /// Paths are from the repository's top folder, whatever folder the
    /// terminal is in; its panel is brought up to date.
    #[test]
    fn a_change_is_made_from_the_top_folder_and_read_for_the_terminals() {
        let repo = TestRepo::with(&[("sub/deep.txt", "a\n")]);
        repo.write("sub/deep.txt", "b\n");
        let worker = worker();
        let sub = place(&repo, "sub");
        worker.change(sub.clone(), Change::Stage("sub/deep.txt".into()));
        let results = wait_for(&worker, |r| r.states.contains_key(&sub.cwd));
        assert_eq!(
            files_of(&results, &sub.cwd),
            [("sub/deep.txt".into(), true)]
        );
        assert_eq!(results.changes[0].outcome, Ok(Outcome::Done));

        worker.change(sub.clone(), Change::Ignore("sub/deep.txt".into()));
        wait_for(&worker, |r| r.states.contains_key(&sub.cwd));
        assert_eq!(repo.read(".gitignore"), "sub/deep.txt\n");
    }

    /// The bug: the panel went on showing a file git refused to stage as
    /// staged.
    #[test]
    fn a_refused_change_is_told_and_the_state_read_again() {
        let repo = TestRepo::empty();
        repo.write("a.txt", "a\n");
        repo.write(".git/index.lock", "");
        let worker = worker();
        let top = place(&repo, "");
        worker.change(top.clone(), Change::Stage("a.txt".into()));
        let results = wait_for(&worker, |r| !r.states.is_empty());
        assert_eq!(files_of(&results, &top.cwd), [("a.txt".into(), false)]);
        let why = results.changes[0].outcome.as_ref().unwrap_err();
        assert!(why.contains("index.lock"), "{why}");
        assert!(!worker.is_staging());
    }

    #[test]
    fn a_push_is_under_way_until_it_ends() {
        let repo = TestRepo::with(&[("a.txt", "a\n")]);
        let worker = worker();
        let push = Change::Push { force: false };
        worker.change(place(&repo, ""), push.clone());
        assert_eq!(worker.under_way(Path::new("/elsewhere")), []);
        let results = wait_for(&worker, |r| !r.changes.is_empty() && !r.states.is_empty());
        assert_eq!(results.changes[0].change, push);
        assert!(results.changes[0].outcome.is_err(), "there is no origin");
        while !worker.under_way(repo.root()).is_empty() {
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_diff_is_read_as_often_as_it_is_asked_for() {
        let repo = TestRepo::empty();
        let file = repo.root().join("a.txt");
        let worker = worker();
        for text in ["one\n", "two\n"] {
            repo.write("a.txt", text);
            worker.diff(&file);
            let results = wait_for(&worker, |r| r.diffs.contains_key(&file));
            assert_eq!(results.diffs[&file].new_content, text);
        }
    }

    #[test]
    fn a_refused_commit_gives_its_message_and_the_reason_back() {
        let repo = TestRepo::empty();
        repo.write("src/a.txt", "a\n");
        // Nothing is staged, which git refuses on every system.
        let worker = worker();
        let folder = repo.root().join("src");
        worker.commit(&folder, "typed with care".into(), Amend::No);
        let mut results = wait_for(&worker, |r| !r.commits.is_empty());
        let failed = results.commits.remove(0).unwrap_err();
        assert_eq!(failed.message, "typed with care");
        assert_eq!(failed.folder, repo.root(), "kept for the whole repository");
        assert!(!failed.amend);
        assert!(!failed.reason.trim().is_empty(), "{failed:?}");
        assert_eq!(failed.head, None, "there is no commit yet");
        let last = worker.ask_last_commit(&folder).recv_timeout(PATIENCE);
        assert_eq!(last, Ok(None));
    }
}
