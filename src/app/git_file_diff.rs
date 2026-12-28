//! What changed in one file since the last commit, for its diff pane. Runs
//! git and reads files: worker threads only.

use std::hash::{Hash as _, Hasher as _};
use std::io::ErrorKind;
use std::path::Path;

use super::diff_parser::{new_file_hunks, parse_diff, DiffHunk};
use super::git_cmd::{by_name, git, git_text, Patience};
use super::git_paths::locate;
use crate::theme::ThemeId;
use crate::util::MAX_TEXT_FILE_BYTES;

/// A text's lines, each in pieces of one colour.
pub(super) type HighlightedLines = Vec<Vec<(egui::Color32, String)>>;

const NOT_TEXT: &str = "This file is not text, so its changes can't be shown.";
const TOO_LARGE: &str = "This file is too large to show its changes.";
const A_FOLDER: &str = "This is a repository of its own. Open a terminal in it to see its changes.";

#[derive(Clone, Debug, PartialEq)]
pub(super) struct FileDiff {
    /// As committed; empty when it is not.
    pub(super) old_content: String,
    /// As it is now; empty when it is gone.
    pub(super) new_content: String,
    pub(super) hunks: Vec<DiffHunk>,
    pub(super) old_highlights: Option<HighlightedLines>,
    pub(super) new_highlights: Option<HighlightedLines>,
    pub(super) highlight_theme: ThemeId,
    /// Why there is nothing to show.
    pub(super) notice: Option<String>,
    /// Stands for the two texts, the notice and the theme.
    pub(super) fingerprint: u64,
}

impl FileDiff {
    /// Reads it, unless it is still the one with the fingerprint `known`:
    /// colouring a long file takes seconds.
    pub(super) fn read(file: &Path, known: Option<u64>) -> Option<Self> {
        let highlight_theme = crate::theme::active().id;
        let (contents, notice) = match changes(file) {
            Ok(contents) => (contents, None),
            Err(why) => (Contents::default(), Some(why)),
        };
        let mut hasher = std::hash::DefaultHasher::new();
        (&contents.old, &contents.new, &notice, highlight_theme).hash(&mut hasher);
        let fingerprint = hasher.finish();
        if known == Some(fingerprint) {
            return None;
        }
        let syntax = crate::syntax::find_syntax_for_file(file);
        let highlighted = |text: &str| {
            let syntax = syntax.filter(|_| !text.is_empty())?;
            Some(crate::syntax::highlighted_lines(text, syntax))
        };
        Some(Self {
            old_highlights: highlighted(&contents.old),
            new_highlights: highlighted(&contents.new),
            old_content: contents.old,
            new_content: contents.new,
            hunks: contents.hunks,
            highlight_theme,
            notice,
            fingerprint,
        })
    }
}

#[derive(Debug, Default)]
struct Contents {
    old: String,
    new: String,
    hunks: Vec<DiffHunk>,
}

fn changes(file: &Path) -> Result<Contents, String> {
    let new = text_now(file)?;
    let Some((root, path)) = locate(file) else {
        return Err(A_FOLDER.into());
    };
    let committed = format!("HEAD:{path}");
    let Ok(old) = git(&["cat-file", "blob", &committed], &root, Patience::Read) else {
        // Not committed, unless git gives no answer at all.
        git_text(&["rev-parse", "--git-dir"], &root)?;
        return Ok(Contents {
            hunks: new_file_hunks(&new),
            old: String::new(),
            new,
        });
    };
    let old = as_text(old)?;
    let diff = [
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--text",
        "HEAD",
        "--",
        &by_name(&path),
    ];
    let hunks = parse_diff(&git_text(&diff, &root)?);
    Ok(Contents { old, new, hunks })
}

/// The file's text. Of a link: what it points to, which is what git keeps.
fn text_now(file: &Path) -> Result<String, String> {
    let unreadable = |e: std::io::Error| format!("This file can't be read: {e}");
    let found = match std::fs::symlink_metadata(file) {
        Ok(found) => found,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(String::new()),
        Err(e) => return Err(unreadable(e)),
    };
    if found.is_symlink() {
        let target = std::fs::read_link(file).map_err(unreadable)?;
        return Ok(target.to_string_lossy().into_owned());
    }
    if found.is_dir() {
        return Err(A_FOLDER.into());
    }
    if found.len() > MAX_TEXT_FILE_BYTES {
        return Err(TOO_LARGE.into());
    }
    as_text(std::fs::read(file).map_err(unreadable)?)
}

fn as_text(bytes: Vec<u8>) -> Result<String, String> {
    if bytes.len() as u64 > MAX_TEXT_FILE_BYTES {
        return Err(TOO_LARGE.into());
    }
    String::from_utf8(bytes)
        .ok()
        .filter(|text| !text.contains('\0'))
        .ok_or(NOT_TEXT.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::git_test_repo::TestRepo;

    fn diff_of(repo: &TestRepo, name: &str) -> FileDiff {
        FileDiff::read(&repo.root().join(name), None).unwrap()
    }

    /// `tracked.txt` and `sub/deep.txt` ("a b c") edited (b → B), and
    /// `new.txt` never added.
    fn changed() -> TestRepo {
        let files = ["tracked.txt", "sub/deep.txt"];
        let repo = TestRepo::with(&files.map(|name| (name, "a\nb\nc\n")));
        for name in files {
            repo.write(name, "a\nB\nc\n");
        }
        repo.write("new.txt", "x\ny\n");
        repo
    }

    #[test]
    fn an_edited_file_has_its_changed_hunk_in_any_folder() {
        let repo = changed();
        for name in ["tracked.txt", "sub/deep.txt"] {
            let diff = diff_of(&repo, name);
            assert_eq!(diff.old_content, "a\nb\nc\n");
            assert_eq!(diff.new_content, "a\nB\nc\n");
            assert_eq!((diff.hunks.len(), diff.notice), (1, None));
        }
    }

    #[test]
    fn a_new_file_is_one_added_hunk_also_before_the_first_commit() {
        let empty = TestRepo::empty();
        empty.write("new.txt", "x\ny\n");
        for repo in [changed(), empty] {
            let diff = diff_of(&repo, "new.txt");
            assert_eq!(diff.old_content, "", "not committed");
            assert_eq!(diff.new_content, "x\ny\n");
            assert_eq!(diff.hunks.len(), 1, "the arrows have a change to step to");
            assert_eq!(diff.hunks[0].new_count, 2);
        }
    }

    #[test]
    fn a_deleted_file_is_all_removed() {
        let repo = changed();
        std::fs::remove_file(repo.root().join("tracked.txt")).unwrap();
        let diff = diff_of(&repo, "tracked.txt");
        assert_eq!((diff.new_content.as_str(), diff.hunks.len()), ("", 1));
        assert_eq!(diff.notice, None);
    }

    #[test]
    fn a_deleted_file_is_coloured_on_its_old_side_alone() {
        let repo = TestRepo::with(&[("gone.rs", "fn main() {}\n")]);
        std::fs::remove_file(repo.root().join("gone.rs")).unwrap();
        let diff = diff_of(&repo, "gone.rs");
        assert!(diff.old_highlights.is_some());
        assert!(diff.new_highlights.is_none());
    }

    #[test]
    fn a_path_with_no_folder_has_no_diff() {
        let diff = FileDiff::read(Path::new("/"), None).expect("read once");
        assert!(diff.notice.is_some(), "and says why");
        assert_eq!((diff.old_content, diff.new_content), Default::default());
        assert!(diff.hunks.is_empty());
    }

    /// The bug: a file that is no longer text read "No changes".
    #[test]
    fn a_file_that_is_not_text_says_so() {
        let repo = changed();
        for bytes in [&b"caf\xe9\n"[..], b"zero\0byte"] {
            std::fs::write(repo.root().join("tracked.txt"), bytes).unwrap();
            let diff = diff_of(&repo, "tracked.txt");
            assert_eq!(diff.notice.as_deref(), Some(NOT_TEXT));
            assert!(diff.hunks.is_empty());
        }
        repo.git(&["commit", "-qam", "not text"]);
        repo.write("tracked.txt", "text again\n");
        assert_eq!(
            diff_of(&repo, "tracked.txt").notice.as_deref(),
            Some(NOT_TEXT)
        );
    }

    #[test]
    fn a_huge_file_is_not_read() {
        let repo = changed();
        let file = std::fs::File::create(repo.root().join("new.txt")).unwrap();
        file.set_len(MAX_TEXT_FILE_BYTES + 1).unwrap();
        assert_eq!(diff_of(&repo, "new.txt").notice.as_deref(), Some(TOO_LARGE));
    }

    #[test]
    fn a_repository_inside_says_what_it_is() {
        let repo = changed();
        repo.write("inner/a.txt", "");
        repo.git(&["init", "-q", "inner"]);
        assert_eq!(diff_of(&repo, "inner").notice.as_deref(), Some(A_FOLDER));
    }

    /// The bug: with git failing the pane read "No changes".
    #[test]
    fn a_file_git_cant_answer_for_says_why() {
        let repo = changed();
        std::fs::write(repo.root().join(".git/config"), "[broken").unwrap();
        let notice = diff_of(&repo, "tracked.txt").notice.expect("a reason");
        assert!(notice.contains("config"), "{notice}");
    }

    /// Whatever the user set up for `git diff` on the command line.
    #[test]
    fn the_users_own_settings_change_nothing() {
        let repo = changed();
        let before = diff_of(&repo, "tracked.txt");
        repo.git(&["config", "color.ui", "always"]);
        repo.git(&["config", "diff.external", "false"]);
        repo.git(&["config", "diff.mnemonicPrefix", "true"]);
        std::fs::write(repo.root().join(".git/info/attributes"), "*.txt -diff\n").unwrap();
        assert_eq!(diff_of(&repo, "tracked.txt"), before);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_shows_where_it_points() {
        let repo = TestRepo::empty();
        std::os::unix::fs::symlink("old target", repo.root().join("link")).unwrap();
        repo.commit(&[]);
        std::fs::remove_file(repo.root().join("link")).unwrap();
        std::os::unix::fs::symlink("new target", repo.root().join("link")).unwrap();
        let diff = diff_of(&repo, "link");
        assert_eq!(diff.old_content, "old target");
        assert_eq!(diff.new_content, "new target");
        assert_eq!(diff.hunks.len(), 1);
    }
}
