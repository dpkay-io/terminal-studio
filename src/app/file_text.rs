//! Reading a file tab's text in the background: when it is opened, and again
//! when another program changed the file. Every read goes through
//! [`App::read_file_pane`]; what it finds is applied on a later frame.

use std::path::Path;
use std::sync::Arc;

use super::pane::{FileEditorState, PaneContent};
use super::App;

/// What a background read found, for the tab that asked.
pub(super) struct FileRead {
    pane_id: u32,
    /// `FileEditorState::begin_read`'s number.
    read: u64,
    text: std::io::Result<String>,
}

pub(super) type FileReads = Arc<parking_lot::Mutex<Vec<FileRead>>>;

/// A file's bytes as the editor shows them: `�` for what isn't UTF-8.
pub(super) fn shown_text(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

pub(super) fn read_text(path: &Path) -> std::io::Result<String> {
    std::fs::read(path).map(shown_text)
}

impl App {
    /// Read a file tab's text on a thread of its own.
    pub(super) fn read_file_pane(&mut self, pane_id: u32, ctx: &egui::Context) {
        let Some(editor) = self.file_editor_mut(pane_id) else {
            return;
        };
        let read = editor.begin_read();
        let path = editor.path.clone();
        let reads = Arc::clone(&self.file_reads);
        let ctx = ctx.clone();
        crate::util::spawn_tracked(move || {
            let text = read_text(&path);
            reads.lock().push(FileRead {
                pane_id,
                read,
                text,
            });
            ctx.request_repaint();
        });
    }

    /// Give the tabs what their reads found.
    pub(super) fn apply_file_reads(&mut self) {
        let reads = std::mem::take(&mut *self.file_reads.lock());
        for found in reads {
            if let Some(editor) = self.file_editor_mut(found.pane_id) {
                editor.apply_read(found.read, found.text);
            }
        }
    }

    /// Read the files again that changed, or whose tab asked for it.
    pub(super) fn read_stale_files(&mut self, ctx: &egui::Context) {
        let stale: Vec<u32> = self
            .pane_state
            .panes
            .iter()
            .filter(|p| matches!(&p.content, PaneContent::FileEditor(editor) if editor.stale))
            .map(|p| p.id)
            .collect();
        for pane_id in stale {
            self.read_file_pane(pane_id, ctx);
        }
    }

    pub(super) fn file_editor_mut(&mut self, pane_id: u32) -> Option<&mut FileEditorState> {
        self.pane_state
            .panes
            .iter_mut()
            .find(|p| p.id == pane_id)
            .and_then(|p| match &mut p.content {
                PaneContent::FileEditor(editor) => Some(editor),
                _ => None,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn missing() -> std::io::Result<String> {
        Err(std::io::ErrorKind::NotFound.into())
    }

    fn opened(text: &str) -> FileEditorState {
        let mut editor = FileEditorState::opening("a.txt".into(), None);
        let read = editor.begin_read();
        editor.apply_read(read, Ok(text.into()));
        editor
    }

    #[test]
    fn bytes_that_are_not_utf8_are_shown_never_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, b"caf\xe9 text").unwrap();
        assert_eq!(read_text(&path).unwrap(), "caf\u{fffd} text");
        assert!(read_text(&dir.path().join("gone.txt")).is_err());
    }

    #[test]
    fn a_file_that_cannot_be_read_opens_empty() {
        let mut editor = FileEditorState::opening("a.txt".into(), None);
        let read = editor.begin_read();
        editor.apply_read(read, missing());
        assert!(!editor.loading && editor.content.is_empty());
        assert!(!editor.has_unsaved_changes());
    }

    #[test]
    fn a_failed_read_later_keeps_the_text() {
        let mut editor = opened("text");
        let read = editor.begin_read();
        editor.apply_read(read, missing());
        assert_eq!(editor.content, "text");
        assert!(!editor.save_error);
    }

    #[test]
    fn an_earlier_read_never_replaces_what_a_later_one_found() {
        let mut editor = opened("first");
        let early = editor.begin_read();
        let late = editor.begin_read();
        editor.apply_read(late, Ok("third".into()));
        editor.apply_read(early, Ok("second".into()));
        assert_eq!(editor.content, "third");
    }

    #[test]
    fn a_file_that_keeps_changing_is_shown_while_the_next_read_runs() {
        let mut editor = FileEditorState::opening("a.txt".into(), None);
        let first = editor.begin_read();
        let second = editor.begin_read();
        editor.apply_read(first, Ok("first".into()));
        assert!(!editor.loading);
        assert_eq!(editor.content, "first");
        editor.apply_read(second, missing());
        assert_eq!(editor.content, "first");
    }

    #[test]
    fn a_failed_read_waits_for_the_one_after_it() {
        let mut editor = FileEditorState::opening("a.txt".into(), None);
        let first = editor.begin_read();
        let second = editor.begin_read();
        editor.apply_read(first, missing());
        assert!(editor.loading);
        editor.apply_read(second, Ok("text".into()));
        assert!(!editor.loading);
        assert_eq!(editor.content, "text");
    }

    #[test]
    fn typing_after_asking_for_the_files_version_is_kept() {
        let mut editor = opened("text");
        editor.apply_edit("edited".into());
        editor.use_file_text();
        let read = editor.begin_read();
        editor.apply_edit("edited more".into());
        editor.apply_read(read, Ok("theirs".into()));
        assert_eq!(editor.content, "edited more");
        assert!(editor.has_unsaved_changes() && editor.unseen_file_text);
    }

    #[test]
    fn a_read_begun_before_a_save_never_replaces_what_was_saved() {
        let mut editor = opened("before");
        let read = editor.begin_read();
        editor.apply_edit("saved".into());
        editor.mark_saved();
        editor.apply_read(read, Ok("before".into()));
        assert_eq!(editor.content, "saved");
        assert!(!editor.has_unsaved_changes());
    }

    #[test]
    fn using_the_files_version_drops_the_edits_once_it_is_read() {
        let mut editor = opened("text");
        editor.apply_edit("edited".into());
        editor.use_file_text();
        assert!(editor.stale && editor.has_unsaved_changes());
        let read = editor.begin_read();
        editor.apply_read(read, Ok("theirs".into()));
        assert_eq!(editor.content, "theirs");
        assert!(!editor.has_unsaved_changes() && !editor.stale);
    }

    #[test]
    fn using_a_version_that_cannot_be_read_keeps_the_edits_unsaved() {
        let mut editor = opened("text");
        editor.apply_edit("edited".into());
        editor.use_file_text();
        let read = editor.begin_read();
        editor.apply_read(read, missing());
        assert_eq!(editor.content, "edited");
        assert!(editor.has_unsaved_changes() && editor.save_error);
        let read = editor.begin_read();
        editor.apply_read(read, Ok("theirs".into()));
        assert_eq!(editor.content, "edited", "asked once, not for good");
    }
}
