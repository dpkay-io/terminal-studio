//! Pure parsing of `git status --porcelain` output, with no UI dependencies.

/// The kind of change a file has undergone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileChangeKind {
    Modified,
    Added,
    Deleted,
    Renamed,
    Untracked,
    Conflicted,
}

/// A single entry from `git status --porcelain` output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitFileStatus {
    pub kind: FileChangeKind,
    pub path: String,
    /// For renamed files, the original (source) path before the rename.
    pub original_path: Option<String>,
    pub staged: bool,
}

/// Unquote a git path that may be C-style quoted.
///
/// Git's `--porcelain` output quotes filenames containing non-ASCII or special
/// characters using C-style escaping: `"\303\251file"` for `éfile`.
/// This function strips the outer quotes, processes escape sequences
/// (`\\`, `\"`, `\n` and the like, `\NNN` octal), and interprets the result as UTF-8.
fn unquote_git_path(s: &str) -> String {
    if !(s.starts_with('"') && s.ends_with('"') && s.len() >= 2) {
        return s.to_string();
    }
    let inner = &s[1..s.len() - 1];
    let mut bytes: Vec<u8> = Vec::with_capacity(inner.len());
    let mut chars = inner.bytes().peekable();
    while let Some(b) = chars.next() {
        if b == b'\\' {
            match chars.next() {
                Some(b'\\') => bytes.push(b'\\'),
                Some(b'"') => bytes.push(b'"'),
                Some(b'n') => bytes.push(b'\n'),
                Some(b't') => bytes.push(b'\t'),
                Some(b'r') => bytes.push(b'\r'),
                Some(b'a') => bytes.push(0x07),
                Some(b'b') => bytes.push(0x08),
                Some(b'v') => bytes.push(0x0B),
                Some(b'f') => bytes.push(0x0C),
                Some(d @ b'0'..=b'7') => {
                    // Octal escape: up to 3 digits
                    let mut val: u8 = d - b'0';
                    for _ in 0..2 {
                        if let Some(&next) = chars.peek() {
                            if (b'0'..=b'7').contains(&next) {
                                // Past `\377` is no byte: git never writes it.
                                val = val.wrapping_mul(8).wrapping_add(next - b'0');
                                chars.next();
                            } else {
                                break;
                            }
                        }
                    }
                    bytes.push(val);
                }
                Some(other) => {
                    bytes.push(b'\\');
                    bytes.push(other);
                }
                None => bytes.push(b'\\'),
            }
        } else {
            bytes.push(b);
        }
    }
    String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

/// For renamed files, extract `(new_path, Some(old_path))` from `"old -> new"`.
/// For non-renames, returns `(path, None)`.
fn extract_rename_paths(raw: &str) -> (String, Option<String>) {
    if let Some(idx) = raw.find(" -> ") {
        let old = unquote_git_path(raw[..idx].trim());
        let new = unquote_git_path(raw[idx + 4..].trim());
        (new, Some(old))
    } else {
        (unquote_git_path(raw), None)
    }
}

/// The kind a letter of the staged or the unstaged column stands for.
fn kind_of(letter: u8) -> Option<FileChangeKind> {
    match letter {
        // `T`: a file that became a symlink, or the other way round.
        b'M' | b'T' => Some(FileChangeKind::Modified),
        // `C`: a copy, with `status.renames = copies`.
        b'A' | b'C' => Some(FileChangeKind::Added),
        b'D' => Some(FileChangeKind::Deleted),
        b'R' => Some(FileChangeKind::Renamed),
        _ => None,
    }
}

/// Whether both sides of a merge touched the file and git left it to the user.
fn is_unmerged(x: u8, y: u8) -> bool {
    x == b'U' || y == b'U' || (x == y && matches!(x, b'A' | b'D'))
}

/// Parse the full output of `git status --porcelain` into a list of
/// [`GitFileStatus`] entries.
///
/// Each porcelain line has the format `XY path`, where X is the index
/// (staged) status and Y is the working-tree (unstaged) status.  A single
/// file can appear as both staged *and* unstaged if it has changes in both
/// areas.
pub fn parse_git_status(output: &str) -> Vec<GitFileStatus> {
    let mut entries = Vec::new();
    for line in output.lines() {
        let (Some(&[x, y]), Some(raw_path)) = (line.as_bytes().first_chunk::<2>(), line.get(3..))
        else {
            continue;
        };
        let has_two_paths = [x, y].iter().any(|letter| matches!(letter, b'R' | b'C'));
        let (path, original_path) = if has_two_paths {
            extract_rename_paths(raw_path)
        } else {
            (unquote_git_path(raw_path), None)
        };
        let mut push = |kind: FileChangeKind, staged: bool| {
            entries.push(GitFileStatus {
                kind,
                path: path.clone(),
                original_path: original_path
                    .clone()
                    .filter(|_| kind == FileChangeKind::Renamed),
                staged,
            });
        };
        if is_unmerged(x, y) {
            push(FileChangeKind::Conflicted, false);
        } else if x == b'?' {
            push(FileChangeKind::Untracked, false);
        } else {
            if let Some(kind) = kind_of(x) {
                push(kind, true);
            }
            if let Some(kind) = kind_of(y) {
                push(kind, false);
            }
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_output() {
        let entries = parse_git_status("");
        assert!(entries.is_empty());
    }

    #[test]
    fn staged_modified_file() {
        let entries = parse_git_status("M  src/app.rs\n");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].kind, FileChangeKind::Modified);
        assert_eq!(entries[0].path, "src/app.rs");
        assert!(entries[0].staged);
    }

    #[test]
    fn staged_added_file() {
        let entries = parse_git_status("A  src/new.rs\n");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].kind, FileChangeKind::Added);
        assert_eq!(entries[0].path, "src/new.rs");
        assert!(entries[0].staged);
    }

    #[test]
    fn staged_deleted_file() {
        let entries = parse_git_status("D  src/old.rs\n");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].kind, FileChangeKind::Deleted);
        assert_eq!(entries[0].path, "src/old.rs");
        assert!(entries[0].staged);
    }

    #[test]
    fn staged_renamed_file() {
        let entries = parse_git_status("R  old.rs -> new.rs\n");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].kind, FileChangeKind::Renamed);
        assert_eq!(entries[0].path, "new.rs");
        assert_eq!(entries[0].original_path, Some("old.rs".to_string()));
        assert!(entries[0].staged);
    }

    #[test]
    fn unstaged_modified_file() {
        let entries = parse_git_status(" M src/app.rs\n");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].kind, FileChangeKind::Modified);
        assert_eq!(entries[0].path, "src/app.rs");
        assert!(!entries[0].staged);
    }

    #[test]
    fn unstaged_deleted_file() {
        let entries = parse_git_status(" D src/gone.rs\n");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].kind, FileChangeKind::Deleted);
        assert_eq!(entries[0].path, "src/gone.rs");
        assert!(!entries[0].staged);
    }

    #[test]
    fn untracked_file() {
        let entries = parse_git_status("?? newfile.txt\n");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].kind, FileChangeKind::Untracked);
        assert_eq!(entries[0].path, "newfile.txt");
        assert!(!entries[0].staged);
    }

    #[test]
    fn both_staged_and_unstaged() {
        // File modified in index AND working tree
        let entries = parse_git_status("MM src/app.rs\n");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].kind, FileChangeKind::Modified);
        assert!(entries[0].staged);
        assert_eq!(entries[1].kind, FileChangeKind::Modified);
        assert!(!entries[1].staged);
    }

    #[test]
    fn multiple_files() {
        let input = "M  src/app.rs\n?? newfile.txt\n D src/gone.rs\nA  src/added.rs\n";
        let entries = parse_git_status(input);
        assert_eq!(entries.len(), 4);

        assert_eq!(entries[0].kind, FileChangeKind::Modified);
        assert!(entries[0].staged);
        assert_eq!(entries[0].path, "src/app.rs");

        assert_eq!(entries[1].kind, FileChangeKind::Untracked);
        assert!(!entries[1].staged);
        assert_eq!(entries[1].path, "newfile.txt");

        assert_eq!(entries[2].kind, FileChangeKind::Deleted);
        assert!(!entries[2].staged);
        assert_eq!(entries[2].path, "src/gone.rs");

        assert_eq!(entries[3].kind, FileChangeKind::Added);
        assert!(entries[3].staged);
        assert_eq!(entries[3].path, "src/added.rs");
    }

    #[test]
    fn short_lines_are_skipped() {
        // Lines shorter than 3 chars should be ignored
        let entries = parse_git_status("M\n??\nM  ok.rs\n");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].path, "ok.rs");
    }

    #[test]
    fn unquote_plain_path() {
        assert_eq!(unquote_git_path("src/app.rs"), "src/app.rs");
    }

    #[test]
    fn unquote_c_style_octal_utf8() {
        // "\303\251file" is the C-style quoted form of "éfile" (UTF-8: 0xC3 0xA9)
        assert_eq!(unquote_git_path(r#""\303\251file""#), "\u{00e9}file");
    }

    #[test]
    fn unquote_backslash_escapes() {
        assert_eq!(unquote_git_path(r#""a\\b""#), "a\\b");
        assert_eq!(unquote_git_path(r#""a\"b""#), "a\"b");
        assert_eq!(unquote_git_path(r#""a\nb""#), "a\nb");
        assert_eq!(unquote_git_path(r#""a\tb""#), "a\tb");
    }

    #[test]
    fn quoted_path_in_status() {
        // Git outputs: ?? "\303\251file"  (C-style quoted octal)
        let input = "?? \"\\303\\251file\"\n";
        let entries = parse_git_status(input);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].path, "\u{00e9}file");
    }

    #[test]
    fn renamed_file_path_is_destination() {
        let entries = parse_git_status("R  src/old.rs -> src/new.rs\n");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].path, "src/new.rs");
        assert_eq!(entries[0].original_path, Some("src/old.rs".to_string()));
    }

    #[test]
    fn renamed_file_with_quoted_paths() {
        // Both old and new names contain non-ASCII (C-style quoted)
        let input = "R  \"\\303\\251old\" -> \"\\303\\251new\"\n";
        let entries = parse_git_status(input);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].path, "\u{00e9}new");
        assert_eq!(entries[0].original_path, Some("\u{00e9}old".to_string()));
    }

    #[test]
    fn unmerged_both_modified() {
        let entries = parse_git_status("UU src/conflict.rs\n");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].kind, FileChangeKind::Conflicted);
        assert_eq!(entries[0].path, "src/conflict.rs");
        assert!(!entries[0].staged);
    }

    #[test]
    fn unmerged_both_added() {
        let entries = parse_git_status("AA src/both_added.rs\n");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].kind, FileChangeKind::Conflicted);
        assert_eq!(entries[0].path, "src/both_added.rs");
        assert!(!entries[0].staged);
    }

    #[test]
    fn unmerged_delete_modify() {
        let entries = parse_git_status("DU src/del_mod.rs\n");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].kind, FileChangeKind::Conflicted);
    }

    #[test]
    fn unmerged_modify_delete() {
        let entries = parse_git_status("UD src/mod_del.rs\n");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].kind, FileChangeKind::Conflicted);
    }

    #[test]
    fn conflicted_mixed_with_normal() {
        let input = "M  src/ok.rs\nUU src/conflict.rs\n?? new.txt\n";
        let entries = parse_git_status(input);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].kind, FileChangeKind::Modified);
        assert_eq!(entries[1].kind, FileChangeKind::Conflicted);
        assert_eq!(entries[2].kind, FileChangeKind::Untracked);
    }

    #[test]
    fn every_unmerged_state_is_a_conflict() {
        for state in ["DD", "AU", "UD", "UA", "DU", "AA", "UU"] {
            let entries = parse_git_status(&format!("{state} a.txt\n"));
            assert_eq!(entries.len(), 1, "{state}");
            assert_eq!(entries[0].kind, FileChangeKind::Conflicted, "{state}");
            assert!(!entries[0].staged, "{state}");
        }
    }

    #[test]
    fn a_changed_type_an_intent_to_add_and_a_copy_are_listed() {
        let entries = parse_git_status("T  link\n A planned.txt\nC  a.txt -> b.txt\n");
        let listed: Vec<_> = entries
            .iter()
            .map(|e| (e.path.as_str(), e.kind, e.staged))
            .collect();
        assert_eq!(
            listed,
            [
                ("link", FileChangeKind::Modified, true),
                ("planned.txt", FileChangeKind::Added, false),
                ("b.txt", FileChangeKind::Added, true),
            ]
        );
    }

    #[test]
    fn a_renamed_file_changed_since_is_listed_twice() {
        let entries = parse_git_status("RM old.rs -> new.rs\n");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].original_path.as_deref(), Some("old.rs"));
        assert_eq!(entries[1].kind, FileChangeKind::Modified);
        assert_eq!(entries[1].path, "new.rs");
        assert_eq!(entries[1].original_path, None);
    }

    #[test]
    fn an_escape_past_a_byte_is_no_crash() {
        assert_eq!(unquote_git_path(r#""\777""#).chars().count(), 1);
    }
}
