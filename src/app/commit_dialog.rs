//! What the commit dialog opens with. The dialog closes as soon as a commit
//! is asked for, and git may refuse it later (a hook, an unfinished merge).
//! Its message then waits in its repository: the dialog opens with it until
//! it is committed or emptied. Closing the dialog to go and fix what the hook
//! found keeps it.
//!
//! Git's reason and the Amend tick only come back while the last commit is
//! the one the refused commit was made on. Otherwise they are about another
//! commit, and Amend would rewrite one the message was never meant for.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::App;

/// A commit git refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FailedCommit {
    /// The repository's top folder.
    pub(super) folder: PathBuf,
    /// The repository's last commit at that time; `None` before its first.
    pub(super) head: Option<String>,
    pub(super) message: String,
    pub(super) amend: bool,
    /// What git said.
    pub(super) reason: String,
}

impl FailedCommit {
    /// It again with the text it was left with; `None` when that is empty:
    /// then it is given up.
    fn edited(mut self, message: &str) -> Option<Self> {
        self.message = message.trim().to_string();
        (!self.message.is_empty()).then_some(self)
    }
}

/// The refused commits of each repository, the latest last.
#[derive(Default)]
pub(super) struct FailedCommits(HashMap<PathBuf, Vec<FailedCommit>>);

impl FailedCommits {
    pub(super) fn keep(&mut self, failed: FailedCommit) {
        self.0
            .entry(failed.folder.clone())
            .or_default()
            .push(failed);
    }

    /// The latest one of this repository.
    fn take(&mut self, folder: &Path) -> Option<FailedCommit> {
        self.0.get_mut(folder)?.pop()
    }
}

impl App {
    /// Opens the commit dialog: empty, or with the message git refused last
    /// time in this repository.
    pub(super) fn open_commit_dialog(&mut self) {
        self.close_commit_dialog();
        self.show_commit_dialog = true;
        self.refused_commit = self
            .active_git_base()
            .and_then(|folder| self.failed_commits.take(&folder));
        if let Some(refused) = &self.refused_commit {
            self.commit_message.clone_from(&refused.message);
            self.workers.git_worker.enqueue_head(&refused.folder);
        }
    }

    /// Shows why the dialog's message was refused, and ticks Amend again,
    /// once the worker says the last commit is still the same.
    pub(super) fn show_refusals_that_stand(&mut self) {
        for (folder, head) in self.workers.git_worker.take_heads() {
            let stands = |refused: &&FailedCommit| refused.folder == folder && refused.head == head;
            if let Some(refused) = self.refused_commit.as_ref().filter(stands) {
                self.commit_amend = refused.amend;
                self.commit_error = Some(refused.reason.clone());
            }
        }
    }

    /// Commits what the dialog says in `cwd` and closes it.
    pub(super) fn commit_from_dialog(&mut self, cwd: &Path) {
        let message = self.commit_message.trim().to_string();
        self.workers
            .git_worker
            .enqueue_commit(cwd, message, self.commit_amend);
        // Refused again, it comes back from the worker.
        self.refused_commit = None;
        self.close_commit_dialog();
    }

    /// Closes the commit dialog and empties it. A refused message goes back
    /// to its repository as it was left.
    pub(super) fn close_commit_dialog(&mut self) {
        let left = self
            .refused_commit
            .take()
            .and_then(|refused| refused.edited(&self.commit_message));
        if let Some(left) = left {
            self.failed_commits.keep(left);
        }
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
            head: Some("1234567".into()),
            message: message.into(),
            amend: true,
            reason: "hook said no".into(),
        }
    }

    #[test]
    fn refused_messages_wait_in_their_own_repository() {
        let mut commits = FailedCommits::default();
        commits.keep(failed("/a", "first"));
        commits.keep(failed("/b", "other"));
        commits.keep(failed("/a", "second"));
        assert_eq!(commits.take(Path::new("/c")), None);
        assert_eq!(commits.take(Path::new("/a")), Some(failed("/a", "second")));
        assert_eq!(commits.take(Path::new("/a")), Some(failed("/a", "first")));
        assert_eq!(commits.take(Path::new("/a")), None);
        assert_eq!(commits.take(Path::new("/b")), Some(failed("/b", "other")));
    }

    #[test]
    fn a_refused_message_is_kept_as_it_was_left_and_given_up_when_emptied() {
        let left = failed("/a", "first").edited("first, reworded\n");
        assert_eq!(left, Some(failed("/a", "first, reworded")));
        assert_eq!(failed("/a", "first").edited(" \n"), None);
    }
}
