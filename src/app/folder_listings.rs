//! What the open folders of the file tree hold: read on threads, and read
//! again when the watcher says that something in one was added, removed or
//! renamed.

use crate::util::StartThread;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use super::file_browser::FileEntry;

/// What a folder holds, or why that can't be said.
pub(super) type Listing = Result<Arc<Vec<FileEntry>>, String>;

/// A folder on show is read again after this long, for what the watcher
/// doesn't see (a folder reached through a link).
const TRUSTED_FOR: Duration = Duration::from_secs(2);
const MAX_KEPT: usize = 256;
const MAX_READ_AT_ONCE: usize = 8;

pub(super) fn list_folder(folder: &Path) -> Listing {
    super::file_browser::read_folder(folder)
        .map(Arc::new)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => "This folder no longer exists".to_owned(),
            _ => format!("This folder can't be read: {e}"),
        })
}

struct Kept {
    listing: Listing,
    /// None once something in the folder has changed.
    read_at: Option<Instant>,
    drawn_at: Instant,
}

impl Kept {
    fn is_current(&self) -> bool {
        self.read_at
            .is_some_and(|at| crate::clock::elapsed(at) < TRUSTED_FOR)
    }
}

pub(super) struct FolderListings {
    kept: HashMap<PathBuf, Kept>,
    /// Being read, and whether it changed since that began.
    reading: HashMap<PathBuf, bool>,
    done: mpsc::Receiver<(PathBuf, Listing)>,
    send_done: mpsc::Sender<(PathBuf, Listing)>,
}

impl Default for FolderListings {
    fn default() -> Self {
        let (send_done, done) = mpsc::channel();
        Self {
            kept: HashMap::new(),
            reading: HashMap::new(),
            done,
            send_done,
        }
    }
}

impl FolderListings {
    #[cfg(feature = "testkit")]
    pub(super) fn is_reading(&self) -> bool {
        !self.reading.is_empty()
    }

    /// What `folder` held when it was last read; None until it was.
    pub(super) fn get(&mut self, folder: &Path, ctx: &egui::Context) -> Option<Listing> {
        if !self.kept.get(folder).is_some_and(Kept::is_current) {
            self.read(folder, ctx);
        }
        self.kept.get_mut(folder).map(|kept| {
            kept.drawn_at = crate::clock::now();
            kept.listing.clone()
        })
    }

    fn read(&mut self, folder: &Path, ctx: &egui::Context) {
        // One too many is asked for again in the frame the next one done
        // asks for.
        if self.reading.contains_key(folder) || self.reading.len() >= MAX_READ_AT_ONCE {
            return;
        }
        let (send_done, ctx) = (self.send_done.clone(), ctx.clone());
        let asked = folder.to_path_buf();
        let reading = std::thread::Builder::new()
            .name("folder-listing".into())
            .spawn_tracked(move || {
                let listing = list_folder(&asked);
                if send_done.send((asked, listing)).is_ok() {
                    ctx.request_repaint();
                }
            });
        match reading {
            Ok(_) => {
                self.reading.insert(folder.to_path_buf(), false);
            }
            Err(e) => log::error!("Could not read {}: {e}", folder.display()),
        }
    }

    /// Something in `folder` was added, removed or renamed: it is read again
    /// when it is next drawn.
    pub(super) fn changed(&mut self, folder: &Path) {
        if let Some(kept) = self.kept.get_mut(folder) {
            kept.read_at = None;
        }
        if let Some(changed) = self.reading.get_mut(folder) {
            *changed = true;
        }
    }

    /// Changes were missed: any folder may have changed.
    pub(super) fn all_changed(&mut self) {
        self.kept.values_mut().for_each(|kept| kept.read_at = None);
        self.reading
            .values_mut()
            .for_each(|changed| *changed = true);
    }

    /// Takes in what was read since the last frame.
    pub(super) fn take_read(&mut self) {
        while let Ok((folder, listing)) = self.done.try_recv() {
            let changed = self.reading.remove(&folder).unwrap_or(false);
            let now = crate::clock::now();
            if self.kept.len() >= MAX_KEPT && !self.kept.contains_key(&folder) {
                self.make_room(now);
            }
            let kept = Kept {
                listing,
                read_at: (!changed).then_some(now),
                drawn_at: now,
            };
            self.kept.insert(folder, kept);
        }
    }

    /// Drops the one drawn longest ago, but none that is on show: it would be
    /// read again at once, in place of the next one.
    fn make_room(&mut self, now: Instant) {
        let hidden = self
            .kept
            .iter()
            .filter(|(_, kept)| now.duration_since(kept.drawn_at) >= TRUSTED_FOR);
        let oldest = hidden.min_by_key(|(_, kept)| kept.drawn_at);
        if let Some(oldest) = oldest.map(|(folder, _)| folder.clone()) {
            self.kept.remove(&oldest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws `folder` until what was asked for is read.
    fn read(listings: &mut FolderListings, folder: &Path) -> Listing {
        let ctx = egui::Context::default();
        let until = Instant::now() + Duration::from_secs(10);
        listings.get(folder, &ctx);
        while !listings.reading.is_empty() {
            assert!(Instant::now() < until, "never read");
            std::thread::sleep(Duration::from_millis(1));
            listings.take_read();
        }
        listings.get(folder, &ctx).expect("it was read")
    }

    fn names(listing: Listing) -> Vec<String> {
        let entries = listing.expect("a folder");
        entries.iter().map(|entry| entry.name.clone()).collect()
    }

    /// The bug: a file added within two seconds of the last reading stayed
    /// missing until something else drew a frame.
    #[test]
    fn a_folder_that_changed_is_read_again_at_once() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "").unwrap();
        let mut listings = FolderListings::default();
        assert_eq!(names(read(&mut listings, dir.path())), ["a.txt"]);
        std::fs::write(dir.path().join("b.txt"), "").unwrap();
        assert_eq!(names(read(&mut listings, dir.path())), ["a.txt"]);
        listings.changed(dir.path());
        assert_eq!(names(read(&mut listings, dir.path())), ["a.txt", "b.txt"]);
        std::fs::remove_file(dir.path().join("a.txt")).unwrap();
        listings.all_changed();
        assert_eq!(names(read(&mut listings, dir.path())), ["b.txt"]);
    }

    #[test]
    fn one_that_changed_while_it_was_read_is_read_again() {
        let mut listings = FolderListings::default();
        let folder = PathBuf::from("/folder");
        let read = |listings: &mut FolderListings| {
            let nothing = (folder.clone(), Ok(Arc::default()));
            listings.send_done.send(nothing).unwrap();
            listings.take_read();
        };
        listings.reading.insert(folder.clone(), false);
        listings.changed(&folder);
        read(&mut listings);
        assert!(!listings.kept[&folder].is_current());
        listings.reading.insert(folder.clone(), false);
        read(&mut listings);
        assert!(listings.kept[&folder].is_current());
    }

    #[test]
    fn a_folder_that_is_gone_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let mut listings = FolderListings::default();
        assert!(names(read(&mut listings, dir.path())).is_empty());
        let path = dir.path().to_path_buf();
        drop(dir);
        listings.changed(&path);
        let gone = read(&mut listings, &path);
        assert_eq!(gone.err().as_deref(), Some("This folder no longer exists"));
    }

    #[test]
    fn the_one_drawn_longest_ago_makes_room_unless_it_is_on_show() {
        let mut listings = FolderListings::default();
        let name = |n: usize| PathBuf::from(format!("/{n}"));
        let read = |listings: &mut FolderListings, n| {
            let nothing = (name(n), Ok(Arc::default()));
            listings.send_done.send(nothing).unwrap();
            listings.take_read();
        };
        for n in 0..=MAX_KEPT {
            read(&mut listings, n);
        }
        assert_eq!(listings.kept.len(), MAX_KEPT + 1, "all are on show");
        for n in [7, 9] {
            let kept = listings.kept.get_mut(&name(n)).unwrap();
            kept.drawn_at -= TRUSTED_FOR * u32::try_from(10 - n).unwrap();
        }
        read(&mut listings, MAX_KEPT + 1);
        assert!(!listings.kept.contains_key(&name(7)));
        assert!(listings.kept.contains_key(&name(9)));
    }
}
