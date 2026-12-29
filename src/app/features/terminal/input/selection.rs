//! Dragging a terminal selection: every frame while the primary button is
//! held, the selection's end follows the pointer, and past the terminal's
//! top or bottom edge the view scrolls (`SelectionAutoscroll`) so the
//! selection can take in more than the visible rows. The drag is measured
//! against the selecting terminal's own geometry (`drawn_terminal`),
//! wherever the pointer is.

use alacritty_terminal::grid::Scroll;

use crate::app::App;
use crate::renderer::terminal_pass::TerminalGeometry;
use crate::terminal::selection::GridPoint;

impl App {
    /// Follows the pointer with the selection being dragged, if any.
    /// Before the frame's pointer events, so a press this frame starts a
    /// new drag only from the next frame on.
    pub(in crate::app) fn drag_terminal_selection(&mut self, ctx: &egui::Context) {
        if !self.term_selecting {
            self.selection_autoscroll.stop();
            return;
        }
        // A press where a terminal meets a resize handle or a divider starts
        // a selection, but the drag is that widget's.
        if ctx.dragged_id().is_some() {
            self.cancel_terminal_selection();
            return;
        }
        let Some((geo, sid)) = self
            .term_selection_sid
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
            self.term_selecting = false;
            self.selection_autoscroll.stop();
            return;
        }
        let Some(pointer) = pointer else {
            return;
        };
        let Some(entry) = self.session_state.find(sid) else {
            self.cancel_terminal_selection();
            return;
        };
        let lines = self.selection_autoscroll.step(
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
        if let (Some((col, row)), Some(sel)) =
            (geo.nearest_cell(pointer), self.term_selection.as_mut())
        {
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
        self.drawn_terminals
            .iter()
            .find(|geo| geo.session_id == Some(sid))
    }

    /// Drops the terminal selection and any drag of it.
    pub(in crate::app) fn cancel_terminal_selection(&mut self) {
        self.term_selecting = false;
        self.term_selection = None;
        self.term_selection_sid = None;
        self.selection_autoscroll.stop();
    }
}
