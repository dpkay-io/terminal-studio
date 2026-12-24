//! Whether a terminal in the app shows what its console does (Windows).
//! Between the shell and the app sits the system's console, which draws in
//! its own time: once both show the same, everything has arrived.
//!
//! A restored session is the one exception. The app puts the saved output
//! into its own terminal before the shell starts, and tells the console only
//! which line the cursor is on. So the console has empty rows where the
//! terminal has that text, until the console draws those rows again.

use std::collections::BTreeMap;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

/// What a console shows, and so how large it is.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct ConsoleScreen {
    pub(super) columns: usize,
    pub(super) rows: Vec<String>,
}

impl ConsoleScreen {
    /// Columns and rows.
    pub(super) fn size(&self) -> (usize, usize) {
        (self.columns, self.rows.len())
    }
}

/// By session: the rows its terminal showed before its shell started, down
/// to the last with text.
static RESTORED: Mutex<BTreeMap<u32, Vec<String>>> = Mutex::new(BTreeMap::new());

/// Called for every new session, before anything its shell prints is read.
/// Sessions are numbered from 1 again after a restart, so also for one
/// without restored text.
pub(super) fn starts_with(session: u32, mut rows: Vec<String>) {
    drop_empty_end(&mut rows);
    RESTORED.lock().insert(session, rows);
}

pub(super) fn restored(session: u32) -> Vec<String> {
    RESTORED.lock().get(&session).cloned().unwrap_or_default()
}

/// Whether `terminal` shows what `console` does, but for the `restored` rows
/// the console knows nothing of. Those that have not scrolled out yet are at
/// the top, every one of them as it was put there, and where the console is
/// empty. Once the console has drawn over them, none may be left.
pub(super) fn agree(terminal: &[String], console: &[String], restored: &[String]) -> bool {
    let shown = plain(terminal);
    (0..=restored.len()).any(|scrolled_out| {
        let left = &restored[scrolled_out..];
        let is_there = terminal.starts_with(left)
            && plain(&console[..left.len().min(console.len())]).is_empty();
        let mut expected = console.to_vec();
        expected.splice(..left.len().min(console.len()), left.iter().cloned());
        is_there && plain(&expected) == shown
    })
}

/// What two screens must agree on. Only the plain characters: a console
/// gives wide and composed ones back in its own way.
fn plain(rows: &[String]) -> Vec<String> {
    let letters = |row: &String| row.chars().filter(char::is_ascii_graphic).collect();
    let mut rows: Vec<String> = rows.iter().map(letters).collect();
    drop_empty_end(&mut rows);
    rows
}

fn drop_empty_end(rows: &mut Vec<String>) {
    while rows.last().is_some_and(String::is_empty) {
        rows.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(rows: &[&str]) -> Vec<String> {
        rows.iter().map(ToString::to_string).collect()
    }

    fn agrees(terminal: &[&str], console: &[&str], restored: &[&str]) -> bool {
        agree(&rows(terminal), &rows(console), &rows(restored))
    }

    const RESTORED: [&str; 2] = ["ts$", "── restored session ──"];

    #[test]
    fn screens_are_compared_by_their_plain_characters() {
        assert!(agrees(&["a é b  ", "", ""], &["a  b"], &[]));
        assert!(!agrees(&["", "a"], &["a"], &[]));
        assert!(!agrees(&["a"], &["", "a"], &[]));
    }

    #[test]
    fn restored_rows_may_stand_where_the_console_is_empty() {
        let [first, second] = RESTORED;
        assert!(agrees(&[first, second, "ts$"], &["", "", "ts$"], &RESTORED));
        // Without the restored text it is what it was before: not the same.
        assert!(!agrees(&[first, second, "ts$"], &["", "", "ts$"], &[]));
        // One of them has scrolled out.
        assert!(agrees(
            &[second, "ts$ ls", "a"],
            &["", "ts$ ls", "a"],
            &RESTORED
        ));
        // Or both, or the console has drawn over them.
        assert!(agrees(&["ts$ ls", "a"], &["ts$ ls", "a"], &RESTORED));
        assert!(agrees(&["", "", "ts$"], &["", "", "ts$"], &RESTORED));
    }

    #[test]
    fn what_the_shell_prints_later_is_still_waited_for() {
        let [first, second] = RESTORED;
        let before = [first, second, "ts$"];
        // Output, output that scrolls, and a cleared screen.
        assert!(!agrees(&before, &["", "", "ts$ ls", "a"], &RESTORED));
        assert!(!agrees(&before, &["", "ts$ ls", "a"], &RESTORED));
        assert!(!agrees(&before, &["ts$"], &RESTORED));
        assert!(!agrees(&[first, second], &["", "", "ts$"], &RESTORED));
    }

    #[test]
    fn nothing_but_the_restored_text_is_let_through() {
        let [first, second] = RESTORED;
        let console = ["", "", "ts$"];
        for terminal in [
            [first, "", "ts$"], // drawn over by half
            ["", second, "ts$"],
            [second, first, "ts$"],
            [first, "something else", "ts$"],
            [first, "restored session", "ts$"], // its line is gone
            [first, second, "ts$ x"],
        ] {
            assert!(!agrees(&terminal, &console, &RESTORED), "{terminal:?}");
        }
        // The console has text of its own there.
        assert!(!agrees(
            &[first, second, "ts$"],
            &["x", "", "ts$"],
            &RESTORED
        ));
    }
}
