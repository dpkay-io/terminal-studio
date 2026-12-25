//! What the commit dialog opens with. The dialog closes as soon as a commit
//! is asked for, and git may refuse it later (a hook, an unfinished merge):
//! the message is kept for its repository, and the next time the dialog
//! opens there it has the message again, and git's reason.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::App;

/// A commit git refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FailedCommit {
    /// The repository's top folder.
    pub(super) folder: PathBuf,
    pub(super) message: String,
    pub(super) amend: bool,
    /// What git said.
    pub(super) reason: String,
}

/// The last refused commit of each repository, until its dialog opens again.
#[derive(Default)]
pub(super) struct FailedCommits(HashMap<PathBuf, FailedCommit>);

impl FailedCommits {
    pub(super) fn keep(&mut self, failed: FailedCommit) {
        self.0.insert(failed.folder.clone(), failed);
    }

    fn take(&mut self, folder: &Path) -> Option<FailedCommit> {
        self.0.remove(folder)
    }
}

impl App {
    /// Opens the commit dialog: empty, or with the message git refused last
    /// time in this repository.
    pub(super) fn open_commit_dialog(&mut self) {
        let failed = self
            .active_git_base()
            .and_then(|folder| self.failed_commits.take(&folder));
        self.close_commit_dialog();
        self.show_commit_dialog = true;
        if let Some(failed) = failed {
            self.commit_message = failed.message;
            self.commit_amend = failed.amend;
            self.commit_error = Some(failed.reason);
        }
    }

    /// Closes the commit dialog and empties it.
    pub(super) fn close_commit_dialog(&mut self) {
        self.show_commit_dialog = false;
        self.commit_message.clear();
        self.commit_amend = false;
        self.commit_error = None;
        self.commit_dialog_focus_requested = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed(folder: &str, message: &str) -> FailedCommit {
        FailedCommit {
            folder: PathBuf::from(folder),
            message: message.into(),
            amend: false,
            reason: "hook said no".into(),
        }
    }

    #[test]
    fn a_refused_message_waits_in_its_own_repository() {
        let mut commits = FailedCommits::default();
        commits.keep(failed("/a", "first"));
        commits.keep(failed("/b", "other"));
        commits.keep(failed("/a", "second"));
        assert_eq!(commits.take(Path::new("/c")), None);
        assert_eq!(commits.take(Path::new("/a")), Some(failed("/a", "second")));
        assert_eq!(commits.take(Path::new("/a")), None, "given back once");
        assert_eq!(commits.take(Path::new("/b")), Some(failed("/b", "other")));
    }
}
