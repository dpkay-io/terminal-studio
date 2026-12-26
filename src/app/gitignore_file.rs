//! Adding a pattern to a `.gitignore`, whatever that file already holds.

use std::io::{self, Write as _};
use std::path::Path;

/// Characters with a meaning of their own in a pattern.
const SPECIAL: [char; 4] = ['\\', '*', '?', '['];
/// Those that have one at its start.
const SPECIAL_FIRST: [char; 2] = ['#', '!'];

/// The pattern that stands for the file `path` (as git names it) alone: not
/// for others its name would match as a pattern, nor for one of that name in
/// another folder.
pub(super) fn pattern_for(path: &str) -> String {
    let name = path.trim_end_matches(' ');
    let trailing_spaces = path.len() - name.len();
    let mut pattern = String::with_capacity(path.len() + 1);
    let in_a_folder = path.trim_end_matches('/').contains('/');
    if !in_a_folder {
        // A pattern with no folder in it counts in every one.
        pattern.push('/');
    } else if name.starts_with(SPECIAL_FIRST) {
        pattern.push('\\');
    }
    for c in name.chars() {
        if SPECIAL.contains(&c) {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push_str(&"\\ ".repeat(trailing_spaces));
    pattern
}

/// Appends `pattern` as a line of its own unless the file has it. What is in
/// the file stays, byte for byte: a file that can't be read is an error, not
/// an empty one, and one that isn't UTF-8 is nothing special. Spaces before a
/// name are part of it, for git too.
pub(super) fn add_pattern(gitignore: &Path, pattern: &str) -> io::Result<()> {
    let held = match std::fs::read(gitignore) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        read => read?,
    };
    if held
        .split(|byte| *byte == b'\n')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
        .any(|line| line == pattern.as_bytes() || line.trim_ascii_end() == pattern.as_bytes())
    {
        return Ok(());
    }
    let ends_a_line = held.last().is_none_or(|byte| *byte == b'\n');
    let line = format!("{}{pattern}\n", if ends_a_line { "" } else { "\n" });
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(gitignore)?
        .write_all(line.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a file that held `before` holds once `pattern` was added.
    fn added(before: &[u8], pattern: &str) -> Vec<u8> {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(".gitignore");
        std::fs::write(&file, before).unwrap();
        add_pattern(&file, pattern).unwrap();
        std::fs::read(&file).unwrap()
    }

    #[test]
    fn a_pattern_is_a_line_of_its_own() {
        assert_eq!(added(b"*.log\n", "a.txt"), b"*.log\na.txt\n");
        assert_eq!(added(b"*.log", "a.txt"), b"*.log\na.txt\n");
        assert_eq!(added(b"", "a.txt"), b"a.txt\n");
    }

    #[test]
    fn a_pattern_the_file_has_is_not_added_again() {
        for held in [&b"a.txt\n"[..], b"*.log\r\na.txt\r\n", b"a.txt  "] {
            assert_eq!(added(held, "a.txt"), held);
        }
    }

    #[test]
    fn a_name_that_starts_with_a_space_is_another_one() {
        assert_eq!(added(b"a.txt\n", " a.txt"), b"a.txt\n a.txt\n");
        assert_eq!(added(b" a.txt\n", "a.txt"), b" a.txt\na.txt\n");
        assert_eq!(added(b"a.txt \n", "a.txt "), b"a.txt \n", "once");
    }

    #[test]
    fn a_file_that_is_not_utf8_keeps_everything() {
        let held = b"# caf\xe9\n*.log\ntarget/\n";
        let mut expected = held.to_vec();
        expected.extend_from_slice(b"secret.env\n");
        assert_eq!(added(held, "secret.env"), expected);
    }

    #[test]
    fn a_missing_file_is_created_and_an_unreadable_one_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(".gitignore");
        add_pattern(&file, "a.txt").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"a.txt\n");
        let folder = dir.path().join("folder");
        std::fs::create_dir(&folder).unwrap();
        assert!(add_pattern(&folder, "a.txt").is_err());
    }

    #[test]
    fn a_name_stands_for_itself() {
        for (name, pattern) in [
            ("target/a b.txt", "target/a b.txt"),
            ("draft[1].txt", "/draft\\[1].txt"),
            ("what?*.txt", "/what\\?\\*.txt"),
            ("back\\slash", "/back\\\\slash"),
            ("#notes", "/#notes"),
            ("#a/notes", "\\#a/notes"),
            ("!now", "/!now"),
            ("a#b!", "/a#b!"),
            ("ends in two  ", "/ends in two\\ \\ "),
        ] {
            assert_eq!(pattern_for(name), pattern);
        }
    }
}
