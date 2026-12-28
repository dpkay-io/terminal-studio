//! The app's own JSON files (settings, open tabs, workspaces, …): every one
//! is read and written here, so that a file that is damaged or can't be
//! written is never only a line in the log. What went wrong is kept until it
//! is put right or dismissed; `app/ui/app_files_notice.rs` shows it. A save
//! that failed is tried again ([`save_again`]), and nothing is ever written
//! over a file that could be neither read nor kept.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};

use parking_lot::Mutex;
use serde::{de::DeserializeOwned, Serialize};

use crate::util::{self, JsonFile};

/// Why nothing can be saved without a home folder.
pub const NO_HOME: &str = "there is no home folder";

/// What the files hold, as the notice names it, in that order.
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

/// Where [`CONTENTS`] names `what`; anything else comes after them.
fn place_in_contents(what: &str) -> usize {
    let known = CONTENTS.iter().position(|(_, named)| *named == what);
    known.unwrap_or(CONTENTS.len())
}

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
    /// The latest closed terminal whose output could not be kept.
    pub dropped_output: Option<DroppedOutput>,
}

/// Output of a closed terminal that Recently Closed does not have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DroppedOutput {
    pub why: String,
    /// The folder that has what was saved of it before, when one does.
    pub kept_in: Option<String>,
}

impl Problems {
    const fn none() -> Self {
        Self {
            lost: Vec::new(),
            unsaved: Vec::new(),
            dropped_output: None,
        }
    }

    /// Each file once, with the last place it was kept in.
    fn add_lost(&mut self, lost: Lost) {
        match self.lost.iter_mut().find(|l| l.what == lost.what) {
            Some(known) if lost.kept_as.is_some() => *known = lost,
            Some(_) => {}
            None => self.lost.push(lost),
        }
    }

    /// The output of one more closed terminal could not be kept. What was
    /// saved before is still where it was put.
    fn output_dropped(&mut self, why: String) {
        let kept_in = self.dropped_output.take().and_then(|d| d.kept_in);
        self.dropped_output = Some(DroppedOutput { why, kept_in });
    }

    /// Output saved before is in the folder `kept_in`.
    fn output_kept(&mut self, kept_in: &str) {
        if let Some(dropped) = &mut self.dropped_output {
            dropped.kept_in = Some(kept_in.to_owned());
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
            (Err(why), None) => {
                let after = |u: &Unsaved| place_in_contents(&u.what) <= place_in_contents(what);
                let at = self.unsaved.partition_point(after);
                let what = what.to_owned();
                self.unsaved.insert(at, Unsaved { what, why });
            }
        }
    }
}

static PROBLEMS: Mutex<Problems> = Mutex::new(Problems::none());
/// Every loss noted since the start: one the user dismissed isn't named again
/// by whoever reads the file next.
static NOTED: Mutex<Vec<Lost>> = Mutex::new(Vec::new());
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

/// The user has read what was lost up to the [`revision`] `seen`. A save that
/// fails is still true. The revision this makes; `None`, and nothing is
/// forgotten, when something else went wrong meanwhile.
pub fn forget_lost(seen: u64) -> Option<u64> {
    let mut is_all_seen = false;
    let revision = change(|problems| {
        is_all_seen = revision() == seen;
        if is_all_seen {
            problems.lost.clear();
            problems.dropped_output = None;
        }
    });
    is_all_seen.then_some(revision)
}

/// The app starts anew in the same process.
#[cfg(feature = "testkit")]
pub(crate) fn forget_all() {
    FILES.lock().clear();
    NOTED.lock().clear();
    change(|problems| *problems = Problems::default());
}

/// Whether the latest save of the app's file `name` failed.
pub fn is_unsaved(name: &str) -> bool {
    let what = contents(Path::new(name));
    PROBLEMS.lock().unsaved.iter().any(|u| u.what == what)
}

/// `ctx` draws the notice: a frame is asked for whenever it changes.
pub fn show_in(ctx: &egui::Context) {
    *SHOWN_IN.lock() = Some(ctx.clone());
}

fn change(edit: impl FnOnce(&mut Problems)) -> u64 {
    let (changed, revision) = {
        let mut problems = PROBLEMS.lock();
        let before = problems.clone();
        edit(&mut problems);
        let changed = *problems != before;
        // Under the lock, so that each revision is of one change.
        let earlier = REVISION.fetch_add(u64::from(changed), Ordering::Release);
        (changed, earlier + u64::from(changed))
    };
    if changed {
        let shown_in = SHOWN_IN.lock().clone();
        if let Some(ctx) = shown_in {
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
    }
    revision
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
    let lost = Lost { what, kept_as };
    let mut noted = NOTED.lock();
    if !noted.contains(&lost) {
        noted.push(lost.clone());
        change(|problems| problems.add_lost(lost));
    }
}

/// What a file needs beyond its text, held while it is written.
#[derive(Default)]
struct FileState {
    /// What is there could be neither read nor kept: it is moved away before
    /// anything is written.
    in_the_way: bool,
    /// What it should hold, when the latest save failed.
    unsaved: Option<String>,
}

static FILES: LazyLock<Mutex<HashMap<PathBuf, Arc<Mutex<FileState>>>>> =
    LazyLock::new(Mutex::default);

fn state_of(path: &Path) -> Arc<Mutex<FileState>> {
    let mut files = FILES.lock();
    Arc::clone(files.entry(path.to_owned()).or_default())
}

/// The file at `path` can't be used: it is kept under another name (`copy`,
/// if it is already) and noted. If that can't be done now, it is done before
/// the first save.
pub fn give_up(path: &Path, copy: Option<PathBuf>) {
    let kept = copy.or_else(|| {
        util::set_aside(path).unwrap_or_else(|e| {
            log::error!("can't set aside {}: {e}", path.display());
            state_of(path).lock().in_the_way = true;
            None
        })
    });
    note_lost(path, kept.as_deref());
}

/// Writes `text` to `path`, or keeps it to try again.
fn write(path: &Path, file: &mut FileState, text: &str) -> bool {
    let result = make_way(path, file).and_then(|()| util::atomic_write(path, text));
    if let (Err(e), None) = (&result, &file.unsaved) {
        // Not each time it is tried again.
        log::error!("can't save {}: {e}", path.display());
    }
    file.unsaved = result.is_err().then(|| text.to_owned());
    let saved = result.is_ok();
    note_save(contents(path), result);
    saved
}

fn make_way(path: &Path, file: &mut FileState) -> std::io::Result<()> {
    if file.in_the_way {
        if let Some(kept) = util::set_aside(path)? {
            note_lost(path, Some(&kept));
        }
        file.in_the_way = false;
    }
    Ok(())
}

/// Tries the saves that failed once more, but none that is under way. Not on
/// the UI thread, except at the end.
pub fn save_again() {
    let files: Vec<_> = FILES
        .lock()
        .iter()
        .map(|(path, file)| (path.clone(), Arc::clone(file)))
        .collect();
    for (path, file) in files {
        let Some(mut file) = file.try_lock() else {
            continue;
        };
        if let Some(text) = file.unsaved.clone() {
            write(&path, &mut file, &text);
        }
    }
}

/// The value the file at `path` holds, or will once it can be saved.
pub fn read<T: DeserializeOwned>(path: &Path) -> JsonFile<T> {
    let unsaved = {
        let file = state_of(path);
        let file = file.lock();
        file.unsaved
            .as_deref()
            .and_then(|text| serde_json::from_str(text).ok())
    };
    unsaved.map_or_else(|| util::load_json(path), JsonFile::Read)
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
    let loaded = read(path);
    match &loaded {
        JsonFile::Read(_) | JsonFile::Missing => {}
        JsonFile::Damaged(copy) => give_up(path, copy.clone()),
        JsonFile::Unreadable => give_up(path, None),
    }
    loaded
}

/// Keeps the app's file `name` under another one, noted: it can't be used
/// without another that is lost.
pub fn set_aside(name: &str) {
    if let Some(path) = util::data_file(name) {
        give_up(&path, None);
    }
}

/// Writes `value` to the app's file `name`; false, and noted, if it can't be.
pub fn save<T: Serialize + ?Sized>(name: &str, value: &T) -> bool {
    let Some(path) = util::data_file(name) else {
        note_save(
            contents(Path::new(name)),
            Err(std::io::Error::other(NO_HOME)),
        );
        return false;
    };
    save_to(&path, value)
}

pub fn save_to<T: Serialize + ?Sized>(path: &Path, value: &T) -> bool {
    match serde_json::to_string_pretty(value) {
        Ok(text) => save_text(path, &text),
        Err(e) => {
            log::error!("can't put {} into words: {e}", path.display());
            note_save(contents(path), Err(e.into()));
            false
        }
    }
}

pub fn save_text(path: &Path, text: &str) -> bool {
    let file = state_of(path);
    let mut file = file.lock();
    write(path, &mut file, text)
}

/// Why, without the system's error number where there is a plain name for it.
fn reason(e: &std::io::Error) -> String {
    match e.kind() {
        ErrorKind::Other => e.to_string(),
        kind => kind.to_string(),
    }
}

/// Notes that the output of a terminal that was closed could not be stored.
pub fn note_dropped_output(e: &std::io::Error) {
    log::error!("can't record a closed terminal's output: {e}");
    let why = reason(e);
    change(|problems| problems.output_dropped(why));
}

/// Notes that output saved earlier, which could not be recorded, is in the
/// folder `dir`.
pub fn note_dropped_output_kept(dir: &Path) {
    let kept_in = name_of(dir);
    change(|problems| problems.output_kept(&kept_in));
}

/// Notes how the latest save of `what` went.
fn note_save(what: String, result: std::io::Result<()>) {
    let result = result.map_err(|e| reason(&e));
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

    /// The bug: once another terminal's output was lost too, nothing told any
    /// more where the output saved before is.
    #[test]
    fn output_lost_later_leaves_where_the_earlier_is_kept() {
        let mut problems = Problems::none();
        problems.output_kept("too early: none was dropped");
        assert_eq!(problems.dropped_output, None);
        problems.output_dropped("permission denied".to_owned());
        problems.output_kept("output.bak");
        problems.output_dropped("no storage space".to_owned());
        let dropped = problems.dropped_output.expect("noted");
        assert_eq!(dropped.why, "no storage space", "the latest");
        assert_eq!(dropped.kept_in.as_deref(), Some("output.bak"));
    }

    /// The bug: they were named in the order the saves failed in, which goes
    /// by the threads that make them.
    #[test]
    fn what_cannot_be_saved_is_named_in_one_order() {
        let named = |failing: [&str; 3]| {
            let mut problems = Problems::none();
            for what in failing {
                problems.saved(what, failed("no space"));
            }
            problems
                .unsaved
                .into_iter()
                .map(|u| u.what)
                .collect::<Vec<_>>()
        };
        let order = ["open tabs", "closed terminals", "another.json"];
        assert_eq!(named(order), order);
        assert_eq!(named([order[2], order[1], order[0]]), order);
    }

    #[test]
    fn a_lost_file_is_named_once_where_it_was_kept_last() {
        let mut problems = Problems::none();
        for (kept_as, named) in [
            (Some("a.bak"), "a.bak"),
            (None, "a.bak"),
            (Some("b.bak"), "b.bak"),
        ] {
            problems.add_lost(Lost {
                what: "settings".to_owned(),
                kept_as: kept_as.map(str::to_owned),
            });
            assert_eq!(problems.lost.len(), 1);
            assert_eq!(problems.lost[0].kept_as.as_deref(), Some(named));
        }
    }

    #[test]
    fn a_loss_noted_again_changes_nothing() {
        let lose = |kept: &str| {
            note_lost_contents("noted-test".to_owned(), Some(Path::new(kept)));
            let lost = problems().lost;
            let lost = lost.into_iter().find(|l| l.what == "noted-test");
            lost.and_then(|l| l.kept_as)
        };
        assert_eq!(lose("a.bak").as_deref(), Some("a.bak"));
        assert_eq!(lose("b.bak").as_deref(), Some("b.bak"));
        assert_eq!(lose("a.bak").as_deref(), Some("b.bak"), "known");
    }

    #[test]
    fn only_what_was_seen_is_forgotten() {
        let named = || problems().lost.iter().any(|l| l.what == "seen-test");
        note_lost_contents("seen-test".to_owned(), None);
        assert_eq!(forget_lost(revision() - 1), None);
        assert!(named());
    }

    #[test]
    fn a_failed_save_is_tried_again_and_read_meanwhile() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("again-test.json");
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("in it"), "").unwrap();
        assert!(!save_to(&path, &1));
        assert!(!save_to(&path, &2));
        assert!(is_unsaved("again-test.json"));
        assert_eq!(read(&path), JsonFile::Read(2), "the latest");
        std::fs::remove_dir_all(&path).unwrap();
        save_again();
        assert_eq!(util::load_json(&path), JsonFile::Read(2));
        assert!(!is_unsaved("again-test.json"));
        // Nothing is left to try.
        std::fs::write(&path, "3").unwrap();
        save_again();
        assert_eq!(read(&path), JsonFile::Read(3));
    }

    /// Only the first save after the start could still keep it.
    #[test]
    #[cfg(unix)]
    fn a_file_that_could_be_neither_read_nor_kept_is_never_written_over() {
        use crate::util::test_permissions::{are_enforced, while_not_writable};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("in-the-way-test.json");
        std::fs::write(&path, "{").unwrap();
        while_not_writable(dir.path(), || {
            let loaded = load_from::<u32>(&path);
            if are_enforced() {
                assert_eq!(loaded, JsonFile::Damaged(None));
                assert!(!save_to(&path, &1));
                save_again();
                assert_eq!(std::fs::read_to_string(&path).unwrap(), "{");
            }
        });
        if !are_enforced() {
            return;
        }
        save_again();
        assert_eq!(util::load_json(&path), JsonFile::Read(1));
        let kept = dir.path().join("in-the-way-test.json.bak");
        assert_eq!(std::fs::read_to_string(kept).unwrap(), "{");
        let lost = problems().lost;
        let lost = lost.iter().find(|l| l.what == "in-the-way-test.json");
        assert_eq!(
            lost.and_then(|l| l.kept_as.as_deref()),
            Some("in-the-way-test.json.bak")
        );
    }

    #[test]
    fn a_damaged_file_is_noted_with_its_copy_and_a_failed_save_too() {
        let dir = tempfile::tempdir().unwrap();
        // Names of their own: the problems are the whole test program's.
        let path = dir.path().join("damaged-test.json");
        std::fs::write(&path, "{").unwrap();
        let before = revision();
        assert!(matches!(
            load_from::<u32>(&path),
            JsonFile::Damaged(Some(_))
        ));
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
