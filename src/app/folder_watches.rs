//! What the watcher thread has the system watch: which folders, what they are
//! really called, and whether one is still the folder it was.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};

use super::folder_identity::FolderIdentity;

/// On Linux `notify` has one watch per folder, whoever asked for it and under
/// whichever name: the one asked for last. Ending the watch of a folder ends
/// those of all folders below it and of those its links lead to.
const SHARES_EVERY_WATCH: bool = cfg!(target_os = "linux");
/// On macOS it knows a folder by its real name: ending the watch of one name
/// ends that of the others.
const SHARES_WATCHES_OF_ONE_FOLDER: bool = cfg!(target_os = "macos");

struct Watch {
    mode: RecursiveMode,
    /// Where the folder really is: a name it is watched under may be a link.
    real: PathBuf,
    /// Which folder it was; None when that is not known.
    identity: Option<FolderIdentity>,
}

impl Watch {
    fn new(folder: &Path, mode: RecursiveMode) -> Self {
        Self {
            mode,
            real: crate::util::resolved(folder),
            identity: FolderIdentity::of(folder),
        }
    }

    /// Whether ending the watch of the folders `ended` also ends this one, or
    /// that of a folder below it.
    fn ends_with(&self, ended: &[PathBuf]) -> bool {
        ended.iter().any(|ended| {
            (SHARES_WATCHES_OF_ONE_FOLDER && self.real == *ended)
                || (SHARES_EVERY_WATCH
                    && (self.real.starts_with(ended) || ended.starts_with(&self.real)))
        })
    }

    /// Whether `folder`, whose name is inside this one's `name`, is watched
    /// with it.
    fn covers(&self, name: &Path, folder: &Path) -> bool {
        self.mode == RecursiveMode::Recursive && folder.starts_with(name)
    }

    /// Whether there is another folder now than the one watched.
    fn is_replaced(&self, folder: &Path) -> bool {
        let now = FolderIdentity::of(folder);
        // Some network drives number a folder anew each time it is asked for.
        now.is_some() && now != self.identity && now == FolderIdentity::of(folder)
    }
}

pub(super) struct FolderWatches {
    watcher: RecommendedWatcher,
    /// The folders terminals are in and those on show.
    pub(super) watched: HashSet<PathBuf>,
    /// The `.git` folders watched, each for one of `watched`.
    pub(super) git_dirs: HashMap<PathBuf, PathBuf>,
    /// All of them, by the name they are watched under.
    watches: HashMap<PathBuf, Watch>,
}

impl FolderWatches {
    pub(super) fn new(watcher: RecommendedWatcher) -> Self {
        Self {
            watcher,
            watched: HashSet::new(),
            git_dirs: HashMap::new(),
            watches: HashMap::new(),
        }
    }

    /// Whether `folder` is watched from now on.
    pub(super) fn watch(&mut self, folder: &Path, mode: RecursiveMode) -> bool {
        // Looked at first: one replaced in between is noticed later.
        let watch = Watch::new(folder, mode);
        if self.watcher.watch(folder, mode).is_err() {
            return false;
        }
        self.watches.insert(folder.to_path_buf(), watch);
        true
    }

    /// Stops watching `folders`, but none of those that are still to be
    /// watched.
    pub(super) fn unwatch(&mut self, folders: Vec<PathBuf>) {
        let ended: Vec<(PathBuf, Watch)> = folders
            .into_iter()
            .filter_map(|folder| self.watches.remove_entry(&folder))
            .collect();
        for (folder, watch) in &ended {
            let is_covered = SHARES_EVERY_WATCH
                && self
                    .watches
                    .iter()
                    .any(|(name, other)| other.covers(name, folder));
            if is_covered {
                continue;
            }
            let _ = self.watcher.unwatch(folder);
            let mut ended = vec![watch.real.clone()];
            if SHARES_EVERY_WATCH && !self.watches.is_empty() {
                ended.extend(folders_linked_from(&watch.real));
            }
            for (name, other) in &self.watches {
                if other.ends_with(&ended) {
                    let _ = self.watcher.watch(name, other.mode);
                }
            }
        }
    }

    /// The folders that are no longer the ones watched under their names:
    /// deleted or moved away, and there again. Nothing is told of the new one.
    pub(super) fn replaced(&self) -> Vec<PathBuf> {
        let replaced = self
            .watches
            .iter()
            .filter(|(folder, watch)| watch.is_replaced(folder));
        replaced.map(|(folder, _)| folder.clone()).collect()
    }

    pub(super) fn watch_again(&mut self, folder: &Path) {
        let Some(mode) = self.watches.get(folder).map(|watch| watch.mode) else {
            return;
        };
        self.unwatch(vec![folder.to_path_buf()]);
        if !self.watch(folder, mode) {
            let mut watch = Watch::new(folder, mode);
            // Tried again when next looked at.
            watch.identity = None;
            self.watches.insert(folder.to_path_buf(), watch);
        }
    }

    /// Whether `event` is about a watched folder itself.
    pub(super) fn is_about_a_watched_one(&self, event: &Event) -> bool {
        let is_one = |path: &PathBuf| self.watches.contains_key(path);
        event
            .paths
            .iter()
            .any(|path| self.names_of(path).iter().any(is_one))
    }

    /// `path`, and what else it is called: the system may tell of a change
    /// under a folder's real name or under one of its links.
    pub(super) fn names_of(&self, path: &Path) -> Vec<PathBuf> {
        let mut names = vec![path.to_path_buf()];
        let links = || {
            self.watches
                .iter()
                .filter(|(folder, watch)| **folder != watch.real)
        };
        let real = links().find_map(|(link, watch)| moved(path, link, &watch.real));
        let in_links = links().filter_map(|(link, watch)| {
            let real = real.as_deref().unwrap_or(path);
            moved(real, &watch.real, link)
        });
        for name in real.iter().cloned().chain(in_links) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }
}

/// Where the links to folders in `folder`, and below it, lead.
fn folders_linked_from(folder: &Path) -> HashSet<PathBuf> {
    let mut linked = HashSet::new();
    let mut to_read = vec![folder.to_path_buf()];
    while let Some(folder) = to_read.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                to_read.push(path);
            } else if kind.is_symlink() && path.is_dir() {
                let real = crate::util::resolved(&path);
                if linked.insert(real.clone()) {
                    to_read.push(real);
                }
            }
        }
    }
    linked
}

/// What `path`, if it is in the folder `from`, is called in `to`.
fn moved(path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    let inside = path.strip_prefix(from).ok()?;
    Some(if inside.as_os_str().is_empty() {
        to.to_path_buf()
    } else {
        to.join(inside)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    /// Folders below a new one, and what the system tells of them.
    struct Watching {
        root: tempfile::TempDir,
        watches: FolderWatches,
        told: mpsc::Receiver<notify::Result<Event>>,
    }

    impl Watching {
        fn new() -> Self {
            let (tell, told) = mpsc::channel();
            let watcher = notify::recommended_watcher(move |event| {
                let _ = tell.send(event);
            })
            .unwrap();
            Self {
                root: tempfile::tempdir().unwrap(),
                watches: FolderWatches::new(watcher),
                told,
            }
        }

        fn folder(&self, name: &str) -> PathBuf {
            let folder = self.root.path().canonicalize().unwrap().join(name);
            std::fs::create_dir_all(&folder).unwrap();
            folder
        }

        fn watch(&mut self, folder: &Path) {
            assert!(self.watches.watch(folder, RecursiveMode::Recursive));
        }

        /// Writes a file in `folder`, which someone is told of under the name
        /// `named`.
        fn tells_of_a_change_in(&self, folder: &Path, named: &Path) {
            std::fs::write(folder.join("changed.txt"), "by another program").unwrap();
            let expected = named.join("changed.txt");
            let until = Instant::now() + Duration::from_secs(10);
            let told = std::iter::from_fn(|| {
                let left = until.checked_duration_since(Instant::now())?;
                self.told.recv_timeout(left).ok()
            })
            .flatten()
            .flat_map(|event| event.paths)
            .any(|path| self.watches.names_of(&path).contains(&expected));
            assert!(told, "the change was not reported");
        }
    }

    /// One of two terminals leaves a repository; the other, in a folder
    /// below, still sees what other programs change.
    #[test]
    fn letting_go_of_a_folder_keeps_the_watch_of_one_below() {
        let mut watching = Watching::new();
        let [above, below] = ["repo", "repo/below"].map(|name| watching.folder(name));
        watching.watch(&above);
        watching.watch(&below);
        watching.watches.unwatch(vec![above]);
        watching.tells_of_a_change_in(&below, &below);
    }

    #[test]
    fn letting_go_of_a_folder_keeps_the_watch_of_the_one_it_is_in() {
        let mut watching = Watching::new();
        let [above, below] = ["repo", "repo/below"].map(|name| watching.folder(name));
        watching.watch(&above);
        watching.watch(&below);
        watching.watches.unwatch(vec![below.clone()]);
        watching.tells_of_a_change_in(&below, &below);
    }

    /// The bug: with one folder watched under two names, letting go of one
    /// ended the watch of the other.
    #[cfg(unix)]
    #[test]
    fn a_folder_with_two_names_is_watched_while_one_of_them_is() {
        for let_go_of_the_link in [true, false] {
            let mut watching = Watching::new();
            let real = watching.folder("real");
            let link = real.with_file_name("link");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            watching.watch(&real);
            watching.watch(&link);
            let (gone, kept) = if let_go_of_the_link {
                (&link, &real)
            } else {
                (&real, &link)
            };
            watching.watches.unwatch(vec![gone.clone()]);
            watching.tells_of_a_change_in(&real, kept);
        }
    }

    /// The bug (Linux): a repository with a link to a folder also ended the
    /// watch of that folder when it was let go.
    #[cfg(unix)]
    #[test]
    fn a_folder_linked_from_one_let_go_is_still_watched() {
        let mut watching = Watching::new();
        let [repo, library] = ["repo/deep", "library"].map(|name| watching.folder(name));
        std::os::unix::fs::symlink(&library, repo.join("link")).unwrap();
        // Back to where it began: read once, not for ever.
        std::os::unix::fs::symlink(&repo, library.join("back")).unwrap();
        let found = folders_linked_from(repo.parent().unwrap());
        assert_eq!(found, HashSet::from([library.clone(), repo.clone()]));

        watching.watch(&library);
        watching.watch(&repo);
        watching.watches.unwatch(vec![repo]);
        watching.tells_of_a_change_in(&library, &library);
    }

    /// A link that leads elsewhere now: what changes in the folder it led to
    /// is still told under that one's own name.
    #[cfg(unix)]
    #[test]
    fn a_link_that_leads_elsewhere_is_followed() {
        let mut watching = Watching::new();
        let [first, second] = ["first", "second"].map(|name| watching.folder(name));
        let link = first.with_file_name("link");
        std::os::unix::fs::symlink(&first, &link).unwrap();
        watching.watch(&first);
        watching.watch(&link);
        std::fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink(&second, &link).unwrap();
        assert_eq!(watching.watches.replaced(), std::slice::from_ref(&link));
        watching.watches.watch_again(&link);
        watching.tells_of_a_change_in(&second, &link);
        watching.tells_of_a_change_in(&first, &first);
    }

    #[cfg(unix)]
    #[test]
    fn a_change_is_known_under_every_name_whichever_is_told() {
        let mut watching = Watching::new();
        let real = watching.folder("real");
        let links = ["link", "other"].map(|name| real.with_file_name(name));
        for link in &links {
            std::os::unix::fs::symlink(&real, link).unwrap();
            watching.watch(link);
        }
        watching.watch(&real);
        let all = [&real, &links[0], &links[1]].map(|folder| folder.join("a.txt"));
        for told in &all {
            let mut names = watching.watches.names_of(told);
            names.sort();
            assert_eq!(names, [&all[1], &all[2], &all[0]].map(PathBuf::clone));
        }
        let outside = real.with_file_name("elsewhere");
        assert_eq!(watching.watches.names_of(&outside), [outside]);
    }

    /// The bug: a folder deleted and made again, or another one moved to its
    /// name, was never watched (Linux and Windows watch the old one).
    #[test]
    fn a_folder_in_the_place_of_another_is_watched_in_its_stead() {
        let mut watching = Watching::new();
        let folder = watching.folder("project");
        watching.watch(&folder);
        assert!(watching.watches.replaced().is_empty());

        std::fs::rename(&folder, folder.with_file_name("old")).unwrap();
        assert!(watching.watches.replaced().is_empty(), "nothing there yet");
        watching.folder("project");
        assert_eq!(watching.watches.replaced(), std::slice::from_ref(&folder));

        watching.watches.watch_again(&folder);
        assert!(watching.watches.replaced().is_empty());
        watching.tells_of_a_change_in(&folder, &folder);
    }
}
