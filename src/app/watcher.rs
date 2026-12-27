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

use super::file_browser::{list_dir_entries, DirData};
use super::git_commits::CommitLine;
use super::git_state::GitState;
use super::git_worker::GitPlace;

/// Results produced by the watcher worker thread, consumed by the UI thread.
pub(super) enum WatchResult {
    /// A new directory was added to the watch set.
    DirAdded { path: PathBuf, data: DirData },
    /// A directory was removed from the watch set.
    DirRemoved(PathBuf),
    /// Directory entries were refreshed (file create/remove detected).
    DirEntriesRefreshed {
        dir: PathBuf,
        entries: Arc<Vec<super::file_browser::FileEntry>>,
    },
    /// A markdown file was created or modified.
    MdCreated {
        dir: PathBuf,
        path: PathBuf,
        content: Arc<String>,
    },
    /// A markdown file was removed.
    MdRemoved { dir: PathBuf, path: PathBuf },
    /// An open editor file was modified on disk (notification only, no content).
    FileModified(PathBuf),
    /// A directory needs a git refresh (debounced).
    GitRefreshNeeded(PathBuf),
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
    SyncEditorFiles(HashSet<PathBuf>),
    /// Answer once all before it, and the file events so far, are done.
    #[cfg(feature = "testkit")]
    Answer(mpsc::Sender<()>),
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

    pub(super) fn sync_editor_files(&self, paths: HashSet<PathBuf>) {
        let _ = self.cmd_tx.send(WatchCommand::SyncEditorFiles(paths));
    }

    /// The worker answers once it has done all it was sent and heard of so far.
    #[cfg(feature = "testkit")]
    pub(super) fn ask_worker(&self) -> mpsc::Receiver<()> {
        let (done, answer) = mpsc::channel();
        self.cmd_tx.send(WatchCommand::Answer(done)).ok();
        answer
    }

    /// Drain all pending results from the worker thread.
    /// Returns (created_md_paths, removed_md_paths, modified_editor_paths).
    pub(super) fn drain_results(&mut self) -> (Vec<PathBuf>, Vec<PathBuf>, Vec<PathBuf>) {
        let mut created_md = Vec::new();
        let mut removed_md = Vec::new();
        let mut git_refreshes = Vec::new();
        let mut modified_files = Vec::new();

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
                WatchResult::DirEntriesRefreshed { dir, entries } => {
                    if let Some(data) = self.dir_data.get_mut(&dir) {
                        data.dir_entries = entries;
                    }
                }
                WatchResult::MdCreated { dir, path, content } => {
                    if let Some(data) = self.dir_data.get_mut(&dir) {
                        data.md_files.insert(path.clone(), content);
                    }
                    created_md.push(path);
                }
                WatchResult::MdRemoved { dir, path } => {
                    if let Some(data) = self.dir_data.get_mut(&dir) {
                        data.md_files.remove(&path);
                    }
                    removed_md.push(path);
                }
                WatchResult::FileModified(path) => {
                    modified_files.push(path);
                }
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

        (created_md, removed_md, modified_files)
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

struct WorkerState {
    watcher: RecommendedWatcher,
    watched: HashSet<PathBuf>,
    git_dirs: HashMap<PathBuf, PathBuf>,
    events: Arc<Mutex<Vec<Event>>>,
}

fn watcher_thread(
    cmd_rx: mpsc::Receiver<WatchCommand>,
    results: ResultSender,
    alive: Arc<std::sync::atomic::AtomicBool>,
) {
    let events: Arc<Mutex<Vec<Event>>> = Arc::new(Mutex::new(Vec::new()));
    let ev = Arc::clone(&events);

    const MAX_PENDING_EVENTS: usize = 500;
    let watcher = match notify::recommended_watcher(move |res: notify::Result<Event>| {
        if let Ok(event) = res {
            #[cfg(feature = "testkit")]
            if super::testkit::is_mark(&event) {
                return;
            }
            let mut events = ev.lock();
            if events.len() < MAX_PENDING_EVENTS {
                events.push(event);
            }
        }
    }) {
        Ok(w) => w,
        Err(_) => return,
    };

    let mut state = WorkerState {
        watcher,
        watched: HashSet::new(),
        git_dirs: HashMap::new(),
        events,
    };

    let debounce = Duration::from_millis(1000);
    // Track git_refresh_at per dir on the worker side for debouncing.
    let mut git_refresh_pending: HashMap<PathBuf, Instant> = HashMap::new();
    // Track which dirs are git repos.
    let mut is_git: HashMap<PathBuf, bool> = HashMap::new();
    // Track known md files for modify detection.
    let mut known_md: HashMap<PathBuf, HashSet<PathBuf>> = HashMap::new();
    let mut git_root_cache: HashMap<PathBuf, Option<PathBuf>> = HashMap::new();
    let mut editor_files: HashSet<PathBuf> = HashSet::new();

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
                        &mut known_md,
                        &mut git_root_cache,
                    );
                }
                Ok(WatchCommand::SyncEditorFiles(paths)) => {
                    editor_files = paths;
                }
                #[cfg(feature = "testkit")]
                Ok(WatchCommand::Answer(done)) => to_answer.push(done),
                Ok(WatchCommand::Shutdown) => return,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        }

        // Process filesystem events.
        let pending_events: Vec<Event> = {
            let mut g = state.events.lock();
            std::mem::take(&mut *g)
        };

        if !pending_events.is_empty() {
            #[cfg(feature = "testkit")]
            let _turn = super::testkit::turn(super::testkit::FILE_EVENTS);
            let newly_git = process_fs_events(
                &state,
                &results,
                pending_events,
                &mut git_refresh_pending,
                &mut is_git,
                &mut known_md,
                debounce,
                &mut git_root_cache,
                &editor_files,
            );

            for dir in newly_git {
                let git_root = cached_git_root(&mut git_root_cache, &dir);
                if let Some(ref root) = git_root {
                    let gd = root.join(".git");
                    if gd.is_dir()
                        && !state.git_dirs.contains_key(&gd)
                        && state
                            .watcher
                            .watch(&gd, RecursiveMode::NonRecursive)
                            .is_ok()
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
    known_md: &mut HashMap<PathBuf, HashSet<PathBuf>>,
    git_root_cache: &mut HashMap<PathBuf, Option<PathBuf>>,
) {
    let current: HashSet<PathBuf> = cwds
        .iter()
        .filter(|p| {
            if p.as_os_str().is_empty() {
                return false;
            }
            state.watched.contains(*p) || p.is_dir()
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
        known_md.remove(&dir);
        results.send(WatchResult::DirRemoved(dir));
    }
    unwatch(state, let_go);

    // Add new dirs.
    let to_add: Vec<PathBuf> = current
        .into_iter()
        .filter(|d| !state.watched.contains(d))
        .collect();
    for dir in to_add {
        if state.watcher.watch(&dir, RecursiveMode::Recursive).is_ok() {
            let git_root = cached_git_root(git_root_cache, &dir);
            if let Some(ref root) = git_root {
                let gd = root.join(".git");
                if gd.is_dir()
                    && !state.git_dirs.contains_key(&gd)
                    && state
                        .watcher
                        .watch(&gd, RecursiveMode::NonRecursive)
                        .is_ok()
                {
                    state.git_dirs.insert(gd, dir.clone());
                }
            }
            is_git.insert(dir.clone(), git_root.is_some());
            known_md.insert(dir.clone(), HashSet::new());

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
    known_md: &mut HashMap<PathBuf, HashSet<PathBuf>>,
    debounce: Duration,
    git_root_cache: &mut HashMap<PathBuf, Option<PathBuf>>,
    editor_files: &HashSet<PathBuf>,
) -> HashSet<PathBuf> {
    let now = crate::clock::now();
    let mut dirs_needing_refresh: HashSet<PathBuf> = HashSet::new();
    let mut editor_files_sent: HashSet<PathBuf> = HashSet::new();
    let mut newly_git: HashSet<PathBuf> = HashSet::new();

    for event in events {
        for path in &event.paths {
            if matches!(&event.kind, EventKind::Modify(_) | EventKind::Create(_))
                && editor_files.contains(path)
                && !editor_files_sent.contains(path)
            {
                editor_files_sent.insert(path.clone());
                results.send(WatchResult::FileModified(path.clone()));
            }
            // If the event is inside a .git directory, resolve to all CWDs
            // sharing that git root so they all get refreshed.
            let dirs: Vec<PathBuf> = if let Some(mut p) = path.parent().map(PathBuf::from) {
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

                let is_md = path.extension().and_then(|e| e.to_str()) == Some("md");

                match &event.kind {
                    EventKind::Create(_) => {
                        if is_md && path.is_file() {
                            let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
                            if size <= 1_048_576 {
                                let content = std::fs::read_to_string(path).unwrap_or_default();
                                if let Some(set) = known_md.get_mut(&dir) {
                                    set.insert(path.clone());
                                }
                                results.send(WatchResult::MdCreated {
                                    dir: dir.clone(),
                                    path: path.clone(),
                                    content: Arc::new(content),
                                });
                            }
                        }
                        dirs_needing_refresh.insert(dir.clone());
                        if dir_is_git {
                            git_refresh_pending
                                .entry(dir.clone())
                                .or_insert(now + debounce);
                        }
                    }
                    EventKind::Modify(change) => {
                        if matches!(change, ModifyKind::Name(_)) {
                            dirs_needing_refresh.insert(dir.clone());
                        }
                        let is_known_md = known_md
                            .get(&dir)
                            .map(|s| s.contains(path))
                            .unwrap_or(false);
                        if is_md && path.is_file() && is_known_md {
                            let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
                            if size <= 1_048_576 {
                                let content = std::fs::read_to_string(path).unwrap_or_default();
                                results.send(WatchResult::MdCreated {
                                    dir: dir.clone(),
                                    path: path.clone(),
                                    content: Arc::new(content),
                                });
                            }
                        }
                        if dir_is_git {
                            git_refresh_pending
                                .entry(dir.clone())
                                .or_insert(now + debounce);
                        }
                    }
                    EventKind::Remove(_) => {
                        let was_known = known_md
                            .get_mut(&dir)
                            .map(|s| s.remove(path))
                            .unwrap_or(false);
                        if was_known {
                            results.send(WatchResult::MdRemoved {
                                dir: dir.clone(),
                                path: path.clone(),
                            });
                        }
                        dirs_needing_refresh.insert(dir.clone());
                        if dir_is_git {
                            git_refresh_pending
                                .entry(dir.clone())
                                .or_insert(now + debounce);
                        }
                    }
                    _ => {}
                }
            } // for dir in dirs
        }
    }

    // Batch dir refreshes — one scan per dir.
    for dir in dirs_needing_refresh {
        let entries = Arc::new(list_dir_entries(&dir));
        results.send(WatchResult::DirEntriesRefreshed { dir, entries });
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
        let mut state = WorkerState {
            watcher,
            watched: HashSet::from([dir.clone(), below.clone()]),
            git_dirs: HashMap::new(),
            events: Arc::default(),
        };
        for watched in [&dir, &below] {
            let recursive = RecursiveMode::Recursive;
            state.watcher.watch(watched, recursive).unwrap();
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
            md_files: HashMap::new(),
            dir_entries: Arc::new(Vec::new()),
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
            let state = WorkerState {
                watcher: notify::recommended_watcher(|_: Result<Event, notify::Error>| {}).unwrap(),
                watched: HashSet::from([self.path.clone()]),
                git_dirs: HashMap::new(),
                events: Arc::default(),
            };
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
                &mut HashMap::from([(self.path.clone(), HashSet::new())]),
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
        assert!(sent.is_empty());
    }

    #[test]
    fn a_new_markdown_file_too_large_to_read_is_only_listed() {
        let folder = tempfile::tempdir().unwrap();
        let large = vec![b'x'; 1_048_577];
        std::fs::write(folder.path().join("large.md"), large).unwrap();
        let created = EventKind::Create(notify::event::CreateKind::File);
        let (_, sent) = Folder::outside_git(folder.path()).report(
            &egui::Context::default(),
            created,
            "large.md",
        );
        let [WatchResult::DirEntriesRefreshed { entries, .. }] = sent.as_slice() else {
            panic!("the folder refreshed and nothing read");
        };
        assert_eq!(entries[0].name, "large.md");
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
        let [WatchResult::DirEntriesRefreshed { dir, entries }] = sent.as_slice() else {
            panic!("a rename refreshes the folder, once");
        };
        assert_eq!(dir, folder.path());
        assert_eq!(entries[0].name, "new.txt");
        assert!(asks_for_a_frame(&ctx));
    }
}
