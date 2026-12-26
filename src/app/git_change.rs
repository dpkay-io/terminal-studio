//! What the git panel can change in a repository. Runs git and writes files:
//! worker threads only.

use std::path::Path;

use super::conflict_parser::has_conflicts;
use super::git_cmd::{git, Patience, BY_NAME};
use super::git_state::{changed_files, names_of, Operation};
use super::gitignore_file;

/// The ignore file "Add to .gitignore" writes to.
const GITIGNORE_FILE: &str = ".gitignore";
/// The most bytes of file names given to one git command: Windows takes
/// 32,767 characters in all.
const NAMES_PER_COMMAND: usize = 16 * 1024;

const STILL_IN_CONFLICT: &str =
    "It still holds git's conflict markers. Choose a side of each conflict first.";
const NOTHING_UNDER_WAY: &str = "Nothing is under way any more.";

/// Paths are as git names them: from the repository's root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Change {
    /// Of a conflicted file: it is resolved.
    Stage(String),
    /// Every change but the conflicted files.
    StageAll,
    Unstage {
        path: String,
        /// Of a renamed file: its other half in the index.
        original: Option<String>,
    },
    UnstageAll,
    /// Discard a file's changes: back to what is staged of it, or with
    /// `staged` to the last commit.
    Revert {
        path: String,
        staged: bool,
    },
    Delete(String),
    Ignore(String),
    /// Go on with the merge, rebase or cherry-pick under way.
    Continue,
    /// Call it off.
    Abort,
    Push {
        force: bool,
    },
}

/// How a change that git made ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Outcome {
    Done,
    /// A rebase or cherry-pick went on, and stopped at a later commit.
    StoppedAgain,
}

impl Change {
    /// Whether it may take long: talks to a server or runs hooks.
    pub(super) fn takes_long(&self) -> bool {
        matches!(self, Self::Continue | Self::Push { .. })
    }

    /// Whether it only moves changes between the panel's lists.
    pub(super) fn is_staging(&self) -> bool {
        matches!(
            self,
            Self::Stage(_) | Self::StageAll | Self::Unstage { .. } | Self::UnstageAll
        )
    }

    /// Whether it can change what is still to be pushed.
    pub(super) fn moves_head(&self) -> bool {
        matches!(self, Self::Continue | Self::Abort | Self::Push { .. })
    }

    /// Said when it failed, above git's reason.
    pub(super) fn failed(&self) -> String {
        match self {
            Self::Stage(path) => format!("Can't stage {path}"),
            Self::StageAll => "Can't stage everything".into(),
            Self::Unstage { path, .. } => format!("Can't unstage {path}"),
            Self::UnstageAll => "Can't unstage everything".into(),
            Self::Revert { path, .. } => format!("Can't revert {path}"),
            Self::Delete(path) => format!("Can't delete {path}"),
            Self::Ignore(path) => format!("Can't add {path} to {GITIGNORE_FILE}"),
            Self::Continue => "Can't continue".into(),
            Self::Abort => "Can't abort".into(),
            Self::Push { .. } => "Push failed".into(),
        }
    }

    /// Makes it in the repository `root`, or says why not.
    pub(super) fn make(&self, root: &Path) -> Result<Outcome, String> {
        match self {
            Self::Stage(path) => stage(root, path)?,
            Self::StageAll => stage_all(root)?,
            Self::Unstage { path, original } => {
                let names: Vec<&str> = original.iter().chain([path]).map(String::as_str).collect();
                run(root, &["reset", "-q", "--"], &names)?;
            }
            Self::UnstageAll => unstage_all(root)?,
            Self::Revert { path, staged } => {
                let last_commit: &[&str] = if *staged { &["HEAD"] } else { &[] };
                run(
                    root,
                    &[&["checkout"], last_commit, &["--"]].concat(),
                    &[path],
                )?;
            }
            Self::Delete(path) => delete(&root.join(path)).map_err(|e| e.to_string())?,
            Self::Ignore(path) => gitignore_file::add_pattern(
                &root.join(GITIGNORE_FILE),
                &gitignore_file::pattern_for(path),
            )
            .map_err(|e| e.to_string())?,
            Self::Continue => return go_on(root),
            Self::Abort => {
                let command = command_under_way(&Operation::under_way(root))?;
                git(&[command, "--abort"], root, Patience::Change)?;
            }
            Self::Push { force } => {
                let mut args = vec!["push", "origin", "HEAD"];
                args.extend(force.then_some("--force"));
                git(&args, root, Patience::Long)?;
            }
        }
        Ok(Outcome::Done)
    }
}

/// Runs git with `args` on the files `names`, as often as it takes.
fn run(root: &Path, args: &[&str], names: &[&str]) -> Result<(), String> {
    let mut rest = names;
    while !rest.is_empty() {
        let mut bytes = 0;
        let fitting = rest
            .iter()
            .take_while(|name| {
                bytes += name.len() + 1;
                bytes <= NAMES_PER_COMMAND
            })
            .count();
        let (now, later) = rest.split_at(fitting.max(1));
        git(&[&[BY_NAME], args, now].concat(), root, Patience::Change)?;
        rest = later;
    }
    Ok(())
}

fn stage(root: &Path, path: &str) -> Result<(), String> {
    let unmerged = git(
        &[BY_NAME, "ls-files", "-u", "--", path],
        root,
        Patience::Read,
    )?;
    let in_conflict = !unmerged.is_empty()
        && std::fs::read(root.join(path))
            .is_ok_and(|bytes| has_conflicts(&String::from_utf8_lossy(&bytes)));
    if in_conflict {
        return Err(STILL_IN_CONFLICT.into());
    }
    run(root, &["add", "-A", "--"], &[path])
}

/// Staging a conflicted file tells git that it is resolved, which nobody said
/// here: those are left out.
fn stage_all(root: &Path) -> Result<(), String> {
    let files = changed_files(root)?;
    run(root, &["add", "-A", "--"], &names_of(&files, |f| !f.staged))
}

/// File by file: a `git reset` of everything would end a merge under way.
fn unstage_all(root: &Path) -> Result<(), String> {
    let files = changed_files(root)?;
    let staged = names_of(&files, |f| f.staged);
    run(root, &["reset", "-q", "--"], &staged)
}

fn delete(path: &Path) -> std::io::Result<()> {
    if std::fs::symlink_metadata(path)?.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

fn command_under_way(operation: &Operation) -> Result<&'static str, String> {
    operation.command().ok_or(NOTHING_UNDER_WAY.to_string())
}

/// Git reports a rebase that stops at its next conflict as a failure.
fn go_on(root: &Path) -> Result<Outcome, String> {
    let before = Operation::under_way(root);
    let command = command_under_way(&before)?;
    match git(&[command, "--continue"], root, Patience::Long) {
        Ok(_) => Ok(Outcome::Done),
        Err(_) if Operation::under_way(root).is_a_later_step_of(&before) => {
            Ok(Outcome::StoppedAgain)
        }
        Err(why) => Err(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::git_test_repo::TestRepo;

    fn stage(path: &str) -> Change {
        Change::Stage(path.into())
    }

    fn made(repo: &TestRepo, change: Change) {
        assert_eq!(change.make(repo.root()), Ok(Outcome::Done), "{change:?}");
    }

    /// `ours` and `theirs` both changed a.txt and b.txt, and are being merged.
    fn merging() -> TestRepo {
        let repo = TestRepo::with(&[("a.txt", "base\n"), ("b.txt", "base\n")]);
        repo.branch_with("theirs", &[("a.txt", "theirs\n"), ("b.txt", "theirs\n")]);
        repo.commit(&[("a.txt", "ours\n"), ("b.txt", "ours\n")]);
        repo.fails(&["merge", "theirs"]);
        repo
    }

    #[test]
    fn a_file_is_staged_and_unstaged() {
        let repo = TestRepo::with(&[("a.txt", "a\n")]);
        repo.write("a.txt", "b\n");
        made(&repo, stage("a.txt"));
        assert_eq!(repo.status(), "M  a.txt\n");
        let unstage = Change::Unstage {
            path: "a.txt".into(),
            original: None,
        };
        made(&repo, unstage);
        assert_eq!(repo.status(), " M a.txt\n");
    }

    /// The bug: only the new name was unstaged, the old one stayed deleted.
    #[test]
    fn both_halves_of_a_rename_are_unstaged() {
        let repo = TestRepo::with(&[("old.txt", "some\ntext\n")]);
        repo.git(&["mv", "old.txt", "new.txt"]);
        assert_eq!(repo.status(), "R  old.txt -> new.txt\n");
        let unstage = Change::Unstage {
            path: "new.txt".into(),
            original: Some("old.txt".into()),
        };
        made(&repo, unstage);
        assert_eq!(repo.status(), " D old.txt\n?? new.txt\n");
    }

    /// The bug: Stage All told git that files full of markers are resolved.
    #[test]
    fn staging_everything_leaves_conflicts_alone() {
        let repo = merging();
        repo.write("new [1].txt", "new\n");
        made(&repo, Change::StageAll);
        assert_eq!(repo.status(), "UU a.txt\nUU b.txt\nA  \"new [1].txt\"\n");
    }

    /// The bug: a conflicted file could not be staged from the panel at all.
    #[test]
    fn a_conflict_is_staged_once_it_is_resolved() {
        let repo = merging();
        let refused = stage("a.txt").make(repo.root());
        assert_eq!(refused, Err(STILL_IN_CONFLICT.to_string()));
        repo.write("a.txt", "both\n");
        repo.write("b.txt", "both\n");
        made(&repo, stage("a.txt"));
        made(&repo, stage("b.txt"));
        made(&repo, Change::Continue);
        assert_eq!(repo.status(), "");
        assert_eq!(Operation::under_way(repo.root()), Operation::None);
        let nothing = Change::Continue.make(repo.root());
        assert_eq!(nothing, Err(NOTHING_UNDER_WAY.to_string()));
    }

    /// Both sides renamed the file: its old name is in conflict too.
    #[test]
    fn a_name_that_is_gone_on_both_sides_can_be_staged() {
        let long = "one\ntwo\nthree\nfour\n";
        let repo = TestRepo::with(&[("a.txt", long)]);
        repo.git(&["checkout", "-qb", "theirs"]);
        repo.git(&["mv", "a.txt", "b1.txt"]);
        repo.git(&["commit", "-qm", "b1"]);
        repo.git(&["checkout", "-q", "main"]);
        repo.git(&["mv", "a.txt", "b2.txt"]);
        repo.git(&["commit", "-qm", "b2"]);
        repo.fails(&["merge", "theirs"]);
        assert!(repo.status().contains("DD a.txt"), "{}", repo.status());
        made(&repo, stage("a.txt"));
        assert!(!repo.status().contains("a.txt"), "{}", repo.status());
    }

    /// The bug: Unstage All ended the merge, so that its commit had only one
    /// parent.
    #[test]
    fn unstaging_everything_keeps_a_merge_under_way() {
        let repo = merging();
        repo.write("a.txt", "both\n");
        made(&repo, stage("a.txt"));
        made(&repo, Change::UnstageAll);
        assert_eq!(Operation::under_way(repo.root()).command(), Some("merge"));
        assert_eq!(repo.status(), " M a.txt\nUU b.txt\n");
    }

    #[test]
    fn unstaging_before_the_first_commit_works() {
        let repo = TestRepo::empty();
        repo.write("a.txt", "a\n");
        made(&repo, Change::StageAll);
        assert_eq!(repo.status(), "A  a.txt\n");
        made(&repo, Change::UnstageAll);
        assert_eq!(repo.status(), "?? a.txt\n");
    }

    fn revert(path: &str, staged: bool) -> Change {
        let path = path.into();
        Change::Revert { path, staged }
    }

    /// The bug: with the changes to a file its staged version went too.
    #[test]
    fn a_reverted_file_is_as_staged_or_as_committed() {
        let repo = TestRepo::with(&[("a.txt", "a\n")]);
        repo.write("a.txt", "staged\n");
        made(&repo, stage("a.txt"));
        repo.write("a.txt", "changed\n");
        made(&repo, revert("a.txt", false));
        assert_eq!(repo.read("a.txt"), "staged\n");
        assert_eq!(repo.status(), "M  a.txt\n");
        made(&repo, revert("a.txt", true));
        assert_eq!(repo.read("a.txt"), "a\n");
        assert_eq!(repo.status(), "");

        std::fs::remove_file(repo.root().join("a.txt")).unwrap();
        made(&repo, revert("a.txt", false));
        assert_eq!(repo.status(), "");
    }

    /// The bug: git took the name for a pattern, and changed every file it
    /// matches.
    #[cfg(unix)]
    #[test]
    fn a_name_that_reads_as_a_pattern_is_that_file_alone() {
        let repo = TestRepo::with(&[("a*.txt", "a\n"), ("ab.txt", "a\n")]);
        for name in ["a*.txt", "ab.txt"] {
            repo.write(name, "b\n");
        }
        made(&repo, stage("a*.txt"));
        assert_eq!(repo.status(), "M  a*.txt\n M ab.txt\n");
        made(&repo, revert("a*.txt", true));
        assert_eq!(repo.status(), " M ab.txt\n");
        repo.write(":new.txt", "new\n");
        made(&repo, stage(":new.txt"));
        assert_eq!(repo.status(), "A  :new.txt\n M ab.txt\n");
    }

    #[test]
    fn a_change_git_refuses_says_why() {
        let repo = TestRepo::with(&[("a.txt", "a\n")]);
        for change in [stage("gone.txt"), revert("gone.txt", false)] {
            let why = change.make(repo.root()).unwrap_err();
            assert!(why.contains("gone.txt"), "{why}");
        }
        let deleted = Change::Delete("gone.txt".into()).make(repo.root());
        assert!(deleted.is_err());
    }

    /// The bug: a rebase that stopped at its next conflict was called a
    /// failure.
    #[test]
    fn a_rebase_that_stops_at_its_next_commit_went_on() {
        let repo = TestRepo::with(&[("a.txt", "base\n")]);
        repo.git(&["checkout", "-qb", "feature"]);
        repo.commit(&[("a.txt", "one\n")]);
        repo.commit(&[("a.txt", "two\n")]);
        repo.git(&["checkout", "-q", "main"]);
        repo.commit(&[("a.txt", "main\n")]);
        repo.git(&["checkout", "-q", "feature"]);
        repo.fails(&["rebase", "main"]);

        let unresolved = Change::Continue.make(repo.root());
        assert!(unresolved.is_err(), "nothing was resolved: {unresolved:?}");
        repo.write("a.txt", "main and one\n");
        made(&repo, stage("a.txt"));
        let went_on = Change::Continue.make(repo.root());
        assert_eq!(went_on, Ok(Outcome::StoppedAgain));
        made(&repo, Change::Abort);
        assert_eq!(Operation::under_way(repo.root()), Operation::None);
        assert_eq!(repo.read("a.txt"), "two\n");
    }

    /// The bug: Continue with nothing left to commit failed without a word.
    #[test]
    fn an_empty_cherry_pick_says_what_to_do() {
        let repo = TestRepo::with(&[("a.txt", "base\n")]);
        repo.branch_with("theirs", &[("a.txt", "theirs\n")]);
        repo.commit(&[("a.txt", "ours\n")]);
        repo.fails(&["cherry-pick", "theirs"]);
        repo.write("a.txt", "ours\n");
        made(&repo, stage("a.txt"));
        let why = Change::Continue.make(repo.root()).unwrap_err();
        assert!(why.contains("--skip"), "{why}");
    }

    #[test]
    fn many_names_are_given_in_parts() {
        let repo = TestRepo::empty();
        let names: Vec<String> = (0..NAMES_PER_COMMAND / 40)
            .map(|n| format!("{n:0>60}.txt"))
            .collect();
        for name in &names {
            repo.write(name, "");
        }
        made(&repo, Change::StageAll);
        let staged = changed_files(repo.root()).unwrap();
        assert_eq!(staged.len(), names.len());
        assert!(staged.iter().all(|f| f.staged));
    }

    #[test]
    fn an_ignored_name_is_no_pattern() {
        let repo = TestRepo::empty();
        repo.write("draft[1].txt", "");
        repo.write("draft1.txt", "");
        made(&repo, Change::Ignore("draft[1].txt".into()));
        assert_eq!(repo.status(), "?? .gitignore\n?? draft1.txt\n");
    }

    #[test]
    fn a_push_nowhere_says_why() {
        let repo = TestRepo::with(&[("a.txt", "a\n")]);
        let why = Change::Push { force: false }.make(repo.root()).unwrap_err();
        assert!(why.contains("origin"), "{why}");
    }
}
