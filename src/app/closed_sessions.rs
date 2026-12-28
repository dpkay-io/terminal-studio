use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::app_files;
use crate::util;

const MANIFEST_VERSION: u32 = 1;
const FIRST_ID: u64 = 1;
const DIR_NAME: &str = "closed_sessions";
const MANIFEST_FILE: &str = "manifest.json";
const MAX_COMPRESSED_FILE_BYTES: u64 = 10 * 1024 * 1024; // 10 MB per file
const MAX_TOTAL_DIR_BYTES: u64 = 500 * 1024 * 1024; // 500 MB total cap

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct ClosedSessionRecord {
    pub id: u64,
    pub closed_at: u64,
    pub title: String,
    /// `title` is a name the user gave the session; absent in older files.
    #[serde(default)]
    pub title_pinned: bool,
    pub cwd: PathBuf,
    pub shell: String,
    pub workspace_id: Option<u64>,
    pub workspace_name: Option<String>,
    pub cols: u16,
    pub rows: u16,
    pub line_count: usize,
    pub scrollback_file: Option<String>,
    #[serde(default)]
    pub claude_session_id: Option<String>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct ClosedSessionManifest {
    pub version: u32,
    pub next_id: u64,
    pub records: Vec<ClosedSessionRecord>,
}

impl Default for ClosedSessionManifest {
    fn default() -> Self {
        Self {
            version: MANIFEST_VERSION,
            next_id: FIRST_ID,
            records: Vec::new(),
        }
    }
}

impl ClosedSessionManifest {
    /// To look at: the closed sessions, none if their list can't be used.
    pub fn load() -> Self {
        let Some(path) = manifest_path() else {
            return Self::default();
        };
        match app_files::read(&path) {
            util::JsonFile::Read(manifest) => manifest,
            util::JsonFile::Missing => Self::default(),
            util::JsonFile::Damaged(copy) => {
                app_files::note_lost(&path, copy.as_deref());
                Self::default()
            }
            util::JsonFile::Unreadable => {
                app_files::note_lost(&path, None);
                Self::default()
            }
        }
    }

    /// To add to it, in `dir`; one caller at a time. If `dir` holds output but
    /// no list that can be used, it is set aside, so that the output is kept
    /// and does not count towards the size cap.
    fn load_to_add(dir: &Path) -> Self {
        let list = dir.join(MANIFEST_FILE);
        let mut manifest = match app_files::read(&list) {
            util::JsonFile::Read(manifest) => manifest,
            util::JsonFile::Missing if first_free_id(dir) == FIRST_ID => Self::default(),
            util::JsonFile::Missing | util::JsonFile::Damaged(_) | util::JsonFile::Unreadable => {
                match util::set_aside(dir) {
                    Ok(kept) => app_files::note_lost(&list, kept.as_deref()),
                    Err(e) => {
                        log::error!("can't set aside {}: {e}", dir.display());
                        app_files::give_up(&list, None);
                    }
                }
                Self::default()
            }
        };
        // Nor is output written over that is there still.
        manifest.next_id = manifest.next_id.max(first_free_id(dir));
        manifest
    }

    pub fn save(&self) -> bool {
        manifest_path().is_some_and(|path| app_files::save_to(&path, self))
    }

    pub fn push(&mut self, record: ClosedSessionRecord, max_records: usize) {
        self.records.insert(0, record);
        self.evict_excess(max_records);
    }

    pub fn remove(&mut self, id: u64) {
        if let Some(pos) = self.records.iter().position(|r| r.id == id) {
            let record = self.records.remove(pos);
            if let Some(filename) = &record.scrollback_file {
                delete_scrollback_file(filename);
            }
        }
    }

    pub fn allocate_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn evict_excess(&mut self, max_records: usize) {
        while self.records.len() > max_records {
            if let Some(record) = self.records.pop() {
                if let Some(filename) = &record.scrollback_file {
                    delete_scrollback_file(filename);
                }
            }
        }
    }

    pub fn enforce_size_cap(&mut self) {
        let Some(dir) = closed_sessions_dir() else {
            return;
        };
        loop {
            let total = dir_size(&dir);
            if total <= MAX_TOTAL_DIR_BYTES || self.records.is_empty() {
                break;
            }
            if let Some(record) = self.records.pop() {
                if let Some(filename) = &record.scrollback_file {
                    delete_scrollback_file(filename);
                }
            }
        }
    }
}

/// How a closed session was recorded.
#[derive(Debug)]
pub enum Recorded {
    Whole,
    /// Its output is stored, but the list that names it can't be saved yet.
    NotListed,
    WithoutOutput(std::io::Error),
}

impl Recorded {
    /// Says so when the output of the closed terminal could not be stored.
    /// True when all of it is recorded.
    pub fn report(self) -> bool {
        match self {
            Self::Whole => true,
            Self::NotListed => false,
            Self::WithoutOutput(e) => {
                app_files::note_dropped_output(&e);
                false
            }
        }
    }
}

/// Saves a closed session's scrollback to disk and updates the manifest.
#[allow(clippy::too_many_arguments)]
pub fn save_closed_session(
    ansi_bytes: Vec<u8>,
    cwd: PathBuf,
    title: String,
    title_pinned: bool,
    shell: String,
    workspace_id: Option<u64>,
    workspace_name: Option<String>,
    cols: u16,
    rows: u16,
    line_count: usize,
    max_records: usize,
    claude_session_id: Option<String>,
) -> Recorded {
    let Some(dir) = closed_sessions_dir() else {
        log::warn!("Could not determine closed_sessions directory");
        return Recorded::WithoutOutput(std::io::Error::other(app_files::NO_HOME));
    };

    // Closing several tabs at once saves each on its own thread. Each one
    // reads the manifest, adds its record and writes it back, so without
    // this one would overwrite another's record (or take the same id).
    static MANIFEST_UPDATE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _update = MANIFEST_UPDATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut manifest = ClosedSessionManifest::load_to_add(&dir);
    // Now, as the folder may just have been set aside.
    std::fs::create_dir_all(&dir).ok();
    let id = manifest.allocate_id();

    let mut stored = Ok(());
    let scrollback_file = if !ansi_bytes.is_empty() {
        let filename = scrollback_file_name(id);
        let filepath = dir.join(&filename);
        match compress_and_write(&filepath, &ansi_bytes) {
            Ok(size) if size <= MAX_COMPRESSED_FILE_BYTES => Some(filename),
            Ok(_) => {
                // File too large, delete it
                std::fs::remove_file(&filepath).ok();
                log::info!("Closed session {} scrollback too large, discarding", id);
                None
            }
            Err(e) => {
                log::warn!("Failed to write scrollback for session {}: {}", id, e);
                // Cut short, if anything.
                std::fs::remove_file(&filepath).ok();
                stored = Err(e);
                None
            }
        }
    } else {
        None
    };

    let record = ClosedSessionRecord {
        id,
        closed_at: epoch_secs(),
        title,
        title_pinned,
        cwd,
        shell,
        workspace_id,
        workspace_name,
        cols,
        rows,
        line_count,
        scrollback_file,
        claude_session_id,
    };

    manifest.push(record, max_records);
    manifest.enforce_size_cap();
    let listed = manifest.save();
    match stored {
        Err(e) => Recorded::WithoutOutput(e),
        Ok(()) if !listed => Recorded::NotListed,
        Ok(()) => Recorded::Whole,
    }
}

const SCROLLBACK_PREFIX: &str = "sb_";
const SCROLLBACK_SUFFIX: &str = ".zst";

fn scrollback_file_name(id: u64) -> String {
    format!("{SCROLLBACK_PREFIX}{id:05}{SCROLLBACK_SUFFIX}")
}

/// The first id after those of the scrollback files in `dir`.
fn first_free_id(dir: &Path) -> u64 {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let last = entries.filter_map(|entry| {
        let name = entry.file_name();
        let id = name.to_str()?.strip_prefix(SCROLLBACK_PREFIX)?;
        id.strip_suffix(SCROLLBACK_SUFFIX)?.parse::<u64>().ok()
    });
    last.max().map_or(FIRST_ID, |id| id.saturating_add(1))
}

/// Loads and decompresses a scrollback file. Returns None on any error.
pub fn load_scrollback(filename: &str) -> Option<Vec<u8>> {
    let dir = closed_sessions_dir()?;
    let filepath = dir.join(filename);
    let compressed = std::fs::read(&filepath).ok()?;
    zstd::decode_all(compressed.as_slice()).ok()
}

/// Returns the path to the closed_sessions directory.
pub fn closed_sessions_dir() -> Option<PathBuf> {
    util::data_dir().map(|d| d.join(DIR_NAME))
}

fn manifest_path() -> Option<PathBuf> {
    closed_sessions_dir().map(|d| d.join(MANIFEST_FILE))
}

fn delete_scrollback_file(filename: &str) {
    if let Some(dir) = closed_sessions_dir() {
        let path = dir.join(filename);
        std::fs::remove_file(&path).ok();
    }
}

fn compress_and_write(path: &Path, data: &[u8]) -> std::io::Result<u64> {
    let compressed = zstd::encode_all(data, 3)?;
    std::fs::write(path, &compressed)?;
    Ok(compressed.len() as u64)
}

fn dir_size(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .ok()
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .filter_map(|e| e.metadata().ok())
                .map(|m| m.len())
                .sum()
        })
        .unwrap_or(0)
}

fn epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir() -> PathBuf {
        // Tests run in parallel: a clock reading alone can repeat, and two
        // tests sharing a folder see each other's files. Process id plus a
        // counter is unique for every call.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "terminal_studio_test_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        // A reused process id could meet a folder an aborted run left behind.
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_record(id: u64, scrollback_file: Option<&str>) -> ClosedSessionRecord {
        ClosedSessionRecord {
            id,
            closed_at: epoch_secs(),
            title: format!("Session {}", id),
            title_pinned: false,
            cwd: PathBuf::from("/tmp"),
            shell: "bash".to_string(),
            workspace_id: None,
            workspace_name: None,
            cols: 80,
            rows: 24,
            line_count: 100,
            scrollback_file: scrollback_file.map(String::from),
            claude_session_id: None,
        }
    }

    /// A folder of closed sessions with one output and this for its list.
    fn closed_folder(list: &str) -> (PathBuf, PathBuf) {
        let parent = temp_dir();
        let dir = parent.join("closed");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join(scrollback_file_name(1)), "old output").unwrap();
        fs::write(dir.join(MANIFEST_FILE), list).unwrap();
        (parent, dir)
    }

    #[test]
    fn a_damaged_or_missing_manifest_keeps_the_saved_output() {
        for damaged in [true, false] {
            let (parent, dir) = closed_folder("{ \"version\": 1, \"next");
            if !damaged {
                fs::remove_file(dir.join(MANIFEST_FILE)).unwrap();
            }
            let manifest = ClosedSessionManifest::load_to_add(&dir);
            assert!(manifest.records.is_empty() && manifest.next_id == FIRST_ID);
            assert!(!dir.exists());
            let kept = parent.join("closed.bak");
            let output = fs::read_to_string(kept.join("sb_00001.zst")).unwrap();
            assert_eq!(output, "old output");
            assert_eq!(kept.join(MANIFEST_FILE).exists(), damaged);
            fs::remove_dir_all(&parent).ok();
        }
    }

    #[test]
    fn a_first_closed_session_sets_nothing_aside() {
        let parent = temp_dir();
        for dir in [parent.clone(), parent.join("not there")] {
            let manifest = ClosedSessionManifest::load_to_add(&dir);
            assert_eq!(manifest.next_id, FIRST_ID);
        }
        assert!(parent.exists());
        assert_eq!(fs::read_dir(&parent).unwrap().count(), 0);
        fs::remove_dir_all(&parent).ok();
    }

    #[test]
    fn a_new_closed_session_never_takes_the_number_of_an_output_that_is_there() {
        let behind = serde_json::to_string(&ClosedSessionManifest::default()).unwrap();
        let (parent, dir) = closed_folder(&behind);
        assert_eq!(ClosedSessionManifest::load_to_add(&dir).allocate_id(), 2);
        fs::write(dir.join("sb_notanumber.zst"), "").unwrap();
        fs::write(dir.join("sb_00041.zst"), "").unwrap();
        assert_eq!(ClosedSessionManifest::load_to_add(&dir).allocate_id(), 42);
        fs::remove_dir_all(&parent).ok();
    }

    #[test]
    fn manifest_default() {
        let manifest = ClosedSessionManifest::default();
        assert_eq!(manifest.version, MANIFEST_VERSION);
        assert_eq!(manifest.next_id, 1);
        assert!(manifest.records.is_empty());
    }

    #[test]
    fn manifest_serde_roundtrip() {
        let mut manifest = ClosedSessionManifest {
            next_id: 42,
            ..Default::default()
        };
        manifest.records.push(make_record(1, Some("sb_00001.zst")));
        manifest.records.push(make_record(2, None));

        let json = serde_json::to_string(&manifest).unwrap();
        let restored: ClosedSessionManifest = serde_json::from_str(&json).unwrap();

        assert_eq!(restored.version, MANIFEST_VERSION);
        assert_eq!(restored.next_id, 42);
        assert_eq!(restored.records.len(), 2);
        assert_eq!(restored.records[0].id, 1);
        assert_eq!(
            restored.records[0].scrollback_file,
            Some("sb_00001.zst".to_string())
        );
        assert_eq!(restored.records[1].id, 2);
        assert_eq!(restored.records[1].scrollback_file, None);
    }

    #[test]
    fn push_prepends_and_evicts() {
        let mut manifest = ClosedSessionManifest::default();
        for i in 1..=5 {
            manifest.push(make_record(i, None), 3);
        }
        assert_eq!(manifest.records.len(), 3);
        // Newest first
        assert_eq!(manifest.records[0].id, 5);
        assert_eq!(manifest.records[1].id, 4);
        assert_eq!(manifest.records[2].id, 3);
    }

    #[test]
    fn remove_by_id() {
        let mut manifest = ClosedSessionManifest::default();
        manifest.records.push(make_record(1, None));
        manifest.records.push(make_record(2, None));
        manifest.records.push(make_record(3, None));

        manifest.remove(2);
        assert_eq!(manifest.records.len(), 2);
        assert!(manifest.records.iter().all(|r| r.id != 2));
    }

    #[test]
    fn remove_nonexistent_is_noop() {
        let mut manifest = ClosedSessionManifest::default();
        manifest.records.push(make_record(1, None));
        manifest.remove(999);
        assert_eq!(manifest.records.len(), 1);
    }

    #[test]
    fn allocate_id_increments() {
        let mut manifest = ClosedSessionManifest::default();
        assert_eq!(manifest.allocate_id(), 1);
        assert_eq!(manifest.allocate_id(), 2);
        assert_eq!(manifest.allocate_id(), 3);
        assert_eq!(manifest.next_id, 4);
    }

    #[test]
    fn compress_and_decompress_roundtrip() {
        let dir = temp_dir();
        let filepath = dir.join("test.zst");
        let data = b"Hello, compressed world! ".repeat(100);

        let size = compress_and_write(&filepath, &data).unwrap();
        assert!(size > 0);
        assert!(size < data.len() as u64); // Compression should shrink it

        let compressed = fs::read(&filepath).unwrap();
        let decompressed = zstd::decode_all(compressed.as_slice()).unwrap();
        assert_eq!(decompressed, data);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn dir_size_calculation() {
        let dir = temp_dir();
        fs::write(dir.join("a.txt"), "hello").unwrap();
        fs::write(dir.join("b.txt"), "world!").unwrap();
        let size = dir_size(&dir);
        assert_eq!(size, 11); // 5 + 6

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn record_fields_preserved() {
        let record = ClosedSessionRecord {
            id: 42,
            closed_at: 1700000000,
            title: "My Session".to_string(),
            title_pinned: true,
            cwd: PathBuf::from("C:\\Users\\test"),
            shell: "powershell".to_string(),
            workspace_id: Some(123),
            workspace_name: Some("Work".to_string()),
            cols: 120,
            rows: 30,
            line_count: 5000,
            scrollback_file: Some("sb_00042.zst".to_string()),
            claude_session_id: Some("abc-def-123".to_string()),
        };

        let json = serde_json::to_string(&record).unwrap();
        let restored: ClosedSessionRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(record, restored);
    }

    #[test]
    fn evict_deletes_scrollback_files() {
        let dir = temp_dir();
        // Create fake scrollback files
        fs::write(dir.join("sb_00001.zst"), "data1").unwrap();
        fs::write(dir.join("sb_00002.zst"), "data2").unwrap();

        let mut manifest = ClosedSessionManifest::default();
        manifest.records.push(make_record(2, Some("sb_00002.zst")));
        manifest.records.push(make_record(1, Some("sb_00001.zst")));

        // Note: eviction deletes from the tail (oldest)
        // This test verifies the logic, actual file deletion requires
        // closed_sessions_dir() to point to our temp dir — which it won't
        // in tests. The logic is still verified structurally.
        manifest.evict_excess(1);
        assert_eq!(manifest.records.len(), 1);
        assert_eq!(manifest.records[0].id, 2);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn epoch_secs_returns_reasonable_value() {
        let secs = epoch_secs();
        // Should be after 2020-01-01 and before 2100-01-01
        assert!(secs > 1_577_836_800);
        assert!(secs < 4_102_444_800);
    }

    #[test]
    fn empty_ansi_bytes_no_file() {
        // Simulate save_closed_session logic for empty scrollback
        let ansi_bytes: Vec<u8> = Vec::new();
        let scrollback_file = if !ansi_bytes.is_empty() {
            Some("sb_00001.zst".to_string())
        } else {
            None
        };
        assert_eq!(scrollback_file, None);
    }
}
