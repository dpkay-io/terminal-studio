//! The git panel's dialogs. Each belongs to the window it was opened in, and
//! acts in the folder that was active then: by the time it is answered the
//! terminal may be in another repository, and another window shows its own.

use std::path::{Path, PathBuf};

use super::commit_dialog::CommitDialog;
use super::App;

/// "Push commits to the remote branch?"
pub(super) struct PushDialog {
    pub(super) cwd: PathBuf,
    pub(super) force: bool,
}

/// A question about one file of a repository.
pub(super) struct FileQuestion {
    pub(super) cwd: PathBuf,
    /// As git names it: from the repository's top folder.
    pub(super) path: String,
}

impl FileQuestion {
    pub(super) fn new(cwd: &Path, path: String) -> Self {
        Self {
            cwd: cwd.to_path_buf(),
            path,
        }
    }
}

/// The dialogs open in one window.
#[derive(Default)]
pub(super) struct GitDialogs {
    pub(super) commit: Option<CommitDialog>,
    pub(super) push: Option<PushDialog>,
    pub(super) revert: Option<FileQuestion>,
    pub(super) delete: Option<FileQuestion>,
}

impl GitDialogs {
    pub(super) fn any_open(&self) -> bool {
        self.commit.is_some()
            || self.push.is_some()
            || self.revert.is_some()
            || self.delete.is_some()
    }
}

impl App {
    pub(super) fn open_push_dialog(&mut self, cwd: &Path) {
        self.push_error = None;
        self.git_dialogs.push = Some(PushDialog {
            cwd: cwd.to_path_buf(),
            force: false,
        });
    }

    /// Closes an extra window. A refused commit's message in its commit
    /// dialog is kept, as when only the dialog is closed.
    pub(super) fn remove_extra_window(&mut self, idx: usize) {
        let window = self.extra_windows.remove(idx);
        if let Some(dialog) = window.view.git_dialogs.commit {
            self.keep_refused(dialog);
        }
    }
}
