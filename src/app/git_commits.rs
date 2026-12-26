//! The commits of a repository: the last one, those not pushed yet, and
//! making one. Runs git: worker threads only.

use std::path::Path;

use super::commit_dialog::{
    Amend, FailedCommit, LastCommit, NOTHING_TO_AMEND, NOT_THE_LAST_ANY_MORE,
};
use super::git_cmd::{git, git_output, Patience};

/// A commit in the panel's list: its short id, and its message's first line.
pub(super) type CommitLine = (String, String);

/// What a branch without an upstream is compared to.
const DEFAULT_BRANCHES: [&str; 2] = ["origin/main", "origin/master"];

/// `git log`, printing `args` and nothing the user's settings add:
/// `log.showSignature` would put lines of its own before each commit,
/// `i18n.logOutputEncoding` give unreadable text.
fn log(args: &[&str], cwd: &Path) -> Option<String> {
    let plain = [
        "log",
        "--no-show-signature",
        "--no-color",
        "--encoding=UTF-8",
    ];
    git_output(&[&plain, args].concat(), cwd)
}

/// The last commit; `None` before the first one.
pub(super) fn last_commit(cwd: &Path) -> Option<LastCommit> {
    let said = log(&["-1", "--format=%H%n%B"], cwd)?;
    let (id, message) = said.split_once('\n')?;
    Some(LastCommit {
        id: id.trim().to_string(),
        message: message.trim().to_string(),
    })
}

/// The commits a push would send, the newest first.
pub(super) fn unpushed(cwd: &Path) -> Vec<CommitLine> {
    std::iter::once("@{upstream}")
        .chain(DEFAULT_BRANCHES)
        .find_map(|pushed| log(&["--format=%h %s", &format!("{pushed}..HEAD")], cwd))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(id, message)| (id.to_string(), message.to_string()))
        .collect()
}

/// Commits what is staged in `cwd`. On a failure: what to give back.
pub(super) fn commit(cwd: &Path, message: String, amend: Amend) -> Result<(), FailedCommit> {
    let head = last_commit(cwd).map(|last| last.id);
    let refused = match &amend {
        Amend::Only(None) => Some(NOTHING_TO_AMEND),
        Amend::Only(id) if head != *id => Some(NOT_THE_LAST_ANY_MORE),
        _ => None,
    };
    let amend = amend != Amend::No && refused.is_none();
    let mut args = vec!["commit"];
    args.extend(amend.then_some("--amend"));
    args.extend(["-m", &message]);
    let reason = match refused {
        Some(reason) => reason.to_string(),
        None => match git(&args, cwd, Patience::Long) {
            Ok(_) => return Ok(()),
            Err(reason) => reason,
        },
    };
    Err(FailedCommit {
        folder: super::git_paths::repo_root_or_self(cwd),
        head,
        message,
        amend,
        reason,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::git_test_repo::TestRepo;

    #[test]
    fn a_commit_names_what_it_was_made_on_and_amends_nothing_else() {
        let repo = TestRepo::empty();
        let root = repo.root();
        repo.git(&["commit", "--allow-empty", "-m", "first"]);
        let last = || last_commit(root).expect("a commit");
        let first = last();
        assert_eq!(first.message, "first");
        // Nothing is staged, which git refuses.
        let failed = commit(root, "second".into(), Amend::No).unwrap_err();
        assert_eq!(failed.head, Some(first.id.clone()));

        // An amend changes the commit it was meant for and no other.
        repo.write("a.txt", "a\n");
        repo.git(&["add", "a.txt"]);
        repo.git(&["commit", "-m", "from a terminal"]);
        let meant_for = |last: LastCommit| Amend::Only(Some(last.id));
        let failed = commit(root, "first, better".into(), meant_for(first)).unwrap_err();
        assert_eq!(failed.reason, NOT_THE_LAST_ANY_MORE);
        assert_eq!((failed.head, failed.amend), (Some(last().id), false));
        assert_eq!(last().message, "from a terminal");
        commit(root, "reworded".into(), meant_for(last())).unwrap();
        assert_eq!(last().message, "reworded");

        // Nor one the dialog could not be told about.
        let failed = commit(root, "unseen".into(), Amend::Only(None)).unwrap_err();
        assert_eq!(failed.reason, NOTHING_TO_AMEND);
        repo.git(&["config", "i18n.logOutputEncoding", "ISO-8859-1"]);
        commit(root, "caf\u{e9}".into(), meant_for(last())).unwrap();
        assert_eq!(last().message, "caf\u{e9}");
    }

    #[test]
    fn commits_to_push_are_listed_newest_first_whatever_is_configured() {
        let repo = TestRepo::with(&[("a.txt", "a\n")]);
        assert_eq!(unpushed(repo.root()), [], "nothing to compare to");
        repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        repo.git(&["commit", "-q", "--allow-empty", "-m", "one: first"]);
        repo.git(&["commit", "-q", "--allow-empty", "-m", "two"]);
        repo.git(&["config", "color.ui", "always"]);
        repo.git(&["config", "log.showSignature", "true"]);
        repo.git(&["config", "log.decorate", "full"]);
        let messages: Vec<String> = unpushed(repo.root()).into_iter().map(|c| c.1).collect();
        assert_eq!(messages, ["two", "one: first"]);
        // The branch's own upstream goes first.
        repo.git(&["branch", "pushed", "HEAD~1"]);
        repo.git(&["branch", "-q", "--set-upstream-to=pushed"]);
        assert_eq!(unpushed(repo.root()).len(), 1);
    }
}
