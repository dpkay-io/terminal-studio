use crate::util::StartThread;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use notify::event::ModifyKind;
use notify::{Event, EventKind, RecursiveMode};

use super::file_browser::DirData;
use super::folder_listings::{list_folder, Listing};
use super::folder_watches::FolderWatches;
use super::git_commits::CommitLine;
use super::git_state::GitState;
use super::git_worker::GitPlace;

/// Results produced by the watcher worker thread, consumed by the UI thread.
pub(super) enum WatchResult {
    /// A new directory was added to the watch set.
    DirAdded { path: PathBuf, data: DirData },
    /// A directory was removed from the watch set.
    DirRemoved(PathBuf),
    /// What a watched folder holds now (something was added or removed).
    DirListed { dir: PathBuf, listing: Listing },
    /// Something was added, removed or renamed in these folders, watched or
    /// below one that is.
    FoldersChanged(HashSet<PathBuf>),
    /// More changed than the system could tell: any folder may have.
    ChangesMissed,
    /// A file open in a tab was modified on disk (without its content).
    FileModified(PathBuf),
    /// A file open in a tab is gone from the disk.
    FileRemoved(PathBuf),
    /// A directory needs a git refresh (debounced).
    GitRefreshNeeded(PathBuf),
}

/// What changed since the last frame, for those who show it.
#[derive(Default)]
pub(super) struct Changes {
    /// Files open in tabs: modified, or gone.
    pub(super) modified: Vec<PathBuf>,
    pub(super) removed: Vec<PathBuf>,
    /// Folders something was added to, removed from or renamed in.
    pub(super) folders: HashSet<PathBuf>,
    /// More changed than is said here.
    pub(super) missed_some: bool,
}

/// The worker's end of the results. A result is only taken in when a frame is
/// drawn, so sending one always asks for a frame.
struct ResultSender {
    results: mpsc::Sender<WatchResult>,
    ctx: egui::Context,
}

impl ResultSender {
    fn send(&self, result: WatchResult) {
        // Nobody receives any more once the app is quitting.
        if self.results.send(result).is_ok() {
            self.ctx.request_repaint();
        }
    }
}

/// Commands sent from the UI thread to the watcher worker.
enum WatchCommand {
    /// Update the set of CWDs to watch.
    SyncCwds(Vec<PathBuf>),
    /// Answer once all before it, and the file events so far, are done.
    #[cfg(feature = "testkit")]
    Answer(mpsc::Sender<()>),
    /// The files open in tabs.
    SyncOpenFiles(HashSet<PathBuf>),
    Shutdown,
}

/// How long the worker sleeps between two looks at its commands and events.
const WORKER_PAUSE: Duration = Duration::from_millis(50);
/// The same in a scenario test, which waits for a look after every frame.
#[cfg(feature = "testkit")]
const WORKER_PAUSE_IN_SCENARIOS: Duration = Duration::from_millis(1);

fn worker_pause() -> Duration {
    #[cfg(feature = "testkit")]
    if super::testkit::is_running() {
        return WORKER_PAUSE_IN_SCENARIOS;
    }
    WORKER_PAUSE
}

pub(super) struct WatchState {
    cmd_tx: mpsc::Sender<WatchCommand>,
    result_rx: mpsc::Receiver<WatchResult>,
    _alive: Arc<std::sync::atomic::AtomicBool>,

    // Owned by UI thread — updated from WatchResults.
    pub(super) dir_data: HashMap<PathBuf, DirData>,
    pub(super) last_sync: Instant,
    pub(super) last_session_count: usize,
    /// What the worker was last told to watch.
    asked: HashSet<PathBuf>,
}

impl Drop for WatchState {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(WatchCommand::Shutdown);
    }
}

impl WatchState {
    pub(super) fn new(ctx: egui::Context) -> Option<Self> {
        let (cmd_tx, cmd_rx) = mpsc::channel::<WatchCommand>();
        let (result_tx, result_rx) = mpsc::channel::<WatchResult>();
        let alive = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let alive_clone = Arc::clone(&alive);

        let results = ResultSender {
            results: result_tx,
            ctx,
        };
        thread::Builder::new()
            .name("watcher-sync".into())
            .spawn_worker(move || {
                watcher_thread(cmd_rx, results, alive_clone);
            })
            .ok()?;

        Some(WatchState {
            cmd_tx,
            result_rx,
            _alive: alive,
            dir_data: HashMap::new(),
            last_sync: crate::clock::now(),
            last_session_count: 0,
            asked: HashSet::new(),
        })
    }

    /// Send the current session CWDs to the worker for sync.
    /// This is cheap — just sends a Vec over a channel.
    pub(super) fn request_sync(&mut self, cwds: Vec<PathBuf>) {
        self.asked = cwds.iter().cloned().collect();
        // One that was deleted is no longer watched, so the worker does not
        // say that it is let go.
        self.dir_data
            .retain(|folder, _| self.asked.contains(folder));
        let _ = self.cmd_tx.send(WatchCommand::SyncCwds(cwds));
    }

    /// Whether `folder` was in the last sync; one that is gone is not read,
    /// but was asked for.
    pub(super) fn was_asked_for(&self, folder: &Path) -> bool {
        self.asked.contains(folder)
    }

    pub(super) fn sync_open_files(&self, paths: HashSet<PathBuf>) {
        let _ = self.cmd_tx.send(WatchCommand::SyncOpenFiles(paths));
    }

    /// The worker answers once it has done all it was sent and heard of so far.
    #[cfg(feature = "testkit")]
    pub(super) fn ask_worker(&self) -> mpsc::Receiver<()> {
        let (done, answer) = mpsc::channel();
        self.cmd_tx.send(WatchCommand::Answer(done)).ok();
        answer
    }

    /// Drain all pending results from the worker thread.
    pub(super) fn drain_results(&mut self) -> Changes {
        let mut changes = Changes::default();
        let mut git_refreshes = Vec::new();

        while let Ok(result) = self.result_rx.try_recv() {
            match result {
                WatchResult::DirAdded { path, mut data } => {
                    let existing = self.dir_data.get(&path);
                    let is_same_repository = |of: &&DirData| of.git_root == data.git_root;
                    if let Some(existing) = existing.filter(is_same_repository) {
                        data.git = existing.git.clone();
                        data.git_unpushed = existing.git_unpushed.clone();
                    }
                    self.dir_data.insert(path, data);
                }
                WatchResult::DirRemoved(path) => {
                    self.dir_data.remove(&path);
                }
                WatchResult::DirListed { dir, listing } => {
                    if let Some(data) = self.dir_data.get_mut(&dir) {
                        data.listing = listing;
                    }
                }
                WatchResult::FoldersChanged(folders) => changes.folders.extend(folders),
                WatchResult::ChangesMissed => changes.missed_some = true,
                WatchResult::FileModified(path) => changes.modified.push(path),
                WatchResult::FileRemoved(path) => changes.removed.push(path),
                WatchResult::GitRefreshNeeded(dir) => {
                    git_refreshes.push(dir);
                }
            }
        }

        // Mark git_refresh_at on the UI-side DirData so the existing
        // git worker integration picks them up via take_pending_git_refreshes().
        let now = crate::clock::now();
        for dir in git_refreshes {
            if let Some(data) = self.dir_data.get_mut(&dir) {
                data.git_refresh_at.get_or_insert(now);
            }
        }

        changes
    }

    pub(super) fn take_pending_git_refreshes(&mut self) -> Vec<PathBuf> {
        // `git_refresh_at` is also stamped on the watcher thread
        // (`DirData::new`): every side must read `crate::clock`.
        let now = crate::clock::now();
        let mut dirs = Vec::new();
        for (dir, data) in &mut self.dir_data {
            if data.git_refresh_at.map(|t| now >= t).unwrap_or(false) {
                data.git_refresh_at = None;
                dirs.push(dir.clone());
            }
        }
        dirs
    }

    /// The state read for a folder is that of every folder of its repository.
    /// Why it can't be read may be the folder's own: it may be gone.
    pub(super) fn apply_git_state(&mut self, place: &GitPlace, state: &Result<GitState, String>) {
        for (dir, data) in &mut self.dir_data {
            let same_repository = data.git_root.as_ref() == Some(&place.root);
            if *dir == place.cwd || (same_repository && state.is_ok()) {
                data.git = Some(state.clone());
            }
        }
    }

    pub(super) fn apply_unpushed(&mut self, dir: &Path, commits: Vec<CommitLine>) {
        if let Some(data) = self.dir_data.get_mut(dir) {
            data.git_unpushed = commits;
        }
    }
}

#[cfg(test)]
impl WatchState {
    fn new_for_test() -> (Self, mpsc::Sender<WatchResult>) {
        let (cmd_tx, _cmd_rx) = mpsc::channel::<WatchCommand>();
        let (result_tx, result_rx) = mpsc::channel::<WatchResult>();
        let alive = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let ws = WatchState {
            cmd_tx,
            result_rx,
            _alive: alive,
            dir_data: HashMap::new(),
            last_sync: crate::clock::now(),
            last_session_count: 0,
            asked: HashSet::new(),
        };
        (ws, result_tx)
    }
}

// ── Worker thread ────────────────────────────────────────────────────────────

fn cached_git_root(cache: &mut HashMap<PathBuf, Option<PathBuf>>, path: &Path) -> Option<PathBuf> {
    if let Some(cached) = cache.get(path) {
        return cached.clone();
    }
    let result = crate::util::find_git_root(path);
    cache.insert(path.to_path_buf(), result.clone());
    result
}

/// More than this between two looks of the worker (a large install) are not
/// kept one by one: everything on show is read again.
const MAX_PENDING_EVENTS: usize = 500;
/// And not more often than this, however long it goes on.
const READ_AGAIN_EVERY: Duration = Duration::from_secs(1);
/// Git is asked this long after the first change, for the ones that follow.
const GIT_DEBOUNCE: Duration = Duration::from_secs(1);

/// What the system reported and the worker has not looked at yet.
#[derive(Default)]
struct Pending {
    events: Vec<Event>,
    missed_some: bool,
}

impl Pending {
    fn add(&mut self, event: Event) {
        self.missed_some |= event.need_rescan();
        // That a file was read changes nothing.
        if event.kind.is_access() {
            return;
        }
        if self.events.len() < MAX_PENDING_EVENTS {
            self.events.push(event);
        } else {
            self.missed_some = true;
        }
    }
}

/// When everything on show is read again, after changes were missed.
#[derive(Default)]
struct ReadAgain {
    due: Option<Instant>,
    last: Option<Instant>,
}

impl ReadAgain {
    fn missed_some(&mut self, now: Instant) {
        let earliest = self.last.map_or(now, |last| last + READ_AGAIN_EVERY);
        self.due.get_or_insert(earliest.max(now));
    }

    /// Whether to do it now; true once for each time it is due.
    fn take_due(&mut self, now: Instant) -> bool {
        if self.due.is_none_or(|due| now < due) {
            return false;
        }
        *self = Self {
            due: None,
            last: Some(now),
        };
        true
    }
}

/// What the worker knows of the folders it watches.
struct WorkerState {
    folders: FolderWatches,
    /// Folders asked for that can't be watched, mostly because they are gone:
    /// what is known of them was told once.
    unwatched: HashSet<PathBuf>,
    /// Whether each watched folder is in a repository.
    is_git: HashMap<PathBuf, bool>,
    git_roots: HashMap<PathBuf, Option<PathBuf>>,
    /// When git is to be asked again.
    git_refresh_pending: HashMap<PathBuf, Instant>,
    /// The files open in tabs.
    open_files: HashSet<PathBuf>,
    results: ResultSender,
}

impl WorkerState {
    fn new(folders: FolderWatches, results: ResultSender) -> Self {
        Self {
            folders,
            unwatched: HashSet::new(),
            is_git: HashMap::new(),
            git_roots: HashMap::new(),
            git_refresh_pending: HashMap::new(),
            open_files: HashSet::new(),
            results,
        }
    }

    /// `dir` is watched, or something else than it was: its `.git` is watched
    /// too, and what it holds is sent.
    fn tell_of_folder(&mut self, dir: &Path) {
        let git_root = cached_git_root(&mut self.git_roots, dir);
        let git_dir = git_root.as_ref().map(|root| root.join(".git"));
        if let Some(git_dir) = git_dir.filter(|git_dir| git_dir.is_dir()) {
            if !self.folders.git_dirs.contains_key(&git_dir)
                && self.folders.watch(&git_dir, RecursiveMode::NonRecursive)
            {
                self.folders.git_dirs.insert(git_dir, dir.to_path_buf());
            }
        }
        self.is_git.insert(dir.to_path_buf(), git_root.is_some());
        self.results.send(WatchResult::DirAdded {
            path: dir.to_path_buf(),
            data: DirData::new(dir),
        });
    }

    /// A program may remove a file to write it again: what counts is what is
    /// there now.
    fn tell_of_file(&self, file: &Path) {
        self.results.send(if crate::util::is_missing(file) {
            WatchResult::FileRemoved(file.to_path_buf())
        } else {
            WatchResult::FileModified(file.to_path_buf())
        });
    }

    /// Goes on with the folders that are now in the place of watched ones.
    fn renew_replaced(&mut self) {
        for dir in self.folders.replaced() {
            self.folders.watch_again(&dir);
            if let Some(cwd) = self.folders.git_dirs.get(&dir) {
                self.results
                    .send(WatchResult::GitRefreshNeeded(cwd.clone()));
            }
            if self.folders.watched.contains(&dir) {
                self.git_roots.remove(&dir);
                self.tell_of_folder(&dir);
                for file in self.open_files.iter().filter(|file| file.starts_with(&dir)) {
                    self.tell_of_file(file);
                }
            }
        }
    }

    /// Changes were missed: everything on show is read again.
    fn read_all_again(&mut self) {
        for dir in &self.folders.watched {
            self.results.send(WatchResult::DirListed {
                dir: dir.clone(),
                listing: list_folder(dir),
            });
        }
        let outside_git = self.is_git.iter().filter(|(_, is_git)| !**is_git);
        for dir in outside_git.map(|(dir, _)| dir.clone()).collect::<Vec<_>>() {
            // That it became a repository may be among what was missed.
            self.git_roots.remove(&dir);
            if cached_git_root(&mut self.git_roots, &dir).is_some() {
                self.tell_of_folder(&dir);
            }
        }
        let due = crate::clock::now() + GIT_DEBOUNCE;
        for (dir, _) in self.is_git.iter().filter(|(_, is_git)| **is_git) {
            self.git_refresh_pending.entry(dir.clone()).or_insert(due);
        }
        for file in &self.open_files {
            self.tell_of_file(file);
        }
        self.results.send(WatchResult::ChangesMissed);
        self.renew_replaced();
    }

    /// The watched folders that show `path`: the nearest one it is in, and,
    /// for something in a `.git`, all of that repository.
    fn folders_showing(&mut self, path: &Path) -> Vec<PathBuf> {
        let Some(folder) = path.parent() else {
            return Vec::new();
        };
        let watched = &self.folders.watched;
        if !self.folders.git_dirs.contains_key(folder) {
            let nearest = folder.ancestors().find(|above| watched.contains(*above));
            return nearest.map(Path::to_path_buf).into_iter().collect();
        }
        let root = folder.parent();
        let (is_git, git_roots) = (&self.is_git, &mut self.git_roots);
        watched
            .iter()
            .filter(|dir| is_git.get(*dir).copied().unwrap_or(false))
            .filter(|dir| cached_git_root(git_roots, dir).as_deref() == root)
            .cloned()
            .collect()
    }
}

fn watcher_thread(
    cmd_rx: mpsc::Receiver<WatchCommand>,
    results: ResultSender,
    alive: Arc<std::sync::atomic::AtomicBool>,
) {
    let pending: Arc<Mutex<Pending>> = Arc::default();
    let reported = Arc::clone(&pending);

    let watcher = match notify::recommended_watcher(move |res: notify::Result<Event>| {
        if let Ok(event) = res {
            #[cfg(feature = "testkit")]
            if super::testkit::is_mark(&event) {
                return;
            }
            reported.lock().add(event);
        }
    }) {
        Ok(w) => w,
        Err(_) => return,
    };

    let mut state = WorkerState::new(FolderWatches::new(watcher), results);
    let mut read_again = ReadAgain::default();

    while alive.load(std::sync::atomic::Ordering::Relaxed) {
        #[cfg(feature = "testkit")]
        let mut to_answer = Vec::new();
        // Process commands (non-blocking drain).
        loop {
            match cmd_rx.try_recv() {
                Ok(WatchCommand::SyncCwds(cwds)) => {
                    #[cfg(feature = "testkit")]
                    let _turn = super::testkit::turn("the folders to watch");
                    sync_cwds(&mut state, &cwds);
                }
                Ok(WatchCommand::SyncOpenFiles(paths)) => state.open_files = paths,
                #[cfg(feature = "testkit")]
                Ok(WatchCommand::Answer(done)) => to_answer.push(done),
                Ok(WatchCommand::Shutdown) => return,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        }

        // Process filesystem events.
        let Pending {
            events,
            missed_some,
        } = std::mem::take(&mut *pending.lock());

        #[cfg(feature = "testkit")]
        let _turn = (missed_some || !events.is_empty())
            .then(|| super::testkit::turn(super::testkit::FILE_EVENTS));
        if missed_some {
            read_again.missed_some(crate::clock::now());
        }
        if !events.is_empty() {
            process_fs_events(&mut state, events);
        }
        if read_again.take_due(crate::clock::now()) {
            state.read_all_again();
        }

        // Flush matured git refresh timers. `process_fs_events` sets them:
        // both must read `crate::clock`.
        let now = crate::clock::now();
        let results = &state.results;
        state.git_refresh_pending.retain(|dir, due| {
            let waits = now < *due;
            if !waits {
                #[cfg(feature = "testkit")]
                let _turn = super::testkit::turn("the wait before git");
                results.send(WatchResult::GitRefreshNeeded(dir.clone()));
            }
            waits
        });

        #[cfg(feature = "testkit")]
        for done in to_answer {
            done.send(()).ok();
        }

        // Sleep briefly to avoid busy-spinning; wake on events or commands.
        thread::sleep(worker_pause());
    }
}

fn sync_cwds(state: &mut WorkerState, cwds: &[PathBuf]) {
    state.renew_replaced();
    // One that was deleted is no longer watched: it is let go, and added
    // again once it is back.
    let deleted: HashSet<PathBuf> = state
        .folders
        .watched
        .iter()
        .filter(|dir| crate::util::is_missing(dir))
        .cloned()
        .collect();
    let current: HashSet<PathBuf> = cwds
        .iter()
        .filter(|p| {
            if p.as_os_str().is_empty() {
                return false;
            }
            !deleted.contains(*p) && (state.folders.watched.contains(*p) || p.is_dir())
        })
        .cloned()
        .collect();

    // Remove dirs no longer in session set. Directories still in the desired
    // set are kept even if is_dir() temporarily fails (e.g. Windows I/O race)
    // to avoid evict-and-re-add cycles that reset populated git data.
    let to_remove: Vec<PathBuf> = state
        .folders
        .watched
        .iter()
        .filter(|d| !current.contains(*d))
        .cloned()
        .collect();
    let mut let_go = Vec::new();
    for dir in to_remove {
        state.folders.watched.remove(&dir);
        let_go.push(dir.clone());
        let git_dir = state.folders.git_dirs.iter().find(|(_, v)| **v == dir);
        if let Some(gd) = git_dir.map(|(k, _)| k.clone()) {
            // Re-assign the .git watch to another CWD sharing the same repo,
            // or unwatch if no other CWD needs it.
            let other = current.iter().find(|d| {
                **d != dir
                    && cached_git_root(&mut state.git_roots, d)
                        .map(|r| r.join(".git") == gd)
                        .unwrap_or(false)
            });
            if let Some(reassign_to) = other {
                state.folders.git_dirs.insert(gd, reassign_to.clone());
            } else {
                state.folders.git_dirs.remove(&gd);
                let_go.push(gd);
            }
        }
        state.is_git.remove(&dir);
        state.git_roots.remove(&dir);
        state
            .results
            .send(if deleted.contains(&dir) && cwds.contains(&dir) {
                let listing = list_folder(&dir);
                state.unwatched.insert(dir.clone());
                WatchResult::DirListed { dir, listing }
            } else {
                WatchResult::DirRemoved(dir)
            });
    }
    state.folders.unwatch(let_go);

    // Add new dirs.
    state.unwatched.retain(|dir| cwds.contains(dir));
    for dir in cwds.iter().filter(|dir| !dir.as_os_str().is_empty()) {
        if state.folders.watched.contains(dir) {
            continue;
        }
        if current.contains(dir) && state.folders.watch(dir, RecursiveMode::Recursive) {
            state.unwatched.remove(dir);
            state.tell_of_folder(dir);
            state.folders.watched.insert(dir.clone());
        } else if state.unwatched.insert(dir.clone()) {
            state.results.send(WatchResult::DirAdded {
                path: dir.clone(),
                data: DirData::new(dir),
            });
        }
    }
}

fn process_fs_events(state: &mut WorkerState, events: Vec<Event>) {
    let git_due = crate::clock::now() + GIT_DEBOUNCE;
    let mut dirs_needing_refresh: HashSet<PathBuf> = HashSet::new();
    let mut files_sent: HashSet<PathBuf> = HashSet::new();
    let mut changed_folders: HashSet<PathBuf> = HashSet::new();
    let mut newly_git: HashSet<PathBuf> = HashSet::new();
    let mut may_be_replaced = false;

    for event in events {
        let adds_or_removes = matches!(
            &event.kind,
            EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
        );
        let changes = adds_or_removes || matches!(&event.kind, EventKind::Modify(_));
        may_be_replaced |= adds_or_removes && state.folders.is_about_a_watched_one(&event);
        let names = event.paths.iter().flat_map(|p| state.folders.names_of(p));
        for path in &names.collect::<Vec<_>>() {
            if changes && state.open_files.contains(path) && files_sent.insert(path.clone()) {
                state.tell_of_file(path);
            }
            if adds_or_removes {
                changed_folders.extend(path.parent().map(Path::to_path_buf));
                changed_folders.insert(path.clone());
            }
            let mut dirs = state.folders_showing(path);
            if adds_or_removes && state.folders.watched.contains(path) {
                dirs.push(path.clone());
            }

            for dir in dirs {
                let mut dir_is_git = state.is_git.get(&dir).copied().unwrap_or(false);

                if !dir_is_git && matches!(&event.kind, EventKind::Create(_)) {
                    let is_git_event = path
                        .strip_prefix(&dir)
                        .ok()
                        .and_then(|rel| rel.components().next())
                        .is_some_and(|c| c.as_os_str() == ".git");
                    if is_git_event {
                        state.git_roots.remove(&dir);
                        if crate::util::find_git_root(&dir).is_some() {
                            state.is_git.insert(dir.clone(), true);
                            newly_git.insert(dir.clone());
                            dir_is_git = true;
                        }
                    }
                }

                if !changes {
                    continue;
                }
                if adds_or_removes {
                    dirs_needing_refresh.insert(dir.clone());
                }
                if dir_is_git {
                    state.git_refresh_pending.entry(dir).or_insert(git_due);
                }
            } // for dir in dirs
        }
    }

    // Batch dir refreshes — one scan per dir.
    for dir in dirs_needing_refresh {
        let listing = list_folder(&dir);
        state.results.send(WatchResult::DirListed { dir, listing });
    }
    if !changed_folders.is_empty() {
        state
            .results
            .send(WatchResult::FoldersChanged(changed_folders));
    }
    for dir in newly_git {
        state.tell_of_folder(&dir);
    }
    if may_be_replaced {
        state.renew_replaced();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::git_state::Operation;
    use crate::git::parser::parse_git_status;

    #[test]
    fn a_folder_is_asked_for_until_the_next_sync_leaves_it_out() {
        let (mut watched, _results) = WatchState::new_for_test();
        assert!(!watched.was_asked_for(Path::new("/a")));
        watched.request_sync(vec!["/a".into(), "/b".into()]);
        assert!(watched.was_asked_for(Path::new("/a")));
        for folder in ["/a", "/b"] {
            watched.dir_data.insert(folder.into(), empty_dir_data());
        }
        watched.request_sync(vec!["/b".into()]);
        assert!(!watched.was_asked_for(Path::new("/a")));
        // Also what is known of it: the worker says nothing of a deleted one.
        assert!(watched.dir_data.keys().eq([Path::new("/b")]));
    }

    fn empty_dir_data() -> DirData {
        DirData {
            git_root: Some(PathBuf::from("/test/project")),
            git: None,
            git_unpushed: Vec::new(),
            git_refresh_at: None,
            listing: Ok(Arc::default()),
        }
    }

    fn git_state(status: &str) -> Result<GitState, String> {
        Ok(GitState {
            marker_lens: Default::default(),
            files: Arc::new(parse_git_status(status)),
            operation: Operation::None,
        })
    }

    #[test]
    fn dir_added_inserts_new_entry() {
        let (mut ws, tx) = WatchState::new_for_test();
        let path = PathBuf::from("/test/project");
        let mut data = empty_dir_data();
        data.git = Some(git_state(" M file.rs"));
        tx.send(WatchResult::DirAdded {
            path: path.clone(),
            data,
        })
        .unwrap();
        ws.drain_results();
        assert_eq!(ws.dir_data[&path].git, Some(git_state(" M file.rs")));
    }

    #[test]
    fn dir_added_preserves_existing_git_data() {
        let (mut ws, tx) = WatchState::new_for_test();
        let path = PathBuf::from("/test/project");

        let mut existing = empty_dir_data();
        existing.git = Some(git_state(" M src/main.rs"));
        existing.git_unpushed = vec![("abc123".into(), "fix bug".into())];
        ws.dir_data.insert(path.clone(), existing);

        let fresh = empty_dir_data();
        assert!(fresh.git.is_none());
        tx.send(WatchResult::DirAdded {
            path: path.clone(),
            data: fresh,
        })
        .unwrap();
        ws.drain_results();

        assert_eq!(ws.dir_data[&path].git, Some(git_state(" M src/main.rs")));
        assert_eq!(ws.dir_data[&path].git_unpushed.len(), 1);
    }

    /// The bug: a folder made anew went on showing the changes of the
    /// repository that was there before.
    #[test]
    fn what_git_said_goes_with_the_repository() {
        let (mut ws, tx) = WatchState::new_for_test();
        let path = PathBuf::from("/test/project");
        let mut existing = empty_dir_data();
        existing.git = Some(git_state(" M old.rs"));
        existing.git_unpushed = vec![("abc123".into(), "fix bug".into())];
        ws.dir_data.insert(path.clone(), existing);

        let data = DirData {
            git_root: None,
            ..empty_dir_data()
        };
        let path_added = path.clone();
        tx.send(WatchResult::DirAdded {
            path: path_added,
            data,
        })
        .unwrap();
        ws.drain_results();
        assert!(ws.dir_data[&path].git.is_none());
        assert!(ws.dir_data[&path].git_unpushed.is_empty());
    }

    #[test]
    fn dir_removed_then_added_starts_fresh() {
        let (mut ws, tx) = WatchState::new_for_test();
        let path = PathBuf::from("/test/project");

        let mut existing = empty_dir_data();
        existing.git = Some(git_state(" M old.rs"));
        ws.dir_data.insert(path.clone(), existing);

        tx.send(WatchResult::DirRemoved(path.clone())).unwrap();
        let fresh = empty_dir_data();
        tx.send(WatchResult::DirAdded {
            path: path.clone(),
            data: fresh,
        })
        .unwrap();
        ws.drain_results();

        assert!(ws.dir_data[&path].git.is_none());
    }

    fn place(top: &Path) -> GitPlace {
        GitPlace {
            cwd: top.to_path_buf(),
            root: top.to_path_buf(),
        }
    }

    #[test]
    fn apply_git_state_populates_data() {
        let (mut ws, _tx) = WatchState::new_for_test();
        let path = PathBuf::from("/test/project");
        ws.dir_data.insert(path.clone(), empty_dir_data());

        ws.apply_git_state(&place(&path), &git_state(" M file.rs"));

        assert_eq!(ws.dir_data[&path].git, Some(git_state(" M file.rs")));
    }

    /// The bug: after a change made in one folder, a terminal in another of
    /// the same repository showed what was there before.
    #[test]
    fn a_state_is_that_of_every_folder_of_the_repository() {
        let (mut ws, _tx) = WatchState::new_for_test();
        let root = PathBuf::from("/repo");
        let dirs = [root.clone(), root.join("sub"), PathBuf::from("/other")];
        for dir in &dirs {
            let mut data = empty_dir_data();
            data.git_root = dir.starts_with(&root).then(|| root.clone());
            ws.dir_data.insert(dir.clone(), data);
        }
        let state = git_state(" M file.rs");
        let sub = GitPlace {
            cwd: dirs[1].clone(),
            root,
        };
        ws.apply_git_state(&sub, &state);
        assert_eq!(ws.dir_data[&dirs[0]].git, Some(state.clone()));
        assert_eq!(ws.dir_data[&dirs[1]].git, Some(state.clone()));
        assert_eq!(ws.dir_data[&dirs[2]].git, None);

        // The folder is gone, the repository is not.
        let gone = Err("This folder is gone".to_string());
        ws.apply_git_state(&sub, &gone);
        assert_eq!(ws.dir_data[&dirs[1]].git, Some(gone));
        assert_eq!(ws.dir_data[&dirs[0]].git, Some(state));
    }

    #[test]
    fn apply_git_state_ignores_missing_dir() {
        let (mut ws, _tx) = WatchState::new_for_test();
        let path = PathBuf::from("/nonexistent");
        ws.apply_git_state(&place(&path), &git_state(" status"));
        assert!(!ws.dir_data.contains_key(&path));
    }

    #[test]
    fn take_pending_git_refreshes_consumes_once() {
        let (mut ws, _tx) = WatchState::new_for_test();
        let path = PathBuf::from("/test/project");
        let mut data = empty_dir_data();
        data.git_refresh_at = Some(Instant::now());
        ws.dir_data.insert(path.clone(), data);

        let pending = ws.take_pending_git_refreshes();
        assert_eq!(pending, vec![path.clone()]);

        let pending2 = ws.take_pending_git_refreshes();
        assert!(pending2.is_empty());
    }

    #[test]
    fn dir_added_after_apply_preserves_git_data() {
        let (mut ws, tx) = WatchState::new_for_test();
        let path = PathBuf::from("/test/project");
        ws.dir_data.insert(path.clone(), empty_dir_data());

        ws.apply_git_state(&place(&path), &git_state(" M real.rs"));
        assert_eq!(ws.dir_data[&path].git, Some(git_state(" M real.rs")));

        let fresh = empty_dir_data();
        tx.send(WatchResult::DirAdded {
            path: path.clone(),
            data: fresh,
        })
        .unwrap();
        ws.drain_results();

        assert_eq!(ws.dir_data[&path].git, Some(git_state(" M real.rs")));
    }

    /// A worker that watches `folders`, none of them in a repository, without
    /// the system telling it anything.
    fn worker(
        ctx: &egui::Context,
        folders: &[&Path],
    ) -> (WorkerState, mpsc::Receiver<WatchResult>) {
        let watcher = notify::recommended_watcher(|_: notify::Result<Event>| {}).unwrap();
        let (results, sent) = mpsc::channel();
        let ctx = ctx.clone();
        let mut state =
            WorkerState::new(FolderWatches::new(watcher), ResultSender { results, ctx });
        for folder in folders {
            state.folders.watched.insert(folder.to_path_buf());
            state.is_git.insert(folder.to_path_buf(), false);
            state.git_roots.insert(folder.to_path_buf(), None);
        }
        (state, sent)
    }

    fn renamed() -> EventKind {
        EventKind::Modify(ModifyKind::Name(notify::event::RenameMode::Any))
    }

    /// Nothing is above the root of the file system to refresh.
    #[test]
    fn a_change_of_the_root_itself_is_passed_over() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().ancestors().last().unwrap();
        let (mut state, sent) = worker(&egui::Context::default(), &[folder.path()]);
        let event = Event::new(renamed()).add_path(root.to_path_buf());
        process_fs_events(&mut state, vec![event]);
        let sent: Vec<WatchResult> = sent.try_iter().collect();
        let [WatchResult::FoldersChanged(folders)] = sent.as_slice() else {
            panic!("no watched folder is listed again");
        };
        assert_eq!(folders.iter().collect::<Vec<_>>(), [root]);
    }

    /// Such as a system's note that says nothing was written or moved.
    #[test]
    fn an_event_that_changes_nothing_is_passed_over() {
        let folder = tempfile::tempdir().unwrap();
        let (mut state, sent) = worker(&egui::Context::default(), &[folder.path()]);
        let event = Event::new(EventKind::Other).add_path(folder.path().join("a.txt"));
        process_fs_events(&mut state, vec![event]);
        assert_eq!(sent.try_iter().count(), 0);
        assert!(state.git_refresh_pending.is_empty());
    }

    #[test]
    fn a_folder_that_becomes_a_repository_is_one() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        std::fs::create_dir_all(folder.join(".git")).unwrap();
        let (mut state, sent) = worker(&egui::Context::default(), &[folder]);
        let created = EventKind::Create(notify::event::CreateKind::Folder);
        let event = Event::new(created).add_path(folder.join(".git"));
        process_fs_events(&mut state, vec![event]);

        assert_eq!(state.is_git.get(folder), Some(&true));
        assert!(state.git_refresh_pending.contains_key(folder));
        assert!(state.folders.git_dirs.contains_key(&folder.join(".git")));
        let is_told = |result: WatchResult| matches!(result, WatchResult::DirAdded { path, data } if path == folder && data.is_git());
        assert!(sent.try_iter().any(is_told));
    }

    /// The bug: with a terminal in a folder and one in a folder below, the
    /// tree of the first went on listing the second one's after it was gone.
    #[test]
    fn a_watched_folder_that_goes_is_gone_from_the_one_it_was_in() {
        let above = tempfile::tempdir().unwrap();
        let above = above.path();
        let below = above.join("below");
        let (mut state, sent) = worker(&egui::Context::default(), &[above, &below]);
        process_fs_events(
            &mut state,
            vec![Event::new(renamed()).add_path(below.clone())],
        );
        let listed: HashMap<PathBuf, Listing> = sent
            .try_iter()
            .filter_map(|result| match result {
                WatchResult::DirListed { dir, listing } => Some((dir, listing)),
                _ => None,
            })
            .collect();
        assert!(listed[above].as_ref().unwrap().is_empty());
        assert!(listed[&below].is_err());
    }

    /// A large install goes on for minutes: not all of it is read again for
    /// every look of the worker.
    #[test]
    fn missed_changes_are_read_once_a_second_and_none_is_left_out() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut read_again = ReadAgain::default();
        assert!(!read_again.take_due(start));
        let mut read = Vec::new();
        for ms in (0..=4000).step_by(50) {
            if ms <= 2500 {
                read_again.missed_some(at(ms));
            }
            if read_again.take_due(at(ms)) {
                read.push(ms);
            }
        }
        assert_eq!(read, [0, 1000, 2000, 3000]);
    }

    #[test]
    fn reading_all_again_tells_of_open_files_and_of_a_folder_that_became_a_repository() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let (kept, gone) = (folder.join("kept.txt"), folder.join("gone.txt"));
        std::fs::write(&kept, "").unwrap();
        let (mut state, sent) = worker(&egui::Context::default(), &[folder]);
        state.open_files = HashSet::from([kept.clone(), gone.clone()]);
        std::fs::create_dir(folder.join(".git")).unwrap();

        state.read_all_again();

        let sent: Vec<WatchResult> = sent.try_iter().collect();
        let told = |is: &dyn Fn(&WatchResult) -> bool| sent.iter().any(is);
        assert!(told(
            &|r| matches!(r, WatchResult::FileModified(file) if *file == kept)
        ));
        assert!(told(
            &|r| matches!(r, WatchResult::FileRemoved(file) if *file == gone)
        ));
        assert!(told(&|r| matches!(r, WatchResult::ChangesMissed)));
        assert_eq!(state.is_git.get(folder), Some(&true));
        assert!(state.git_refresh_pending.contains_key(folder));
    }

    /// A folder and a `.git` that are not the ones watched any more: git is
    /// asked again, and the files open in the new folder are read again.
    /// Windows moves no folder while one in it is watched.
    #[cfg(unix)]
    #[test]
    fn what_was_put_in_the_place_of_a_watched_folder_is_read_again() {
        let parent = tempfile::tempdir().unwrap();
        let folder = parent.path().join("project");
        let git = folder.join(".git");
        let open = folder.join("open.txt");
        std::fs::create_dir_all(&git).unwrap();
        let (mut state, sent) = worker(&egui::Context::default(), &[]);
        for dir in [&folder, &git] {
            assert!(state.folders.watch(dir, RecursiveMode::NonRecursive));
        }
        state.folders.watched.insert(folder.clone());
        state.folders.git_dirs.insert(git.clone(), folder.clone());
        state.open_files = HashSet::from([open.clone()]);

        std::fs::rename(&folder, parent.path().join("moved")).unwrap();
        std::fs::create_dir_all(&git).unwrap();
        std::fs::write(&open, "new").unwrap();
        state.renew_replaced();

        let sent: Vec<WatchResult> = sent.try_iter().collect();
        assert!(sent
            .iter()
            .any(|r| matches!(r, WatchResult::GitRefreshNeeded(cwd) if *cwd == folder)));
        assert!(sent
            .iter()
            .any(|r| matches!(r, WatchResult::FileModified(file) if *file == open)));
    }

    /// Draws until nothing asks for a frame any more.
    fn rest(ctx: &egui::Context) {
        for _ in 0..10 {
            crate::egui_test_frames::run_pass(ctx, Default::default(), |_| {});
            if !ctx.has_requested_repaint() {
                return;
            }
        }
        panic!("never at rest");
    }

    /// Whether the app is asked for a frame within a few seconds.
    fn asks_for_a_frame(ctx: &egui::Context) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if ctx.has_requested_repaint() {
                return true;
            }
            thread::sleep(Duration::from_millis(5));
        }
        false
    }

    #[test]
    fn a_folder_watched_or_let_go_is_shown_without_waiting_for_the_mouse() {
        const LONG: Duration = Duration::from_secs(20);
        let folder = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut watch = WatchState::new(ctx.clone()).unwrap();
        // The system may also tell, late, that the folder was just made.
        let wait_for = |watch: &WatchState, is: fn(&WatchResult) -> bool| {
            while !is(&watch.result_rx.recv_timeout(LONG).unwrap()) {}
        };

        rest(&ctx);
        watch.request_sync(vec![folder.path().to_path_buf()]);
        wait_for(&watch, |r| matches!(r, WatchResult::DirAdded { .. }));
        assert!(asks_for_a_frame(&ctx));

        rest(&ctx);
        watch.request_sync(Vec::new());
        wait_for(&watch, |r| matches!(r, WatchResult::DirRemoved(_)));
        assert!(asks_for_a_frame(&ctx));
    }

    /// Outside a git repository nothing else would bring a frame.
    #[test]
    fn a_renamed_file_is_shown_without_waiting_for_the_mouse() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("new.txt"), "").unwrap();
        let ctx = egui::Context::default();

        rest(&ctx);
        let (mut state, sent) = worker(&ctx, &[folder.path()]);
        let event = Event::new(renamed()).add_path(folder.path().join("new.txt"));
        process_fs_events(&mut state, vec![event]);
        let sent: Vec<WatchResult> = sent.try_iter().collect();
        let [WatchResult::DirListed { dir, listing }, WatchResult::FoldersChanged(folders)] =
            sent.as_slice()
        else {
            panic!("a rename refreshes the folder, once");
        };
        assert_eq!(dir, folder.path());
        assert_eq!(listing.as_ref().unwrap()[0].name, "new.txt");
        assert!(folders.contains(folder.path()));
        assert!(asks_for_a_frame(&ctx));
    }

    /// What the worker tells within a few seconds, until `told` finds in it
    /// what it looks for.
    fn wait_for(
        watch: &mut WatchState,
        what: &str,
        mut told: impl FnMut(&WatchState, &Changes) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let changes = watch.drain_results();
            if told(watch, &changes) {
                return;
            }
            assert!(Instant::now() < deadline, "never told: {what}");
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn names(watch: &WatchState, folder: &Path) -> Option<Vec<String>> {
        let listing = &watch.dir_data.get(folder)?.listing;
        let entries = listing.as_ref().ok()?;
        Some(entries.iter().map(|entry| entry.name.clone()).collect())
    }

    /// The bug: the tree went on listing the files of a deleted folder.
    #[test]
    fn a_deleted_folder_is_said_to_be_gone_and_read_again_once_it_is_back() {
        let parent = tempfile::tempdir().unwrap();
        let folder = parent.path().join("project");
        let write = |name: &str| {
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(name), "").unwrap();
        };
        write("old.txt");
        let mut watch = WatchState::new(egui::Context::default()).unwrap();
        let cwds = vec![folder.clone()];
        watch.request_sync(cwds.clone());
        wait_for(&mut watch, "the folder", |watch, _| {
            names(watch, &folder).is_some_and(|names| names == ["old.txt"])
        });

        std::fs::remove_dir_all(&folder).unwrap();
        watch.request_sync(cwds.clone());
        wait_for(&mut watch, "gone", |watch, _| {
            watch.dir_data[&folder].listing.is_err()
        });

        write("new.txt");
        watch.request_sync(cwds);
        wait_for(&mut watch, "back", |watch, _| {
            names(watch, &folder).is_some_and(|names| names == ["new.txt"])
        });
        write("later.txt");
        wait_for(&mut watch, "watched again", |watch, _| {
            names(watch, &folder).is_some_and(|names| names == ["later.txt", "new.txt"])
        });
    }

    /// The bug: the tree of a folder that is gone was empty once another tab
    /// had been shown.
    #[test]
    fn a_folder_that_is_gone_says_so_whenever_it_is_asked_for() {
        let parent = tempfile::tempdir().unwrap();
        let gone = parent.path().join("gone");
        let mut watch = WatchState::new(egui::Context::default()).unwrap();
        for _ in 0..2 {
            watch.request_sync(vec![gone.clone()]);
            wait_for(&mut watch, "gone", |watch, _| {
                let told = watch.dir_data.get(&gone);
                told.is_some_and(|data| data.listing.is_err())
            });
            watch.request_sync(Vec::new());
            assert!(watch.dir_data.is_empty());
        }
    }

    /// A `git clone` tells of more changes than are kept.
    #[test]
    fn a_folder_that_became_a_repository_meanwhile_is_one() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let (mut state, sent) = worker(&egui::Context::default(), &[folder]);
        state.read_all_again();
        assert_eq!(state.is_git.get(folder), Some(&false));
        std::fs::create_dir_all(folder.join(".git")).unwrap();
        state.read_all_again();
        assert_eq!(state.is_git.get(folder), Some(&true));
        assert!(state.git_refresh_pending.contains_key(folder));
        let is_told =
            |result| matches!(result, WatchResult::DirAdded { data, .. } if data.is_git());
        assert!(sent.try_iter().any(is_told));
    }

    /// The bug: a folder deleted and made again between two syncs (`rm -rf` and
    /// `git clone`) was not watched any more.
    #[test]
    fn a_folder_made_again_at_once_is_still_watched() {
        let parent = tempfile::tempdir().unwrap();
        let folder = parent.path().join("project");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("old.txt"), "").unwrap();
        let mut watch = WatchState::new(egui::Context::default()).unwrap();
        watch.request_sync(vec![folder.clone()]);
        wait_for(&mut watch, "the folder", |watch, _| {
            names(watch, &folder).is_some_and(|names| names == ["old.txt"])
        });

        std::fs::rename(&folder, parent.path().join("moved")).unwrap();
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("new.txt"), "").unwrap();
        watch.request_sync(vec![folder.clone()]);
        wait_for(&mut watch, "the new one", |watch, _| {
            names(watch, &folder).is_some_and(|names| names == ["new.txt"])
        });
        std::fs::write(folder.join("later.txt"), "").unwrap();
        wait_for(&mut watch, "watched", |watch, _| {
            names(watch, &folder).is_some_and(|names| names == ["later.txt", "new.txt"])
        });
    }

    /// The bug: an open file that was there before its folder was watched was
    /// never read again.
    #[test]
    fn an_open_file_is_told_of_as_it_changes_and_goes() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("notes.md");
        std::fs::write(&file, "one").unwrap();
        let mut watch = WatchState::new(egui::Context::default()).unwrap();
        watch.sync_open_files(HashSet::from([file.clone()]));
        watch.request_sync(vec![folder.path().to_path_buf()]);
        wait_for(&mut watch, "the folder", |watch, _| {
            names(watch, folder.path()).is_some()
        });
        std::fs::write(&file, "two").unwrap();
        wait_for(&mut watch, "modified", |_, changes| {
            changes.modified.contains(&file)
        });
        std::fs::remove_file(&file).unwrap();
        wait_for(&mut watch, "removed", |_, changes| {
            changes.removed.contains(&file)
        });
    }

    /// The bug: macOS reports changes under a folder's real name, which no
    /// folder watched through a link has.
    #[cfg(unix)]
    #[test]
    fn what_changes_in_a_folder_reached_through_a_link_is_told() {
        let parent = tempfile::tempdir().unwrap();
        let [real, link] = ["real", "link"].map(|name| parent.path().join(name));
        std::fs::create_dir_all(real.join("below")).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let mut watch = WatchState::new(egui::Context::default()).unwrap();
        watch.request_sync(vec![link.clone()]);
        wait_for(&mut watch, "the folder", |watch, _| {
            names(watch, &link).is_some_and(|names| names == ["below"])
        });
        std::fs::write(real.join("new.txt"), "").unwrap();
        wait_for(&mut watch, "in the link", |watch, _| {
            names(watch, &link).is_some_and(|names| names == ["below", "new.txt"])
        });
        std::fs::write(real.join("below/deep.txt"), "").unwrap();
        wait_for(&mut watch, "below it", |_, changes| {
            changes.folders.contains(&link.join("below"))
        });
    }

    #[test]
    fn more_changes_than_are_kept_are_known_to_be_missed() {
        let created = || Event::new(EventKind::Create(notify::event::CreateKind::Any));
        let mut pending = Pending::default();
        for _ in 0..MAX_PENDING_EVENTS {
            pending.add(created());
        }
        assert!(!pending.missed_some);
        pending.add(created());
        assert!(pending.missed_some);
        assert_eq!(pending.events.len(), MAX_PENDING_EVENTS);

        let mut read = Pending::default();
        read.add(Event::new(EventKind::Access(
            notify::event::AccessKind::Read,
        )));
        assert!(read.events.is_empty() && !read.missed_some);

        let mut told_to_rescan = Pending::default();
        told_to_rescan.add(created().set_flag(notify::event::Flag::Rescan));
        assert!(told_to_rescan.missed_some);
    }
}
