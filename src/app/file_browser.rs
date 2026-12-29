use std::path::{Path, PathBuf};
use std::time::Instant;

use super::folder_listings::{list_folder, Listing};
use super::git_commits::CommitLine;
use super::git_state::GitState;

#[derive(Clone)]
pub(super) struct FileEntry {
    pub(super) name: String,
    pub(super) path: PathBuf,
    pub(super) is_dir: bool,
}

pub(super) struct DirData {
    /// The repository this folder is in (its top folder), if any: the git
    /// panel's status paths are relative to it (`git_paths`).
    pub(super) git_root: Option<PathBuf>,
    /// What git says of it, or why it says nothing; None until it was asked.
    pub(super) git: Option<Result<GitState, String>>,
    pub(super) git_unpushed: Vec<CommitLine>,
    pub(super) git_refresh_at: Option<Instant>,
    pub(super) listing: Listing,
}

impl DirData {
    pub(super) fn new(path: &Path) -> Self {
        let git_root = crate::util::find_git_root(path);
        let is_git = git_root.is_some();
        DirData {
            git_root,
            git: None,
            git_unpushed: Vec::new(),
            git_refresh_at: if is_git {
                Some(crate::clock::now())
            } else {
                None
            },
            listing: list_folder(path),
        }
    }

    /// Whether this folder is in a git repository.
    pub(super) fn is_git(&self) -> bool {
        self.git_root.is_some()
    }
}

/// What the tree shows of folder `path`: folders first, by name.
pub(super) fn read_folder(path: &Path) -> std::io::Result<Vec<FileEntry>> {
    let mut entries = Vec::new();
    for e in std::fs::read_dir(path)?.flatten() {
        let p = e.path();
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.starts_with('.') {
            const ALLOWED_DOTFILES: &[&str] = &[
                ".github",
                ".vscode",
                ".gitignore",
                ".gitmodules",
                ".editorconfig",
                ".env.example",
                ".dockerignore",
                ".prettierrc",
                ".eslintrc",
            ];
            if !ALLOWED_DOTFILES.iter().any(|&a| name == a) {
                continue;
            }
        }
        // Follow symlinks so symlinked directories show as dirs (L4)
        let is_dir = std::fs::metadata(&p).map(|m| m.is_dir()).unwrap_or(false);
        entries.push(FileEntry {
            is_dir,
            name,
            path: p,
        });
    }
    entries.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.cmp(&b.name),
    });
    Ok(entries)
}

pub(super) fn is_supported_text_file(_path: &Path, content: &str) -> bool {
    if content.is_empty() {
        return true;
    }
    if content.len() >= 2_000_000 {
        return false;
    }
    let bytes = content.as_bytes();
    // Check first 8KB for binary indicators
    let check_len = bytes.len().min(8192);
    let sample = &bytes[..check_len];
    // Null bytes are a definitive binary signal
    if sample.contains(&0) {
        return false;
    }
    // High ratio of non-text control chars indicates binary (PDF, images, etc.)
    let control_count = sample
        .iter()
        .filter(|&&b| b < 0x20 && b != b'\n' && b != b'\r' && b != b'\t' && b != 0x1b)
        .count();
    let threshold = check_len / 8;
    control_count <= threshold
}
