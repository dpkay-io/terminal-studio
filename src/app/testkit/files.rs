//! What changed on disk between two recorded steps: in the app's data folder
//! and in the folders a scenario works with.
//!
//! The rules here that change what is written down are listed, with their
//! reasons, in `tests/recordings/README.md`. Add one only for something that
//! can differ between two runs of the same program, and with a test.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Never looked into: git's own files (their times and hashes of times).
const SKIPPED_FOLDER: &str = ".git";
const SESSION_FILE: &str = "session.json";
const COMPRESSED: &str = "zst";

/// Every file's bytes, by the name it is written down with.
type Contents = BTreeMap<String, Vec<u8>>;

pub(super) struct FileWatch {
    /// A folder, and what its files' names start with.
    roots: Vec<(PathBuf, &'static str)>,
    before: Contents,
}

impl FileWatch {
    /// Starts from the files there are now.
    pub(super) fn start(data: PathBuf, work: PathBuf) -> FileWatch {
        let mut watch = FileWatch {
            roots: vec![(data, "data"), (work, "work")],
            before: Contents::new(),
        };
        watch.before = watch.read_all();
        watch
    }

    /// The files made, changed and deleted since the last call.
    pub(super) fn changes(&mut self) -> Vec<String> {
        let now = self.read_all();
        let mut lines = Vec::new();
        for (name, bytes) in &now {
            let what = match self.before.get(name) {
                Some(old) if old == bytes => continue,
                Some(_) => "changed",
                None => "new",
            };
            lines.push(format!("{what} {name}"));
            lines.extend(contents(name, bytes));
        }
        let gone = self.before.keys().filter(|name| !now.contains_key(*name));
        lines.extend(gone.map(|name| format!("deleted {name}")));
        self.before = now;
        lines
    }

    fn read_all(&self) -> Contents {
        let mut files = Contents::new();
        for (root, name) in &self.roots {
            read_folder(root, name, &mut files);
        }
        files
    }
}

fn read_folder(dir: &Path, name: &str, files: &mut Contents) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let name = format!("{name}/{file_name}");
        let path = entry.path();
        if path.is_dir() {
            if file_name != SKIPPED_FOLDER {
                read_folder(&path, &name, files);
            }
        } else if let Ok(bytes) = std::fs::read(&path) {
            files.insert(name, bytes);
        }
    }
}

/// A file's text, a line each, indented under its name.
fn contents(name: &str, bytes: &[u8]) -> Vec<String> {
    let extension = Path::new(name).extension().unwrap_or_default();
    // What was compressed is what matters, not how.
    let unpacked = (extension == COMPRESSED)
        .then(|| zstd::decode_all(bytes).ok())
        .flatten();
    let bytes = unpacked.as_deref().unwrap_or(bytes);
    let Ok(text) = std::str::from_utf8(bytes) else {
        return vec![format!("  {} bytes: {}", bytes.len(), bytes.escape_ascii())];
    };
    let sorted = name.ends_with(SESSION_FILE).then(|| sort_unordered(text));
    let text = sorted.flatten().unwrap_or_else(|| text.to_owned());
    let mut lines: Vec<String> = text
        .split_terminator('\n') // `lines` would drop a `\r`
        .map(|line| format!("  {}", visible(line)))
        .collect();
    if !text.is_empty() && !text.ends_with('\n') {
        // Told apart from the same text with a line break at the end.
        lines.push("  (no line break at the end)".into());
    }
    lines
}

/// `text` with control characters written out.
pub(super) fn visible(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\x1b' => "\\e".to_owned(),
            '\\' => "\\\\".to_owned(),
            c if c.is_control() => c.escape_default().to_string(),
            c => c.to_string(),
        })
        .collect()
}

/// `session.json` with the lists sorted that the app keeps in hash maps:
/// their order changes from run to run and means nothing to the app. The
/// fields come out in alphabetical order. `None` if it is no JSON.
fn sort_unordered(text: &str) -> Option<String> {
    const UNORDERED: [&str; 3] = [
        "/group_layout/groups",
        "/last_pane_per_group",
        "/shown_md_tabs",
    ];
    let mut session: serde_json::Value = serde_json::from_str(text).ok()?;
    for list in UNORDERED {
        if let Some(serde_json::Value::Array(items)) = session.pointer_mut(list) {
            items.sort_by_key(ToString::to_string);
        }
    }
    serde_json::to_string_pretty(&session).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(groups: &str, panes: &str) -> String {
        format!(
            r#"{{"panes":{panes},"nav_order":[1,0],"group_layout":{{"groups":{groups}}},
               "last_pane_per_group":[[null,1],[7,0]],"shown_md_tabs":["b.md","a.md"]}}"#
        )
    }

    #[test]
    fn only_lists_without_an_order_are_sorted() {
        let one = session(r#"[{"id":1},{"id":2}]"#, r#"["x","y"]"#);
        let other = session(r#"[{"id":2},{"id":1}]"#, r#"["x","y"]"#);
        assert_eq!(sort_unordered(&one), sort_unordered(&other));

        // The order of panes is the app's, and what is in a split matters.
        let swapped = session(r#"[{"id":1},{"id":2}]"#, r#"["y","x"]"#);
        assert_ne!(sort_unordered(&one), sort_unordered(&swapped));
        let split = session(r#"[{"id":1},{"id":3}]"#, r#"["x","y"]"#);
        assert_ne!(sort_unordered(&one), sort_unordered(&split));
        let sorted = sort_unordered(&one).unwrap();
        assert!(sorted.contains("1,\n    0"), "nav_order as saved: {sorted}");
        assert_eq!(sort_unordered("no json"), None);
    }

    #[test]
    fn scrollback_files_are_read_unpacked() {
        let packed = zstd::encode_all(&b"\x1b[31mred\r\n"[..], 3).unwrap();
        assert_eq!(contents("data/1.zst", &packed), ["  \\e[31mred\\r"]);
        // A broken one shows as the bytes it is.
        assert_eq!(
            contents("data/1.zst", b"\xff\x00"),
            ["  2 bytes: \\xff\\x00"]
        );
    }

    #[test]
    fn only_changes_since_the_last_step_are_told() {
        let temp = tempfile::tempdir().unwrap();
        let (data, work) = (temp.path().join("d"), temp.path().join("w"));
        std::fs::create_dir_all(work.join(SKIPPED_FOLDER)).unwrap();
        std::fs::create_dir(&data).unwrap();
        std::fs::write(work.join("seen.txt"), "old\n").unwrap();
        let mut watch = FileWatch::start(data.clone(), work.clone());
        assert!(watch.changes().is_empty());

        std::fs::write(work.join("seen.txt"), "new").unwrap();
        std::fs::write(work.join(".git/index"), "x").unwrap();
        std::fs::write(data.join("a.json"), "{}\n").unwrap();
        assert_eq!(
            watch.changes(),
            [
                "new data/a.json",
                "  {}",
                "changed work/seen.txt",
                "  new",
                "  (no line break at the end)",
            ]
        );
        std::fs::remove_file(data.join("a.json")).unwrap();
        assert_eq!(watch.changes(), ["deleted data/a.json"]);
    }
}
