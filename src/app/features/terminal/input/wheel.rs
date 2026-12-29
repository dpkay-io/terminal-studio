//! The wheel and the trackpad over a terminal: reported to a program that asks
//! for the mouse, else scrolling its history.

use alacritty_terminal::grid::Scroll;

use super::mouse_reports::MouseModes;
use crate::app::App;

/// The smallest cell height a point delta is divided by.
const MIN_CELL_H: f32 = 1.0;

/// Lines to scroll for one wheel event, positive = up (into the history).
///
/// A trackpad (`Point`) moves the text with the fingers: one line per cell
/// height. "Lines per scroll tick" (`scroll_lines`, at least 1) is for wheel
/// notches (`Line`) only; multiplying trackpad deltas by it made the text
/// race ahead of the fingers. `Page` scrolls a screen per page.
pub(in crate::app) fn wheel_lines(
    delta_y: f32,
    unit: egui::MouseWheelUnit,
    cell_h: f32,
    visible_rows: f32,
    scroll_lines: u32,
) -> f32 {
    match unit {
        egui::MouseWheelUnit::Point => delta_y / cell_h.max(MIN_CELL_H),
        egui::MouseWheelUnit::Line => delta_y * scroll_lines.max(1) as f32,
        egui::MouseWheelUnit::Page => delta_y * visible_rows,
    }
}

/// The most reports one event of the wheel sends a program.
const MOST_REPORTS_PER_EVENT: usize = 255;

/// Adds `lines` to what was left over and takes the whole lines out of it, at
/// most `most`: whether they go up, and how many.
fn take_whole_lines(left_over: &mut f32, lines: f32, most: usize) -> (bool, usize) {
    *left_over += lines;
    let up = *left_over > 0.0;
    let count = (left_over.abs() as usize).min(most);
    if count > 0 {
        let direction = if up { 1.0 } else { -1.0 };
        *left_over -= direction * count as f32;
    }
    (up, count)
}

/// What one event of the wheel says, and the terminal it is over.
struct Turn {
    sid: u32,
    delta_y: f32,
    unit: egui::MouseWheelUnit,
    cell_h: f32,
    height: f32,
}

impl App {
    pub(super) fn terminal_wheel(
        &mut self,
        ctx: &egui::Context,
        focused: Option<u32>,
        delta_y: f32,
        unit: egui::MouseWheelUnit,
        modifiers: &egui::Modifiers,
    ) {
        let pointer = ctx.input(|i| i.pointer.latest_pos());
        let geo = self.terminal.window.geo.as_ref();
        let Some((pos, geo)) = pointer
            .zip(geo)
            .filter(|(pos, geo)| geo.rect.contains(*pos))
        else {
            return;
        };
        let Some(sid) = self.terminal.pointed_at(focused) else {
            return;
        };
        let turn = Turn {
            sid,
            delta_y,
            unit,
            cell_h: geo.cell_h,
            height: geo.rect.height(),
        };
        let cell = geo.to_cell(pos);
        if self.session_state.find(sid).is_none() {
            return;
        }
        let modes = self.mouse_modes(sid);
        if modes.takes_clicks() && !modifiers.shift {
            if let Some(cell) = cell {
                self.report_wheel(&turn, modes, cell, modifiers);
            }
        } else {
            self.scroll_history(&turn);
        }
    }

    /// The whole lines `turn` adds up to for its terminal.
    fn whole_lines(
        &mut self,
        turn: &Turn,
        cell_h: f32,
        visible_rows: f32,
        most: usize,
    ) -> (bool, usize) {
        let lines = wheel_lines(
            turn.delta_y,
            turn.unit,
            cell_h,
            visible_rows,
            self.settings.scroll_lines,
        );
        let left_over = self.terminal.wheel_left_over.entry(turn.sid).or_insert(0.0);
        take_whole_lines(left_over, lines, most)
    }

    /// One report a line, as native terminals send them.
    fn report_wheel(
        &mut self,
        turn: &Turn,
        modes: MouseModes,
        cell: (u16, u16),
        modifiers: &egui::Modifiers,
    ) {
        let cell_h = turn.cell_h.max(MIN_CELL_H);
        let visible_rows = (turn.height / cell_h).max(1.0);
        let (up, count) = self.whole_lines(turn, cell_h, visible_rows, MOST_REPORTS_PER_EVENT);
        let Some(entry) = self.session_state.find(turn.sid) else {
            return;
        };
        for _ in 0..count {
            if let Some(bytes) = modes.wheel_report(up, cell, modifiers) {
                let _ = entry.pty_tx.try_send(bytes);
            }
        }
    }

    fn scroll_history(&mut self, turn: &Turn) {
        let visible_rows = turn.height / turn.cell_h;
        let (up, count) = self.whole_lines(turn, turn.cell_h, visible_rows, usize::MAX);
        if count == 0 {
            return;
        }
        if let Some(entry) = self.session_state.find(turn.sid) {
            let lines = count as i32;
            let delta = if up { lines } else { -lines };
            entry
                .session
                .write()
                .term
                .scroll_display(Scroll::Delta(delta));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::MouseWheelUnit::{Line, Page, Point};

    const CELL_H: f32 = 17.0;
    const ROWS: f32 = 40.0;

    #[test]
    fn trackpad_points_scroll_one_to_one() {
        for scroll_lines in [1, 3, 20] {
            assert_eq!(
                wheel_lines(2.0 * CELL_H, Point, CELL_H, ROWS, scroll_lines),
                2.0
            );
            assert_eq!(
                wheel_lines(-CELL_H, Point, CELL_H, ROWS, scroll_lines),
                -1.0
            );
        }
    }

    #[test]
    fn wheel_notches_use_lines_per_tick() {
        assert_eq!(wheel_lines(1.0, Line, CELL_H, ROWS, 3), 3.0);
        assert_eq!(wheel_lines(-1.0, Line, CELL_H, ROWS, 3), -3.0);
        assert_eq!(wheel_lines(1.0, Line, CELL_H, ROWS, 0), 1.0);
    }

    #[test]
    fn page_scrolls_a_screen() {
        assert_eq!(wheel_lines(1.0, Page, CELL_H, ROWS, 3), ROWS);
    }

    #[test]
    fn whole_lines_are_taken_and_the_rest_waits() {
        let mut left_over = 0.0;
        assert_eq!(
            take_whole_lines(&mut left_over, 0.75, usize::MAX),
            (true, 0)
        );
        assert_eq!(take_whole_lines(&mut left_over, 1.5, usize::MAX), (true, 2));
        assert_eq!(left_over, 0.25);
        assert_eq!(
            take_whole_lines(&mut left_over, -1.75, usize::MAX),
            (false, 1)
        );
        assert_eq!(left_over, -0.5);
    }

    #[test]
    fn one_event_sends_at_most_255_reports_and_the_rest_waits() {
        let mut left_over = 0.0;
        assert_eq!(
            take_whole_lines(&mut left_over, 300.0, MOST_REPORTS_PER_EVENT),
            (true, 255)
        );
        assert_eq!(left_over, 45.0);
    }

    #[test]
    fn a_zero_cell_height_never_divides_by_zero() {
        assert!(wheel_lines(10.0, Point, 0.0, ROWS, 3).is_finite());
    }
}
