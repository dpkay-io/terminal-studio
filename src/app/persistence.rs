use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::pane::FileEditorState;
use super::settings::InfoBarPosition;
use super::ui::left_panel::list_sort::{SessionSort, WorkspaceSort};
use crate::app_files;
use crate::editor_group::GroupNode;
use crate::util;
use crate::workspace::WindowId;

fn default_panel_ratio() -> f32 {
    0.35
}

fn default_left_panel_width() -> f32 {
    crate::theme::LEFT_SIDEBAR_W
}

fn default_right_panel_width() -> f32 {
    crate::theme::RIGHT_SIDEBAR_W
}

#[derive(Serialize, Deserialize)]
pub(super) struct SavedSession {
    pub(super) cwd: PathBuf,
    #[serde(default)]
    pub(super) command: Option<String>,
    #[serde(default)]
    pub(super) title: Option<String>,
    /// `title` is a name the user gave the session; absent in older files.
    #[serde(default)]
    pub(super) title_pinned: bool,
    #[serde(default)]
    pub(super) scrollback_file: Option<String>,
    #[serde(default)]
    pub(super) claude_session_id: Option<String>,
}

/// A file tab, with its text: unsaved edits and never-saved buffers come back.
#[derive(Serialize, Deserialize)]
pub(super) struct SavedFileEditor {
    pub(super) path: PathBuf,
    pub(super) content: String,
    pub(super) dirty: bool,
    pub(super) workspace_id: Option<u64>,
    /// A new buffer never saved to a file; `path` is only its name.
    #[serde(default)]
    pub(super) untitled: bool,
    /// Which version of the file the text was made from
    /// (`FileEditorState::saved_text_hash`); not known from older files.
    #[serde(default)]
    pub(super) saved_text_hash: Option<u64>,
    /// `FileEditorState::unseen_file_text`.
    #[serde(default)]
    pub(super) unseen_file_text: bool,
}

impl From<&FileEditorState> for SavedFileEditor {
    fn from(editor: &FileEditorState) -> Self {
        Self {
            path: editor.path.clone(),
            content: editor.content.clone(),
            dirty: editor.dirty,
            workspace_id: editor.workspace_id,
            untitled: editor.untitled,
            saved_text_hash: editor.saved_text_hash,
            unseen_file_text: editor.unseen_file_text,
        }
    }
}

impl From<&SavedFileEditor> for FileEditorState {
    /// Its file is read again in the background: it may have changed since
    /// the last run. Unsaved edits are kept.
    fn from(saved: &SavedFileEditor) -> Self {
        let (path, workspace_id) = (saved.path.clone(), saved.workspace_id);
        let editor = if saved.untitled {
            Self::untitled(path, workspace_id)
        } else {
            Self {
                stale: true,
                loading: false,
                saved_text_hash: saved.saved_text_hash,
                unseen_file_text: saved.unseen_file_text,
                ..Self::opening(path, workspace_id)
            }
        };
        Self {
            content: saved.content.clone(),
            dirty: saved.dirty,
            show_preview: crate::util::is_markdown_path(&saved.path),
            ..editor
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(super) enum SavedPaneContent {
    Terminal {
        session_index: usize,
    },
    DeferredTerminal {
        cwd: PathBuf,
        #[serde(default)]
        command: Option<String>,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        title_pinned: bool,
        /// Scrollback saved by an earlier run, kept for a restored session
        /// whose shell hasn't started yet; absent in older files.
        #[serde(default)]
        scrollback_file: Option<String>,
    },
    FileEditor(SavedFileEditor),
    FileDiff {
        path: PathBuf,
    },
    NoteEditor {
        workspace_id: Option<u64>,
        /// Showing the Markdown preview (older files: editing).
        #[serde(default)]
        show_preview: bool,
    },
}

#[derive(Serialize, Deserialize)]
pub(super) struct SavedPane {
    pub(super) content: SavedPaneContent,
    pub(super) manual_width: Option<f32>,
    #[serde(default)]
    pub(super) labels: Vec<u32>,
    #[serde(default)]
    pub(super) last_active_at: u64,
    #[serde(default)]
    pub(super) workspace_id: Option<u64>,
    /// The pane's zoom (⌘ / Ctrl + scroll); absent at 100 % and in older
    /// session files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) zoom: Option<f32>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct SavedEditorGroup {
    pub(super) id: u32,
    pub(super) pane_indices: Vec<usize>,
    pub(super) active_pane_index: Option<usize>,
    /// The split's own info bar position; absent in older session files.
    #[serde(default)]
    pub(super) info_bar: Option<InfoBarPosition>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct SavedGroupLayout {
    pub(super) groups: Vec<SavedEditorGroup>,
    pub(super) layout: GroupNode,
    pub(super) focused_group_id: u32,
    pub(super) next_group_id: u32,
    #[serde(default = "default_next_split_id")]
    pub(super) next_split_id: u32,
}

fn default_next_split_id() -> u32 {
    1
}

#[derive(Serialize, Deserialize, Default)]
pub(super) enum SavedRightTab {
    #[default]
    Directory,
    GitDiff,
    Markdown(PathBuf),
}

#[derive(Serialize, Deserialize, Default)]
pub(super) struct AppSession {
    #[serde(default)]
    pub(super) sessions: Vec<SavedSession>,
    #[serde(default)]
    pub(super) panes: Vec<SavedPane>,
    #[serde(default)]
    pub(super) active_pane_index: Option<usize>,
    #[serde(default)]
    pub(super) active_session_index: Option<usize>,
    #[serde(default)]
    pub(super) active_group: Option<u64>,
    #[serde(default)]
    pub(super) last_pane_per_group: Vec<(Option<u64>, usize)>,
    #[serde(default = "default_panel_ratio")]
    pub(super) workspace_panel_ratio: f32,
    #[serde(default)]
    pub(super) workspace_panel_collapsed: bool,
    #[serde(default = "default_panel_ratio")]
    pub(super) notes_panel_ratio: f32,
    #[serde(default)]
    pub(super) notes_panel_collapsed: bool,
    #[serde(default)]
    pub(super) notes_panel_preview: bool,
    #[serde(default = "default_left_panel_width")]
    pub(super) left_panel_width: f32,
    #[serde(default = "default_right_panel_width")]
    pub(super) right_panel_width: f32,
    #[serde(default)]
    pub(super) right_tab: SavedRightTab,
    #[serde(default)]
    pub(super) shown_md_tabs: Vec<PathBuf>,
    #[serde(default)]
    pub(super) group_layout: Option<SavedGroupLayout>,
    /// The left nav's row order (`NavOrder`), as indices into `panes`. Empty
    /// in older files: the list then starts in most-recent-first order.
    #[serde(default)]
    pub(super) nav_order: Vec<usize>,
    /// Each extra window's left nav order, like `nav_order`. Kept here, not
    /// in windows.json, because the indices name this file's `panes`.
    #[serde(default)]
    pub(super) window_nav_orders: Vec<SavedWindowNavOrder>,
    /// The workspace list's row order, by workspace id. Empty in older
    /// files: the list then starts in its old order (`workspace_order_sync`).
    #[serde(default)]
    pub(super) workspace_order: Vec<u64>,
    /// How the session list is sorted. Older files: Auto.
    #[serde(default)]
    pub(super) session_sort: SessionSort,
    /// How the workspace list is sorted. Older files: Auto.
    #[serde(default)]
    pub(super) workspace_sort: WorkspaceSort,
}

#[derive(Serialize, Deserialize)]
pub(super) struct SavedWindowNavOrder {
    pub(super) window: WindowId,
    pub(super) order: Vec<usize>,
    /// This window's workspace list order, like `AppSession.workspace_order`.
    #[serde(default)]
    pub(super) workspace_order: Vec<u64>,
    /// This window's sorts, like `AppSession.session_sort` / `workspace_sort`.
    #[serde(default)]
    pub(super) session_sort: SessionSort,
    #[serde(default)]
    pub(super) workspace_sort: WorkspaceSort,
    /// The window's own splits; absent in files saved when all windows
    /// shared the main window's.
    #[serde(default)]
    pub(super) group_layout: Option<SavedGroupLayout>,
    /// What its session list was filtered to, so that its splits come back
    /// showing their tabs; absent in older files: its own workspace.
    #[serde(default)]
    pub(super) shows: Option<SavedWorkspaceFilter>,
}

/// The workspace a session list is filtered to (`session_workspace_filter`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum SavedWorkspaceFilter {
    All,
    /// The tabs of no workspace.
    Other,
    Workspace(u64),
}

impl From<Option<Option<u64>>> for SavedWorkspaceFilter {
    fn from(filter: Option<Option<u64>>) -> Self {
        match filter {
            None => Self::All,
            Some(None) => Self::Other,
            Some(Some(id)) => Self::Workspace(id),
        }
    }
}

impl From<SavedWorkspaceFilter> for Option<Option<u64>> {
    fn from(saved: SavedWorkspaceFilter) -> Self {
        match saved {
            SavedWorkspaceFilter::All => None,
            SavedWorkspaceFilter::Other => Some(None),
            SavedWorkspaceFilter::Workspace(id) => Some(Some(id)),
        }
    }
}

/// A left nav order as indices into the saved panes; panes not saved
/// (`pane_id_to_index` has no entry) are left out.
pub(super) fn saved_nav_indices(
    order: &[u32],
    pane_id_to_index: &HashMap<u32, usize>,
) -> Vec<usize> {
    order
        .iter()
        .filter_map(|id| pane_id_to_index.get(id).copied())
        .collect()
}

impl AppSession {
    /// Every scrollback file this state names: running sessions' and
    /// those kept for restored sessions not started yet.
    pub(super) fn scrollback_files(&self) -> HashSet<String> {
        let running = self
            .sessions
            .iter()
            .filter_map(|s| s.scrollback_file.clone());
        let restored = self.panes.iter().filter_map(|p| match &p.content {
            SavedPaneContent::DeferredTerminal {
                scrollback_file, ..
            } => scrollback_file.clone(),
            _ => None,
        });
        running.chain(restored).collect()
    }
}

/// The pane id each saved pane got on restore, by its index in
/// `AppSession::panes`. A saved pane that can't be restored keeps its slot
/// (empty), so every later saved index still names its own pane.
#[derive(Default)]
pub(super) struct RestoredPaneIds(Vec<Option<u32>>);

impl RestoredPaneIds {
    pub(super) fn push(&mut self, pane_id: u32) {
        self.0.push(Some(pane_id));
    }

    /// The saved pane at the next index was not restored.
    pub(super) fn skip(&mut self) {
        self.0.push(None);
    }

    pub(super) fn get(&self, saved_index: usize) -> Option<u32> {
        self.0.get(saved_index).copied().flatten()
    }

    pub(super) fn first(&self) -> Option<u32> {
        self.0.iter().copied().flatten().next()
    }

    /// The restored pane ids at `saved_indices`, in that order; indices with
    /// no restored pane are left out.
    pub(super) fn ids_at(&self, saved_indices: &[usize]) -> Vec<u32> {
        saved_indices
            .iter()
            .filter_map(|&idx| self.get(idx))
            .collect()
    }
}

pub(super) fn session_data_path() -> Option<PathBuf> {
    util::data_file("session.json")
}

/// The saved session, as [`load_session`] found it.
#[derive(Default)]
pub(super) struct LoadedSession {
    pub(super) session: Option<AppSession>,
    /// Files still in the output folder that nothing names any more, since
    /// it couldn't be set aside: to be kept
    /// ([`super::scrollback_saver::ScrollbackSaver::set_aside`]).
    pub(super) stuck_output: Vec<String>,
}

/// Reads the session saved at `path`. If there is one but it can't be used,
/// the terminals' saved output in `scrollback_dir` is set aside, with a copy
/// of the file: the next save would delete every output it doesn't name.
pub(super) fn load_session(path: &Path, scrollback_dir: Option<&Path>) -> LoadedSession {
    let loaded = util::load_json(path);
    let unreadable = matches!(loaded, util::JsonFile::Unreadable);
    let copy = util::damaged_copy(path);
    match loaded {
        util::JsonFile::Read(session) => LoadedSession {
            session: Some(session),
            stuck_output: Vec::new(),
        },
        util::JsonFile::Missing => LoadedSession::default(),
        util::JsonFile::Damaged | util::JsonFile::Unreadable => {
            let stuck_output = scrollback_dir
                .map(|dir| set_output_aside(path, dir))
                .unwrap_or_default();
            // Of a damaged one there is a copy already. Last, so that the
            // next start does the same if this one is cut off.
            let kept = if unreadable {
                util::set_aside(path).unwrap_or_else(|e| {
                    log::error!("can't set aside {}: {e}", path.display());
                    None
                })
            } else {
                Some(copy)
            };
            app_files::note_lost(path, kept.as_deref());
            LoadedSession {
                session: None,
                stuck_output,
            }
        }
    }
}

/// The files that are still in `dir`: none if it could be set aside.
fn set_output_aside(session: &Path, dir: &Path) -> Vec<String> {
    let list = dir.join(session.file_name().unwrap_or_default());
    if dir.is_dir() {
        if let Err(e) = std::fs::copy(session, list) {
            log::error!("can't keep {} with its output: {e}", session.display());
        }
    }
    let Err(e) = util::set_aside(dir) else {
        return Vec::new();
    };
    log::error!("can't set aside {}: {e}", dir.display());
    let files = std::fs::read_dir(dir)
        .inspect_err(|e| log::error!("can't list {} either: {e}", dir.display()));
    let files = files.into_iter().flatten().flatten();
    files
        .filter_map(|file| file.file_name().into_string().ok())
        .collect()
}

const RECENT_FILES: &str = "recent_files.json";
const MAX_RECENT_FILES: usize = 20;

pub(crate) fn load_recent_files() -> Vec<PathBuf> {
    util::data_file(RECENT_FILES)
        .map(|path| load_recent_files_from_path(&path))
        .unwrap_or_default()
}

fn load_recent_files_from_path(path: &Path) -> Vec<PathBuf> {
    match app_files::load_from::<Vec<PathBuf>>(path) {
        util::JsonFile::Read(files) => files,
        _ => Vec::new(),
    }
}

pub(crate) fn save_recent_files(files: &[PathBuf]) {
    let Some(path) = util::data_file(RECENT_FILES) else {
        return;
    };
    save_recent_files_to_path(files, &path);
}

fn save_recent_files_to_path(files: &[PathBuf], path: &Path) {
    let strings: Vec<String> = files
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    app_files::save_to(path, &strings);
}

pub(crate) fn push_recent_file(recents: &mut Vec<PathBuf>, path: &PathBuf) {
    recents.retain(|p| p != path);
    recents.insert(0, path.clone());
    recents.truncate(MAX_RECENT_FILES);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder with a session file and one saved output, and their paths.
    fn saved_session(text: &str) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (path, output) = (dir.path().join("session.json"), dir.path().join("output"));
        std::fs::write(&path, text).unwrap();
        std::fs::create_dir(&output).unwrap();
        std::fs::write(output.join("10-1.zst"), "old output").unwrap();
        (dir, path, output)
    }

    #[test]
    fn a_damaged_session_file_keeps_the_saved_output() {
        let whole = serde_json::to_string(&AppSession::default()).unwrap();
        let cut = &whole[..whole.len() / 2];
        let (dir, path, output) = saved_session(cut);
        let loaded = load_session(&path, Some(&output));
        assert!(loaded.session.is_none() && loaded.stuck_output.is_empty());
        assert!(!output.exists(), "the next save finds nothing to delete");
        let kept = |name| std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(kept("output.bak/10-1.zst"), "old output");
        assert_eq!(kept("output.bak/session.json"), cut, "with its list");
        assert_eq!(kept("session.json.bak"), cut);
    }

    #[test]
    fn a_whole_or_missing_session_file_leaves_the_output_alone() {
        let whole = serde_json::to_string(&AppSession::default()).unwrap();
        let (_dir, path, output) = saved_session(&whole);
        let loaded = load_session(&path, Some(&output));
        assert!(loaded.session.is_some() && loaded.stuck_output.is_empty());
        std::fs::remove_file(&path).unwrap();
        let loaded = load_session(&path, Some(&output));
        assert!(loaded.session.is_none() && loaded.stuck_output.is_empty());
        assert!(output.join("10-1.zst").exists());
    }

    #[test]
    fn a_session_file_that_cannot_be_read_is_set_aside_too() {
        let (dir, path, output) = saved_session("");
        // A folder in its place can't be read on any system.
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let loaded = load_session(&path, Some(&output));
        assert!(loaded.session.is_none() && loaded.stuck_output.is_empty());
        assert!(!path.exists() && !output.exists());
        assert!(dir.path().join("session.json.bak").is_dir());
        assert!(dir.path().join("output.bak/10-1.zst").exists());
    }

    #[test]
    #[cfg(unix)]
    fn output_that_cannot_be_set_aside_is_named() {
        use crate::util::test_permissions::{are_enforced, while_not_writable};
        let (dir, path, output) = saved_session("cut");
        let loaded = while_not_writable(dir.path(), || load_session(&path, Some(&output)));
        if are_enforced() {
            let mut stuck = loaded.stuck_output;
            stuck.sort_unstable();
            assert_eq!(stuck, ["10-1.zst", "session.json"]);
            assert!(output.join("10-1.zst").exists());
        }
    }

    #[test]
    fn scrollback_files_lists_running_and_restored_sessions_files() {
        let saved = |file: Option<&str>| SavedSession {
            cwd: PathBuf::new(),
            command: None,
            title: None,
            title_pinned: false,
            scrollback_file: file.map(String::from),
            claude_session_id: None,
        };
        let pane = |content| SavedPane {
            content,
            manual_width: None,
            labels: vec![],
            last_active_at: 0,
            workspace_id: None,
            zoom: None,
        };
        let state = AppSession {
            sessions: vec![saved(Some("10-1.zst")), saved(None)],
            panes: vec![
                pane(SavedPaneContent::Terminal { session_index: 0 }),
                pane(SavedPaneContent::DeferredTerminal {
                    cwd: PathBuf::new(),
                    command: None,
                    title: None,
                    title_pinned: false,
                    scrollback_file: Some("5-0.zst".into()),
                }),
            ],
            ..AppSession::default()
        };
        let expected: HashSet<String> = ["10-1.zst".to_string(), "5-0.zst".to_string()].into();
        assert_eq!(state.scrollback_files(), expected);
    }

    #[test]
    fn test_saved_session_roundtrip() {
        let original = SavedSession {
            cwd: PathBuf::from("/tmp/mydir"),
            command: Some("ls -la".into()),
            title: Some("my session".into()),
            title_pinned: true,
            scrollback_file: None,
            claude_session_id: None,
        };
        let json = serde_json::to_string(&original).unwrap();
        let restored: SavedSession = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.cwd, original.cwd);
        assert_eq!(restored.command, original.command);
        assert_eq!(restored.title, original.title);
        assert!(restored.title_pinned);
        assert_eq!(restored.claude_session_id, None);
    }

    #[test]
    fn test_saved_session_missing_command_defaults() {
        let json = r#"{"cwd": "/home/user"}"#;
        let s: SavedSession = serde_json::from_str(json).unwrap();
        assert_eq!(s.cwd, PathBuf::from("/home/user"));
        assert_eq!(s.command, None);
        assert_eq!(s.title, None);
        assert!(!s.title_pinned, "older files have no user-given names");
        assert_eq!(s.claude_session_id, None);
    }

    #[test]
    fn test_saved_session_with_claude_session_id_roundtrip() {
        let original = SavedSession {
            cwd: PathBuf::from("/home/user/project"),
            command: Some("claude".into()),
            title: Some("Claude session".into()),
            title_pinned: false,
            scrollback_file: None,
            claude_session_id: Some("abc-def-123-456".into()),
        };
        let json = serde_json::to_string(&original).unwrap();
        let restored: SavedSession = serde_json::from_str(&json).unwrap();
        assert_eq!(
            restored.claude_session_id,
            Some("abc-def-123-456".to_string())
        );
    }

    #[test]
    fn test_saved_session_without_claude_session_id_defaults_none() {
        let json = r#"{"cwd": "/home/user"}"#;
        let s: SavedSession = serde_json::from_str(json).unwrap();
        assert_eq!(s.claude_session_id, None);
    }

    #[test]
    fn test_saved_pane_content_terminal_roundtrip() {
        let original = SavedPaneContent::Terminal { session_index: 42 };
        let json = serde_json::to_string(&original).unwrap();
        let restored: SavedPaneContent = serde_json::from_str(&json).unwrap();
        match restored {
            SavedPaneContent::Terminal { session_index } => assert_eq!(session_index, 42),
            _ => panic!("expected Terminal variant"),
        }
    }

    #[test]
    fn test_saved_pane_content_deferred_terminal_roundtrip() {
        let original = SavedPaneContent::DeferredTerminal {
            cwd: PathBuf::from("/usr/local"),
            command: Some("bash".into()),
            title: Some("my terminal".into()),
            title_pinned: true,
            scrollback_file: Some("1.zst".into()),
        };
        let json = serde_json::to_string(&original).unwrap();
        let restored: SavedPaneContent = serde_json::from_str(&json).unwrap();
        match restored {
            SavedPaneContent::DeferredTerminal {
                cwd,
                command,
                title,
                title_pinned,
                scrollback_file,
            } => {
                assert_eq!(cwd, PathBuf::from("/usr/local"));
                assert_eq!(command, Some("bash".into()));
                assert_eq!(title, Some("my terminal".into()));
                assert!(title_pinned);
                assert_eq!(scrollback_file.as_deref(), Some("1.zst"));
            }
            _ => panic!("expected DeferredTerminal variant"),
        }
    }

    #[test]
    fn test_saved_pane_content_file_editor_roundtrip() {
        let original = SavedPaneContent::FileEditor(SavedFileEditor {
            path: PathBuf::from("/tmp/test.rs"),
            content: "fn main() {}".into(),
            dirty: true,
            workspace_id: Some(99),
            untitled: true,
            saved_text_hash: Some(u64::MAX),
            unseen_file_text: true,
        });
        let json = serde_json::to_string(&original).unwrap();
        let restored: SavedPaneContent = serde_json::from_str(&json).unwrap();
        let SavedPaneContent::FileEditor(restored) = restored else {
            panic!("expected FileEditor variant");
        };
        assert_eq!(restored.path, PathBuf::from("/tmp/test.rs"));
        assert_eq!(restored.content, "fn main() {}");
        assert!(restored.dirty);
        assert_eq!(restored.workspace_id, Some(99));
        assert!(restored.untitled, "an untitled buffer comes back untitled");
        assert_eq!(restored.saved_text_hash, Some(u64::MAX));
        assert!(restored.unseen_file_text);
    }

    #[test]
    fn a_file_tab_comes_back_as_it_was_and_reads_its_file_again() {
        let mut editor = FileEditorState::opening("/tmp/a.md".into(), Some(7));
        editor.apply_file_text("as loaded".into());
        editor.apply_edit("edited".into());
        let back = FileEditorState::from(&SavedFileEditor::from(&editor));
        assert_eq!((&back.path, &back.content), (&editor.path, &editor.content));
        assert_eq!(back.workspace_id, Some(7));
        assert_eq!(back.saved_text_hash, editor.saved_text_hash);
        assert!(back.has_unsaved_changes() && back.show_preview);
        assert!(back.stale && !back.loading && !back.untitled);
    }

    #[test]
    fn a_new_buffer_comes_back_without_a_file_to_read() {
        let mut editor = FileEditorState::untitled("Untitled-1".into(), None);
        editor.apply_edit("typed".into());
        let mut back = FileEditorState::from(&SavedFileEditor::from(&editor));
        assert!(back.untitled && !back.stale && back.has_unsaved_changes());
        back.apply_edit(String::new());
        assert!(!back.has_unsaved_changes());
    }

    #[test]
    fn older_file_editor_entries_load_as_files() {
        let json = r#"{"FileEditor":{"path":"/tmp/a.rs","content":"x","dirty":false,"workspace_id":null}}"#;
        match serde_json::from_str::<SavedPaneContent>(json).unwrap() {
            SavedPaneContent::FileEditor(saved) => {
                assert!(!saved.untitled && !saved.unseen_file_text);
                assert_eq!(saved.saved_text_hash, None);
            }
            _ => panic!("expected FileEditor variant"),
        }
    }

    #[test]
    fn test_saved_pane_content_file_diff_roundtrip() {
        let original = SavedPaneContent::FileDiff {
            path: PathBuf::from("/tmp/changed.rs"),
        };
        let json = serde_json::to_string(&original).unwrap();
        let restored: SavedPaneContent = serde_json::from_str(&json).unwrap();
        match restored {
            SavedPaneContent::FileDiff { path } => {
                assert_eq!(path, PathBuf::from("/tmp/changed.rs"));
            }
            _ => panic!("expected FileDiff variant"),
        }
    }

    #[test]
    fn test_saved_pane_content_note_editor_roundtrip() {
        let original = SavedPaneContent::NoteEditor {
            workspace_id: Some(7),
            show_preview: true,
        };
        let json = serde_json::to_string(&original).unwrap();
        let restored: SavedPaneContent = serde_json::from_str(&json).unwrap();
        match restored {
            SavedPaneContent::NoteEditor {
                workspace_id,
                show_preview,
            } => {
                assert_eq!(workspace_id, Some(7));
                assert!(show_preview);
            }
            _ => panic!("expected NoteEditor variant"),
        }
        // Files saved before the preview existed open for editing.
        let old = r#"{"NoteEditor":{"workspace_id":7}}"#;
        match serde_json::from_str::<SavedPaneContent>(old).unwrap() {
            SavedPaneContent::NoteEditor { show_preview, .. } => assert!(!show_preview),
            _ => panic!("expected NoteEditor variant"),
        }
    }

    #[test]
    fn test_app_session_roundtrip() {
        let original = AppSession {
            sessions: vec![
                SavedSession {
                    cwd: PathBuf::from("/home/user"),
                    command: None,
                    title: None,
                    title_pinned: false,
                    scrollback_file: None,
                    claude_session_id: None,
                },
                SavedSession {
                    cwd: PathBuf::from("/tmp"),
                    command: Some("vim".into()),
                    title: Some("vim session".into()),
                    title_pinned: false,
                    scrollback_file: None,
                    claude_session_id: None,
                },
            ],
            panes: vec![
                SavedPane {
                    content: SavedPaneContent::Terminal { session_index: 0 },
                    manual_width: None,
                    labels: vec![],
                    last_active_at: 0,
                    workspace_id: None,
                    zoom: None,
                },
                SavedPane {
                    content: SavedPaneContent::FileEditor(SavedFileEditor {
                        path: PathBuf::from("/tmp/file.txt"),
                        content: "hello".into(),
                        dirty: false,
                        workspace_id: Some(1),
                        untitled: false,
                        saved_text_hash: None,
                        unseen_file_text: false,
                    }),
                    manual_width: Some(400.0),
                    labels: vec![],
                    last_active_at: 0,
                    workspace_id: None,
                    zoom: None,
                },
                SavedPane {
                    content: SavedPaneContent::NoteEditor {
                        workspace_id: None,
                        show_preview: false,
                    },
                    manual_width: None,
                    labels: vec![],
                    last_active_at: 0,
                    workspace_id: None,
                    zoom: None,
                },
            ],
            active_pane_index: Some(1),
            active_session_index: Some(0),
            active_group: Some(42),
            last_pane_per_group: vec![(None, 0), (Some(42), 1)],
            workspace_panel_ratio: 0.25,
            workspace_panel_collapsed: false,
            notes_panel_ratio: 0.3,
            notes_panel_collapsed: true,
            notes_panel_preview: true,
            left_panel_width: 200.0,
            right_panel_width: 250.0,
            right_tab: SavedRightTab::Markdown(PathBuf::from("/docs/README.md")),
            shown_md_tabs: vec![
                PathBuf::from("/docs/README.md"),
                PathBuf::from("/docs/CHANGELOG.md"),
            ],
            group_layout: None,
            nav_order: Vec::new(),
            window_nav_orders: Vec::new(),
            workspace_order: Vec::new(),
            session_sort: SessionSort::default(),
            workspace_sort: WorkspaceSort::default(),
        };
        let json = serde_json::to_string(&original).unwrap();
        let restored: AppSession = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.sessions.len(), 2);
        assert_eq!(restored.sessions[0].cwd, PathBuf::from("/home/user"));
        assert_eq!(restored.sessions[1].command, Some("vim".into()));
        assert_eq!(restored.panes.len(), 3);
        assert_eq!(restored.active_pane_index, Some(1));
        assert_eq!(restored.active_session_index, Some(0));
        assert_eq!(restored.active_group, Some(42));
        assert_eq!(restored.last_pane_per_group.len(), 2);
        assert!((restored.workspace_panel_ratio - 0.25).abs() < f32::EPSILON);
        assert!(!restored.workspace_panel_collapsed);
        assert!((restored.notes_panel_ratio - 0.3).abs() < f32::EPSILON);
        assert!(restored.notes_panel_collapsed);
        assert!(restored.notes_panel_preview);
        match &restored.right_tab {
            SavedRightTab::Markdown(p) => assert_eq!(p, &PathBuf::from("/docs/README.md")),
            _ => panic!("expected Markdown variant"),
        }
        assert_eq!(restored.shown_md_tabs.len(), 2);
    }

    #[test]
    fn test_session_data_path_returns_some() {
        let path = session_data_path();
        assert!(path.is_some(), "session_data_path() should return Some");
        let p = path.unwrap();
        assert!(
            p.ends_with("session.json"),
            "path should end with session.json, got: {:?}",
            p
        );
    }

    #[test]
    fn test_corrupt_json_fails_gracefully() {
        let result = serde_json::from_str::<AppSession>("not json");
        assert!(result.is_err(), "corrupt JSON should return Err");

        let result2 = serde_json::from_str::<AppSession>("{\"sessions\": 123}");
        assert!(result2.is_err(), "invalid schema should return Err");
    }

    #[test]
    fn saved_pane_labels_roundtrip() {
        let pane = SavedPane {
            content: SavedPaneContent::Terminal { session_index: 0 },
            manual_width: None,
            labels: vec![1, 9, 100],
            last_active_at: 0,
            workspace_id: None,
            zoom: None,
        };
        let json = serde_json::to_string(&pane).unwrap();
        let loaded: SavedPane = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded.labels, vec![1, 9, 100]);
    }

    #[test]
    fn saved_pane_labels_default_empty() {
        let json = r#"{"content":{"Terminal":{"session_index":0}},"manual_width":null}"#;
        let loaded: SavedPane = serde_json::from_str(json).unwrap();
        assert_eq!(loaded.labels, Vec::<u32>::new());
    }

    #[test]
    fn a_panes_zoom_is_saved_and_old_files_have_none() {
        let pane = |zoom| SavedPane {
            content: SavedPaneContent::FileDiff {
                path: PathBuf::from("/repo/a.rs"),
            },
            manual_width: None,
            labels: vec![],
            last_active_at: 0,
            workspace_id: None,
            zoom,
        };
        let json = serde_json::to_string(&pane(Some(1.5))).unwrap();
        let loaded: SavedPane = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded.zoom, Some(1.5));
        let json = serde_json::to_string(&pane(None)).unwrap();
        assert!(!json.contains("zoom"), "100 % writes nothing: {json}");
        let old = r#"{"content":{"Terminal":{"session_index":0}},"manual_width":null}"#;
        assert_eq!(serde_json::from_str::<SavedPane>(old).unwrap().zoom, None);
    }

    // ── Group layout persistence tests ──────────────────────────

    #[test]
    fn saved_editor_group_roundtrip() {
        let g = SavedEditorGroup {
            id: 1,
            pane_indices: vec![0, 2, 3],
            active_pane_index: Some(2),
            info_bar: None,
        };
        let json = serde_json::to_string(&g).unwrap();
        let restored: SavedEditorGroup = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.id, 1);
        assert_eq!(restored.pane_indices, vec![0, 2, 3]);
        assert_eq!(restored.active_pane_index, Some(2));
    }

    #[test]
    fn saved_editor_group_keeps_its_info_bar_position() {
        let g = SavedEditorGroup {
            id: 1,
            pane_indices: vec![0],
            active_pane_index: Some(0),
            info_bar: Some(InfoBarPosition::Hidden),
        };
        let json = serde_json::to_string(&g).unwrap();
        let restored: SavedEditorGroup = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.info_bar, Some(InfoBarPosition::Hidden));

        // Session files from before per-split positions still load.
        let old = r#"{"id":1,"pane_indices":[0],"active_pane_index":0}"#;
        let restored: SavedEditorGroup = serde_json::from_str(old).unwrap();
        assert_eq!(restored.info_bar, None);
    }

    #[test]
    fn saved_group_layout_roundtrip() {
        use crate::editor_group::GroupNode;
        use crate::pane_tree::SplitDir;
        let layout = SavedGroupLayout {
            groups: vec![
                SavedEditorGroup {
                    id: 1,
                    pane_indices: vec![0, 1],
                    active_pane_index: Some(0),
                    info_bar: None,
                },
                SavedEditorGroup {
                    id: 2,
                    pane_indices: vec![2],
                    active_pane_index: Some(0),
                    info_bar: None,
                },
            ],
            layout: GroupNode::Split {
                split_id: 1,
                dir: SplitDir::Horizontal,
                ratio: 0.5,
                a: Box::new(GroupNode::Leaf { group_id: 1 }),
                b: Box::new(GroupNode::Leaf { group_id: 2 }),
            },
            focused_group_id: 1,
            next_group_id: 3,
            next_split_id: 2,
        };
        let json = serde_json::to_string(&layout).unwrap();
        let restored: SavedGroupLayout = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.groups.len(), 2);
        assert_eq!(restored.groups[0].id, 1);
        assert_eq!(restored.groups[1].id, 2);
        assert_eq!(restored.focused_group_id, 1);
        assert_eq!(restored.next_group_id, 3);
        assert_eq!(restored.next_split_id, 2);
    }

    #[test]
    fn restored_ids_keep_saved_indices_after_a_skip() {
        let mut ids = RestoredPaneIds::default();
        ids.skip();
        ids.push(20);
        ids.push(30);
        assert_eq!(ids.get(0), None, "the skipped pane");
        assert_eq!(ids.get(1), Some(20));
        assert_eq!(ids.get(2), Some(30));
        assert_eq!(ids.get(3), None);
        assert_eq!(ids.first(), Some(20));
    }

    #[test]
    fn restored_ids_at_saved_indices_skip_unrestored_panes() {
        let mut ids = RestoredPaneIds::default();
        ids.push(10);
        ids.skip();
        ids.push(30);
        assert_eq!(ids.ids_at(&[2, 1, 0, 7]), vec![30, 10]);
    }

    #[test]
    fn nav_indices_name_saved_panes_only() {
        let saved: HashMap<u32, usize> = [(10, 0), (30, 1)].into_iter().collect();
        assert_eq!(saved_nav_indices(&[30, 20, 10], &saved), vec![1, 0]);
    }

    #[test]
    fn window_nav_orders_roundtrip() {
        let json = r#"{"window_nav_orders":[{"window":3,"order":[1,0]}]}"#;
        let original: AppSession = serde_json::from_str(json).unwrap();
        let text = serde_json::to_string(&original).unwrap();
        let restored: AppSession = serde_json::from_str(&text).unwrap();
        assert_eq!(restored.window_nav_orders.len(), 1);
        assert_eq!(restored.window_nav_orders[0].window, WindowId(3));
        assert_eq!(restored.window_nav_orders[0].order, vec![1, 0]);
        // Saved before workspace orders existed: an empty one.
        assert!(restored.window_nav_orders[0].workspace_order.is_empty());
    }

    #[test]
    fn workspace_orders_roundtrip() {
        let json = r#"{"workspace_order":[7,3,12],
            "window_nav_orders":[{"window":3,"order":[],"workspace_order":[12,7]}]}"#;
        let original: AppSession = serde_json::from_str(json).unwrap();
        let text = serde_json::to_string(&original).unwrap();
        let restored: AppSession = serde_json::from_str(&text).unwrap();
        assert_eq!(restored.workspace_order, vec![7, 3, 12]);
        assert_eq!(restored.window_nav_orders[0].workspace_order, vec![12, 7]);
    }

    #[test]
    fn list_sorts_roundtrip_and_old_files_load_auto() {
        use crate::app::ui::left_panel::list_sort::{SessionSort, WorkspaceSort};
        let json = r#"{"session_sort":"labels","workspace_sort":"name",
            "window_nav_orders":[{"window":3,"order":[],"session_sort":"splits","workspace_sort":"time"}]}"#;
        let original: AppSession = serde_json::from_str(json).unwrap();
        let text = serde_json::to_string(&original).unwrap();
        let restored: AppSession = serde_json::from_str(&text).unwrap();
        assert_eq!(restored.session_sort, SessionSort::Labels);
        assert_eq!(restored.workspace_sort, WorkspaceSort::Name);
        assert_eq!(
            restored.window_nav_orders[0].session_sort,
            SessionSort::Splits
        );
        assert_eq!(
            restored.window_nav_orders[0].workspace_sort,
            WorkspaceSort::Time
        );

        let old: AppSession = serde_json::from_str(
            r#"{"sessions":[],"window_nav_orders":[{"window":3,"order":[]}]}"#,
        )
        .unwrap();
        assert_eq!(old.session_sort, SessionSort::Auto);
        assert_eq!(old.workspace_sort, WorkspaceSort::Auto);
        assert_eq!(old.window_nav_orders[0].session_sort, SessionSort::Auto);
    }

    #[test]
    fn old_session_file_has_empty_workspace_order() {
        let restored: AppSession = serde_json::from_str(r#"{"sessions":[]}"#).unwrap();
        assert!(restored.workspace_order.is_empty());
    }

    #[test]
    fn a_windows_filter_comes_back_and_old_files_have_none() {
        for filter in [None, Some(None), Some(Some(7))] {
            let saved = SavedWorkspaceFilter::from(filter);
            let text = serde_json::to_string(&saved).unwrap();
            let read: SavedWorkspaceFilter = serde_json::from_str(&text).unwrap();
            assert_eq!(Option::<Option<u64>>::from(read), filter, "{text}");
        }
        let old: SavedWindowNavOrder = serde_json::from_str(r#"{"window":3,"order":[]}"#).unwrap();
        assert_eq!(old.shows, None);
    }

    #[test]
    fn old_session_file_has_no_window_nav_orders() {
        let restored: AppSession = serde_json::from_str(r#"{"nav_order":[0]}"#).unwrap();
        assert!(restored.window_nav_orders.is_empty());
    }

    #[test]
    fn app_session_nav_order_roundtrip() {
        let original: AppSession = serde_json::from_str(r#"{"nav_order":[2,0,1]}"#).unwrap();
        let json = serde_json::to_string(&original).unwrap();
        let restored: AppSession = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.nav_order, vec![2, 0, 1]);
    }

    #[test]
    fn old_session_file_has_empty_nav_order() {
        let restored: AppSession = serde_json::from_str(r#"{"sessions":[]}"#).unwrap();
        assert!(restored.nav_order.is_empty());
    }

    #[test]
    fn app_session_with_group_layout_roundtrip() {
        use crate::editor_group::GroupNode;
        let original = AppSession {
            sessions: vec![SavedSession {
                cwd: PathBuf::from("/home/user"),
                command: None,
                title: None,
                title_pinned: false,
                scrollback_file: None,
                claude_session_id: None,
            }],
            panes: vec![
                SavedPane {
                    content: SavedPaneContent::Terminal { session_index: 0 },
                    manual_width: None,
                    labels: vec![],
                    last_active_at: 0,
                    workspace_id: None,
                    zoom: None,
                },
                SavedPane {
                    content: SavedPaneContent::Terminal { session_index: 0 },
                    manual_width: None,
                    labels: vec![],
                    last_active_at: 0,
                    workspace_id: None,
                    zoom: None,
                },
            ],
            active_pane_index: Some(0),
            active_session_index: Some(0),
            active_group: None,
            last_pane_per_group: vec![],
            workspace_panel_ratio: 0.35,
            workspace_panel_collapsed: false,
            notes_panel_ratio: 0.35,
            notes_panel_collapsed: false,
            notes_panel_preview: false,
            left_panel_width: 180.0,
            right_panel_width: 180.0,
            right_tab: SavedRightTab::Directory,
            shown_md_tabs: vec![],
            group_layout: Some(SavedGroupLayout {
                groups: vec![SavedEditorGroup {
                    id: 1,
                    pane_indices: vec![0, 1],
                    active_pane_index: Some(0),
                    info_bar: None,
                }],
                layout: GroupNode::Leaf { group_id: 1 },
                focused_group_id: 1,
                next_group_id: 2,
                next_split_id: 1,
            }),
            nav_order: Vec::new(),
            window_nav_orders: Vec::new(),
            workspace_order: Vec::new(),
            session_sort: SessionSort::default(),
            workspace_sort: WorkspaceSort::default(),
        };
        let json = serde_json::to_string(&original).unwrap();
        let restored: AppSession = serde_json::from_str(&json).unwrap();
        assert!(restored.group_layout.is_some());
        let gl = restored.group_layout.unwrap();
        assert_eq!(gl.groups.len(), 1);
        assert_eq!(gl.groups[0].pane_indices, vec![0, 1]);
        assert_eq!(gl.focused_group_id, 1);
        assert_eq!(gl.next_group_id, 2);
        match &gl.layout {
            GroupNode::Leaf { group_id } => assert_eq!(*group_id, 1),
            _ => panic!("expected Leaf layout"),
        }
    }

    #[test]
    fn app_session_without_group_layout_defaults_none() {
        let json = r#"{"sessions":[],"panes":[]}"#;
        let s: AppSession = serde_json::from_str(json).unwrap();
        assert!(s.group_layout.is_none());
    }

    #[test]
    fn saved_group_layout_missing_next_split_id_defaults() {
        let json = r#"{"groups":[],"layout":{"Leaf":{"group_id":1}},"focused_group_id":1,"next_group_id":2}"#;
        let restored: SavedGroupLayout = serde_json::from_str(json).unwrap();
        assert_eq!(restored.next_split_id, 1);
    }

    #[test]
    fn saved_group_layout_single_group() {
        use crate::editor_group::GroupNode;
        let layout = SavedGroupLayout {
            groups: vec![SavedEditorGroup {
                id: 5,
                pane_indices: vec![0],
                active_pane_index: Some(0),
                info_bar: None,
            }],
            layout: GroupNode::Leaf { group_id: 5 },
            focused_group_id: 5,
            next_group_id: 6,
            next_split_id: 1,
        };
        let json = serde_json::to_string(&layout).unwrap();
        let restored: SavedGroupLayout = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.groups.len(), 1);
        assert_eq!(restored.groups[0].id, 5);
        assert_eq!(restored.focused_group_id, 5);
        match &restored.layout {
            GroupNode::Leaf { group_id } => assert_eq!(*group_id, 5),
            _ => panic!("expected Leaf"),
        }
    }

    #[test]
    fn test_load_recent_files_missing_file() {
        let result = load_recent_files_from_path(&std::path::PathBuf::from(
            "/nonexistent/recent_files.json",
        ));
        assert!(result.is_empty());
    }

    #[test]
    fn test_save_and_load_recent_files() {
        let dir = std::env::temp_dir().join(format!("ts_recent_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("recent_files.json");

        let files = vec![
            std::path::PathBuf::from("/foo/bar.rs"),
            std::path::PathBuf::from("/baz/qux.toml"),
        ];
        save_recent_files_to_path(&files, &path);

        let loaded = load_recent_files_from_path(&path);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0], std::path::PathBuf::from("/foo/bar.rs"));
        assert_eq!(loaded[1], std::path::PathBuf::from("/baz/qux.toml"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_push_recent_file_deduplicates() {
        let mut recents = vec![
            std::path::PathBuf::from("/a.rs"),
            std::path::PathBuf::from("/b.rs"),
            std::path::PathBuf::from("/c.rs"),
        ];
        push_recent_file(&mut recents, &std::path::PathBuf::from("/b.rs"));
        assert_eq!(recents[0], std::path::PathBuf::from("/b.rs"));
        assert_eq!(recents.len(), 3);
    }

    #[test]
    fn test_push_recent_file_caps_at_20() {
        let mut recents: Vec<std::path::PathBuf> = (0..20)
            .map(|i| std::path::PathBuf::from(format!("/file{}.rs", i)))
            .collect();
        push_recent_file(&mut recents, &std::path::PathBuf::from("/new.rs"));
        assert_eq!(recents.len(), 20);
        assert_eq!(recents[0], std::path::PathBuf::from("/new.rs"));
    }

    #[test]
    fn saved_group_layout_nested_split() {
        use crate::editor_group::GroupNode;
        use crate::pane_tree::SplitDir;
        let layout = SavedGroupLayout {
            groups: vec![
                SavedEditorGroup {
                    id: 1,
                    pane_indices: vec![0],
                    active_pane_index: Some(0),
                    info_bar: None,
                },
                SavedEditorGroup {
                    id: 2,
                    pane_indices: vec![1],
                    active_pane_index: Some(0),
                    info_bar: None,
                },
                SavedEditorGroup {
                    id: 3,
                    pane_indices: vec![2],
                    active_pane_index: Some(0),
                    info_bar: None,
                },
            ],
            layout: GroupNode::Split {
                split_id: 1,
                dir: SplitDir::Horizontal,
                ratio: 0.5,
                a: Box::new(GroupNode::Leaf { group_id: 1 }),
                b: Box::new(GroupNode::Split {
                    split_id: 2,
                    dir: SplitDir::Vertical,
                    ratio: 0.5,
                    a: Box::new(GroupNode::Leaf { group_id: 2 }),
                    b: Box::new(GroupNode::Leaf { group_id: 3 }),
                }),
            },
            focused_group_id: 2,
            next_group_id: 4,
            next_split_id: 3,
        };
        let json = serde_json::to_string(&layout).unwrap();
        let restored: SavedGroupLayout = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.groups.len(), 3);
        assert_eq!(restored.focused_group_id, 2);
        assert_eq!(restored.next_group_id, 4);
        assert_eq!(restored.next_split_id, 3);
        // Verify the nested structure by checking group IDs in the layout
        match &restored.layout {
            GroupNode::Split { a, b, .. } => {
                match a.as_ref() {
                    GroupNode::Leaf { group_id } => assert_eq!(*group_id, 1),
                    _ => panic!("expected Leaf for a"),
                }
                match b.as_ref() {
                    GroupNode::Split { a: ba, b: bb, .. } => {
                        match ba.as_ref() {
                            GroupNode::Leaf { group_id } => assert_eq!(*group_id, 2),
                            _ => panic!("expected Leaf for b.a"),
                        }
                        match bb.as_ref() {
                            GroupNode::Leaf { group_id } => assert_eq!(*group_id, 3),
                            _ => panic!("expected Leaf for b.b"),
                        }
                    }
                    _ => panic!("expected Split for b"),
                }
            }
            _ => panic!("expected Split root"),
        }
    }
}
