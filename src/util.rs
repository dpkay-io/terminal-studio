use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

/// Largest text file the app edits (the editor, a note): its text box holds
/// the whole file in memory and lays out every line.
pub const MAX_TEXT_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// The time the UI stamps things with (a tab's last use, say).
pub fn now_millis() -> u64 {
    unix_millis(crate::clock::system_now())
}

/// `time` in milliseconds since 1970; 0 for anything earlier.
pub fn unix_millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// What came of reading one of the app's own JSON files.
#[derive(Debug, PartialEq, Eq)]
pub enum JsonFile<T> {
    Read(T),
    /// There is none, as on the first start.
    Missing,
    /// It makes no sense. The next save takes the file's place: this is its
    /// copy, if one could be made.
    Damaged(Option<PathBuf>),
    /// The system would not let it be read, though it may be whole.
    Unreadable,
}

/// What the names of kept files end in.
const BACKUP_SUFFIX: &str = ".bak";

/// How often, and how long apart, to try what the system refuses: another
/// program may hold the file for a moment.
const TRIES: u32 = 5;
const TRY_AGAIN_AFTER: std::time::Duration = std::time::Duration::from_millis(20);

/// `action`, tried again for a moment while it fails, unless the error is one
/// that trying again won't change.
pub(crate) fn persistently<T>(
    mut action: impl FnMut() -> std::io::Result<T>,
) -> std::io::Result<T> {
    use std::io::ErrorKind::{InvalidData, NotFound};
    for _ in 1..TRIES {
        match action() {
            Err(e) if !matches!(e.kind(), NotFound | InvalidData) => {
                std::thread::sleep(TRY_AGAIN_AFTER);
            }
            done => return done,
        }
    }
    action()
}

/// Reads the JSON file at `path`. It moves and removes nothing, and writes
/// only the copy of a damaged one, so any thread may call it at any time.
pub fn load_json<T: serde::de::DeserializeOwned>(path: &Path) -> JsonFile<T> {
    use std::io::ErrorKind::{InvalidData, NotFound};
    let why = match persistently(|| std::fs::read_to_string(path)) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(value) => return JsonFile::Read(value),
            Err(e) => e.to_string(),
        },
        Err(e) if e.kind() == NotFound => return JsonFile::Missing,
        Err(e) if e.kind() == InvalidData => e.to_string(),
        Err(e) => {
            log::error!("can't read {}: {e}", path.display());
            return JsonFile::Unreadable;
        }
    };
    log::warn!("damaged {}: {why}", path.display());
    let copy = keep_a_copy(path);
    if let Err(e) = &copy {
        log::error!("can't keep a copy of {}: {e}", path.display());
    }
    JsonFile::Damaged(copy.ok())
}

/// A copy of the file at `path` beside it: the one made earlier, if it still
/// holds the same, else a new one at its [`free_backup_path`].
fn keep_a_copy(path: &Path) -> std::io::Result<PathBuf> {
    let bytes = std::fs::read(path)?;
    let name = with_suffix(path, ".");
    let is_copy = |other: &PathBuf| {
        let (Some(name), Some(other_name)) = (name.file_name(), other.file_name()) else {
            return false;
        };
        let other_name = other_name.to_string_lossy();
        other_name.starts_with(&*name.to_string_lossy())
            && other_name.ends_with(BACKUP_SUFFIX)
            && std::fs::read(other).is_ok_and(|other| other == bytes)
    };
    let beside = path.parent().map(std::fs::read_dir).transpose()?;
    let made_earlier = beside
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .find(is_copy);
    if let Some(copy) = made_earlier {
        return Ok(copy);
    }
    let copy = free_backup_path(path);
    std::fs::write(&copy, &bytes)?;
    Ok(copy)
}

/// The value in the JSON file at `path`, if it can be read; otherwise callers
/// go on with their defaults ([`JsonFile`]).
pub fn safe_json_load<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    match load_json(path) {
        JsonFile::Read(value) => Some(value),
        JsonFile::Missing | JsonFile::Damaged(_) | JsonFile::Unreadable => None,
    }
}

/// Moves the file or folder at `path` out of the way, to its
/// [`free_backup_path`]. Where it is now; `None` if there was nothing.
pub fn set_aside(path: &Path) -> std::io::Result<Option<PathBuf>> {
    if !path.try_exists()? {
        return Ok(None);
    }
    let kept = free_backup_path(path);
    persistently(|| std::fs::rename(path, &kept))?;
    log::warn!("kept {} as {}", path.display(), kept.display());
    Ok(Some(kept))
}

/// Where to keep what is at `path`, beside it: `<name>.bak`, or
/// `<name>.<time>.bak` if that is taken, so that nothing kept before is lost.
pub fn free_backup_path(path: &Path) -> PathBuf {
    let mut kept = with_suffix(path, BACKUP_SUFFIX);
    let mut stamp = now_millis();
    while kept.symlink_metadata().is_ok() {
        kept = with_suffix(path, &format!(".{stamp}{BACKUP_SUFFIX}"));
        stamp += 1;
    }
    kept
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(suffix);
    path.with_file_name(name)
}

/// Write `content` to `path` atomically: writes to a sibling temp file, then
/// renames over the target. On failure the target file is left untouched (or
/// absent). This prevents data corruption if the app crashes mid-write.
/// A file that was there keeps its permissions (a script stays executable).
pub fn atomic_write(path: &std::path::Path, content: &str) -> std::io::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "path has no parent")
    })?;
    std::fs::create_dir_all(parent)?;

    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = parent.join(format!(
        ".{}.{}.{}.tmp",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("data"),
        std::process::id(),
        seq,
    ));

    if let Err(e) = std::fs::write(&tmp, content) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    #[cfg(unix)]
    if let Ok(meta) = std::fs::metadata(path) {
        // Some file systems have none to set; the text matters more.
        if let Err(e) = std::fs::set_permissions(&tmp, meta.permissions()) {
            log::warn!("Can't keep the permissions of {}: {e}", path.display());
        }
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        let wide = |p: &std::path::Path| -> Vec<u16> {
            p.as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect()
        };
        let src = wide(&tmp);
        let dst = wide(path);
        let ret = unsafe {
            windows_sys::Win32::Storage::FileSystem::MoveFileExW(
                src.as_ptr(),
                dst.as_ptr(),
                windows_sys::Win32::Storage::FileSystem::MOVEFILE_REPLACE_EXISTING
                    | windows_sys::Win32::Storage::FileSystem::MOVEFILE_WRITE_THROUGH,
            )
        };
        if ret == 0 {
            let e = std::io::Error::last_os_error();
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        if let Err(e) = std::fs::rename(&tmp, path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        Ok(())
    }
}

/// Returns the platform-appropriate config directory for Terminal Studio.
///
/// - Windows: `%APPDATA%\terminal-studio\`
/// - Linux/macOS: `$XDG_CONFIG_HOME/terminal-studio/` (falls back to `$HOME/.config/terminal-studio/`)
pub fn data_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var("APPDATA")
            .ok()
            .map(|base| PathBuf::from(base).join("terminal-studio"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            if !xdg.is_empty() {
                return Some(PathBuf::from(xdg).join("terminal-studio"));
            }
        }
        std::env::var("HOME")
            .ok()
            .map(|base| PathBuf::from(base).join(".config").join("terminal-studio"))
    }
}

/// Convenience: returns `data_dir().join(filename)`.
pub fn data_file(filename: &str) -> Option<PathBuf> {
    data_dir().map(|d| d.join(filename))
}

/// The folder holding `path`, or `None` for a bare name such as an untitled
/// buffer's (`Path::parent` gives an empty path there, not `None`).
pub fn parent_dir(path: &Path) -> Option<PathBuf> {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
}

/// Walk up from `path` looking for a `.git` directory. Returns the directory
/// containing `.git` (the repository root), or `None` if not inside a git repo.
pub fn find_git_root(path: &Path) -> Option<PathBuf> {
    let mut current = path.to_path_buf();
    loop {
        if current.join(".git").exists() {
            return Some(current);
        }
        if !current.pop() {
            return None;
        }
    }
}

/// Menu label for [`reveal_in_file_manager`], in each platform's own words.
#[cfg(target_os = "macos")]
pub const REVEAL_IN_FILE_MANAGER_LABEL: &str = "Show in Finder";
#[cfg(target_os = "windows")]
pub const REVEAL_IN_FILE_MANAGER_LABEL: &str = "Show in File Explorer";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub const REVEAL_IN_FILE_MANAGER_LABEL: &str = "Show in File Manager";

/// Open the system file manager showing the parent folder of `path`, with the
/// file/folder selected if the platform supports it.
/// File extensions Markdown is written in.
pub const MARKDOWN_EXTENSIONS: [&str; 4] = ["md", "markdown", "mdown", "mkd"];
/// File extensions plain text is written in.
pub const PLAIN_TEXT_EXTENSIONS: [&str; 2] = ["txt", "text"];

/// Whether `path` names a Markdown file (by its extension, any case).
pub fn is_markdown_path(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        MARKDOWN_EXTENSIONS
            .iter()
            .any(|m| e.eq_ignore_ascii_case(m))
    })
}

/// How the app starts a thread. Not by `std::thread` itself (`clippy.toml`):
/// the scenario tests would not know of its work, and what it changes would
/// be drawn in one run and not in the next.
pub trait StartThread {
    /// For work that ends by itself. The scenario tests wait until all of it
    /// is done before they go on, and check that it asks for a frame if it
    /// changes what is shown.
    fn spawn_tracked<T: Send + 'static>(
        self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> std::io::Result<JoinHandle<T>>;

    /// For a worker that goes on while the app runs. It takes a turn
    /// (`testkit::turn`) for each piece of work, from its first change to
    /// its request for a frame, and `testkit::probe::idle` asks it whether
    /// it is done.
    fn spawn_worker<T: Send + 'static>(
        self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> std::io::Result<JoinHandle<T>>;
}

impl StartThread for std::thread::Builder {
    #[cfg_attr(feature = "testkit", track_caller)]
    #[expect(clippy::disallowed_methods, reason = "this is what to use instead")]
    fn spawn_tracked<T: Send + 'static>(
        self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> std::io::Result<JoinHandle<T>> {
        self.spawn(tracked(work))
    }

    #[expect(clippy::disallowed_methods, reason = "this is what to use instead")]
    fn spawn_worker<T: Send + 'static>(
        self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> std::io::Result<JoinHandle<T>> {
        self.spawn(work)
    }
}

/// [`StartThread::spawn_tracked`] on a thread without a name.
#[cfg_attr(feature = "testkit", track_caller)]
#[expect(clippy::disallowed_methods, reason = "this is what to use instead")]
pub fn spawn_tracked<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> JoinHandle<T> {
    std::thread::spawn(tracked(work))
}

/// `work` as it is, with a turn of its own, and counted until it is done.
#[cfg_attr(feature = "testkit", track_caller)]
fn tracked<T>(work: impl FnOnce() -> T) -> impl FnOnce() -> T {
    #[cfg(feature = "testkit")]
    let (under_way, from) = (
        crate::app::testkit::under_way(),
        std::panic::Location::caller(),
    );
    move || {
        #[cfg(feature = "testkit")]
        let _turn = crate::app::testkit::turn(format!("the work begun at {from}"));
        let done = work();
        #[cfg(feature = "testkit")]
        drop(under_way);
        done
    }
}

/// Not there, as opposed to not readable just now.
pub fn is_missing(path: &Path) -> bool {
    path.try_exists().is_ok_and(|exists| !exists)
}

/// `path` with its links followed, in the form people use: on Windows,
/// without the `\\?\` that `canonicalize` puts before it. As it is when it
/// can't be followed.
pub fn resolved(path: &Path) -> PathBuf {
    path.canonicalize()
        .map_or_else(|_| path.to_path_buf(), usual_form)
}

/// `path` without the `\\?\` of Windows, where it works without it.
pub fn usual_form(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(without_verbatim_prefix) {
        Some(usual) => usual.into(),
        None => path,
    }
}

/// None for a path that has no usual form (a device, a volume by its id).
fn without_verbatim_prefix(path: &str) -> Option<String> {
    let inside = path.strip_prefix(r"\\?\")?;
    if let Some(share) = inside.strip_prefix(r"UNC\") {
        return Some(format!(r"\\{share}"));
    }
    let is_on_a_drive =
        matches!(inside.as_bytes(), [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic());
    is_on_a_drive.then(|| inside.to_owned())
}

pub fn reveal_in_file_manager(path: &Path) {
    let path = path.to_path_buf();
    // Off the UI thread: the path may be on a slow or network disk.
    #[expect(clippy::disallowed_methods, reason = "it hands nothing to the app")]
    std::thread::spawn(move || {
        let _result = reveal_platform(&nearest_existing(&path));
    });
}

/// `path` resolved, or its nearest folder that exists when it does not
/// (a file not written yet is shown by its folder).
fn nearest_existing(path: &Path) -> PathBuf {
    path.ancestors()
        .find(|p| p.exists())
        .map_or_else(|| path.to_path_buf(), resolved)
}

#[cfg(target_os = "windows")]
fn reveal_platform(path: &Path) -> std::io::Result<()> {
    std::process::Command::new("explorer")
        .arg("/select,")
        .arg(path)
        .status()
        .map(|_| ())
}

#[cfg(target_os = "macos")]
fn reveal_platform(path: &Path) -> std::io::Result<()> {
    std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .status()
        .map(|_| ())
}

#[cfg(target_os = "linux")]
fn reveal_platform(path: &Path) -> std::io::Result<()> {
    let uri = format!("file://{}", path.display());
    let dbus = std::process::Command::new("dbus-send")
        .args([
            "--session",
            "--dest=org.freedesktop.FileManager1",
            "--type=method_call",
            "/org/freedesktop/FileManager1",
            "org.freedesktop.FileManager1.ShowItems",
        ])
        .arg(format!("array:string:{uri}"))
        .arg("string:")
        .status();
    match dbus {
        Ok(_) => Ok(()),
        Err(_) => {
            let dir = if path.is_dir() {
                path
            } else {
                path.parent().unwrap_or(path)
            };
            std::process::Command::new("xdg-open")
                .arg(dir)
                .status()
                .map(|_| ())
        }
    }
}

/// Case-aware path prefix check. On Windows, uses case-insensitive comparison.
pub fn path_starts_with(child: &std::path::Path, parent: &std::path::Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        let child_lower = child.to_string_lossy().to_lowercase();
        let parent_lower = parent.to_string_lossy().to_lowercase();
        let child_path = std::path::Path::new(&child_lower);
        let parent_path = std::path::Path::new(&parent_lower);
        child_path.starts_with(parent_path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        child.starts_with(parent)
    }
}

/// Case-aware path equality. On Windows, uses case-insensitive comparison.
pub fn paths_equal(a: &std::path::Path, b: &std::path::Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    }
    #[cfg(not(target_os = "windows"))]
    {
        a == b
    }
}

/// For tests of what the system refuses.
#[cfg(all(test, unix))]
pub mod test_permissions {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    const NOT_WRITABLE: u32 = 0o500;
    const CLOSED: u32 = 0o000;
    const OPEN: u32 = 0o700;

    fn with_mode<T>(folder: &Path, mode: u32, action: impl FnOnce() -> T) -> T {
        let set = |mode| {
            std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        set(mode);
        let result = action();
        set(OPEN);
        result
    }

    /// Runs `action` while nothing can be added to or taken from `folder`.
    pub fn while_not_writable<T>(folder: &Path, action: impl FnOnce() -> T) -> T {
        with_mode(folder, NOT_WRITABLE, action)
    }

    /// Runs `action` while `folder` can't even be looked into.
    pub fn while_closed<T>(folder: &Path, action: impl FnOnce() -> T) -> T {
        with_mode(folder, CLOSED, action)
    }

    /// False for root, whom permissions don't stop.
    pub fn are_enforced() -> bool {
        let folder = tempfile::tempdir().unwrap();
        while_closed(folder.path(), || std::fs::read_dir(folder.path()).is_err())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn tracked_work_gives_back_its_result() {
        let work = tracked(|| 7);
        #[cfg(feature = "testkit")]
        assert!(
            crate::app::testkit::work_under_way() > 0,
            "before it starts"
        );
        assert_eq!(work(), 7);
    }

    #[test]
    fn unix_millis_counts_from_1970() {
        let later = UNIX_EPOCH + std::time::Duration::from_millis(1_234);
        assert_eq!(unix_millis(later), 1_234);
        let earlier = UNIX_EPOCH - std::time::Duration::from_secs(1);
        assert_eq!(unix_millis(earlier), 0);
    }

    #[test]
    fn a_path_of_windows_loses_only_the_prefix_it_can_do_without() {
        let usual = |path| without_verbatim_prefix(path);
        assert_eq!(
            usual(r"\\?\C:\notes\a.md").as_deref(),
            Some(r"C:\notes\a.md")
        );
        assert_eq!(
            usual(r"\\?\UNC\pc\share\a.md").as_deref(),
            Some(r"\\pc\share\a.md")
        );
        assert_eq!(usual(r"\\?\Volume{b75e2c83}\a.md"), None);
        assert_eq!(usual("/home/a.md"), None);
    }

    #[test]
    fn a_path_is_missing_only_when_it_is_not_there() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!is_missing(dir.path()));
        assert!(is_missing(&dir.path().join("none")));
    }

    #[test]
    fn markdown_files_are_known_by_extension() {
        for md in ["a.md", "b.MD", "c.markdown", "d.mdown", "/v/e.mkd"] {
            assert!(is_markdown_path(Path::new(md)), "{md}");
        }
        for other in ["a.txt", "b", "c.md.bak", "md", ".md"] {
            assert!(!is_markdown_path(Path::new(other)), "{other}");
        }
    }

    #[test]
    fn a_missing_file_is_revealed_by_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().canonicalize().unwrap();
        assert_eq!(nearest_existing(&dir.path().join("gone/x.md")), real);
        let file = dir.path().join("here.md");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(nearest_existing(&file), real.join("here.md"));
    }

    #[test]
    fn test_data_dir_returns_some() {
        // Should return Some on any system with HOME or APPDATA set
        if cfg!(target_os = "windows") {
            if std::env::var("APPDATA").is_ok() {
                assert!(data_dir().is_some());
            }
        } else if std::env::var("HOME").is_ok() {
            assert!(data_dir().is_some());
        }
    }

    #[test]
    fn test_data_file() {
        if let Some(dir) = data_dir() {
            let f = data_file("test.json").unwrap();
            assert_eq!(f, dir.join("test.json"));
        }
    }

    #[test]
    fn test_paths_equal_same() {
        let p = Path::new("/home/user/project");
        assert!(paths_equal(p, p));
    }

    #[test]
    fn test_path_starts_with_basic() {
        let child = Path::new("/home/user/project/src");
        let parent = Path::new("/home/user/project");
        assert!(path_starts_with(child, parent));
        assert!(!path_starts_with(parent, child));
    }

    #[cfg(unix)]
    #[test]
    fn a_file_written_again_keeps_its_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("run.sh");
        std::fs::write(&script, "old").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        atomic_write(&script, "new").unwrap();
        let mode = std::fs::metadata(&script).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
    }

    #[test]
    fn a_json_file_is_read_missing_or_damaged() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("list.json");
        let bak = dir.path().join("list.json.bak");
        assert_eq!(load_json::<Vec<u32>>(&file), JsonFile::Missing);
        std::fs::write(&file, "[1, 2]").unwrap();
        assert_eq!(load_json(&file), JsonFile::Read(vec![1, 2]));
        assert!(!bak.exists(), "nothing to keep");

        // Cut short, not UTF-8, zeros after a power cut.
        let damaged = [&b"[1, 2"[..], b"[1, \xff]", b"\0\0\0\0"];
        // The second start finds each as it was.
        for bytes in damaged.into_iter().chain(damaged) {
            std::fs::write(&file, bytes).unwrap();
            let JsonFile::Damaged(Some(copy)) = load_json::<Vec<u32>>(&file) else {
                panic!("not damaged, or no copy: {bytes:?}");
            };
            assert_eq!(std::fs::read(copy).unwrap(), bytes);
        }
        assert_eq!(std::fs::read(&bak).unwrap(), damaged[0], "still the first");
        let files = std::fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(files, 1 + damaged.len(), "each kept once");
    }

    #[test]
    fn a_json_file_that_cannot_be_read_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("list.json");
        // A folder in its place can't be read on any system.
        std::fs::create_dir(&file).unwrap();
        assert_eq!(load_json::<Vec<u32>>(&file), JsonFile::Unreadable);
        assert!(file.is_dir());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn what_was_set_aside_before_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("output");
        assert_eq!(set_aside(&folder).unwrap(), None, "there was nothing");
        let mut kept = Vec::new();
        for name in ["first", "second", "third"] {
            std::fs::create_dir(&folder).unwrap();
            std::fs::write(folder.join(name), name).unwrap();
            let now = set_aside(&folder).unwrap().expect("it was there");
            assert!(!folder.exists());
            kept.push(now.join(name));
        }
        assert_eq!(kept[0], dir.path().join("output.bak/first"));
        assert!(kept.iter().all(|file| file.exists()), "{kept:?}");
    }

    #[test]
    fn test_atomic_write_creates_file() {
        let dir = std::env::temp_dir().join("ts_test_atomic");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("test_atomic.json");
        let _ = std::fs::remove_file(&path);

        atomic_write(&path, "hello world").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "hello world");

        // Overwrite
        atomic_write(&path, "updated").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "updated");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn test_paths_equal_case_insensitive() {
        let a = Path::new("C:\\Users\\Dpk\\Project");
        let b = Path::new("c:\\users\\dpk\\project");
        assert!(paths_equal(a, b));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn test_path_starts_with_case_insensitive() {
        let child = Path::new("C:\\Users\\Dpk\\Project\\src");
        let parent = Path::new("c:\\users\\dpk\\project");
        assert!(path_starts_with(child, parent));
    }

    #[test]
    fn parent_dir_is_none_for_a_bare_name() {
        assert_eq!(parent_dir(Path::new("Untitled-1")), None);
        assert_eq!(
            parent_dir(Path::new("/home/u/Untitled-1")),
            Some(PathBuf::from("/home/u"))
        );
    }

    #[test]
    fn test_find_git_root_at_root() {
        let dir = std::env::temp_dir().join("ts_test_git_root_at_root");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        assert_eq!(find_git_root(&dir), Some(dir.clone()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_find_git_root_in_subdirectory() {
        let dir = std::env::temp_dir().join("ts_test_git_root_subdir");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        let sub = dir.join("src").join("components");
        std::fs::create_dir_all(&sub).unwrap();
        assert_eq!(find_git_root(&sub), Some(dir.clone()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_find_git_root_none() {
        let dir = std::env::temp_dir().join("ts_test_git_root_none");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(find_git_root(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_find_git_root_nested_repos() {
        let outer = std::env::temp_dir().join("ts_test_git_root_nested");
        let _ = std::fs::remove_dir_all(&outer);
        std::fs::create_dir_all(outer.join(".git")).unwrap();
        let inner = outer.join("vendor").join("dep");
        std::fs::create_dir_all(inner.join(".git")).unwrap();
        let sub = inner.join("src");
        std::fs::create_dir_all(&sub).unwrap();
        // Should find the innermost repo
        assert_eq!(find_git_root(&sub), Some(inner.clone()));
        // From inner root itself
        assert_eq!(find_git_root(&inner), Some(inner.clone()));
        let _ = std::fs::remove_dir_all(&outer);
    }
}
