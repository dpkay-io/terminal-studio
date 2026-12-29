//! Dragging a terminal selection: every frame while the primary button is
//! held, the selection's end follows the pointer, and past the terminal's
//! top or bottom edge the view scrolls (`SelectionAutoscroll`) so the
//! selection can take in more than the visible rows. The drag is measured
//! against the selecting terminal's own geometry (`drawn_terminal`),
//! wherever the pointer is.

use std::time::{Duration, Instant};

use alacritty_terminal::grid::Scroll;

use crate::app::pane::TermSelection;
use crate::app::App;
use crate::renderer::terminal_pass::TerminalGeometry;
use crate::terminal::selection::{GridPoint, SelectionAutoscroll};

/// Presses further apart than this are each a single click.
const MULTI_CLICK_WITHIN: Duration = Duration::from_millis(400);
/// A third click selects a line; one more counts as the third again.
const MOST_CLICKS: u8 = 3;

/// The terminal selection: there is one for all terminals.
#[derive(Default)]
pub(in crate::app) struct SelectionState {
    pub range: Option<TermSelection>,
    /// The button is down and the range's end follows the pointer.
    pub dragging: bool,
    /// The terminal `range` is in.
    pub session: Option<u32>,
    /// Scrolls the view while the pointer is past its top or bottom edge.
    pub autoscroll: SelectionAutoscroll,
}

/// Presses on one cell in a row.
pub(in crate::app) struct Clicks {
    count: u8,
    last_at: Instant,
    last_cell: (u16, u16),
}

impl Clicks {
    pub(in crate::app) fn new(now: Instant) -> Self {
        Self {
            count: 0,
            last_at: now,
            last_cell: (0, 0),
        }
    }

    /// A press on `cell` at `now`: how many in a row it is.
    pub(in crate::app) fn press(&mut self, cell: (u16, u16), now: Instant) -> u8 {
        let again = self.last_cell == cell && now.duration_since(self.last_at) < MULTI_CLICK_WITHIN;
        self.count = if again {
            (self.count + 1).min(MOST_CLICKS)
        } else {
            1
        };
        self.last_at = now;
        self.last_cell = cell;
        self.count
    }

    /// Of the last press.
    pub(in crate::app) fn count(&self) -> u8 {
        self.count
    }
}

impl App {
    /// Follows the pointer with the selection being dragged, if any.
    /// Before the frame's pointer events, so a press this frame starts a
    /// new drag only from the next frame on.
    pub(in crate::app) fn drag_terminal_selection(&mut self, ctx: &egui::Context) {
        if !self.terminal.selection.dragging {
            self.terminal.selection.autoscroll.stop();
            return;
        }
        // A press where a terminal meets a resize handle or a divider starts
        // a selection, but the drag is that widget's.
        if ctx.dragged_id().is_some() {
            self.cancel_terminal_selection();
            return;
        }
        let Some((geo, sid)) = self
            .terminal
            .selection
            .session
            .and_then(|sid| Some((self.drawn_terminal(sid)?.clone(), sid)))
        else {
            // The selecting terminal is in another window: that window's
            // frame follows its pointer.
            return;
        };
        let (pointer, primary_down, dt) = ctx.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.primary_down(),
                i.stable_dt,
            )
        });
        if !primary_down {
            // Let go, possibly outside the terminal (where its own release
            // handling never sees it).
            self.terminal.selection.dragging = false;
            self.terminal.selection.autoscroll.stop();
            return;
        }
        let Some(pointer) = pointer else {
            return;
        };
        let Some(entry) = self.session_state.find(sid) else {
            self.cancel_terminal_selection();
            return;
        };
        let lines = self.terminal.selection.autoscroll.step(
            pointer.y,
            geo.rect.min.y,
            geo.rect.max.y,
            geo.cell_h,
            dt,
        );
        let display_offset = if lines == 0 {
            entry.session.read().term.grid().display_offset()
        } else {
            let mut session = entry.session.write();
            session.term.scroll_display(Scroll::Delta(lines));
            session.term.grid().display_offset()
        };
        if let (Some((col, row)), Some(sel)) = (
            geo.nearest_cell(pointer),
            self.terminal.selection.range.as_mut(),
        ) {
            sel.head = GridPoint::from_screen(col, row, display_offset);
        }
        let past_an_edge = pointer.y < geo.rect.min.y || pointer.y > geo.rect.max.y;
        if past_an_edge {
            // Keeps scrolling while the pointer holds still.
            ctx.request_repaint();
        }
    }

    /// Where this window drew terminal `sid` this frame.
    pub(in crate::app) fn drawn_terminal(&self, sid: u32) -> Option<&TerminalGeometry> {
        self.terminal
            .drawn
            .iter()
            .find(|geo| geo.session_id == Some(sid))
    }

    /// Drops the terminal selection and any drag of it.
    pub(in crate::app) fn cancel_terminal_selection(&mut self) {
        self.terminal.selection.dragging = false;
        self.terminal.selection.range = None;
        self.terminal.selection.session = None;
        self.terminal.selection.autoscroll.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: (u16, u16) = (4, 2);

    #[test]
    fn quick_presses_on_one_cell_count_to_three() {
        let start = Instant::now();
        let step = Duration::from_millis(399);
        let mut clicks = Clicks::new(start);
        let counts: Vec<u8> = (1..=4)
            .map(|n| clicks.press(CELL, start + step * n))
            .collect();
        assert_eq!(counts, [1, 2, 3, 3]);
        assert_eq!(clicks.count(), 3);
    }

    #[test]
    fn a_late_press_or_another_cell_begins_anew() {
        let start = Instant::now();
        let mut clicks = Clicks::new(start);
        clicks.press(CELL, start);
        assert_eq!(clicks.press(CELL, start + MULTI_CLICK_WITHIN), 1);
        assert_eq!(MULTI_CLICK_WITHIN, Duration::from_millis(400));
        assert_eq!(clicks.press((5, 2), start + MULTI_CLICK_WITHIN), 1);
    }
}
