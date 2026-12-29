//! Markdown files named in a line of text.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;

static MD_PATH_REGEX: OnceLock<Regex> = OnceLock::new();

fn md_path_regex() -> &'static Regex {
    MD_PATH_REGEX.get_or_init(|| {
        Regex::new(r"(?:(?:[A-Za-z]:|\.\.?)?[\\/])?(?:[\w.~\-]+[\\/])*[\w.~\-]+\.md\b").unwrap()
    })
}

/// The Markdown files named in `text` that exist, relative names from `cwd`,
/// and where they stand, in bytes.
pub fn detect_md_paths(text: &str, cwd: &Path) -> Vec<(Range<usize>, PathBuf)> {
    let is_in_url = |start: usize| start >= 3 && text[..start].ends_with("://");
    md_path_regex()
        .find_iter(text)
        .filter(|found| !is_in_url(found.start()))
        .filter_map(|found| {
            let named = Path::new(found.as_str());
            let path = if named.is_absolute() {
                named.to_path_buf()
            } else if !cwd.as_os_str().is_empty() {
                cwd.join(named)
            } else {
                return None;
            };
            path.is_file().then(|| (found.range(), path))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn test_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("md_detect_test_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn detect_absolute_path_with_empty_cwd() {
        let dir = test_dir("abs_empty_cwd");
        let md_file = dir.join("test.md");
        std::fs::File::create(&md_file)
            .unwrap()
            .write_all(b"# hello")
            .unwrap();

        let abs = md_file.to_string_lossy().to_string();
        let text = format!("Created {abs}");
        let results = detect_md_paths(&text, Path::new(""));
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].1, md_file);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn relative_path_skipped_with_empty_cwd() {
        let text = "memory/plan.md".to_string();
        let results = detect_md_paths(&text, Path::new(""));
        assert!(results.is_empty());
    }

    #[test]
    fn relative_path_resolved_with_cwd() {
        let dir = test_dir("rel_with_cwd");
        let sub = dir.join("docs");
        std::fs::create_dir(&sub).unwrap();
        let md_file = sub.join("plan.md");
        std::fs::File::create(&md_file)
            .unwrap()
            .write_all(b"# plan")
            .unwrap();

        let text = "docs/plan.md".to_string();
        let results = detect_md_paths(&text, &dir);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].1, md_file);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn url_with_md_extension_is_skipped() {
        let text = "https://example.com/readme.md".to_string();
        let results = detect_md_paths(&text, Path::new(""));
        assert!(results.is_empty());
    }

    #[test]
    fn multiple_md_paths_on_same_line() {
        let dir = test_dir("multi_same_line");
        let a = dir.join("a.md");
        let b = dir.join("b.md");
        std::fs::File::create(&a).unwrap();
        std::fs::File::create(&b).unwrap();

        let text = "a.md and b.md".to_string();
        let results = detect_md_paths(&text, &dir);
        assert_eq!(results.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nonexistent_file_not_detected() {
        let dir = test_dir("nonexistent");
        let text = "ghost.md".to_string();
        let results = detect_md_paths(&text, &dir);
        assert!(results.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
