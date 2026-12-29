use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::sync::Arc;

use parking_lot::RwLock;

use super::conflict_pane::ConflictResolverState;
use super::diff_parser::DiffViewMode;
use super::git_file_diff::FileDiff;
use super::git_worker::GitWorker;
use crate::pty::ShellKind;
use crate::terminal::Session;

/// The terminal selection type (grid lines, kept across scrolling).
pub(super) use crate::terminal::selection::TermSelection;

#[derive(PartialEq, Clone, Debug)]
pub(super) enum RightTab {
    Directory,
    GitDiff,
    Markdown(PathBuf),
}

#[derive(Clone, Debug)]
pub(super) struct FileEditorState {
    pub(super) path: PathBuf,
    pub(super) content: String,
    pub(super) dirty: bool,
    pub(super) save_error: bool,
    pub(super) workspace_id: Option<u64>,
    pub(super) show_preview: bool,
    /// File was modified on disk; re-read needed before next render.
    pub(super) stale: bool,
    /// Content is being loaded from a background thread.
    pub(super) loading: bool,
    /// A brand-new buffer with no path yet; first save prompts for a filename.
    pub(super) untitled: bool,
    /// [`text_hash`] of the text the file holds: last read from it, last
    /// written to it, or empty for a new buffer. An edit that brings the
    /// buffer back to it (undo, retyping) leaves nothing unsaved. None until
    /// that text is known, and then any edit counts as unsaved.
    pub(super) saved_text_hash: Option<u64>,
    /// The file's text changed behind unsaved edits: the editor never showed
    /// the version `saved_text_hash` stands for (`features/editor/save.rs`).
    pub(super) unseen_file_text: bool,
    /// The user gave up the edits for the file's text (`use_file_text`).
    pub(super) drop_edits: bool,
    /// Number of the last background read begun.
    pub(super) last_read: u64,
    /// The reads up to this one no longer count: a later one, or a save, has
    /// already set what the file holds.
    pub(super) settled_read: u64,
    /// Goes up whenever `content` changes, so what was worked out from the
    /// text (find's matches) is told without reading it.
    pub(super) revision: u64,
}

/// Fingerprint of an editor's text, compared to tell whether the buffer
/// still matches its file. Computed once per edit, never per frame. Also kept
/// in the saved session: should Rust ever change the algorithm, edits
/// restored then are asked about once when they are saved (`features/editor/save.rs`).
pub(super) fn text_hash(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

impl FileEditorState {
    /// A tab on `path` whose text is about to be read.
    pub(super) fn opening(path: PathBuf, workspace_id: Option<u64>) -> Self {
        Self {
            path,
            content: String::new(),
            dirty: false,
            save_error: false,
            workspace_id,
            show_preview: false,
            stale: false,
            loading: true,
            untitled: false,
            saved_text_hash: None,
            unseen_file_text: false,
            drop_edits: false,
            last_read: 0,
            settled_read: 0,
            revision: 0,
        }
    }

    /// A new, empty buffer; `path` is only its name.
    pub(super) fn untitled(path: PathBuf, workspace_id: Option<u64>) -> Self {
        Self {
            loading: false,
            untitled: true,
            // A new buffer's "file" is empty.
            saved_text_hash: Some(text_hash("")),
            ..Self::opening(path, workspace_id)
        }
    }

    /// A Markdown file, which can show its preview.
    pub(super) fn is_markdown(&self) -> bool {
        crate::util::is_markdown_path(&self.path)
    }

    /// Edits that are not in any file yet: an edited file, or an untitled
    /// buffer someone typed into.
    pub(super) fn has_unsaved_changes(&self) -> bool {
        self.dirty
    }

    fn set_content(&mut self, text: String) {
        self.content = text;
        self.revision += 1;
    }

    /// Take text typed into the editor. It is unsaved unless it is exactly
    /// what the file already holds.
    pub(super) fn apply_edit(&mut self, text: String) {
        self.dirty = self.saved_text_hash != Some(text_hash(&text));
        self.unseen_file_text &= self.dirty;
        // Typed after asking for the file's text: not given up with the rest.
        self.drop_edits = false;
        self.set_content(text);
        self.save_error = false;
    }

    /// The file's text, read in the background. It replaces the buffer only
    /// when nothing in it is unsaved; either way it is what later edits are
    /// compared to.
    pub(super) fn apply_file_text(&mut self, text: String) {
        let file = Some(text_hash(&text));
        let changed = self.saved_text_hash != file;
        self.saved_text_hash = file;
        if !self.dirty {
            self.set_content(text);
        }
        self.dirty = self.saved_text_hash != Some(text_hash(&self.content));
        self.unseen_file_text = self.dirty && (self.unseen_file_text || changed);
        self.loading = false;
    }

    /// The buffer was just written to its file.
    pub(super) fn mark_saved(&mut self) {
        self.saved_text_hash = Some(text_hash(&self.content));
        self.unseen_file_text = false;
        self.drop_edits = false;
        self.settled_read = self.last_read;
        self.loading = false;
        self.dirty = false;
        self.save_error = false;
    }

    /// Give up the edits for the file's text, once that has been read.
    pub(super) fn use_file_text(&mut self) {
        self.drop_edits = true;
        self.stale = true;
    }

    /// The file is being read again. Returns this read's number.
    pub(super) fn begin_read(&mut self) -> u64 {
        self.stale = false;
        self.last_read += 1;
        self.last_read
    }

    /// What the background read `read` found. A file that can't be read
    /// opens empty; later on, the text shown stays, and so do edits that were
    /// to be given up for it.
    pub(super) fn apply_read(&mut self, read: u64, text: std::io::Result<String>) {
        if read <= self.settled_read {
            return;
        }
        match text {
            Ok(text) => {
                self.settled_read = read;
                if std::mem::take(&mut self.drop_edits) {
                    self.dirty = false;
                    self.save_error = false;
                }
                self.apply_file_text(text);
            }
            Err(e) => {
                log::warn!("Could not read {}: {e}", self.path.display());
                if read < self.last_read {
                    return; // the one after it is still to come
                }
                if self.loading {
                    self.apply_file_text(String::new());
                }
                self.save_error |= std::mem::take(&mut self.drop_edits);
            }
        }
    }

    /// Write the buffer to its file, whatever that holds (`features/editor/save.rs` looks
    /// first). An untitled buffer has none and needs a Save As instead, so it
    /// is left alone and reported as not saved.
    pub(super) fn write_to_disk(&mut self) -> bool {
        if self.untitled {
            return false;
        }
        match std::fs::write(&self.path, &self.content) {
            Ok(()) => {
                self.mark_saved();
                true
            }
            Err(e) => {
                log::error!("Failed to save {}: {e}", self.path.display());
                self.save_error = true;
                false
            }
        }
    }
}

#[derive(Debug)]
pub(super) struct FileDiffState {
    pub(super) path: PathBuf,
    /// None until it was read.
    pub(super) diff: Option<FileDiff>,
    /// The file may have changed since: it is read again once it is on screen.
    pub(super) to_read: bool,
    /// Brings the diff that is being read; one at a time, so that no answer
    /// is about another diff than the one shown.
    reading: Option<mpsc::Receiver<Option<FileDiff>>>,
    pub(super) diff_mode: DiffViewMode,
    pub(super) current_hunk: usize,
    pub(super) workspace_id: Option<u64>,
    /// When true, scroll to the first hunk on next render then clear.
    pub(super) scroll_to_first_hunk: bool,
}

impl FileDiffState {
    pub(super) fn loading(
        path: PathBuf,
        diff_mode: DiffViewMode,
        workspace_id: Option<u64>,
    ) -> Self {
        Self {
            path,
            diff: None,
            to_read: true,
            reading: None,
            diff_mode,
            current_hunk: 0,
            workspace_id,
            scroll_to_first_hunk: false,
        }
    }

    pub(super) fn wants_to_be_read(&self) -> bool {
        self.to_read && self.reading.is_none()
    }

    #[cfg(feature = "testkit")]
    pub(super) fn is_being_read(&self) -> bool {
        self.reading.is_some()
    }

    pub(super) fn read_by(&mut self, worker: &GitWorker) {
        self.to_read = false;
        let shown = self.diff.as_ref().map(|diff| diff.fingerprint);
        self.reading = Some(worker.diff(&self.path, shown));
    }

    /// Shows the diff that was asked for, once it is there.
    pub(super) fn take_answer(&mut self) {
        let Some(answer) = self.reading.as_ref().map(mpsc::Receiver::try_recv) else {
            return;
        };
        match answer {
            Err(mpsc::TryRecvError::Empty) => return,
            Ok(Some(diff)) => self.show(diff),
            // As it was, or its reader failed.
            Ok(None) | Err(mpsc::TryRecvError::Disconnected) => {}
        }
        self.reading = None;
    }

    /// Shows what the file's changes are now: the first of them at first,
    /// later on what was in view.
    fn show(&mut self, diff: FileDiff) {
        let last_hunk = diff.hunks.len().saturating_sub(1);
        self.current_hunk = self.current_hunk.min(last_hunk);
        self.scroll_to_first_hunk |= self.diff.is_none() && !diff.hunks.is_empty();
        self.diff = Some(diff);
    }
}

#[derive(Clone, Debug)]
pub(super) struct NoteEditorState {
    pub(super) workspace_id: Option<u64>,
    /// Showing the Markdown preview instead of the text box.
    pub(super) show_preview: bool,
}

#[derive(Debug)]
pub(super) enum PaneContent {
    Terminal(u32),
    DeferredTerminal {
        cwd: Option<PathBuf>,
        pending_command: Option<String>,
        saved_title: Option<String>,
        /// `saved_title` is a name the user gave the session.
        title_pinned: bool,
        scrollback_file: Option<String>,
    },
    FileEditor(FileEditorState),
    FileDiff(FileDiffState),
    NoteEditor(NoteEditorState),
    ConflictResolver(ConflictResolverState),
}

pub(super) struct PaneEntry {
    pub(super) id: u32,
    pub(super) content: PaneContent,
    pub(super) manual_width: Option<f32>,
    pub(super) last_size: (u16, u16),
    pub(super) labels: Vec<u32>,
    pub(super) last_active_at: u64,
    /// Workspace this pane was created in. Persists across CWD changes so
    /// close-all and filtering stay reliable when the shell navigates away.
    pub(super) workspace_id: Option<u64>,
}

pub(super) struct SessionEntry {
    pub(super) id: u32,
    pub(super) session: Arc<RwLock<Session>>,
    pub(super) pty_tx: mpsc::SyncSender<Vec<u8>>,
    pub(super) master: Box<dyn portable_pty::MasterPty + Send>,
    pub(super) shell_pid: u32,
    pub(super) alive: Arc<AtomicBool>,
    pub(super) is_active: Arc<AtomicBool>,
    pub(super) pending_command: Option<String>,
    pub(super) shell: ShellKind,
    pub(super) restore_scroll_lines: Option<usize>,
    pub(super) restore_scroll_ready: bool,
    pub(super) restore_title: Option<String>,
    pub(super) claude_session_id: Option<String>,
    /// Ends the shell when this entry is dropped (tab closed).
    pub(super) hangup: crate::pty::hangup::ShellHangup,
    /// What the terminal showed when last drawn, painted when a frame can't
    /// get the session lock in time.
    pub(super) render_snapshot:
        parking_lot::Mutex<crate::renderer::terminal_pass::TerminalSnapshot>,
    /// Keeps the scrollback saver tracking this session until the entry goes.
    pub(super) _scrollback_tracking: super::scrollback_saver::SaverTracking,
}

/// Every way a session leaves the app (closing its tab, Close All, deleting
/// its workspace, quitting) drops its entry, so this is the one place that
/// ends the shell. A shell that already exited is left alone.
impl Drop for SessionEntry {
    fn drop(&mut self) {
        #[cfg(feature = "testkit")]
        super::testkit::terminal_closes(self.id);
        self.hangup.hang_up();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor(path: PathBuf, untitled: bool) -> FileEditorState {
        FileEditorState {
            content: "edited".into(),
            dirty: true,
            loading: false,
            untitled,
            ..FileEditorState::opening(path, None)
        }
    }

    #[test]
    fn saving_a_file_writes_it_and_clears_unsaved() {
        let dir = std::env::temp_dir().join(format!("ts_pane_save_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.txt");
        let mut ed = editor(path.clone(), false);
        assert!(ed.has_unsaved_changes());
        assert!(ed.write_to_disk());
        assert!(!ed.has_unsaved_changes() && !ed.save_error);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "edited");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_revision_goes_up_with_every_change_of_the_text() {
        let mut ed = FileEditorState::opening(PathBuf::from("a.txt"), None);
        ed.apply_file_text("on disk".into());
        let loaded = ed.revision;
        ed.apply_edit("typed".into());
        let typed = ed.revision;
        assert!(typed > loaded && loaded > 0);
        // Unsaved edits stay when the file changes: the text shown did not.
        ed.apply_file_text("theirs".into());
        assert_eq!(ed.revision, typed);
    }

    #[test]
    fn undoing_back_to_the_saved_text_leaves_nothing_unsaved() {
        let mut ed = editor(PathBuf::from("a.txt"), false);
        ed.dirty = false;
        ed.loading = true;
        ed.apply_file_text("on disk".into());
        assert!(!ed.has_unsaved_changes() && !ed.loading);
        assert_eq!(ed.content, "on disk");
        ed.apply_edit("on disk!".into());
        assert!(ed.has_unsaved_changes());
        ed.apply_edit("on disk".into());
        assert!(!ed.has_unsaved_changes(), "back to the file's text");
    }

    #[test]
    fn text_typed_before_the_file_loads_is_kept_and_compared_to_it() {
        let mut ed = editor(PathBuf::from("a.txt"), false);
        ed.apply_edit("typed".into());
        assert!(ed.has_unsaved_changes(), "the file's text is not known yet");
        ed.apply_file_text("on disk".into());
        assert_eq!(ed.content, "typed", "unsaved typing is never replaced");
        assert!(ed.has_unsaved_changes());
        ed.apply_edit("on disk".into());
        assert!(!ed.has_unsaved_changes());
    }

    #[test]
    fn after_a_save_the_saved_text_is_the_new_baseline() {
        let dir = std::env::temp_dir().join(format!("ts_pane_baseline_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut ed = editor(dir.join("b.txt"), false);
        assert!(ed.write_to_disk());
        ed.apply_edit("edited more".into());
        assert!(ed.has_unsaved_changes());
        ed.apply_edit("edited".into());
        assert!(!ed.has_unsaved_changes(), "matches what was saved");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_new_buffer_emptied_again_has_nothing_unsaved() {
        let mut ed = editor(PathBuf::from("Untitled-1"), true);
        ed.dirty = false;
        ed.saved_text_hash = Some(text_hash(""));
        ed.apply_edit("x".into());
        assert!(ed.has_unsaved_changes());
        ed.apply_edit(String::new());
        assert!(!ed.has_unsaved_changes());
    }

    #[test]
    fn an_untitled_buffer_is_never_written_to_its_name() {
        let mut ed = editor(PathBuf::from("Untitled-1"), true);
        assert!(!ed.write_to_disk(), "needs Save As, not a write");
        assert!(ed.has_unsaved_changes(), "the edits are still unsaved");
        assert!(!PathBuf::from("Untitled-1").exists());
    }

    #[test]
    fn a_failed_save_keeps_the_edits_and_flags_the_error() {
        let mut ed = editor(PathBuf::from("/nonexistent-dir-ts/a.txt"), false);
        assert!(!ed.write_to_disk());
        assert!(ed.has_unsaved_changes() && ed.save_error);
    }

    #[test]
    fn test_file_editor_state_clone() {
        let state = FileEditorState {
            content: "fn main() {}".to_string(),
            dirty: true,
            loading: false,
            ..FileEditorState::opening(PathBuf::from("/tmp/test.rs"), Some(42))
        };
        let cloned = state.clone();
        assert_eq!(cloned.path, state.path);
        assert_eq!(cloned.content, state.content);
        assert_eq!(cloned.dirty, state.dirty);
        assert_eq!(cloned.save_error, state.save_error);
        assert_eq!(cloned.workspace_id, state.workspace_id);
        assert_eq!(cloned.show_preview, state.show_preview);
        assert_eq!(cloned.stale, state.stale);
        assert_eq!(cloned.loading, state.loading);
        assert_eq!(cloned.untitled, state.untitled);
    }

    #[test]
    fn test_pane_content_variants() {
        // Verify each variant can be constructed and supports Debug
        let terminal = PaneContent::Terminal(1);
        let deferred = PaneContent::DeferredTerminal {
            cwd: Some(PathBuf::from("/home")),
            pending_command: Some("ls".to_string()),
            saved_title: None,
            title_pinned: false,
            scrollback_file: None,
        };
        let editor = PaneContent::FileEditor(FileEditorState {
            loading: false,
            ..FileEditorState::opening(PathBuf::from("test.txt"), None)
        });
        let diff = PaneContent::FileDiff(FileDiffState::loading(
            PathBuf::from("file.rs"),
            DiffViewMode::Inline,
            None,
        ));
        let note = PaneContent::NoteEditor(NoteEditorState {
            workspace_id: Some(99),
            show_preview: false,
        });
        let conflict = PaneContent::ConflictResolver(ConflictResolverState::showing(
            PathBuf::from("conflict.rs"),
            "",
            crate::app::conflict_parser::MARKER_LEN,
        ));

        // All variants implement Debug
        assert!(!format!("{:?}", terminal).is_empty());
        assert!(!format!("{:?}", deferred).is_empty());
        assert!(!format!("{:?}", editor).is_empty());
        assert!(!format!("{:?}", diff).is_empty());
        assert!(!format!("{:?}", note).is_empty());
        assert!(!format!("{:?}", conflict).is_empty());
    }

    #[test]
    fn test_right_tab_eq() {
        assert_eq!(RightTab::Directory, RightTab::Directory);
        assert_eq!(RightTab::GitDiff, RightTab::GitDiff);
        assert_eq!(
            RightTab::Markdown(PathBuf::from("README.md")),
            RightTab::Markdown(PathBuf::from("README.md"))
        );
    }

    #[test]
    fn test_right_tab_ne() {
        assert_ne!(RightTab::Directory, RightTab::GitDiff);
        assert_ne!(
            RightTab::Markdown(PathBuf::from("a.md")),
            RightTab::Markdown(PathBuf::from("b.md"))
        );
        assert_ne!(
            RightTab::Directory,
            RightTab::Markdown(PathBuf::from("x.md"))
        );
    }

    /// A file that changes while it is read is read once more after that, and
    /// what is shown in the end is what it holds.
    #[test]
    fn a_diff_is_read_once_at_a_time_and_ends_up_to_date() {
        use crate::app::git_test_repo::TestRepo;
        let repo = TestRepo::with(&[("a.txt", "a\n")]);
        let worker = GitWorker::spawn(egui::Context::default());
        let mut state =
            FileDiffState::loading(repo.root().join("a.txt"), DiffViewMode::Inline, None);
        for text in ["b\n", "a\n", "b\n"] {
            repo.write("a.txt", text);
            state.to_read = true;
            state.read_by(&worker);
            state.to_read = true;
            assert!(!state.wants_to_be_read(), "one is under way");
            let start = std::time::Instant::now();
            while state.reading.is_some() {
                assert!(start.elapsed().as_secs() < 10, "it takes too long");
                state.take_answer();
                std::thread::yield_now();
            }
            assert!(state.wants_to_be_read());
            assert_eq!(state.diff.as_ref().unwrap().new_content, text);
        }
        // A reader that failed holds nothing up.
        state.reading = Some(mpsc::channel().1);
        state.take_answer();
        assert!(state.wants_to_be_read() && state.diff.is_some());
    }

    /// The bug: a diff kept what the file held when it was opened.
    #[test]
    fn a_diff_read_again_shows_the_file_as_it_is_and_keeps_its_place() {
        use crate::app::git_test_repo::TestRepo;
        let before = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
        let repo = TestRepo::with(&[("a.txt", before)]);
        let file = repo.root().join("a.txt");
        let mut state = FileDiffState::loading(file.clone(), DiffViewMode::Inline, None);
        repo.write("a.txt", "one\n2\n3\n4\n5\n6\n7\n8\nnine\n");
        state.show(FileDiff::read(&file, None).unwrap());
        assert_eq!(state.diff.as_ref().unwrap().hunks.len(), 2);
        assert!(std::mem::take(&mut state.scroll_to_first_hunk));

        state.current_hunk = 1;
        repo.write("a.txt", "one\n2\n3\n4\n5\n6\n7\n8\n9\n");
        state.show(FileDiff::read(&file, None).unwrap());
        assert_eq!(state.diff.as_ref().unwrap().hunks.len(), 1);
        assert_eq!(state.current_hunk, 0, "the last one there is");
        assert!(!state.scroll_to_first_hunk, "what was in view stays");
    }
}
