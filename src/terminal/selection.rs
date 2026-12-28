//! A mouse selection of a terminal's text, and the scrolling that carries
//! it past the visible rows while it is dragged.
//!
//! The selection is held in grid lines (alacritty's `Line`: 0 is the top of
//! the live screen, negative lines are scrollback), not in rows of the view,
//! so it stays on its text while the view scrolls and can be taller than
//! the view. The view, the copy and the mouse input all read this one type.
//! Pure, but for reading a selection's text out of a `Term`.

use std::cmp::Ordering;

use alacritty_terminal::grid::{Dimensions, Row};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Cell;
use alacritty_terminal::term::Term;

use super::cell_text::{holds_no_text, is_second_half, push_cell_text};
use super::written_lines::{first_row, goes_on, visit_line, CellRun, MAX_ROWS};

/// Columns between tab stops.
const TAB_STOP: usize = 8;

/// One cell of the grid, wherever the view is scrolled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridPoint {
    /// Grid line: 0 = top of the live screen, negative = scrollback.
    pub line: i32,
    pub col: u16,
}

impl GridPoint {
    /// The cell at `col` of the view's `screen_row` while the view is
    /// scrolled `display_offset` lines into the scrollback.
    pub fn from_screen(col: u16, screen_row: u16, display_offset: usize) -> Self {
        Self {
            line: grid_line(screen_row, display_offset),
            col,
        }
    }
}

impl Ord for GridPoint {
    /// Reading order: line, then column.
    fn cmp(&self, other: &Self) -> Ordering {
        self.line
            .cmp(&other.line)
            .then_with(|| self.col.cmp(&other.col))
    }
}

impl PartialOrd for GridPoint {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The grid line shown on the view's `screen_row` at `display_offset`.
pub fn grid_line(screen_row: u16, display_offset: usize) -> i32 {
    i32::from(screen_row) - display_offset as i32
}

/// The part of a selection the view shows, in the view's rows and columns
/// (both ends inclusive).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenSpan {
    pub start_row: u16,
    pub start_col: u16,
    pub end_row: u16,
    pub end_col: u16,
}

/// The selected text: from where the drag began (`anchor`) to where the
/// pointer is (`head`), in either direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TermSelection {
    pub anchor: GridPoint,
    pub head: GridPoint,
}

impl TermSelection {
    /// A selection from `anchor` to `head`.
    pub fn new(anchor: GridPoint, head: GridPoint) -> Self {
        Self { anchor, head }
    }

    /// A selection of just the cell at `point`, as a drag begins.
    pub fn at(point: GridPoint) -> Self {
        Self::new(point, point)
    }

    /// First and last selected cell, in reading order.
    pub fn ordered(&self) -> (GridPoint, GridPoint) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    /// Whether only one cell is selected (a click, not a drag).
    pub fn is_single_cell(&self) -> bool {
        self.anchor == self.head
    }

    /// The part of the selection a view of `screen_rows` rows × `cols`
    /// columns shows at `display_offset`; `None` when none of it is in view.
    /// A part above the view starts at its first cell, a part below it ends
    /// at its last.
    pub fn on_screen(
        &self,
        display_offset: usize,
        screen_rows: usize,
        cols: u16,
    ) -> Option<ScreenSpan> {
        if screen_rows == 0 || cols == 0 {
            return None;
        }
        let (start, end) = self.ordered();
        let offset = display_offset as i64;
        let last_row = screen_rows as i64 - 1;
        let start_row = i64::from(start.line) + offset;
        let end_row = i64::from(end.line) + offset;
        if end_row < 0 || start_row > last_row {
            return None;
        }
        let last_col = cols - 1;
        let (start_row, start_col) = if start_row < 0 {
            (0, 0)
        } else {
            (start_row, start.col.min(last_col))
        };
        let (end_row, end_col) = if end_row > last_row {
            (last_row, last_col)
        } else {
            (end_row, end.col.min(last_col))
        };
        Some(ScreenSpan {
            start_row: start_row as u16,
            start_col,
            end_row: end_row as u16,
            end_col,
        })
    }
}

/// The text `sel` covers in `term`, whether or not it is in view: one line
/// of text per grid line, trailing blanks trimmed. Parts outside the lines
/// the grid still holds (scrollback dropped since) are left out.
pub fn selected_text<T>(term: &Term<T>, sel: &TermSelection) -> String {
    let (start, end) = sel.ordered();
    let grid = term.grid();
    let cols = term.columns();
    let first_line = -(grid.history_size() as i32);
    let last_line = (term.screen_lines() as i32 - 1).min(end.line);
    let mut text = String::new();
    for line in start.line.max(first_line)..=last_line {
        let to = if line == end.line {
            (usize::from(end.col) + 1).min(cols)
        } else {
            cols
        };
        let row = &grid[Line(line)];
        let from = if line == start.line {
            first_half(row, usize::from(start.col), cols)
        } else {
            0
        };
        let mut line_text = String::with_capacity(to.saturating_sub(from));
        let mut after_tab = false;
        for col in from..to {
            let cell = &row[Column(col)];
            // A tab is a cell of its own and blanks up to the next stop.
            if after_tab && cell.c == ' ' && col % TAB_STOP != 0 {
                continue;
            }
            after_tab = cell.c == '\t';
            if !holds_no_text(cell) {
                push_cell_text(&mut line_text, cell);
            }
        }
        if line < last_line && goes_on(row) {
            text.push_str(&line_text);
        } else {
            text.push_str(line_text.trim_end());
            if line < last_line {
                text.push('\n');
            }
        }
    }
    text
}

/// `col`, or the column before it when `col` is the second half of a wide
/// character.
fn first_half(row: &Row<Cell>, col: usize, cols: usize) -> usize {
    if col > 0 && col < cols && is_second_half(&row[Column(col)]) {
        col - 1
    } else {
        col
    }
}

/// Part of a word, for a double-click.
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.')
}

/// The word at `at` (a double-click), or just that character when it is
/// none; wide characters whole. `None` outside the lines the grid holds.
pub fn word_at<T>(term: &Term<T>, at: GridPoint) -> Option<TermSelection> {
    let grid = term.grid();
    let cols = term.columns();
    let lines = -(grid.history_size() as i32)..term.screen_lines() as i32;
    let col = usize::from(at.col);
    if !lines.contains(&at.line) || col >= cols {
        return None;
    }
    let first = first_row(term, at.line);
    // The cells of the written line, counted on from its first row's.
    let row_of = |number: usize| &grid[Line(first + (number / cols) as i32)];
    let mut end_of_line = cols;
    while end_of_line < MAX_ROWS * cols
        && goes_on(row_of(end_of_line - 1))
        && lines.contains(&(first + (end_of_line / cols) as i32))
    {
        end_of_line += cols;
    }
    let in_word = |number: usize| {
        let row = row_of(number);
        let cell = &row[Column(first_half(row, number % cols, cols))];
        // The column a wide character did not fit in goes with it.
        if holds_no_text(cell) && number + 1 < end_of_line {
            is_word_char(row_of(number + 1)[Column(0)].c)
        } else {
            is_word_char(cell.c)
        }
    };
    let at_number = (at.line - first) as usize * cols + col;
    let (mut start, mut end) = (at_number, at_number);
    if in_word(at_number) {
        while start > 0 && in_word(start - 1) {
            start -= 1;
        }
        while end + 1 < end_of_line && in_word(end + 1) {
            end += 1;
        }
    } else {
        let row = row_of(at_number);
        start -= col - first_half(row, col, cols);
        if col + 1 < cols && is_second_half(&row[Column(col + 1)]) {
            end += 1;
        }
    }
    let point = |number: usize| {
        let cell = CellRun::new(first, number..number + 1, cols);
        GridPoint {
            line: cell.line,
            col: cell.start_col as u16,
        }
    };
    Some(TermSelection::new(point(start), point(end)))
}

/// The whole line at `at` (a triple click), every row it wraps over.
pub fn line_at<T>(term: &Term<T>, at: GridPoint) -> TermSelection {
    let lines = -(term.grid().history_size() as i32)..term.screen_lines() as i32;
    let (first, after) = if lines.contains(&at.line) {
        let first = first_row(term, at.line);
        (first, visit_line(term, first, |_, _| {}))
    } else {
        (at.line, at.line + 1)
    };
    let last_col = term.columns().saturating_sub(1) as u16;
    TermSelection::new(
        GridPoint {
            line: first,
            col: 0,
        },
        GridPoint {
            line: after - 1,
            col: last_col,
        },
    )
}

/// How fast a dragged selection scrolls the view per row of distance
/// between the pointer and the view's edge (lines per second).
const AUTOSCROLL_LINES_PER_SEC_PER_ROW: f32 = 15.0;
/// The fastest a dragged selection scrolls the view (lines per second).
const AUTOSCROLL_MAX_LINES_PER_SEC: f32 = 600.0;
/// The longest frame one scroll step accounts for (a stalled frame must
/// not jump the view).
const AUTOSCROLL_MAX_STEP_SECS: f32 = 0.1;

/// Scrolls the view while a selection is dragged above or below it, as
/// native terminals do: on every frame, not only when the pointer moves,
/// faster the farther the pointer is past the edge, and at the same speed
/// at any frame rate.
#[derive(Debug, Default)]
pub struct SelectionAutoscroll {
    /// Lines scrolled but not whole yet.
    carry: f32,
}

impl SelectionAutoscroll {
    /// Lines to scroll the view this frame (`dt` seconds long) for the
    /// pointer at `pointer_y` and a view spanning `top..bottom` with rows
    /// `cell_h` tall: positive = up into the scrollback (alacritty's
    /// `Scroll::Delta`), negative = down, 0 while the pointer is beside
    /// the view.
    pub fn step(&mut self, pointer_y: f32, top: f32, bottom: f32, cell_h: f32, dt: f32) -> i32 {
        let overshoot = if pointer_y < top {
            top - pointer_y
        } else if pointer_y > bottom {
            -(pointer_y - bottom)
        } else {
            0.0
        };
        // A NaN size or time is no positive number either.
        let positive = |v: f32| v.is_finite() && v > 0.0;
        if overshoot == 0.0 || !overshoot.is_finite() || !positive(cell_h) || !positive(dt) {
            self.stop();
            return 0;
        }
        let rows_past = (overshoot.abs() / cell_h).max(1.0);
        let speed =
            (AUTOSCROLL_LINES_PER_SEC_PER_ROW * rows_past).min(AUTOSCROLL_MAX_LINES_PER_SEC);
        if self.carry.signum() != overshoot.signum() {
            // Turned around: what was left over belongs to the other way.
            self.carry = 0.0;
        }
        self.carry += speed * dt.min(AUTOSCROLL_MAX_STEP_SECS) * overshoot.signum();
        let lines = self.carry.trunc();
        self.carry -= lines;
        lines as i32
    }

    /// Forgets the part of a line left over (the drag ended or came back).
    pub fn stop(&mut self) {
        self.carry = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::Session;
    use alacritty_terminal::grid::Scroll;
    use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

    const COLS: u16 = 80;
    const ROWS: usize = 24;

    fn point(line: i32, col: u16) -> GridPoint {
        GridPoint { line, col }
    }

    #[test]
    fn screen_rows_map_to_grid_lines_by_the_scroll() {
        assert_eq!(GridPoint::from_screen(3, 0, 0), point(0, 3));
        assert_eq!(GridPoint::from_screen(3, 5, 10), point(-5, 3));
        assert_eq!(grid_line(0, 100), -100);
    }

    #[test]
    fn either_direction_orders_the_same() {
        let down = TermSelection::new(point(-2, 10), point(4, 1));
        let up = TermSelection::new(point(4, 1), point(-2, 10));
        assert_eq!(down.ordered(), (point(-2, 10), point(4, 1)));
        assert_eq!(up.ordered(), down.ordered());
        let same_line = TermSelection::new(point(3, 15), point(3, 5));
        assert_eq!(same_line.ordered(), (point(3, 5), point(3, 15)));
    }

    #[test]
    fn a_click_is_one_cell_and_a_drag_is_not() {
        assert!(TermSelection::at(point(1, 1)).is_single_cell());
        assert!(!TermSelection::new(point(1, 1), point(1, 2)).is_single_cell());
    }

    #[test]
    fn a_selection_inside_the_view_shows_as_is() {
        let sel = TermSelection::new(point(-3, 4), point(-1, 9));
        assert_eq!(
            sel.on_screen(5, ROWS, COLS),
            Some(ScreenSpan {
                start_row: 2,
                start_col: 4,
                end_row: 4,
                end_col: 9
            })
        );
    }

    #[test]
    fn a_selection_taller_than_the_view_fills_it() {
        // From far up the scrollback to below the live screen's bottom.
        let sel = TermSelection::new(point(-500, 7), point(30, 2));
        assert_eq!(
            sel.on_screen(0, ROWS, COLS),
            Some(ScreenSpan {
                start_row: 0,
                start_col: 0,
                end_row: ROWS as u16 - 1,
                end_col: COLS - 1,
            })
        );
    }

    #[test]
    fn a_selection_scrolled_out_of_view_shows_nothing() {
        let sel = TermSelection::new(point(-50, 0), point(-40, 5));
        assert_eq!(sel.on_screen(0, ROWS, COLS), None, "above the view");
        let below = TermSelection::new(point(30, 0), point(31, 5));
        assert_eq!(below.on_screen(0, ROWS, COLS), None, "below the view");
        assert_eq!(sel.on_screen(45, ROWS, COLS).map(|s| s.start_row), Some(0));
    }

    #[test]
    fn a_selection_stays_on_its_text_while_the_view_scrolls() {
        // Lines -3..=-1 at offset 5 are rows 2..=4; scrolled 2 more, rows 4..=6.
        let sel = TermSelection::new(point(-3, 4), point(-1, 9));
        let span = sel.on_screen(7, ROWS, COLS).unwrap();
        assert_eq!((span.start_row, span.end_row), (4, 6));
    }

    #[test]
    fn an_empty_view_shows_nothing() {
        let sel = TermSelection::at(point(0, 0));
        assert_eq!(sel.on_screen(0, 0, COLS), None);
        assert_eq!(sel.on_screen(0, ROWS, 0), None);
    }

    #[test]
    fn columns_past_a_narrower_view_are_clamped() {
        let sel = TermSelection::new(point(0, 5), point(0, 200));
        assert_eq!(sel.on_screen(0, ROWS, COLS).unwrap().end_col, COLS - 1);
    }

    /// A 20 × 5 terminal that printed "line 0" … "line {count-1}", one per
    /// line: all but the last few are in the scrollback.
    fn terminal_with_lines(count: usize) -> Session {
        let mut session = Session::new_for_test(1, 20, 5);
        let mut parser: Processor<StdSyncHandler> = Processor::new();
        let text: String = (0..count).map(|i| format!("line {i}\r\n")).collect();
        parser.advance(&mut session.term, text.as_bytes());
        session
    }

    #[test]
    fn copies_text_taller_than_the_view() {
        let mut session = terminal_with_lines(40);
        // The live screen shows "line 36".."line 39" on rows 0..=3 and the
        // prompt line; the drag scrolled up to "line 2" (30 lines above).
        let display_offset = 34;
        session
            .term
            .scroll_display(Scroll::Delta(display_offset as i32));
        let anchor = GridPoint::from_screen(0, 0, display_offset); // "line 2"
        let head = GridPoint::from_screen(6, 2, 0); // end of "line 38"
        let text = selected_text(&session.term, &TermSelection::new(head, anchor));
        let expected: Vec<String> = (2..=38).map(|i| format!("line {i}")).collect();
        assert_eq!(text, expected.join("\n"));
    }

    fn terminal_showing(text: &str) -> Session {
        let mut session = Session::new_for_test(1, 40, 3);
        let mut processor: Processor<StdSyncHandler> = Processor::new();
        processor.advance(&mut session.term, text.as_bytes());
        session
    }

    #[test]
    fn a_click_deep_in_an_endless_line_selects_what_was_clicked() {
        let session = terminal_showing(&"x".repeat(40 * (MAX_ROWS + 20)));
        for line in [0, 2] {
            let at = point(line, 3);
            let holds_it = |sel: TermSelection| {
                let (start, end) = sel.ordered();
                start.line < line && end >= point(line, 39)
            };
            assert!(holds_it(line_at(&session.term, at)), "line {line}");
            assert!(word_at(&session.term, at).is_some_and(holds_it));
        }
    }

    /// The bug: a tab was copied with the blanks it was drawn as.
    #[test]
    fn a_tab_is_copied_as_a_tab() {
        let session = terminal_showing("a\tb\t\tc  d");
        let all = TermSelection::new(point(0, 0), point(0, 39));
        assert_eq!(selected_text(&session.term, &all), "a\tb\t\tc  d");
    }

    #[test]
    fn copies_accents_with_their_letters() {
        let session = terminal_showing("cafe\u{301} noir");
        let sel = TermSelection::new(point(0, 0), point(0, 8));
        assert_eq!(selected_text(&session.term, &sel), "cafe\u{301} noir");
    }

    #[test]
    fn a_wide_character_is_copied_from_either_half() {
        let session = terminal_showing("日本語");
        let sel = TermSelection::new(point(0, 1), point(0, 2));
        assert_eq!(selected_text(&session.term, &sel), "日本");
    }

    #[test]
    fn a_double_click_selects_the_whole_word() {
        let session = terminal_showing("ls 日本語x-1 / 日");
        let word = |col| {
            let sel = word_at(&session.term, point(0, col)).expect("on the grid");
            (sel.anchor.col, sel.head.col)
        };
        for col in 3..12 {
            assert_eq!(word(col), (3, 11), "column {col}");
        }
        assert_eq!(word(0), (0, 1));
        assert_eq!(word(2), (2, 2), "a blank is no word");
        assert_eq!(word(13), (13, 13), "nor is a slash");
        assert_eq!(word(15), (15, 16), "both halves");
        assert_eq!(word(16), (15, 16));
        assert_eq!(word_at(&session.term, point(5, 0)), None);
        assert_eq!(word_at(&session.term, point(0, 40)), None);
    }

    /// The bug: a command too long for one row was copied with line breaks in
    /// it, and ran in pieces when pasted.
    #[test]
    fn a_line_that_wraps_is_copied_and_selected_as_one() {
        // Broken after the blank that follows "and".
        let mut session = Session::new_for_test(1, 20, 5);
        let mut processor: Processor<StdSyncHandler> = Processor::new();
        let text = "ls a-long-name  and wraps-abcdefghijk日本\r\nend";
        processor.advance(&mut session.term, text.as_bytes());
        let all = TermSelection::new(point(0, 0), point(3, 19));
        assert_eq!(
            selected_text(&session.term, &all),
            "ls a-long-name  and wraps-abcdefghijk日本\nend"
        );
        // "本" had one column left in its row and went to the next.
        let word = TermSelection::new(point(1, 0), point(2, 1));
        for at in [point(1, 0), point(1, 18), point(1, 19), point(2, 0)] {
            let found = word_at(&session.term, at);
            assert_eq!(found.map(|s| s.ordered()), Some(word.ordered()), "{at:?}");
            let line = line_at(&session.term, at);
            assert_eq!(line, TermSelection::new(point(0, 0), point(2, 19)));
        }
    }

    #[test]
    fn copies_part_lines_at_both_ends() {
        let session = terminal_with_lines(3);
        // "line 0" from column 2 to "line 1" up to column 3.
        let sel = TermSelection::new(GridPoint { line: 0, col: 2 }, GridPoint { line: 1, col: 3 });
        assert_eq!(selected_text(&session.term, &sel), "ne 0\nline");
    }

    #[test]
    fn lines_the_grid_no_longer_holds_are_left_out() {
        let session = terminal_with_lines(3);
        let sel = TermSelection::new(
            GridPoint {
                line: -1000,
                col: 0,
            },
            GridPoint {
                line: 1000,
                col: 19,
            },
        );
        // Everything there is: three lines and three empty screen lines.
        assert_eq!(
            selected_text(&session.term, &sel),
            "line 0\nline 1\nline 2\n\n"
        );
    }

    const TOP: f32 = 100.0;
    const BOTTOM: f32 = 580.0;
    const CELL_H: f32 = 20.0;

    /// Lines scrolled over `secs` at `hz` frames per second.
    fn scrolled(pointer_y: f32, secs: f32, hz: f32) -> i32 {
        let mut auto = SelectionAutoscroll::default();
        let frames = (secs * hz).round() as u32;
        (0..frames)
            .map(|_| auto.step(pointer_y, TOP, BOTTOM, CELL_H, 1.0 / hz))
            .sum()
    }

    #[test]
    fn dragging_above_scrolls_up_and_below_scrolls_down() {
        assert!(scrolled(TOP - 5.0, 1.0, 60.0) > 0);
        assert!(scrolled(BOTTOM + 5.0, 1.0, 60.0) < 0);
        assert_eq!(scrolled((TOP + BOTTOM) / 2.0, 1.0, 60.0), 0, "inside");
    }

    #[test]
    fn scrolling_keeps_going_while_the_pointer_holds_still() {
        // Every frame scrolls, no pointer movement needed: one row past the
        // edge for a second is the base speed.
        assert_eq!(
            scrolled(TOP - 1.0, 1.0, 60.0),
            AUTOSCROLL_LINES_PER_SEC_PER_ROW as i32
        );
    }

    #[test]
    fn the_speed_is_the_same_at_any_frame_rate() {
        let at_60 = scrolled(TOP - 3.0 * CELL_H, 1.0, 60.0);
        for hz in [30.0, 144.0, 240.0] {
            assert!(
                (scrolled(TOP - 3.0 * CELL_H, 1.0, hz) - at_60).abs() <= 1,
                "{hz} Hz"
            );
        }
    }

    #[test]
    fn farther_past_the_edge_is_faster_up_to_a_limit() {
        let near = scrolled(TOP - CELL_H, 1.0, 60.0);
        let far = scrolled(TOP - 5.0 * CELL_H, 1.0, 60.0);
        assert!(far > near, "{far} > {near}");
        let very_far = scrolled(TOP - 10_000.0, 1.0, 60.0);
        assert!((very_far - AUTOSCROLL_MAX_LINES_PER_SEC as i32).abs() <= 1);
    }

    #[test]
    fn a_stalled_frame_does_not_jump_the_view() {
        let mut auto = SelectionAutoscroll::default();
        let lines = auto.step(TOP - CELL_H, TOP, BOTTOM, CELL_H, 5.0);
        assert_eq!(
            lines,
            (AUTOSCROLL_LINES_PER_SEC_PER_ROW * AUTOSCROLL_MAX_STEP_SECS) as i32
        );
    }

    #[test]
    fn coming_back_or_turning_around_drops_the_leftover() {
        let mut auto = SelectionAutoscroll::default();
        // A third of a line up, then back inside: nothing carries over.
        auto.step(TOP - 1.0, TOP, BOTTOM, CELL_H, 1.0 / 45.0);
        assert_eq!(auto.step(TOP + 1.0, TOP, BOTTOM, CELL_H, 1.0 / 60.0), 0);
        assert_eq!(auto.carry, 0.0);
        // A leftover up never adds to a step down.
        auto.step(TOP - 1.0, TOP, BOTTOM, CELL_H, 1.0 / 45.0);
        assert!(auto.step(BOTTOM + 1.0, TOP, BOTTOM, CELL_H, 1.0 / 45.0) <= 0);
    }

    #[test]
    fn broken_input_scrolls_nothing() {
        let mut auto = SelectionAutoscroll::default();
        for (y, cell_h, dt) in [
            (f32::NAN, CELL_H, 0.016),
            (TOP - 10.0, 0.0, 0.016),
            (TOP - 10.0, CELL_H, 0.0),
            (TOP - 10.0, f32::NAN, 0.016),
        ] {
            assert_eq!(auto.step(y, TOP, BOTTOM, cell_h, dt), 0);
        }
    }
}
