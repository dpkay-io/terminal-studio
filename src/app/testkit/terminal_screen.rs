//! A terminal's rows as text.

use alacritty_terminal::grid::{Dimensions, Grid, Row};
use alacritty_terminal::index::Line;
use alacritty_terminal::term::cell::{Cell, Flags};

use crate::terminal::Session;

/// The live screen (not what is scrolled into view), and where it is in all
/// the terminal holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TerminalScreen {
    pub(super) columns: usize,
    pub(super) rows: Vec<String>,
    /// The cursor's row.
    pub(super) cursor: usize,
    /// How many lines have scrolled out at the top and are kept.
    pub(super) history: usize,
}

impl TerminalScreen {
    pub(super) fn of(session: &Session) -> TerminalScreen {
        let grid = session.term.grid();
        TerminalScreen {
            columns: grid.columns(),
            rows: lines(grid, 0, grid.screen_lines()),
            cursor: usize::try_from(grid.cursor.point.line.0).unwrap_or_default(),
            history: grid.history_size(),
        }
    }

    /// Columns and rows.
    pub(super) fn size(&self) -> (usize, usize) {
        (self.columns, self.rows.len())
    }
}

/// `count` lines from `first` on; the live screen's top one is 0, what has
/// scrolled out is above.
pub(super) fn lines(grid: &Grid<Cell>, first: i32, count: usize) -> Vec<String> {
    let lines = (first..).take(count);
    lines.map(|line| text(&grid[Line(line)])).collect()
}

fn text(row: &Row<Cell>) -> String {
    let cells = row.into_iter();
    let text: String = cells
        .filter(|cell| !cell.flags.contains(Flags::WIDE_CHAR_SPACER))
        .map(|cell| cell.c)
        .collect();
    text.trim_end().to_owned()
}
