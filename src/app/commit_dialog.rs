//! The commit dialog's contents. The dialog closes as soon as a commit is
//! asked for, and git may refuse it later (a hook, an unfinished merge). Its
//! message then waits in its repository: the dialog opens with it until it is
//! committed or emptied, as long as the app runs. Closing the dialog to go
//! and fix what the hook found keeps it.
//!
//! Git's reason and the Amend tick only come back while the last commit is
//! the one the refused commit was made on. Otherwise they are about another
//! commit, and Amend would rewrite one the message was never meant for. For
//! the same reason an amend waits until the dialog knows the last commit, and
//! the worker refuses it when that is no longer the last one.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use super::App;

/// Why the worker did not amend a commit the dialog never saw.
pub(super) const NOT_THE_LAST_ANY_MORE: &str =
    "Not amended: another commit was made since. Tick Amend again to change that one.";

/// Why the worker did not amend when it knew of no commit.
pub(super) const NOTHING_TO_AMEND: &str =
    "Not amended: there is no commit yet, or git's answer could not be read.";

/// The last commit of a repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LastCommit {
    pub(super) id: String,
    pub(super) message: String,
}

/// Whether a commit replaces the last one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Amend {
    No,
    /// This one, if it still is the last. `None`: none was found, and none is
    /// amended.
    Only(Option<String>),
}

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

/// An open commit dialog.
pub(super) struct CommitDialog {
    /// The folder it commits in, wherever the terminal is by now.
    pub(super) cwd: PathBuf,
    pub(super) message: String,
    pub(super) amend: bool,
    pub(super) focus_requested: bool,
    /// The user ticked or unticked Amend: that stands.
    amend_chosen: bool,
    /// Amend was ticked before the last commit's message was known.
    message_awaited: bool,
    /// Where the worker says what the last commit is.
    answer: Receiver<Option<LastCommit>>,
    /// That commit once it has; `Some(None)`: there is none.
    last: Option<Option<LastCommit>>,
    /// The refused commit whose message this is.
    refused: Option<FailedCommit>,
}

impl CommitDialog {
    fn new(
        cwd: PathBuf,
        refused: Option<FailedCommit>,
        answer: Receiver<Option<LastCommit>>,
    ) -> Self {
        Self {
            cwd,
            answer,
            message: refused
                .as_ref()
                .map(|refused| refused.message.clone())
                .unwrap_or_default(),
            amend: false,
            focus_requested: false,
            amend_chosen: false,
            message_awaited: false,
            last: None,
            refused,
        }
    }

    /// The refused commit, if it was made on what is still the last commit.
    fn standing(&self) -> Option<&FailedCommit> {
        let last_id = self.last.as_ref()?.as_ref().map(|last| &last.id);
        self.refused
            .as_ref()
            .filter(|refused| refused.head.as_ref() == last_id)
    }

    /// Why git refused the message.
    pub(super) fn reason(&self) -> Option<&str> {
        self.standing().map(|refused| refused.reason.as_str())
    }

    /// It has a message and knows what an amend would replace.
    pub(super) fn can_commit(&self) -> bool {
        self.has_message() && self.amends().is_some()
    }

    fn has_message(&self) -> bool {
        !self.message.trim().is_empty()
    }

    /// Takes in the worker's answer. Returns whether it came just now: it
    /// is to be shown before a key can commit it.
    pub(super) fn listen(&mut self) -> bool {
        let answer = self.answer.try_recv();
        let came = answer.is_ok();
        if let Ok(last) = answer {
            self.last_commit_is(last);
        }
        came
    }

    fn last_commit_is(&mut self, last: Option<LastCommit>) {
        self.last = Some(last);
        if let Some(amend) = self.standing().map(|refused| refused.amend) {
            if !self.amend_chosen {
                self.amend = amend;
            }
        }
        if self.message_awaited {
            self.fill_in_last_message();
        }
    }

    /// The Amend box was clicked: ticked, the last commit's message is there
    /// to change. A refused message stays; that one is what to amend with.
    pub(super) fn amend_clicked(&mut self) {
        self.amend_chosen = true;
        self.message_awaited = false;
        if self.amend && (self.refused.is_none() || !self.has_message()) {
            self.fill_in_last_message();
        }
    }

    fn fill_in_last_message(&mut self) {
        self.message_awaited = self.last.is_none();
        if let Some(last) = &self.last {
            self.message = last
                .as_ref()
                .map(|last| last.message.clone())
                .unwrap_or_default();
        }
    }

    /// `None` while it is not known what an amend would replace.
    fn amends(&self) -> Option<Amend> {
        if !self.amend {
            return Some(Amend::No);
        }
        let last = self.last.as_ref()?;
        Some(Amend::Only(last.as_ref().map(|last| last.id.clone())))
    }

    /// The refused commit as the dialog was left; `None` without one, and
    /// when its message was emptied: then it is given up.
    fn left(self) -> Option<FailedCommit> {
        if !self.has_message() {
            return None;
        }
        let amend = self.standing().is_some().then_some(self.amend);
        let refused = self.refused?;
        Some(FailedCommit {
            message: self.message.trim().to_string(),
            amend: amend.unwrap_or(refused.amend),
            ..refused
        })
    }
}

impl App {
    /// Opens the commit dialog for the folder `cwd` of the active tab: empty,
    /// or with the message git refused last time in this repository.
    pub(super) fn open_commit_dialog(&mut self, cwd: &Path) {
        let refused = self
            .active_git_base()
            .and_then(|folder| self.failed_commits.take(&folder));
        let answer = self.workers.git_worker.ask_last_commit(cwd);
        self.git_dialogs.commit = Some(CommitDialog::new(cwd.to_path_buf(), refused, answer));
    }

    /// Commits what the closed `dialog` says. Refused again, its message
    /// comes back from the worker.
    pub(super) fn commit_from(&mut self, dialog: CommitDialog) {
        let Some(amend) = dialog.amends() else {
            return;
        };
        let message = dialog.message.trim().to_string();
        self.workers
            .git_worker
            .enqueue_commit(&dialog.cwd, message, amend);
    }

    /// Keeps the refused message of a `dialog` that was closed.
    pub(super) fn keep_refused(&mut self, dialog: CommitDialog) {
        if let Some(refused) = dialog.left() {
            self.failed_commits.keep(refused);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed(folder: &str, message: &str) -> FailedCommit {
        FailedCommit {
            folder: PathBuf::from(folder),
            head: Some("1111".into()),
            message: message.into(),
            amend: true,
            reason: "hook said no".into(),
        }
    }

    fn last(id: &str) -> Option<LastCommit> {
        Some(LastCommit {
            id: id.into(),
            message: format!("message of {id}"),
        })
    }

    fn dialog(refused: Option<FailedCommit>) -> CommitDialog {
        let (_, answer) = std::sync::mpsc::channel();
        CommitDialog::new(PathBuf::from("/a/src"), refused, answer)
    }

    fn amending(id: &str) -> Option<Amend> {
        Some(Amend::Only(Some(id.into())))
    }

    fn click_amend(dialog: &mut CommitDialog) {
        dialog.amend = !dialog.amend;
        dialog.amend_clicked();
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
    fn a_refused_commit_comes_back_whole_while_nothing_was_committed_since() {
        let mut dialog = dialog(Some(failed("/a", "typed")));
        assert_eq!((dialog.reason(), dialog.amend), (None, false), "not yet");
        dialog.last_commit_is(last("1111"));
        assert_eq!(dialog.message, "typed");
        assert_eq!(dialog.reason(), Some("hook said no"));
        assert_eq!(dialog.amends(), amending("1111"));
        assert_eq!(dialog.left(), Some(failed("/a", "typed")));
    }

    #[test]
    fn only_the_message_comes_back_after_another_commit() {
        let mut dialog = dialog(Some(failed("/a", "typed")));
        dialog.last_commit_is(last("2222"));
        assert_eq!(dialog.message, "typed");
        assert_eq!(dialog.reason(), None);
        assert_eq!(dialog.amends(), Some(Amend::No));
        assert_eq!(dialog.left(), Some(failed("/a", "typed")), "as it was");
    }

    #[test]
    fn a_refusal_before_the_first_commit_comes_back_too() {
        let first = FailedCommit {
            head: None,
            amend: false,
            ..failed("/a", "typed")
        };
        let mut dialog = dialog(Some(first));
        dialog.last_commit_is(None);
        assert_eq!(dialog.reason(), Some("hook said no"));
    }

    #[test]
    fn what_was_chosen_before_the_answer_stands() {
        let mut dialog = dialog(Some(failed("/a", "typed")));
        click_amend(&mut dialog);
        click_amend(&mut dialog);
        dialog.last_commit_is(last("1111"));
        assert_eq!(dialog.amends(), Some(Amend::No));
        assert_eq!(dialog.message, "typed");
    }

    #[test]
    fn an_edited_message_is_kept_and_an_emptied_one_given_up() {
        let mut edited = dialog(Some(failed("/a", "typed")));
        edited.message = "typed, reworded\n".into();
        assert_eq!(edited.left(), Some(failed("/a", "typed, reworded")));
        let mut emptied = dialog(Some(failed("/a", "typed")));
        emptied.message = " \n".into();
        assert_eq!(emptied.left(), None);
        let mut never_refused = dialog(None);
        never_refused.message = "new".into();
        assert_eq!(never_refused.left(), None);
    }

    #[test]
    fn amend_starts_from_the_last_message_unless_a_refused_one_is_there() {
        let mut early = dialog(None);
        click_amend(&mut early);
        early.message = "typed".into();
        assert!(!early.can_commit(), "it would replace a commit nobody saw");
        early.last_commit_is(last("1111"));
        assert_eq!(early.message, "message of 1111");
        assert!(early.can_commit());

        let mut late = dialog(None);
        late.last_commit_is(last("1111"));
        assert_eq!(late.message, "", "only when ticked");
        click_amend(&mut late);
        assert_eq!(late.message, "message of 1111");

        let mut refused = dialog(Some(failed("/a", "typed")));
        refused.last_commit_is(last("2222"));
        click_amend(&mut refused);
        assert_eq!(refused.message, "typed");
        assert_eq!(refused.amends(), amending("2222"));
        click_amend(&mut refused);
        refused.message.clear();
        click_amend(&mut refused);
        assert_eq!(refused.message, "message of 2222", "it was given up");
    }
}
