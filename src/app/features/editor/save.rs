//! Asks before a save would destroy text the editor never showed.
//!
//! Saving writes the whole buffer over the file. That loses something when
//! the file is no longer the version the edits were made to (another program
//! changed it, or its text came in after typing had begun), when it isn't
//! UTF-8 text (the editor shows `�` for what it can't read and would write
//! that), and when what it holds can't be read at all. Every save of a tab to
//! its own file goes through [`App::save_file_pane`], which looks at the file
//! first and otherwise leaves the save to the "Replace?" dialog
//! (`ui/replace_file_dialog.rs`). Save As is asked about by the system's
//! file picker.

use std::path::Path;

use crate::app::close_guard::TabClose;
use crate::app::file_text::shown_text;
use crate::app::pane::{text_hash, FileEditorState};
use crate::app::App;

/// Why saving would destroy something in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum Replaces {
    /// The file is not the version these edits were made to.
    AnotherVersion,
    /// The version these edits were made to, with bytes that are not text
    /// the editor can show.
    NotUtf8,
    /// There is a file, but what it holds can't be read.
    Unreadable,
}

/// A save waiting for the user's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) struct PendingReplace {
    pub(in crate::app) pane_id: u32,
    pub(in crate::app) replaces: Replaces,
    /// The tab was being closed: close it once saved.
    pub(in crate::app) then_close: Option<TabClose>,
}

/// What a tab's file holds when it is about to be saved.
enum FileNow {
    /// Nothing a save could destroy: no file, or no file at all but a folder,
    /// where the write fails and says so.
    Nothing,
    Unreadable,
    Holds(Vec<u8>),
}

impl FileNow {
    fn at(path: &Path) -> Self {
        match std::fs::read(path) {
            Ok(bytes) => Self::Holds(bytes),
            Err(_) if path.is_file() => Self::Unreadable,
            Err(_) => Self::Nothing,
        }
    }
}

/// How a save went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Save {
    Written,
    /// The write failed; the tab keeps its edits and shows the error.
    Failed,
    /// Nothing of the user's to save and the file has changed: the tab shows
    /// the file as it is now instead.
    ReadAgain,
    Asks(Replaces),
}

impl FileEditorState {
    /// What saving over `file` would destroy.
    fn replaces(&self, file: FileNow) -> Option<Replaces> {
        let bytes = match file {
            FileNow::Nothing => return None,
            FileNow::Unreadable => return Some(Replaces::Unreadable),
            FileNow::Holds(bytes) => bytes,
        };
        let is_utf8 = std::str::from_utf8(&bytes).is_ok();
        let text = shown_text(bytes);
        let known = !self.unseen_file_text && self.saved_text_hash == Some(text_hash(&text));
        if !known && text != self.content {
            Some(Replaces::AnotherVersion)
        } else {
            (!is_utf8).then_some(Replaces::NotUtf8)
        }
    }

    /// Save to the tab's file, unless that would destroy something.
    fn save(&mut self) -> Save {
        match self.replaces(FileNow::at(&self.path)) {
            Some(replaces) if self.has_unsaved_changes() => Save::Asks(replaces),
            Some(_) => {
                self.stale = true;
                Save::ReadAgain
            }
            None if self.write_to_disk() => Save::Written,
            None => Save::Failed,
        }
    }
}

impl App {
    /// Save a file tab, first asking when that would destroy text the editor
    /// never showed. `then_close`: the tab was being closed.
    pub(in crate::app) fn save_file_pane(&mut self, pane_id: u32, then_close: Option<TabClose>) {
        let Some(save) = self.file_editor_mut(pane_id).map(FileEditorState::save) else {
            return;
        };
        match save {
            Save::Written => self.close_saved(pane_id, then_close),
            Save::Asks(replaces) => {
                self.pending_replace = Some(PendingReplace {
                    pane_id,
                    replaces,
                    then_close,
                });
            }
            Save::Failed | Save::ReadAgain => {}
        }
    }

    /// Whether a save of this tab waits for an answer; it closes the tab too
    /// then.
    pub(in crate::app) fn close_once_replaced(&mut self, pane_id: u32, via: TabClose) -> bool {
        let waiting = self.pending_replace.as_mut();
        let Some(replace) = waiting.filter(|replace| replace.pane_id == pane_id) else {
            return false;
        };
        replace.then_close = Some(via);
        true
    }

    /// Write a file tab over its file, whatever that holds. A failed save
    /// keeps the tab open with its edits; the editor shows the error.
    pub(in crate::app) fn replace_file_of_pane(
        &mut self,
        pane_id: u32,
        then_close: Option<TabClose>,
    ) {
        let written = self
            .file_editor_mut(pane_id)
            .is_some_and(FileEditorState::write_to_disk);
        if written {
            self.close_saved(pane_id, then_close);
        }
    }

    fn close_saved(&mut self, pane_id: u32, then_close: Option<TabClose>) {
        if let Some(via) = then_close {
            self.close_tab_now(pane_id, via);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOADED: &str = "as loaded\n";
    const EDITED: &str = "as edited\n";
    const THEIRS: &str = "by someone else\n";

    /// A file on disk and its tab, opened and then edited.
    struct Tab {
        _dir: tempfile::TempDir,
        editor: FileEditorState,
    }

    impl Tab {
        fn opened(bytes: &[u8]) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("a.txt");
            std::fs::write(&path, bytes).unwrap();
            let mut editor = FileEditorState::opening(path, None);
            editor.apply_file_text(shown_text(bytes.to_vec()));
            Self { _dir: dir, editor }
        }

        fn edited() -> Self {
            let mut tab = Self::opened(LOADED.as_bytes());
            tab.editor.apply_edit(EDITED.into());
            tab
        }

        fn change_file(&self, bytes: &[u8]) {
            std::fs::write(&self.editor.path, bytes).unwrap();
        }

        fn file(&self) -> Vec<u8> {
            std::fs::read(&self.editor.path).unwrap()
        }

        /// Saving asks for this reason and leaves file and edits alone.
        #[track_caller]
        fn asks(&mut self, replaces: Replaces) {
            let (file, text) = (self.file(), self.editor.content.clone());
            assert_eq!(self.editor.save(), Save::Asks(replaces));
            assert_eq!(self.file(), file);
            assert_eq!(self.editor.content, text);
            assert!(self.editor.has_unsaved_changes());
        }

        #[track_caller]
        fn saves(&mut self) {
            assert_eq!(self.editor.save(), Save::Written);
            assert_eq!(self.file(), self.editor.content.as_bytes());
            assert!(!self.editor.has_unsaved_changes());
        }
    }

    #[test]
    fn a_file_nobody_else_changed_is_saved_without_asking() {
        let mut tab = Tab::edited();
        tab.saves();
        tab.editor.apply_edit("more\n".into());
        tab.saves();
    }

    #[test]
    fn a_missing_file_is_written_without_asking() {
        let mut tab = Tab::edited();
        std::fs::remove_file(&tab.editor.path).unwrap();
        tab.saves();
    }

    #[test]
    fn a_change_by_another_program_is_asked_about() {
        let mut tab = Tab::edited();
        tab.change_file(THEIRS.as_bytes());
        tab.asks(Replaces::AnotherVersion);
    }

    #[test]
    fn the_same_change_made_elsewhere_loses_nothing() {
        let mut tab = Tab::edited();
        tab.change_file(EDITED.as_bytes());
        tab.saves();
    }

    #[test]
    fn a_change_read_while_editing_is_still_asked_about() {
        let mut tab = Tab::edited();
        tab.change_file(THEIRS.as_bytes());
        tab.editor.apply_file_text(THEIRS.into());
        assert_eq!(tab.editor.content, EDITED);
        tab.asks(Replaces::AnotherVersion);
    }

    #[test]
    fn text_typed_before_the_file_loaded_never_replaces_it_unasked() {
        let mut tab = Tab::opened(LOADED.as_bytes());
        tab.editor = FileEditorState::opening(tab.editor.path.clone(), None);
        tab.editor.apply_edit("typed".into());
        tab.asks(Replaces::AnotherVersion);
        tab.editor.apply_file_text(LOADED.into());
        tab.asks(Replaces::AnotherVersion);
    }

    #[test]
    fn editing_back_to_the_files_text_is_seeing_it() {
        let mut tab = Tab::edited();
        tab.change_file(THEIRS.as_bytes());
        tab.editor.apply_file_text(THEIRS.into());
        tab.editor.apply_edit(THEIRS.into());
        tab.editor.apply_edit("and more\n".into());
        tab.saves();
    }

    #[test]
    fn a_tab_without_edits_never_writes_over_a_change() {
        let mut tab = Tab::opened(LOADED.as_bytes());
        tab.change_file(THEIRS.as_bytes());
        assert_eq!(tab.editor.save(), Save::ReadAgain);
        assert!(tab.editor.stale);
        assert_eq!(tab.file(), THEIRS.as_bytes());
    }

    #[test]
    fn a_file_that_is_not_utf8_is_asked_about_and_left_alone_without_edits() {
        let bytes = b"caf\xe9\n";
        let mut tab = Tab::opened(bytes);
        assert_eq!(tab.editor.save(), Save::ReadAgain);
        assert_eq!(tab.file(), bytes);
        tab.editor.apply_edit("caf\u{fffd}!\n".into());
        tab.asks(Replaces::NotUtf8);
    }

    #[test]
    fn another_version_that_is_not_utf8_is_asked_about_as_another_version() {
        let mut tab = Tab::edited();
        tab.change_file(b"by someone \xe9lse\n");
        tab.asks(Replaces::AnotherVersion);
    }

    #[test]
    fn what_cannot_be_read_is_asked_about_and_a_folder_fails_to_save() {
        let mut tab = Tab::edited();
        assert_eq!(
            tab.editor.replaces(FileNow::Unreadable),
            Some(Replaces::Unreadable)
        );
        std::fs::remove_file(&tab.editor.path).unwrap();
        std::fs::create_dir(&tab.editor.path).unwrap();
        assert_eq!(tab.editor.save(), Save::Failed);
        assert!(tab.editor.has_unsaved_changes() && tab.editor.save_error);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_may_be_written_but_not_read_counts_as_unreadable() {
        use std::os::unix::fs::PermissionsExt;
        let tab = Tab::edited();
        let path = &tab.editor.path;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o200)).unwrap();
        // Root reads it all the same.
        if std::fs::read(path).is_err() {
            assert!(matches!(FileNow::at(path), FileNow::Unreadable));
        }
    }

    #[test]
    fn replacing_another_version_makes_the_tabs_text_the_known_one() {
        let mut tab = Tab::edited();
        tab.change_file(THEIRS.as_bytes());
        tab.editor.apply_file_text(THEIRS.into());
        assert!(tab.editor.write_to_disk());
        tab.editor.apply_edit("again\n".into());
        tab.saves();
    }

    #[test]
    fn edits_kept_over_a_restart_are_checked_against_the_version_they_began_from() {
        use crate::app::persistence::SavedFileEditor;
        let restart = |tab: &mut Tab| {
            let json = serde_json::to_string(&SavedFileEditor::from(&tab.editor)).unwrap();
            let saved: SavedFileEditor = serde_json::from_str(&json).unwrap();
            tab.editor = FileEditorState::from(&saved);
            assert!(tab.editor.stale, "read again");
        };
        let mut tab = Tab::edited();
        restart(&mut tab);
        tab.editor.apply_file_text(LOADED.into());
        tab.saves();

        let mut tab = Tab::edited();
        restart(&mut tab);
        tab.change_file(THEIRS.as_bytes());
        tab.editor.apply_file_text(THEIRS.into());
        restart(&mut tab);
        tab.editor.apply_file_text(THEIRS.into());
        tab.asks(Replaces::AnotherVersion);
    }
}
