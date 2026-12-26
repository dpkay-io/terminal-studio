//! The git panel's dialogs. Each belongs to the window it was opened in, and
//! acts in the folder that was active then: by the time it is answered the
//! terminal may be in another repository, and another window shows its own.

use super::commit_dialog::CommitDialog;
use super::git_worker::GitPlace;
use super::multi_window::ExtraWindow;
use super::App;

/// "Push commits to the remote branch?"
pub(super) struct PushDialog {
    pub(super) place: GitPlace,
    pub(super) force: bool,
}

/// "Discard all changes to this file?"
pub(super) struct RevertQuestion {
    pub(super) file: FileQuestion,
    /// The staged ones too.
    pub(super) staged: bool,
}

/// A question about one file of a repository.
pub(super) struct FileQuestion {
    pub(super) place: GitPlace,
    /// As git names it: from the repository's top folder.
    pub(super) path: String,
}

/// The dialogs open in one window.
#[derive(Default)]
pub(super) struct GitDialogs {
    pub(super) commit: Option<CommitDialog>,
    pub(super) push: Option<PushDialog>,
    pub(super) revert: Option<RevertQuestion>,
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
    pub(super) fn open_push_dialog(&mut self, place: GitPlace) {
        self.git_problems.remove(&place.root);
        self.git_dialogs.push = Some(PushDialog {
            place,
            force: false,
        });
    }

    /// Of a window just closed: a refused commit's message in its commit
    /// dialog is kept, as when only the dialog is closed.
    pub(super) fn keep_refused_commit_of(&mut self, window: ExtraWindow) {
        if let Some(dialog) = window.view.git_dialogs.commit {
            self.keep_refused(dialog);
        }
    }
}
