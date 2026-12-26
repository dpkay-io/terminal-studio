//! Tests only: a git repository of its own, in a folder that goes with it.

use std::path::{Path, PathBuf};

use super::git_cmd::{git, git_output, Patience};

pub(super) struct TestRepo {
    _folder: tempfile::TempDir,
    root: PathBuf,
}

impl TestRepo {
    /// On the branch `main`, nothing committed.
    pub(super) fn empty() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        let repo = Self {
            _folder: folder,
            root,
        };
        repo.git(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "Test"),
            ("user.email", "test@example.com"),
            ("commit.gpgsign", "false"),
            // The tests compare exact bytes; Git for Windows converts line
            // endings on checkout unless the repository says not to.
            ("core.autocrlf", "false"),
        ] {
            repo.git(&["config", key, value]);
        }
        repo
    }

    /// With `files` committed.
    pub(super) fn with(files: &[(&str, &str)]) -> Self {
        let repo = Self::empty();
        repo.commit(files);
        repo
    }

    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    pub(super) fn write(&self, name: &str, text: &str) {
        let path = self.root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    pub(super) fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.root.join(name)).unwrap()
    }

    pub(super) fn git(&self, args: &[&str]) {
        if let Err(why) = git(args, &self.root, Patience::Change) {
            panic!("git {args:?}: {why}");
        }
    }

    pub(super) fn fails(&self, args: &[&str]) {
        let did = git(args, &self.root, Patience::Change);
        assert!(did.is_err(), "git {args:?} did not stop");
    }

    pub(super) fn commit(&self, files: &[(&str, &str)]) {
        for (name, text) in files {
            self.write(name, text);
        }
        self.git(&["add", "-A"]);
        self.git(&["commit", "-qm", "changes"]);
    }

    /// A branch from here with one more commit; back on `main` after.
    pub(super) fn branch_with(&self, branch: &str, files: &[(&str, &str)]) {
        self.git(&["checkout", "-qb", branch]);
        self.commit(files);
        self.git(&["checkout", "-q", "main"]);
    }

    pub(super) fn status(&self) -> String {
        git_output(&["status", "--porcelain", "-u"], &self.root).unwrap()
    }
}
