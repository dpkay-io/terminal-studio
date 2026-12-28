//! What the git panel shows of a repository: the changed files, and the
//! merge, rebase or cherry-pick that is under way. Reads the file system and
//! runs git: worker threads only.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::git_cmd::{git_output, git_text, in_parts};
use super::git_paths::repo_root_or_self;
use crate::git::parser::{parse_git_status, FileChangeKind, GitFileStatus};

/// How much of a commit's id is shown.
const SHORT_ID: usize = 7;

/// What git has begun and waits for the user to go on with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) enum Operation {
    #[default]
    None,
    Merge {
        /// What git would call the commit: "Merge branch 'feature'".
        subject: String,
    },
    Rebase {
        /// None while no branch was checked out.
        branch: Option<String>,
        onto: String,
        step: usize,
        steps: usize,
    },
    CherryPick {
        commit: String,
    },
}

impl Operation {
    /// The operation under way in the repository around `dir`.
    pub(super) fn under_way(dir: &Path) -> Self {
        let Some(git_dir) = git_dir(dir) else {
            return Self::None;
        };
        let text = |name: &str| {
            std::fs::read_to_string(git_dir.join(name))
                .map(|text| text.trim().to_string())
                .unwrap_or_default()
        };
        let rebase = |folder: &str, step: &str, steps: &str| Self::Rebase {
            branch: text(&format!("{folder}/head-name"))
                .strip_prefix("refs/heads/")
                .map(str::to_string),
            onto: text(&format!("{folder}/onto")),
            step: text(&format!("{folder}/{step}")).parse().unwrap_or(0),
            steps: text(&format!("{folder}/{steps}")).parse().unwrap_or(0),
        };
        if git_dir.join("rebase-merge").is_dir() {
            return rebase("rebase-merge", "msgnum", "end");
        }
        // `git am` keeps its patches there too, and is no rebase.
        if git_dir.join("rebase-apply").is_dir() && !git_dir.join("rebase-apply/applying").exists()
        {
            return rebase("rebase-apply", "next", "last");
        }
        if git_dir.join("MERGE_HEAD").exists() {
            let message = text("MERGE_MSG");
            return Self::Merge {
                subject: message.lines().next().unwrap_or_default().to_string(),
            };
        }
        if git_dir.join("CHERRY_PICK_HEAD").exists() {
            return Self::CherryPick {
                commit: text("CHERRY_PICK_HEAD"),
            };
        }
        Self::None
    }

    /// The git command that goes on with it or calls it off.
    pub(super) fn command(&self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Merge { .. } => Some("merge"),
            Self::Rebase { .. } => Some("rebase"),
            Self::CherryPick { .. } => Some("cherry-pick"),
        }
    }

    /// Whether git went on from `earlier` to another commit of the same
    /// rebase or cherry-pick.
    pub(super) fn is_a_later_step_of(&self, earlier: &Self) -> bool {
        self != earlier && self.command() == earlier.command() && self.command().is_some()
    }

    /// What is under way, for the panel; None when nothing is.
    pub(super) fn description(&self) -> Option<String> {
        match self {
            Self::None => None,
            Self::Merge { subject } => Some(match subject.strip_prefix("Merge ") {
                Some(what) => format!("Merging {what}"),
                None if subject.is_empty() => "Merging".to_string(),
                None => format!("Merging: {subject}"),
            }),
            Self::Rebase {
                branch,
                onto,
                step,
                steps,
            } => {
                let branch = branch.as_deref().map(|b| format!(" '{b}'"));
                let progress = (*steps > 0).then(|| format!(" \u{2014} step {step} of {steps}"));
                Some(format!(
                    "Rebasing{} onto {}{}",
                    branch.unwrap_or_default(),
                    short_id(onto),
                    progress.unwrap_or_default()
                ))
            }
            Self::CherryPick { commit } => Some(format!("Cherry-picking {}", short_id(commit))),
        }
    }
}

fn short_id(commit: &str) -> &str {
    commit.get(..SHORT_ID).unwrap_or(commit)
}

/// Where git keeps what belongs to the checkout around `dir`. In a worktree
/// or a submodule `.git` is a file that names the folder, for a submodule
/// from where the file is.
fn git_dir(dir: &Path) -> Option<PathBuf> {
    let root = crate::util::find_git_root(dir)?;
    let dot_git = root.join(".git");
    if dot_git.is_dir() {
        return Some(dot_git);
    }
    let text = std::fs::read_to_string(&dot_git).ok()?;
    Some(root.join(text.trim().strip_prefix("gitdir:")?.trim()))
}

/// What the panel lists of a repository.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct GitState {
    pub(super) files: Arc<Vec<GitFileStatus>>,
    pub(super) operation: Operation,
    /// How long git's markers are in the conflicted files that say so.
    pub(super) marker_lens: Arc<HashMap<String, usize>>,
}

impl GitState {
    /// Reads it, or says why it can't be read.
    pub(super) fn read(dir: &Path) -> Result<Self, String> {
        let files = changed_files(dir)?;
        let conflicted = files.iter().filter(|file| is_conflicted(file));
        let conflicted: Vec<&str> = conflicted.map(|file| file.path.as_str()).collect();
        Ok(Self {
            marker_lens: Arc::new(marker_lens(dir, &conflicted)),
            files: Arc::new(files),
            operation: Operation::under_way(dir),
        })
    }
}

/// The changed files of the repository around `dir`, named from its root.
pub(super) fn changed_files(dir: &Path) -> Result<Vec<GitFileStatus>, String> {
    git_text(&["status", "--porcelain", "-u"], dir).map(|status| parse_git_status(&status))
}

pub(super) fn is_conflicted(file: &GitFileStatus) -> bool {
    file.kind == FileChangeKind::Conflicted
}

/// The length of the conflict markers in those of `files` for which
/// `.gitattributes` gives one, as it does where a file shows markers of the
/// usual length as an example.
pub(super) fn marker_lens(dir: &Path, files: &[&str]) -> HashMap<String, usize> {
    const ATTRIBUTE: &str = "conflict-marker-size";
    let root = repo_root_or_self(dir);
    let mut lens = HashMap::new();
    for some in in_parts(files) {
        let ask = [&["check-attr", "-z", ATTRIBUTE, "--"], some].concat();
        let said = git_output(&ask, &root).unwrap_or_default();
        // A file, the attribute and its value, one after the other.
        let mut fields = said.split('\0');
        while let (Some(file), Some(_), Some(value)) = (fields.next(), fields.next(), fields.next())
        {
            if let Ok(len) = value.parse() {
                lens.insert(file.to_string(), len);
            }
        }
    }
    lens
}

/// The names of the files `wanted` picks, each once.
pub(super) fn names_of(
    files: &[GitFileStatus],
    wanted: impl Fn(&GitFileStatus) -> bool,
) -> Vec<&str> {
    files
        .iter()
        .filter(|file| !is_conflicted(file) && wanted(file))
        .flat_map(|file| file.original_path.iter().chain([&file.path]))
        .map(String::as_str)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A repository's folder with `files` in its `.git`.
    fn with_git_files(files: &[(&str, &str)]) -> tempfile::TempDir {
        let repo = tempfile::tempdir().unwrap();
        for (name, text) in files {
            let path = repo.path().join(".git").join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        std::fs::create_dir_all(repo.path().join(".git")).unwrap();
        repo
    }

    fn described(files: &[(&str, &str)]) -> Option<String> {
        let repo = with_git_files(files);
        Operation::under_way(repo.path()).description()
    }

    const ID: &str = "634b43f0c1d2e3f405162738495a6b7c8d9e0f12\n";

    #[test]
    fn nothing_under_way_is_no_operation() {
        assert_eq!(described(&[]), None);
        let nowhere = tempfile::tempdir().unwrap();
        assert_eq!(Operation::under_way(nowhere.path()), Operation::None);
    }

    /// The bug: "Merging branch 'Merge branch 'feature''".
    #[test]
    fn a_merge_is_named_once() {
        let merging = |message| described(&[("MERGE_HEAD", ID), ("MERGE_MSG", message)]);
        let from_git = merging("Merge branch 'feature'\n\n# Conflicts:\n#\ta.txt\n");
        assert_eq!(from_git.as_deref(), Some("Merging branch 'feature'"));
        let own = merging("Bring the release back\n");
        assert_eq!(own.as_deref(), Some("Merging: Bring the release back"));
        assert_eq!(merging("").as_deref(), Some("Merging"));
    }

    /// The bug: a rebase showed all forty characters of a commit's id.
    #[test]
    fn a_rebase_shows_its_branch_a_short_id_and_how_far_it_is() {
        let shown = described(&[
            ("rebase-merge/onto", ID),
            ("rebase-merge/head-name", "refs/heads/fix/a\n"),
            ("rebase-merge/msgnum", "2\n"),
            ("rebase-merge/end", "5\n"),
        ]);
        let expected = "Rebasing 'fix/a' onto 634b43f \u{2014} step 2 of 5";
        assert_eq!(shown.as_deref(), Some(expected));
        let detached = described(&[
            ("rebase-apply/onto", ID),
            ("rebase-apply/head-name", "detached HEAD\n"),
            ("rebase-apply/next", "1\n"),
            ("rebase-apply/last", "3\n"),
        ]);
        let expected = "Rebasing onto 634b43f \u{2014} step 1 of 3";
        assert_eq!(detached.as_deref(), Some(expected));
    }

    #[test]
    fn applying_patches_is_no_rebase() {
        let files = [("rebase-apply/applying", ""), ("rebase-apply/next", "1\n")];
        assert_eq!(described(&files), None);
    }

    #[test]
    fn a_cherry_pick_shows_a_short_id() {
        let shown = described(&[("CHERRY_PICK_HEAD", ID)]);
        assert_eq!(shown.as_deref(), Some("Cherry-picking 634b43f"));
    }

    #[test]
    fn a_later_step_is_another_commit_of_the_same_operation() {
        let rebase = |step| Operation::Rebase {
            branch: None,
            onto: ID.into(),
            step,
            steps: 3,
        };
        assert!(rebase(2).is_a_later_step_of(&rebase(1)));
        assert!(!rebase(1).is_a_later_step_of(&rebase(1)));
        assert!(!Operation::None.is_a_later_step_of(&rebase(1)));
        assert!(!Operation::None.is_a_later_step_of(&Operation::None));
    }

    /// The bug: a submodule's operation was never seen, as its `.git` file
    /// names a folder from where it is.
    #[test]
    fn a_submodules_folder_is_named_from_the_submodule() {
        let outer = with_git_files(&[("modules/inner/MERGE_HEAD", ID)]);
        let inner = outer.path().join("inner");
        std::fs::create_dir(&inner).unwrap();
        std::fs::write(inner.join(".git"), "gitdir: ../.git/modules/inner\n").unwrap();
        assert_eq!(
            Operation::under_way(&inner).description().as_deref(),
            Some("Merging")
        );
    }

    #[test]
    fn a_worktrees_folder_is_named_in_full() {
        let main = with_git_files(&[("worktrees/other/MERGE_HEAD", ID)]);
        let named = main.path().join(".git/worktrees/other");
        let other = tempfile::tempdir().unwrap();
        let text = format!("gitdir: {}\n", named.display());
        std::fs::write(other.path().join(".git"), text).unwrap();
        assert_eq!(
            Operation::under_way(other.path()).description().as_deref(),
            Some("Merging")
        );
    }

    /// The bug: a repository git can't read showed as clean.
    #[test]
    fn a_folder_git_cant_read_says_why() {
        let nowhere = tempfile::tempdir().unwrap();
        let why = GitState::read(nowhere.path()).unwrap_err();
        assert!(!why.trim().is_empty());
    }
}
