//! What there is before the app starts: folders, files, workspaces and
//! settings.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::mpsc;
use std::time::Duration;

use notify::Watcher;
use parking_lot::Mutex;
use serde_json::{json, Map, Value};

use super::harness::Harness;
use super::probe;
use crate::shortcuts::{AppAction, Shortcut, ShortcutRegistry};

/// The workspaces' colours, in turn.
const COLORS: [[u8; 3]; 4] = [
    [137, 180, 250],
    [166, 227, 161],
    [249, 226, 175],
    [243, 139, 168],
];

/// How long the system may take to report a new file.
const REPORT_LIMIT: Duration = Duration::from_secs(20);

#[derive(Default)]
pub(super) struct SetUp {
    pub(super) settings: Map<String, Value>,
    workspaces: Vec<(String, PathBuf)>,
}

/// The chords the scenario says the system takes for itself.
static SYSTEM_CHORDS: Mutex<Vec<Shortcut>> = Mutex::new(Vec::new());

pub(crate) fn system_chords() -> Vec<Shortcut> {
    SYSTEM_CHORDS.lock().clone()
}

impl Harness {
    /// Before the start: the system takes the usual chord of `action`.
    pub fn system_takes(&mut self, action: AppAction) {
        let chord = ShortcutRegistry::new().find_shortcut(action).cloned();
        let chord = chord.unwrap_or_else(|| panic!("no chord for {action:?}"));
        SYSTEM_CHORDS.lock().push(chord);
    }

    /// Where a scenario keeps its folders and files.
    pub fn work(&self) -> PathBuf {
        self.places.work()
    }

    /// Writes a file under [`Harness::work`], with the folders it needs.
    ///
    /// A folder the app has only begun to watch reports nothing, so while it
    /// watches none yet (right after a start) it first comes to rest. A
    /// folder entered later ([`Harness::change_folder`]) is not waited for:
    /// `settle` on what shows there before writing to it.
    pub fn write_file(&mut self, name: &str, text: &str) -> PathBuf {
        let app = self.app.as_ref();
        if app.is_some_and(|app| probe::watched_folders(app).is_empty()) {
            self.rest();
        }
        let path = self.work().join(name);
        let folder = path.parent().expect("it is in the work folder");
        std::fs::create_dir_all(folder).expect("the folder can't be made");
        std::fs::write(&path, text).expect("the file can't be written");
        self.look_again();
        path
    }

    /// Runs git in a folder under [`Harness::work`] and gives what it
    /// printed. Its author, dates and settings are the same every time.
    pub fn git(&mut self, folder: &str, args: &[&str]) -> String {
        let git = self.run_git(folder, args);
        let said = String::from_utf8_lossy(&git.stderr);
        assert!(git.status.success(), "git {args:?}: {said}");
        String::from_utf8_lossy(&git.stdout).trim_end().to_owned()
    }

    /// [`Harness::git`] for a command that has to stop with an error, such
    /// as a merge that leaves conflicts.
    pub fn git_stops(&mut self, folder: &str, args: &[&str]) {
        let git = self.run_git(folder, args);
        assert!(!git.status.success(), "git {args:?} went through");
    }

    fn run_git(&mut self, folder: &str, args: &[&str]) -> Output {
        let git = Command::new("git")
            .args(args)
            .current_dir(self.work().join(folder))
            .output()
            .expect("git can't be started");
        self.look_again();
        git
    }

    /// Before the start: a workspace on a new folder of that name. The first
    /// has id 1.
    pub fn workspace(&mut self, name: &str) -> PathBuf {
        let path = self.work().join(name);
        std::fs::create_dir_all(&path).expect("the folder can't be made");
        self.set_up.workspaces.push((name.into(), path.clone()));
        path
    }

    /// Before the start: one of `settings.json`'s fields.
    pub fn setting(&mut self, name: &str, value: impl Into<Value>) {
        self.set_up.settings.insert(name.into(), value.into());
    }

    /// Before the start: any other file in the app's data folder, such as a
    /// `session.json` from an older version.
    pub fn data_file(&mut self, name: &str, text: &str) {
        self.data_bytes(name, text.as_bytes());
    }

    /// [`Harness::data_file`] for one that is not text.
    pub(super) fn data_bytes(&mut self, name: &str, bytes: &[u8]) {
        let path = self.places.data().join(name);
        let folder = path.parent().expect("it is in the data folder");
        std::fs::create_dir_all(folder).expect("the folder can't be made");
        std::fs::write(path, bytes).expect("the file can't be written");
    }

    /// What is in a file of the app's data folder, if it is there.
    pub fn data_file_text(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.places.data().join(name)).ok()
    }

    /// Before the start: how many pixels the screen has to a point. 1 unless
    /// said otherwise.
    pub fn screen_scale(&mut self, scale: f32) {
        self.screen_scale = scale;
    }

    /// Before the start: the size the main window opens at, at every start.
    pub fn opening_size(&mut self, size: egui::Vec2) {
        self.opening_size = Some(size);
    }

    pub(super) fn write_set_up(&mut self) -> std::io::Result<()> {
        let data = self.places.data();
        std::fs::create_dir_all(&data)?;
        let SetUp {
            mut settings,
            workspaces,
        } = std::mem::take(&mut self.set_up);
        // The updater goes by the real clock, for which this is still to
        // come: it never looks for a new version.
        let today = crate::util::unix_millis(crate::clock::system_now()) / 1000;
        settings.insert("last_update_check".into(), today.into());
        // One a scenario wrote itself, damaged say, is left as it is.
        let file = data.join("settings.json");
        if !file.exists() {
            std::fs::write(file, Value::Object(settings).to_string())?;
        }

        if !workspaces.is_empty() {
            let workspaces: Vec<Value> = workspaces
                .iter()
                .zip(COLORS.iter().cycle())
                .enumerate()
                .map(|(at, ((name, path), color))| {
                    json!({ "id": at + 1, "name": name, "path": path, "color": color })
                })
                .collect();
            let file = json!({ "workspaces": workspaces }).to_string();
            std::fs::write(data.join("workspaces.json"), file)?;
        }
        wait_for_file_reports(&self.places.scratch).map_err(std::io::Error::other)
    }
}

/// Waits until the system has reported every file written so far. Otherwise
/// the app would hear of some of them after it started, now and then, and
/// take them for new ones.
fn wait_for_file_reports(folder: &Path) -> notify::Result<()> {
    let last = folder.join("reported");
    let (reports, reported) = mpsc::channel();
    let mut watcher = notify::recommended_watcher(move |event| {
        reports.send(event).ok();
    })?;
    watcher.watch(folder, notify::RecursiveMode::NonRecursive)?;
    std::fs::write(&last, "")?;
    loop {
        let event: notify::Event = reported
            .recv_timeout(REPORT_LIMIT)
            .map_err(|_| notify::Error::generic("new files are not reported"))??;
        if event.paths.contains(&last) {
            return Ok(());
        }
    }
}
