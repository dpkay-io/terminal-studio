//! The app's own JSON files (settings, open tabs, workspaces, …): every one
//! is read and written here, so that a file that is damaged or can't be
//! written is never only a line in the log. What went wrong is kept until it
//! is put right or dismissed; `app/ui/app_files_notice.rs` shows it.

use std::io::ErrorKind;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use parking_lot::Mutex;
use serde::{de::DeserializeOwned, Serialize};

use crate::util::{self, JsonFile};

/// Why nothing can be saved without a home folder.
const NO_HOME: &str = "there is no home folder";

/// What the files hold, as the notice names it.
const CONTENTS: [(&str, &str); 9] = [
    ("settings.json", "settings"),
    ("session.json", "open tabs"),
    ("workspaces.json", "workspaces"),
    ("windows.json", "other windows"),
    ("labels.json", "labels"),
    ("keybindings.json", "shortcuts"),
    ("recent_files.json", "recent files"),
    ("manifest.json", "closed terminals"),
    ("links.json", "links between notes and files"),
];

/// A file that could not be used at the start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lost {
    pub what: String,
    /// The name it is kept under, when it is.
    pub kept_as: Option<String>,
}

/// A file whose latest save failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsaved {
    pub what: String,
    pub why: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Problems {
    pub lost: Vec<Lost>,
    pub unsaved: Vec<Unsaved>,
}

impl Problems {
    const fn none() -> Self {
        Self {
            lost: Vec::new(),
            unsaved: Vec::new(),
        }
    }

    fn add_lost(&mut self, lost: Lost) {
        if !self.lost.iter().any(|l| l.what == lost.what) {
            self.lost.push(lost);
        }
    }

    /// How the latest save of `what` went: `Err` says why it failed.
    fn saved(&mut self, what: &str, result: Result<(), String>) {
        let known = self.unsaved.iter().position(|u| u.what == what);
        match (result, known) {
            (Ok(()), Some(at)) => {
                self.unsaved.remove(at);
            }
            (Ok(()), None) => {}
            (Err(why), Some(at)) => self.unsaved[at].why = why,
            (Err(why), None) => self.unsaved.push(Unsaved {
                what: what.to_owned(),
                why,
            }),
        }
    }
}

static PROBLEMS: Mutex<Problems> = Mutex::new(Problems::none());
/// The window that shows them: saves are made on many threads.
static SHOWN_IN: Mutex<Option<egui::Context>> = Mutex::new(None);
/// Counts the changes of [`PROBLEMS`]: looked at every frame, without a lock.
static REVISION: AtomicU64 = AtomicU64::new(0);

/// Changes whenever the problems do; 0 while there never was one.
pub fn revision() -> u64 {
    REVISION.load(Ordering::Acquire)
}

pub fn problems() -> Problems {
    PROBLEMS.lock().clone()
}

/// The user has read which files were lost. A save that fails is still true.
pub fn forget_lost() {
    change(|problems| problems.lost.clear());
}

/// The app starts anew in the same process.
#[cfg(feature = "testkit")]
pub(crate) fn forget_all() {
    change(|problems| *problems = Problems::default());
}

/// `ctx` draws the notice: a frame is asked for whenever it changes.
pub fn show_in(ctx: &egui::Context) {
    *SHOWN_IN.lock() = Some(ctx.clone());
}

fn change(edit: impl FnOnce(&mut Problems)) {
    let changed = {
        let mut problems = PROBLEMS.lock();
        let before = problems.clone();
        edit(&mut problems);
        *problems != before
    };
    if changed {
        REVISION.fetch_add(1, Ordering::Release);
        let shown_in = SHOWN_IN.lock().clone();
        if let Some(ctx) = shown_in {
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
    }
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn contents(path: &Path) -> String {
    let name = name_of(path);
    let known = CONTENTS.iter().find(|(file, _)| *file == name);
    known.map_or(name.clone(), |(_, what)| (*what).to_owned())
}

/// Notes that what `path` held could not be used, and where it is kept.
pub fn note_lost(path: &Path, kept: Option<&Path>) {
    note_lost_contents(contents(path), kept);
}

pub fn note_lost_contents(what: String, kept: Option<&Path>) {
    let kept_as = kept.map(name_of);
    change(|problems| problems.add_lost(Lost { what, kept_as }));
}

/// Reads the app's file `name`. One that is damaged or can't be read is kept
/// under another name, as the next save takes its place, and noted.
pub fn load<T: DeserializeOwned>(name: &str) -> JsonFile<T> {
    match util::data_file(name) {
        Some(path) => load_from(&path),
        None => JsonFile::Missing,
    }
}

pub fn load_from<T: DeserializeOwned>(path: &Path) -> JsonFile<T> {
    let loaded = util::load_json(path);
    match &loaded {
        JsonFile::Read(_) | JsonFile::Missing => {}
        JsonFile::Damaged => note_lost(path, Some(&util::damaged_copy(path))),
        JsonFile::Unreadable => {
            let kept = util::set_aside(path).unwrap_or_else(|e| {
                log::error!("can't set aside {}: {e}", path.display());
                None
            });
            note_lost(path, kept.as_deref());
        }
    }
    loaded
}

/// Keeps the app's file `name` under another one, noted: it can't be used
/// without another that is lost.
pub fn set_aside(name: &str) {
    let Some(path) = util::data_file(name) else {
        return;
    };
    match util::set_aside(&path) {
        Ok(None) => {}
        Ok(kept) => note_lost(&path, kept.as_deref()),
        Err(e) => log::error!("can't set aside {}: {e}", path.display()),
    }
}

/// Writes `value` to the app's file `name`; false, and noted, if it can't be.
pub fn save<T: Serialize + ?Sized>(name: &str, value: &T) -> bool {
    let Some(path) = util::data_file(name) else {
        note_save(Path::new(name), Err(NO_HOME.to_owned()));
        return false;
    };
    save_to(&path, value)
}

pub fn save_to<T: Serialize + ?Sized>(path: &Path, value: &T) -> bool {
    match serde_json::to_string_pretty(value) {
        Ok(text) => save_text(path, &text),
        Err(e) => {
            log::error!("can't put {} into words: {e}", path.display());
            note_save(path, Err(e.to_string()));
            false
        }
    }
}

pub fn save_text(path: &Path, text: &str) -> bool {
    let result = util::atomic_write(path, text);
    if let Err(e) = &result {
        log::error!("can't save {}: {e}", path.display());
    }
    let saved = result.is_ok();
    note_save(path, result.map_err(|e| reason(&e)));
    saved
}

/// Why, without the system's error number where there is a plain name for it.
fn reason(e: &std::io::Error) -> String {
    match e.kind() {
        ErrorKind::Other => e.to_string(),
        kind => kind.to_string(),
    }
}

fn note_save(path: &Path, result: Result<(), String>) {
    let what = contents(path);
    change(|problems| problems.saved(&what, result));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed(why: &str) -> Result<(), String> {
        Err(why.to_owned())
    }

    #[test]
    fn a_save_that_works_again_clears_only_its_own_problem() {
        let mut problems = Problems::none();
        problems.saved("settings", Ok(()));
        assert_eq!(problems, Problems::default());
        problems.saved("settings", failed("no space"));
        problems.saved("open tabs", failed("no space"));
        problems.saved("settings", failed("permission denied"));
        assert_eq!(problems.unsaved.len(), 2, "each file once");
        assert_eq!(problems.unsaved[0].why, "permission denied", "the latest");
        problems.saved("settings", Ok(()));
        assert_eq!(problems.unsaved.len(), 1);
        assert_eq!(problems.unsaved[0].what, "open tabs");
    }

    #[test]
    fn a_lost_file_is_named_once() {
        let mut problems = Problems::none();
        for kept_as in [Some("a.bak".to_owned()), None] {
            let what = "settings".to_owned();
            problems.add_lost(Lost { what, kept_as });
        }
        assert_eq!(problems.lost.len(), 1);
        assert_eq!(problems.lost[0].kept_as.as_deref(), Some("a.bak"));
    }

    #[test]
    fn a_damaged_file_is_noted_with_its_copy_and_a_failed_save_too() {
        let dir = tempfile::tempdir().unwrap();
        // Names of their own: the problems are the whole test program's.
        let path = dir.path().join("damaged-test.json");
        std::fs::write(&path, "{").unwrap();
        let before = revision();
        assert!(matches!(load_from::<u32>(&path), JsonFile::Damaged));
        assert!(revision() > before);
        let lost = problems().lost;
        let lost = lost.iter().find(|l| l.what == "damaged-test.json").unwrap();
        let kept = lost.kept_as.as_deref().expect("a copy");
        let copy = std::fs::read_to_string(dir.path().join(kept)).unwrap();
        assert_eq!(copy, "{");

        // A folder stands where the file goes.
        let blocked = dir.path().join("blocked-test.json");
        std::fs::create_dir(&blocked).unwrap();
        std::fs::write(blocked.join("in it"), "").unwrap();
        let named = |p: &Problems| p.unsaved.iter().any(|u| u.what == "blocked-test.json");
        assert!(!save_to(&blocked, &1));
        assert!(named(&problems()));
        std::fs::remove_dir_all(&blocked).unwrap();
        assert!(save_to(&blocked, &1));
        assert!(!named(&problems()));
        assert!(matches!(load_from::<u32>(&blocked), JsonFile::Read(1)));
    }

    #[test]
    fn files_go_by_what_they_hold_and_errors_by_plain_words() {
        assert_eq!(contents(Path::new("/x/session.json")), "open tabs");
        assert_eq!(contents(Path::new("other.json")), "other.json");
        let e = std::io::Error::from(ErrorKind::PermissionDenied);
        assert_eq!(reason(&e), "permission denied");
        assert_eq!(reason(&std::io::Error::other("odd")), "odd");
    }
}
