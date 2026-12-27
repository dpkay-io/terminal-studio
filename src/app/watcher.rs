use crate::util::StartThread;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use notify::event::ModifyKind;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use super::file_browser::DirData;
use super::folder_listings::{list_folder, Listing};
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
                    if let Some(existing) = self.dir_data.get(&path) {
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

/// What the system reported and the worker has not looked at yet.
#[derive(Default)]
struct Pending {
    events: Vec<Event>,
    missed_some: bool,
}

impl Pending {
    fn add(&mut self, event: Event) {
        self.missed_some |= event.need_rescan();
        if self.events.len() < MAX_PENDING_EVENTS {
            self.events.push(event);
        } else {
            self.missed_some = true;
        }
    }
}

struct WorkerState {
    watcher: RecommendedWatcher,
    watched: HashSet<PathBuf>,
    git_dirs: HashMap<PathBuf, PathBuf>,
    /// The folders watched through a link, with where they really are: macOS
    /// reports what changes in them under that name.
    linked: HashMap<PathBuf, PathBuf>,
    pending: Arc<Mutex<Pending>>,
}

impl WorkerState {
    fn new(watcher: RecommendedWatcher, pending: Arc<Mutex<Pending>>) -> Self {
        Self {
            watcher,
            watched: HashSet::new(),
            git_dirs: HashMap::new(),
            linked: HashMap::new(),
            pending,
        }
    }

    /// Whether `folder` is watched from now on.
    fn watch(&mut self, folder: &Path, mode: RecursiveMode) -> bool {
        if self.watcher.watch(folder, mode).is_err() {
            return false;
        }
        match folder.canonicalize() {
            Ok(real) if real != folder => {
                self.linked.insert(folder.to_path_buf(), real);
            }
            _ => {
                self.linked.remove(folder);
            }
        }
        true
    }

    /// `path`, and what it is called in the folders watched through a link.
    fn names_of(&self, path: &Path) -> Vec<PathBuf> {
        let in_links = self.linked.iter().filter_map(|(link, real)| {
            let inside = path.strip_prefix(real).ok()?;
            Some(if inside.as_os_str().is_empty() {
                link.clone()
            } else {
                link.join(inside)
            })
        });
        std::iter::once(path.to_path_buf())
            .chain(in_links)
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

    let mut state = WorkerState::new(watcher, pending);

    let debounce = Duration::from_millis(1000);
    // Track git_refresh_at per dir on the worker side for debouncing.
    let mut git_refresh_pending: HashMap<PathBuf, Instant> = HashMap::new();
    // Track which dirs are git repos.
    let mut is_git: HashMap<PathBuf, bool> = HashMap::new();
    let mut git_root_cache: HashMap<PathBuf, Option<PathBuf>> = HashMap::new();
    let mut open_files: HashSet<PathBuf> = HashSet::new();

    while alive.load(std::sync::atomic::Ordering::Relaxed) {
        #[cfg(feature = "testkit")]
        let mut to_answer = Vec::new();
        // Process commands (non-blocking drain).
        loop {
            match cmd_rx.try_recv() {
                Ok(WatchCommand::SyncCwds(cwds)) => {
                    #[cfg(feature = "testkit")]
                    let _turn = super::testkit::turn("the folders to watch");
                    sync_cwds(
                        &mut state,
                        &results,
                        &cwds,
                        &mut is_git,
                        &mut git_root_cache,
                    );
                }
                Ok(WatchCommand::SyncOpenFiles(paths)) => {
                    open_files = paths;
                }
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
        } = std::mem::take(&mut *state.pending.lock());

        #[cfg(feature = "testkit")]
        let _turn = (missed_some || !events.is_empty())
            .then(|| super::testkit::turn(super::testkit::FILE_EVENTS));
        if missed_some {
            for dir in &state.watched {
                let listing = list_folder(dir);
                let dir = dir.clone();
                results.send(WatchResult::DirListed { dir, listing });
            }
            for dir in is_git.iter().filter(|(_, is_git)| **is_git) {
                let due = crate::clock::now() + debounce;
                git_refresh_pending.entry(dir.0.clone()).or_insert(due);
            }
            for file in &open_files {
                results.send(WatchResult::FileModified(file.clone()));
            }
            results.send(WatchResult::ChangesMissed);
        }
        if !events.is_empty() {
            let newly_git = process_fs_events(
                &state,
                &results,
                events,
                &mut git_refresh_pending,
                &mut is_git,
                debounce,
                &mut git_root_cache,
                &open_files,
            );

            for dir in newly_git {
                let git_root = cached_git_root(&mut git_root_cache, &dir);
                if let Some(ref root) = git_root {
                    let gd = root.join(".git");
                    if gd.is_dir()
                        && !state.git_dirs.contains_key(&gd)
                        && state.watch(&gd, RecursiveMode::NonRecursive)
                    {
                        state.git_dirs.insert(gd, dir.clone());
                    }
                }
                let data = DirData::new(&dir);
                results.send(WatchResult::DirAdded { path: dir, data });
            }
        }

        // Flush matured git refresh timers. `process_fs_events` sets them:
        // both must read `crate::clock`.
        let now = crate::clock::now();
        let matured: Vec<PathBuf> = git_refresh_pending
            .iter()
            .filter(|(_, t)| now >= **t)
            .map(|(d, _)| d.clone())
            .collect();
        for dir in matured {
            #[cfg(feature = "testkit")]
            let _turn = super::testkit::turn("the wait before git");
            git_refresh_pending.remove(&dir);
            results.send(WatchResult::GitRefreshNeeded(dir));
        }

        #[cfg(feature = "testkit")]
        for done in to_answer {
            done.send(()).ok();
        }

        // Sleep briefly to avoid busy-spinning; wake on events or commands.
        thread::sleep(worker_pause());
    }
}

/// Stops watching the folders `gone`, already out of `state`'s lists. On
/// Linux (`notify`'s inotify watches are one per folder) that would also end
/// the watch of every folder below them, whoever asked for it. So one inside a
/// folder still watched is left to it, and what was below the others is
/// watched again.
fn unwatch(state: &mut WorkerState, gone: Vec<PathBuf>) {
    let shares_watches = cfg!(target_os = "linux");
    let ended: Vec<PathBuf> = gone
        .into_iter()
        .filter(|dir| !(shares_watches && is_inside_one_of(dir, state.watched.iter())))
        .collect();
    for dir in &ended {
        let _ = state.watcher.unwatch(dir);
        state.linked.remove(dir);
    }
    if !shares_watches {
        return;
    }
    for dir in state.watched.iter() {
        if is_inside_one_of(dir, ended.iter()) {
            let _ = state.watcher.watch(dir, RecursiveMode::Recursive);
        }
    }
    for git_dir in state.git_dirs.keys() {
        if is_inside_one_of(git_dir, ended.iter()) {
            let _ = state.watcher.watch(git_dir, RecursiveMode::NonRecursive);
        }
    }
}

fn is_inside_one_of<'a>(dir: &Path, mut folders: impl Iterator<Item = &'a PathBuf>) -> bool {
    folders.any(|folder| dir.starts_with(folder))
}

fn sync_cwds(
    state: &mut WorkerState,
    results: &ResultSender,
    cwds: &[PathBuf],
    is_git: &mut HashMap<PathBuf, bool>,
    git_root_cache: &mut HashMap<PathBuf, Option<PathBuf>>,
) {
    // One that was deleted is no longer watched, not even once a folder of
    // that name is there again: it is let go, and added again then.
    let deleted: HashSet<PathBuf> = state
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
            !deleted.contains(*p) && (state.watched.contains(*p) || p.is_dir())
        })
        .cloned()
        .collect();

    // Remove dirs no longer in session set. Directories still in the desired
    // set are kept even if is_dir() temporarily fails (e.g. Windows I/O race)
    // to avoid evict-and-re-add cycles that reset populated git data.
    let to_remove: Vec<PathBuf> = state
        .watched
        .iter()
        .filter(|d| !current.contains(*d))
        .cloned()
        .collect();
    let mut let_go = Vec::new();
    for dir in to_remove {
        state.watched.remove(&dir);
        let_go.push(dir.clone());
        if let Some(gd) = state
            .git_dirs
            .iter()
            .find(|(_, v)| **v == dir)
            .map(|(k, _)| k.clone())
        {
            // Re-assign the .git watch to another CWD sharing the same repo,
            // or unwatch if no other CWD needs it.
            let other = current.iter().find(|d| {
                **d != dir
                    && cached_git_root(git_root_cache, d)
                        .map(|r| r.join(".git") == gd)
                        .unwrap_or(false)
            });
            if let Some(reassign_to) = other {
                state.git_dirs.insert(gd, reassign_to.clone());
            } else {
                state.git_dirs.remove(&gd);
                let_go.push(gd);
            }
        }
        is_git.remove(&dir);
        git_root_cache.remove(&dir);
        results.send(if deleted.contains(&dir) && cwds.contains(&dir) {
            let listing = list_folder(&dir);
            WatchResult::DirListed { dir, listing }
        } else {
            WatchResult::DirRemoved(dir)
        });
    }
    unwatch(state, let_go);

    // Add new dirs.
    let to_add: Vec<PathBuf> = current
        .into_iter()
        .filter(|d| !state.watched.contains(d))
        .collect();
    for dir in to_add {
        if state.watch(&dir, RecursiveMode::Recursive) {
            let git_root = cached_git_root(git_root_cache, &dir);
            if let Some(ref root) = git_root {
                let gd = root.join(".git");
                if gd.is_dir()
                    && !state.git_dirs.contains_key(&gd)
                    && state.watch(&gd, RecursiveMode::NonRecursive)
                {
                    state.git_dirs.insert(gd, dir.clone());
                }
            }
            is_git.insert(dir.clone(), git_root.is_some());
            let data = DirData::new(&dir);
            results.send(WatchResult::DirAdded {
                path: dir.clone(),
                data,
            });
            state.watched.insert(dir);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn process_fs_events(
    state: &WorkerState,
    results: &ResultSender,
    events: Vec<Event>,
    git_refresh_pending: &mut HashMap<PathBuf, Instant>,
    is_git: &mut HashMap<PathBuf, bool>,
    debounce: Duration,
    git_root_cache: &mut HashMap<PathBuf, Option<PathBuf>>,
    open_files: &HashSet<PathBuf>,
) -> HashSet<PathBuf> {
    let now = crate::clock::now();
    let mut dirs_needing_refresh: HashSet<PathBuf> = HashSet::new();
    let mut files_sent: HashSet<PathBuf> = HashSet::new();
    let mut changed_folders: HashSet<PathBuf> = HashSet::new();
    let mut newly_git: HashSet<PathBuf> = HashSet::new();

    for event in events {
        let adds_or_removes = matches!(
            &event.kind,
            EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
        );
        let changes = matches!(
            &event.kind,
            EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(_)
        );
        for path in &event
            .paths
            .iter()
            .flat_map(|path| state.names_of(path))
            .collect::<Vec<_>>()
        {
            if changes && open_files.contains(path) && files_sent.insert(path.clone()) {
                // A program may remove a file to write it again: what counts
                // is what is there now.
                results.send(if crate::util::is_missing(path) {
                    WatchResult::FileRemoved(path.clone())
                } else {
                    WatchResult::FileModified(path.clone())
                });
            }
            if adds_or_removes {
                changed_folders.extend(path.parent().map(Path::to_path_buf));
                changed_folders.insert(path.clone());
            }
            // If the event is inside a .git directory, resolve to all CWDs
            // sharing that git root so they all get refreshed.
            let dirs: Vec<PathBuf> = if state.watched.contains(path) && adds_or_removes {
                vec![path.clone()]
            } else if let Some(mut p) = path.parent().map(PathBuf::from) {
                if state.git_dirs.contains_key(&p) {
                    let git_root = p.parent().unwrap_or(&p).to_path_buf();
                    state
                        .watched
                        .iter()
                        .filter(|d| is_git.get(*d).copied().unwrap_or(false))
                        .filter(|d| {
                            cached_git_root(git_root_cache, d)
                                .map(|r| r == git_root)
                                .unwrap_or(false)
                        })
                        .cloned()
                        .collect()
                } else {
                    let resolved = loop {
                        if state.watched.contains(&p) {
                            break p;
                        }
                        match p.parent() {
                            Some(parent) if parent != p => p = parent.to_path_buf(),
                            _ => break p,
                        }
                    };
                    vec![resolved]
                }
            } else {
                continue;
            };

            for dir in dirs {
                if !state.watched.contains(&dir) {
                    continue;
                }

                let mut dir_is_git = is_git.get(&dir).copied().unwrap_or(false);

                if !dir_is_git && matches!(&event.kind, EventKind::Create(_)) {
                    let is_git_event = path
                        .strip_prefix(&dir)
                        .ok()
                        .and_then(|rel| rel.components().next())
                        .is_some_and(|c| c.as_os_str() == ".git");
                    if is_git_event {
                        git_root_cache.remove(&dir);
                        if crate::util::find_git_root(&dir).is_some() {
                            is_git.insert(dir.clone(), true);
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
                    git_refresh_pending
                        .entry(dir.clone())
                        .or_insert(now + debounce);
                }
            } // for dir in dirs
        }
    }

    // Batch dir refreshes — one scan per dir.
    for dir in dirs_needing_refresh {
        let listing = list_folder(&dir);
        results.send(WatchResult::DirListed { dir, listing });
    }
    if !changed_folders.is_empty() {
        results.send(WatchResult::FoldersChanged(changed_folders));
    }

    newly_git
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_asked_for_until_the_next_sync_leaves_it_out() {
        let (mut watched, _results) = WatchState::new_for_test();
        assert!(!watched.was_asked_for(Path::new("/a")));
        watched.request_sync(vec!["/a".into(), "/b".into()]);
        assert!(watched.was_asked_for(Path::new("/a")));
        watched.request_sync(vec!["/b".into()]);
        assert!(!watched.was_asked_for(Path::new("/a")));
    }

    #[test]
    fn a_folder_is_inside_itself_and_those_above_it_only() {
        let folders = ["/w/repo", "/x"].map(PathBuf::from);
        let inside = |dir: &str| is_inside_one_of(Path::new(dir), folders.iter());
        assert!(inside("/w/repo") && inside("/w/repo/src/deep"));
        assert!(!inside("/w") && !inside("/w/repo-two") && !inside("/y"));
    }

    /// Two folders watched, one inside the other; `let_go` picks the one no
    /// longer needed. Whether a change in the other is still reported.
    fn other_is_still_watched(name: &str, let_go: fn(PathBuf, PathBuf) -> (PathBuf, PathBuf)) {
        let dir = std::env::temp_dir().join(format!("ts-{name}-{}", std::process::id()));
        let below = dir.join("below");
        std::fs::create_dir_all(&below).unwrap();
        let (dir, below) = (dir.canonicalize().unwrap(), below.canonicalize().unwrap());
        let (seen, sees) = mpsc::channel();
        let watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
            let _ = seen.send(event);
        })
        .unwrap();
        let mut state = WorkerState::new(watcher, Arc::default());
        for watched in [&dir, &below] {
            assert!(state.watch(watched, RecursiveMode::Recursive));
            state.watched.insert(watched.clone());
        }
        let changed = below.join("changed.txt");
        let (gone, kept) = let_go(dir.clone(), below);
        state.watched.remove(&gone);
        unwatch(&mut state, vec![gone]);
        assert!(state.watched.contains(&kept));
        std::fs::write(&changed, "by another program").unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        let seen = std::iter::from_fn(|| {
            let left = until.checked_duration_since(Instant::now())?;
            sees.recv_timeout(left).ok()
        })
        .any(|event| event.is_ok_and(|event| event.paths.contains(&changed)));
        std::fs::remove_dir_all(&dir).ok();
        assert!(seen, "the change was not reported");
    }

    /// One of two terminals leaves a repository; the other, in a folder
    /// below, still sees what other programs change.
    #[test]
    fn letting_go_of_a_folder_keeps_the_watch_of_one_below() {
        other_is_still_watched("watch-below", |dir, below| (dir, below));
    }

    #[test]
    fn letting_go_of_a_folder_keeps_the_watch_of_the_one_it_is_in() {
        other_is_still_watched("watch-above", |dir, below| (below, dir));
    }
    use crate::app::git_state::Operation;
    use crate::git::parser::parse_git_status;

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

    #[test]
    fn dir_added_updates_non_git_fields() {
        let (mut ws, tx) = WatchState::new_for_test();
        let path = PathBuf::from("/test/project");

        let mut existing = empty_dir_data();
        existing.git = Some(git_state(" M old.rs"));
        existing.git_root = None;
        ws.dir_data.insert(path.clone(), existing);

        let mut fresh = empty_dir_data();
        fresh.git_root = Some(path.clone());
        tx.send(WatchResult::DirAdded {
            path: path.clone(),
            data: fresh,
        })
        .unwrap();
        ws.drain_results();

        assert!(ws.dir_data[&path].is_git());
        assert_eq!(ws.dir_data[&path].git, Some(git_state(" M old.rs")));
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

    /// What the watcher knows of one folder, and what it sends about it.
    struct Folder {
        path: PathBuf,
        is_git: HashMap<PathBuf, bool>,
        git_refresh_pending: HashMap<PathBuf, Instant>,
    }

    impl Folder {
        fn outside_git(path: &Path) -> Self {
            Self {
                path: path.to_path_buf(),
                is_git: HashMap::from([(path.to_path_buf(), false)]),
                git_refresh_pending: HashMap::new(),
            }
        }

        /// Reports one change to it: folders new in git, and what is sent.
        fn report(
            &mut self,
            ctx: &egui::Context,
            kind: EventKind,
            changed: &str,
        ) -> (HashSet<PathBuf>, Vec<WatchResult>) {
            let watcher =
                notify::recommended_watcher(|_: Result<Event, notify::Error>| {}).unwrap();
            let mut state = WorkerState::new(watcher, Arc::default());
            state.watched.insert(self.path.clone());
            let (result_tx, result_rx) = mpsc::channel();
            let results = ResultSender {
                results: result_tx,
                ctx: ctx.clone(),
            };
            let newly_git = process_fs_events(
                &state,
                &results,
                vec![Event::new(kind).add_path(self.path.join(changed))],
                &mut self.git_refresh_pending,
                &mut self.is_git,
                Duration::from_millis(500),
                &mut HashMap::from([(self.path.clone(), None)]),
                &HashSet::new(),
            );
            (newly_git, result_rx.try_iter().collect())
        }
    }

    /// Nothing is above the root of the file system to refresh.
    #[test]
    fn a_change_of_the_root_itself_is_passed_over() {
        let folder = tempfile::tempdir().unwrap();
        let renamed = EventKind::Modify(ModifyKind::Name(notify::event::RenameMode::Any));
        let root = folder.path().ancestors().last().unwrap().to_str().unwrap();
        let (_, sent) =
            Folder::outside_git(folder.path()).report(&egui::Context::default(), renamed, root);
        let [WatchResult::FoldersChanged(folders)] = sent.as_slice() else {
            panic!("no watched folder is listed again");
        };
        assert_eq!(folders.iter().collect::<Vec<_>>(), [Path::new(root)]);
    }

    #[test]
    fn a_file_only_looked_at_changes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("read.md"), "").unwrap();
        let access = EventKind::Access(notify::event::AccessKind::Any);
        let (_, sent) =
            Folder::outside_git(folder.path()).report(&egui::Context::default(), access, "read.md");
        assert!(sent.is_empty());
    }

    #[test]
    fn process_fs_events_detects_git_init() {
        let tmp = std::env::temp_dir().join("ts_test_git_init");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        // Create .git directory to simulate git init
        std::fs::create_dir_all(tmp.join(".git")).unwrap();

        let mut folder = Folder::outside_git(&tmp);
        let created = EventKind::Create(notify::event::CreateKind::Folder);
        let (newly_git, _) = folder.report(&egui::Context::default(), created, ".git");
        let Folder {
            is_git,
            git_refresh_pending,
            ..
        } = folder;

        assert!(newly_git.contains(&tmp));
        assert_eq!(is_git.get(&tmp), Some(&true));
        assert!(git_refresh_pending.contains_key(&tmp));

        // Verify DirAdded was NOT sent from process_fs_events
        // (that's the main loop's job), but GitRefreshNeeded is queued via pending
        let _ = std::fs::remove_dir_all(&tmp);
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

        rest(&ctx);
        watch.request_sync(vec![folder.path().to_path_buf()]);
        let added = watch.result_rx.recv_timeout(LONG).unwrap();
        assert!(matches!(added, WatchResult::DirAdded { .. }));
        assert!(asks_for_a_frame(&ctx));

        rest(&ctx);
        watch.request_sync(Vec::new());
        let removed = watch.result_rx.recv_timeout(LONG).unwrap();
        assert!(matches!(removed, WatchResult::DirRemoved(_)));
        assert!(asks_for_a_frame(&ctx));
    }

    /// Outside a git repository nothing else would bring a frame.
    #[test]
    fn a_renamed_file_is_shown_without_waiting_for_the_mouse() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("new.txt"), "").unwrap();
        let ctx = egui::Context::default();

        rest(&ctx);
        let renamed = EventKind::Modify(ModifyKind::Name(notify::event::RenameMode::Any));
        let (_, sent) = Folder::outside_git(folder.path()).report(&ctx, renamed, "new.txt");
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

        let mut told_to_rescan = Pending::default();
        told_to_rescan.add(created().set_flag(notify::event::Flag::Rescan));
        assert!(told_to_rescan.missed_some);
    }
}
