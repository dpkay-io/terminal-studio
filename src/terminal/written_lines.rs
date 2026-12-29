//! Lines as programs wrote them. One longer than the terminal is wide takes
//! several rows of the grid; what reads text out of a terminal (copying,
//! links, search, saved output) reads it as the one line it is.
//!
//! A cell of such a line is counted on from the first cell of its first row.

use std::ops::Range;

use alacritty_terminal::grid::{Dimensions, Row};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::Term;

use super::cell_text::{holds_no_text, marks};

/// The most rows read as one line. Output without a line break in it can be
/// as long as the whole scrollback.
pub const MAX_ROWS: usize = 256;

/// Whether the terminal wrapped `row`: its text and the next row's were
/// written without a line break.
pub fn is_wrapped(row: &Row<Cell>) -> bool {
    row.last()
        .is_some_and(|cell| cell.flags.contains(Flags::WRAPLINE))
}

/// Whether the line in `row` was too long for it and goes on in the next.
pub fn goes_on(row: &Row<Cell>) -> bool {
    is_wrapped(row) && !ends_in_a_shells_mark(row)
}

/// After output without a line break at its end, zsh and fish show a mark and
/// fill the row with blanks until it wraps, to begin the prompt in a row of
/// its own: a `%` (`#` for root) in reversed colours, or a return symbol.
fn ends_in_a_shells_mark(row: &Row<Cell>) -> bool {
    const FISH_MARK: char = '\u{23ce}';
    let last = row[..].iter().rev().find(|cell| cell.c != ' ');
    last.is_some_and(|cell| match cell.c {
        '%' | '#' => cell.flags.contains(Flags::INVERSE),
        c => c == FISH_MARK,
    })
}

/// The first row of the line that `line` is a row of, or a later one from
/// which [`visit_line`] still reaches `line`.
pub fn first_row<T>(term: &Term<T>, line: i32) -> i32 {
    let grid = term.grid();
    let oldest = (-(grid.history_size() as i32)).max(line.saturating_sub(MAX_ROWS as i32 - 1));
    let mut first = line;
    while first > oldest && goes_on(&grid[Line(first - 1)]) {
        first -= 1;
    }
    first
}

/// Shows `visit` each cell with text of the line whose first row is `first`,
/// and its number. Returns the row after the line.
pub fn visit_line<T>(term: &Term<T>, first: i32, mut visit: impl FnMut(usize, &Cell)) -> i32 {
    let grid = term.grid();
    let cols = term.columns();
    let end = term.screen_lines() as i32;
    let mut line = first;
    for row_index in 0..MAX_ROWS {
        if line >= end {
            break;
        }
        let row = &grid[Line(line)];
        for col in 0..cols {
            let cell = &row[Column(col)];
            if !holds_no_text(cell) {
                visit(row_index * cols + col, cell);
            }
        }
        line += 1;
        if !goes_on(row) {
            break;
        }
    }
    line
}

/// Text, and the cell each of its characters stands in. Several can share a
/// cell: a letter and its accents, or what one became when folded.
#[derive(Default)]
pub struct TextCells {
    text: String,
    /// Where each character begins in `text`, and its cell; both only grow.
    chars: Vec<(usize, usize)>,
    /// The cell after the last row's, for the lines of a terminal.
    end: Option<usize>,
}

impl TextCells {
    /// The line whose first row is `first`, and the row after it.
    pub fn of_line<T>(term: &Term<T>, first: i32) -> (Self, i32) {
        let mut line = Self::default();
        let next = visit_line(term, first, |number, cell| {
            line.push(cell.c, number);
            for mark in marks(cell) {
                line.push(*mark, number);
            }
        });
        line.end_after((next - first) as usize, term.columns());
        (line, next)
    }

    /// The line takes `rows` rows of `cols` columns.
    pub fn end_after(&mut self, rows: usize, cols: usize) {
        self.end = Some(rows * cols);
    }

    pub fn push(&mut self, c: char, cell: usize) {
        self.chars.push((self.text.len(), cell));
        self.text.push(c);
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The cells that `bytes` of the text cover, up to the next one with
    /// text: both halves of a wide character. `None` when it is empty.
    pub fn cells_of(&self, bytes: Range<usize>) -> Option<Range<usize>> {
        let after = self.chars.partition_point(|(at, _)| *at < bytes.end);
        let first = self.chars.partition_point(|(at, _)| *at < bytes.start);
        let last_cell = self.chars[first..after].last()?.1;
        let next = after + self.chars[after..].partition_point(|(_, cell)| *cell == last_cell);
        let end = match self.chars.get(next) {
            Some((_, cell)) => *cell,
            None => self.end.unwrap_or(last_cell + 1),
        };
        Some(self.chars[first].1..end)
    }
}

/// Neighbouring cells of a written line, wherever it wraps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellRun {
    /// The row it begins in.
    pub line: i32,
    pub start_col: usize,
    /// The column after its last one; past the last column when it goes on
    /// in the rows below.
    pub end_col: usize,
}

impl CellRun {
    /// `cells` of the line whose first row is `first`.
    pub fn new(first: i32, cells: Range<usize>, cols: usize) -> Self {
        let cols = cols.max(1);
        let start_col = cells.start % cols;
        Self {
            line: first + (cells.start / cols) as i32,
            start_col,
            end_col: start_col + cells.len(),
        }
    }

    /// Its part in each row: the row and the columns.
    pub fn rows(&self, cols: usize) -> impl Iterator<Item = (i32, Range<usize>)> + '_ {
        let cols = cols.max(1);
        (0..self.end_col.div_ceil(cols)).map(move |row| {
            let from = if row == 0 { self.start_col } else { 0 };
            let to = (self.end_col - row * cols).min(cols);
            (self.line + row as i32, from..to)
        })
    }

    pub fn contains(&self, line: i32, col: usize, cols: usize) -> bool {
        usize::try_from(line - self.line)
            .is_ok_and(|row| (self.start_col..self.end_col).contains(&(row * cols + col)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::Session;
    use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

    fn showing(cols: u16, rows: u16, text: &str) -> Session {
        let mut session = Session::new_for_test(1, cols, rows);
        let mut processor: Processor<StdSyncHandler> = Processor::new();
        processor.advance(&mut session.term, text.as_bytes());
        session
    }

    #[test]
    fn a_line_longer_than_the_terminal_is_one() {
        let session = showing(5, 6, "one\r\nabcdefghijkl\r\nend");
        let term = &session.term;
        assert_eq!([0, 1, 2, 3, 4].map(|l| first_row(term, l)), [0, 1, 1, 1, 4]);
        let (line, next) = TextCells::of_line(term, 1);
        assert_eq!((line.text().trim_end(), next), ("abcdefghijkl", 4));
        assert_eq!(line.cells_of(3..11), Some(3..11));
    }

    #[test]
    fn it_begins_above_the_screen_too() {
        let session = showing(4, 2, "abcdefghijkl");
        assert_eq!(first_row(&session.term, 1), -1);
        let (line, next) = TextCells::of_line(&session.term, -1);
        assert_eq!((line.text(), next), ("abcdefghijkl", 2));
    }

    /// A wide character with one column left goes to the next row whole, and
    /// the column stays empty.
    #[test]
    fn the_column_left_by_a_wide_character_is_no_text() {
        let session = showing(5, 3, "abcd日e\u{301}f");
        let (line, _) = TextCells::of_line(&session.term, 0);
        assert_eq!(line.text().trim_end(), "abcd日e\u{301}f");
        let at = |part: &str| {
            let start = line.text().find(part).expect("in it");
            line.cells_of(start..start + part.len())
        };
        assert_eq!(at("日"), Some(5..7), "both halves");
        assert_eq!(at("e\u{301}"), Some(7..8));
        assert_eq!(at("e"), Some(7..8), "with its accent");
        assert_eq!(line.cells_of(0..0), None);
    }

    #[test]
    fn a_wide_character_at_the_very_end_has_both_halves() {
        let session = showing(4, 1, "ab日");
        let (line, _) = TextCells::of_line(&session.term, 0);
        assert_eq!(line.cells_of(2..5), Some(2..4));
    }

    /// The bug: `curl` output without a line break at its end became one line
    /// with the prompt after it.
    #[test]
    fn the_mark_a_shell_puts_before_its_prompt_ends_the_line() {
        for (output, mark) in [
            ("foo", "\x1b[7m%\x1b[0m"),
            ("as root", "\x1b[1m\x1b[7m#\x1b[0m"),
            ("the edge.", "\x1b[7m%\x1b[0m"),
            ("foo", "\u{23ce}"),
        ] {
            let filled = format!("{output}{mark}{}\r \r$ next", " ".repeat(9));
            let session = showing(10, 5, &filled);
            let prompt = (0..5).find(|line| {
                let (line, _) = TextCells::of_line(&session.term, *line);
                line.text().starts_with("$ next")
            });
            let last = prompt.expect("in a row of its own") - 1;
            assert_ne!(first_row(&session.term, last + 1), last, "{output}");
        }
        for text in ["one two   three", "is it 50%   or not", "one words日 more"] {
            let session = showing(10, 4, text);
            assert_eq!(
                TextCells::of_line(&session.term, 0).0.text().trim_end(),
                text
            );
        }
    }

    #[test]
    fn output_without_line_breaks_is_read_in_parts() {
        let rows = MAX_ROWS + 10;
        let session = showing(2, 4, &"x".repeat(rows * 2));
        let oldest = 4 - rows as i32;
        let (line, next) = TextCells::of_line(&session.term, oldest);
        assert_eq!(line.text().len(), MAX_ROWS * 2);
        assert_eq!(next, oldest + MAX_ROWS as i32);
        let first = first_row(&session.term, 3);
        assert_eq!(first, 4 - MAX_ROWS as i32);
        assert_eq!(TextCells::of_line(&session.term, first).1, 4, "with row 3");
    }

    #[test]
    fn a_run_is_in_each_row_it_reaches() {
        let run = CellRun::new(-3, 12..27, 10);
        assert_eq!((run.line, run.start_col, run.end_col), (-2, 2, 17));
        let rows: Vec<_> = run.rows(10).collect();
        assert_eq!(rows, [(-2, 2..10), (-1, 0..7)]);
        let held = [(-3, 5), (-2, 1), (-2, 2), (-1, 6), (-1, 7), (0, 0)]
            .map(|(line, col)| run.contains(line, col, 10));
        assert_eq!(held, [false, false, true, true, false, false]);
        let to_the_edge: Vec<_> = CellRun::new(0, 4..10, 10).rows(10).collect();
        assert_eq!(to_the_edge, [(0, 4..10)]);
    }
}
