//! Whether a terminal in the app shows what its console does (Windows).
//! Between the shell and the app sits the system's console, which draws in
//! its own time: once both show the same, everything has arrived.
//!
//! The two are allowed to differ in what the console can't know:
//!
//! - **Restored text.** The app puts the saved output into its own terminal
//!   before the shell starts, and tells the console only which row the
//!   cursor is on. The console has empty rows there.
//! - **Lines from before.** A terminal that gets taller shows lines again
//!   that had scrolled out. A console keeps none, and gets empty rows at the
//!   bottom. From then on its rows stand higher than the terminal's, by one
//!   less with every line the terminal scrolls and the console does not.
//!   (Or it moves the terminal's rows up again, to where its own are.)
//!
//! Both are worked out, not guessed: the restored text by resizing a copy of
//! it as the terminal was resized, the lines from before by doing the same
//! with a copy made whenever the app is at rest, the shift by where the
//! cursors are right after a resize, when nothing else is under way.

use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

use alacritty_terminal::grid::{Dimensions, Grid};
use alacritty_terminal::term::cell::Cell;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use super::terminal_screen::{lines, TerminalScreen};
use crate::terminal::Session;

/// What a console shows, and so how large it is.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct ConsoleScreen {
    pub(super) columns: usize,
    pub(super) rows: Vec<String>,
    /// The cursor's row.
    pub(super) cursor: usize,
}

impl ConsoleScreen {
    /// Columns and rows.
    pub(super) fn size(&self) -> (usize, usize) {
        (self.columns, self.rows.len())
    }
}

/// By session.
static PAIRS: Mutex<BTreeMap<u32, Pair>> = Mutex::new(BTreeMap::new());

/// Called for every new session, before anything its shell prints is read.
/// Sessions are numbered from 1 again after a restart.
pub(super) fn starts(id: u32, session: &Session) {
    PAIRS.lock().insert(id, Pair::new(session));
}

/// Called after every frame, the only time a terminal is resized. Whether
/// it was.
pub(super) fn has_size(id: u32, columns: usize, rows: usize) -> bool {
    let mut pairs = PAIRS.lock();
    pairs
        .get_mut(&id)
        .is_some_and(|pair| pair.has_size(columns, rows))
}

/// Called with a terminal at rest: it holds what it should.
pub(super) fn is_at_rest(id: u32, session: &Session) {
    if let Some(pair) = PAIRS.lock().get_mut(&id) {
        pair.is_at_rest(session);
    }
}

/// Whether both show the same, but for what the console can't know.
pub(super) fn agree(id: u32, terminal: &TerminalScreen, console: &ConsoleScreen) -> bool {
    let mut pairs = PAIRS.lock();
    pairs
        .get_mut(&id)
        .is_some_and(|pair| pair.agree(terminal, console))
}

/// A terminal and its console.
struct Pair {
    /// The terminal as it was before its shell started, resized since as it
    /// was.
    restored: Grid<Cell>,
    /// The terminal when it was last at rest, resized since as it was, and
    /// its `content_generation` then.
    before: Grid<Cell>,
    generation: u64,
    /// It was resized, and has not been compared since.
    resized: bool,
    /// How much higher the console's rows stood then, and how many lines the
    /// terminal had scrolled out.
    shift: usize,
    history: usize,
}

impl Pair {
    fn new(session: &Session) -> Pair {
        Pair {
            restored: session.term.grid().clone(),
            before: session.term.grid().clone(),
            generation: session.content_generation().load(Ordering::Acquire),
            resized: false,
            shift: 0,
            history: 0,
        }
    }

    fn has_size(&mut self, columns: usize, rows: usize) -> bool {
        let size = (self.restored.columns(), self.restored.screen_lines());
        let resized = size != (columns, rows);
        if resized {
            eprintln!("a terminal is {columns}×{rows} now, it was {size:?}");
            self.restored.resize(true, rows, columns);
            self.before.resize(true, rows, columns);
            self.resized = true;
        }
        resized
    }

    fn is_at_rest(&mut self, session: &Session) {
        let generation = session.content_generation().load(Ordering::Acquire);
        if self.generation != generation {
            self.before = session.term.grid().clone();
            self.generation = generation;
        }
    }

    fn agree(&mut self, terminal: &TerminalScreen, console: &ConsoleScreen) -> bool {
        if are_the_same(terminal, console) {
            // As after a console that has drawn its whole screen anew.
            self.stand_apart(0, terminal);
            return true;
        }
        if self.resized {
            let Some(shift) = terminal.cursor.checked_sub(console.cursor) else {
                return false;
            };
            if !self.agree_at(shift, terminal, console) {
                return false;
            }
            self.stand_apart(shift, terminal);
            return true;
        }
        // Fewer lines than then: they were cleared away, and the screen too.
        let scrolled = terminal.history.checked_sub(self.history);
        let shift = scrolled.map_or(0, |lines| self.shift.saturating_sub(lines));
        self.agree_at(shift, terminal, console)
    }

    /// From now on the console's rows stand `shift` higher.
    fn stand_apart(&mut self, shift: usize, terminal: &TerminalScreen) {
        self.resized = false;
        self.shift = shift;
        self.history = terminal.history;
    }

    /// The same with the console's first row at the terminal's row `shift`.
    fn agree_at(&self, shift: usize, terminal: &TerminalScreen, console: &ConsoleScreen) -> bool {
        let rows = terminal.rows.len();
        let restored = self.restored_rows(terminal.history, rows);
        let is_restored = |row: usize| terminal.rows[row] == restored[row];
        let of_console = |row: usize| plain(console.rows.get(row - shift).map_or("", |r| r));
        let same = |row: usize| plain(&terminal.rows[row]) == of_console(row);

        // Every restored row is as it was put there, and the console has
        // nothing in its place; or it has drawn over all of them.
        let both_know = shift.min(rows)..restored.len().max(shift).min(rows);
        let untouched = both_know
            .clone()
            .all(|row| is_restored(row) && of_console(row).is_empty());
        // What only the terminal has room for: restored text, and below it
        // what the shell had printed.
        let above = 0..shift.min(restored.len());
        let came_back = above.end..shift.min(rows);
        let below = console.rows.iter().skip(rows.saturating_sub(shift));

        above.into_iter().all(is_restored)
            && came_back
                .into_iter()
                .all(|row| self.was_there_before(terminal, row))
            && (untouched || both_know.clone().all(same))
            && (both_know.end..rows).all(same)
            && below.into_iter().all(|row| plain(row).is_empty())
    }

    /// Whether the terminal held what is in its row `row` when it was last at
    /// rest, in the same place among all its lines.
    fn was_there_before(&self, terminal: &TerminalScreen, row: usize) -> bool {
        let line = (terminal.history + row) as i32 - self.before.history_size() as i32;
        line < self.before.screen_lines() as i32
            && lines(&self.before, line, 1)[0] == terminal.rows[row]
    }

    /// What the terminal's top rows show of the restored text, once
    /// `history` lines have scrolled out: at most `rows`.
    fn restored_rows(&self, history: usize, rows: usize) -> Vec<String> {
        let scrolled_out = self.restored.history_size() as i32;
        // The shell went on in the cursor's row.
        let all = scrolled_out + self.restored.cursor.point.line.0;
        let history = i32::try_from(history).unwrap_or(i32::MAX);
        let left = usize::try_from(all.saturating_sub(history)).unwrap_or_default();
        lines(&self.restored, history - scrolled_out, left.min(rows))
    }
}

/// Row by row, and the cursor in the same.
fn are_the_same(terminal: &TerminalScreen, console: &ConsoleScreen) -> bool {
    let rows = terminal.rows.iter().map(|row| plain(row));
    terminal.cursor == console.cursor && rows.eq(console.rows.iter().map(|row| plain(row)))
}

/// What two screens must agree on. Only the plain characters: a console
/// gives wide and composed ones back in its own way.
fn plain(row: &str) -> String {
    row.chars().filter(char::is_ascii_graphic).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::scrollback_inject::inject_scrollback;
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::term::{Config, Term};
    use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

    use crate::terminal::TermSize;

    /// As the app starts a restored terminal, and what it grows to.
    const SMALL: (u16, u16) = (80, 24);
    const LARGE: (u16, u16) = (107, 45);

    /// A terminal of the app and the console behind it. The console keeps no
    /// lines that scroll out, as Windows' own.
    struct Two {
        session: Session,
        console: Term<VoidListener>,
        to_session: Processor<StdSyncHandler>,
        to_console: Processor<StdSyncHandler>,
        pair: Pair,
    }

    impl Two {
        fn start(restored: &str) -> Two {
            let (cols, rows) = SMALL;
            let mut session = Session::new_for_test(1, cols, rows);
            inject_scrollback(&mut session.term, restored.as_bytes());
            let config = Config {
                scrolling_history: 0,
                ..Config::default()
            };
            let size = TermSize {
                cols: cols.into(),
                lines: rows.into(),
            };
            let mut two = Two {
                pair: Pair::new(&session),
                console: Term::new(config, &size, VoidListener),
                session,
                to_session: Processor::new(),
                to_console: Processor::new(),
            };
            // It is told where the cursor is.
            let cursor = two.session.term.grid().cursor.point.line.0 + 1;
            two.console_prints(&format!("\x1b[{cursor};1H"));
            two
        }

        fn console_prints(&mut self, text: &str) {
            self.to_console.advance(&mut self.console, text.as_bytes());
        }

        fn arrives(&mut self, text: &str) {
            self.to_session
                .advance(&mut self.session.term, text.as_bytes());
            self.session.mark_content_changed();
        }

        fn print(&mut self, text: &str) {
            self.console_prints(text);
            assert!(!self.agree(), "{text:?} has not arrived yet");
            self.arrives(text);
            assert!(self.agree(), "{:#?}", self.screens());
        }

        fn resize(&mut self, (cols, rows): (u16, u16)) {
            self.session.resize(cols, rows);
            assert!(self.pair.has_size(cols.into(), rows.into()));
            self.console.resize(TermSize {
                cols: cols.into(),
                lines: rows.into(),
            });
            assert!(self.agree(), "{:#?}", self.screens());
        }

        fn screens(&self) -> (TerminalScreen, ConsoleScreen) {
            let grid = self.console.grid();
            let console = ConsoleScreen {
                columns: grid.columns(),
                rows: lines(grid, 0, grid.screen_lines()),
                cursor: grid.cursor.point.line.0 as usize,
            };
            (TerminalScreen::of(&self.session), console)
        }

        fn agree(&mut self) -> bool {
            let (terminal, console) = self.screens();
            let agree = self.pair.agree(&terminal, &console);
            if agree {
                self.pair.is_at_rest(&self.session);
            }
            agree
        }

        /// Whether they would with this row of the terminal changed.
        fn agree_with(&mut self, row: usize, text: &str) -> bool {
            let (mut terminal, console) = self.screens();
            terminal.rows[row] = text.into();
            self.pair.agree(&terminal, &console)
        }
    }

    fn numbered(lines: usize) -> String {
        (1..=lines).map(|n| format!("line {n}\r\n")).collect()
    }

    #[test]
    fn screens_are_compared_by_their_plain_characters() {
        assert_eq!(plain("a é b  "), plain("a  b"));
        let mut two = Two::start("");
        two.print("ts$ ls\r\na\r\nts$ ");
        assert!(two.agree_with(1, "aé"));
        assert!(!two.agree_with(1, "b"));
        assert!(!two.agree_with(3, "more"));
    }

    #[test]
    fn restored_rows_may_stand_where_the_console_is_empty() {
        let mut two = Two::start("old\r\n");
        assert!(two.agree());
        two.print("ts$ ");
        assert_eq!(two.screens().0.rows[0], "old");
        assert_eq!(two.screens().1.rows[..2], ["", ""]);
        // Exactly those, not less and not more.
        for changed in ["", "older", "olé"] {
            assert!(!two.agree_with(0, changed), "{changed:?}");
        }
        assert!(!two.agree_with(1, "restored session"), "its line is gone");
        assert!(!two.agree_with(3, "more"));
    }

    /// The usual case: more output than fits. The terminal starts small and
    /// then shows lines again that had scrolled out.
    #[test]
    fn long_restored_text_is_followed_when_the_terminal_grows() {
        let mut two = Two::start(&numbered(80));
        two.print("ts$ ");
        two.resize(LARGE);
        let (terminal, console) = two.screens();
        assert_eq!(terminal.rows[0], "line 38");
        assert!(terminal.cursor > console.cursor);
        assert!(!two.agree_with(0, "line 37"));
        assert!(!two.agree_with(0, ""));
        // Until the console's screen is full, only the terminal scrolls.
        for n in 1..=2 * usize::from(LARGE.1) {
            two.print(&format!("echo {n}\r\n{n}\r\nts$ "));
        }
        assert_eq!(two.screens().0.rows, two.screens().1.rows);
    }

    #[test]
    fn long_lines_are_wrapped_as_the_terminal_wraps_them() {
        let long: String = (0..60)
            .map(|n| format!("{n} {}\r\n", "x".repeat(95)))
            .collect();
        let mut two = Two::start(&long);
        two.print("ts$ ");
        for size in [LARGE, (52, 45), (90, 20), LARGE] {
            two.resize(size);
            two.print("echo a\r\na\r\nts$ ");
        }
    }

    #[test]
    fn output_from_before_the_terminal_grew_may_come_back_too() {
        let mut two = Two::start("");
        two.print(&numbered(80));
        two.resize(LARGE);
        let (terminal, console) = two.screens();
        assert_eq!(terminal.rows[0], "line 37");
        // The console has none of the rows above its first one.
        for row in 0..terminal.cursor - console.cursor {
            for changed in ["", "line", "line 1"] {
                assert!(!two.agree_with(row, changed), "row {row}: {changed:?}");
            }
        }
        two.print("ts$ ");
        two.resize(SMALL);
        two.print("echo a\r\na\r\nts$ ");
    }

    #[test]
    fn a_cleared_screen_is_still_waited_for() {
        const CLEAR: &str = "\x1b[H\x1b[2J";
        const FORGET: &str = "\x1b[3J";
        for restored in ["", "old\r\n", &numbered(80)] {
            let mut two = Two::start(restored);
            two.print("ts$ ");
            two.resize(LARGE);
            two.print(&format!("{CLEAR}clean$ "));
            two.print("echo a\r\na\r\nts$ ");
            // Now also what has scrolled out.
            two.print(&format!("{CLEAR}{FORGET}new$ "));
            two.print("echo b\r\nb\r\nnew$ ");
        }
    }

    #[test]
    fn a_console_may_draw_its_whole_screen_anew_after_a_resize() {
        let mut two = Two::start(&numbered(80));
        two.print("ts$ ");
        two.resize(LARGE);
        let (_, console) = two.screens();
        let mut anew = String::from("\x1b[2J");
        for (row, text) in console.rows.iter().enumerate() {
            anew += &format!("\x1b[{};1H{text}", row + 1);
        }
        two.arrives(&format!("{anew}\x1b[{};4H", console.cursor + 1));
        assert!(two.agree(), "{:#?}", two.screens());
        two.print("\recho a\r\na\r\nts$ ");
    }

    /// Word for word what Windows' console sends (seen on CI): it draws the
    /// prompt's row and the empty ones below it again. The terminal's cursor
    /// stands on its last row, so each of those lines moves everything up by
    /// one, by as many as the terminal showed again. They are back in the
    /// history then, not lost.
    #[test]
    fn a_console_may_move_the_rows_back_out_of_the_terminal() {
        let mut two = Two::start(&numbered(80));
        two.print("ts$ ");
        let (before, _) = two.screens();
        two.resize(LARGE);
        let (grown, console) = two.screens();
        let back = grown.cursor - console.cursor;
        assert_eq!(grown.history + back, before.history);
        let empty = "\r\n\x1b[K".repeat(back);
        two.arrives(&format!(
            "\x1b[?25l\x1b[8;{};{}t\rts$\x1b[K{empty}",
            LARGE.1, LARGE.0
        ));
        two.arrives(&format!("\x1b[{};5H\x1b[?25h", console.cursor + 1));
        assert!(two.agree(), "{:#?}", two.screens());
        let (terminal, _) = two.screens();
        assert_eq!(terminal.history, before.history);
        let filled = before.rows.len();
        assert_eq!(terminal.rows[..filled], before.rows);
        assert!(terminal.rows[filled..].iter().all(String::is_empty));
        two.print("echo a\r\na\r\nts$ ");
    }

    #[test]
    fn a_console_that_draws_over_restored_rows_must_leave_none() {
        let mut two = Two::start("one\r\ntwo\r\n");
        two.print("ts$ ");
        let erase_all_but_the_prompt = "\x1b7\x1b[1;1H\x1b[K\x1b[2;1H\x1b[K\x1b[3;1H\x1b[K\x1b8";
        two.arrives("\x1b7\x1b[1;1H\x1b[K\x1b8");
        assert!(!two.agree(), "only the first is gone");
        two.arrives(erase_all_but_the_prompt);
        assert!(two.agree());
    }
}
