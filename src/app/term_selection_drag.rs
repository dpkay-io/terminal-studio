//! Dragging a terminal selection: every frame while the primary button is
//! held, the selection's end follows the pointer, and past the terminal's
//! top or bottom edge the view scrolls (`SelectionAutoscroll`) so the
//! selection can take in more than the visible rows. The drag is measured
//! against the selecting terminal's own geometry (`drawn_terminal`),
//! wherever the pointer is.

use alacritty_terminal::grid::Scroll;

use super::App;
use crate::renderer::terminal_pass::TerminalGeometry;
use crate::terminal::selection::{GridPoint, TermSelection};

impl App {
    /// The button went down on `at` in terminal `sid`: a drag from there
    /// selects. Not where the terminal meets a divider or the edge of a panel,
    /// which can be grabbed a little beside them: that drag is theirs, also
    /// one that is over before egui sees it begin.
    pub(super) fn begin_terminal_selection(
        &mut self,
        ctx: &egui::Context,
        sid: u32,
        at: GridPoint,
    ) {
        if a_widget_would_be_dragged(ctx) {
            self.cancel_terminal_selection();
            return;
        }
        self.term_selection = Some(TermSelection::at(at));
        self.term_selecting = true;
        self.term_selection_sid = Some(sid);
    }

    /// Follows the pointer with the selection being dragged, if any.
    /// Before the frame's pointer events, so a press this frame starts a
    /// new drag only from the next frame on.
    pub(super) fn drag_terminal_selection(&mut self, ctx: &egui::Context) {
        if !self.term_selecting {
            self.selection_autoscroll.stop();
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
        let (pointer, primary_down, let_go_at, dt) = ctx.input(|i| {
            let pointer = &i.pointer;
            // A finger lifted is gone from the screen at once: `latest_pos`
            // no longer knows where it was.
            let let_go_at = pointer.primary_released().then(|| pointer.interact_pos());
            (
                pointer.latest_pos(),
                pointer.primary_down(),
                let_go_at.flatten(),
                i.stable_dt,
            )
        });
        if !primary_down {
            // Let go, possibly outside the terminal (where its own release
            // handling never sees it). A quick drag can have come here in
            // this frame only.
            if let Some(let_go_at) = let_go_at {
                self.end_selection_at(&geo, sid, let_go_at);
            }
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
        if lines != 0 {
            let mut session = entry.session.write();
            session.term.scroll_display(Scroll::Delta(lines));
        }
        self.end_selection_at(&geo, sid, pointer);
        let past_an_edge = pointer.y < geo.rect.min.y || pointer.y > geo.rect.max.y;
        if past_an_edge {
            // Keeps scrolling while the pointer holds still.
            ctx.request_repaint();
        }
    }

    /// Has the selection in terminal `sid`, drawn as `geo`, reach to the cell
    /// at `pointer`, or to the one nearest to it.
    fn end_selection_at(&mut self, geo: &TerminalGeometry, sid: u32, pointer: egui::Pos2) {
        let Some(entry) = self.session_state.find(sid) else {
            return;
        };
        let display_offset = entry.session.read().term.grid().display_offset();
        if let (Some((col, row)), Some(sel)) =
            (geo.nearest_cell(pointer), self.term_selection.as_mut())
        {
            sel.head = GridPoint::from_screen(col, row, display_offset);
        }
    }

    /// Where this window drew terminal `sid` this frame.
    pub(super) fn drawn_terminal(&self, sid: u32) -> Option<&TerminalGeometry> {
        self.drawn_terminals
            .iter()
            .find(|geo| geo.session_id == Some(sid))
    }

    /// Drops the terminal selection and any drag of it.
    pub(super) fn cancel_terminal_selection(&mut self) {
        self.term_selecting = false;
        self.term_selection = None;
        self.term_selection_sid = None;
        self.selection_autoscroll.stop();
    }
}

/// Whether a drag from where the pointer is would drag a widget.
fn a_widget_would_be_dragged(ctx: &egui::Context) -> bool {
    let under_pointer = ctx.interaction_snapshot(|seen| seen.hovered.clone());
    under_pointer.into_iter().any(|widget| {
        let widget = ctx.read_response(widget);
        widget.is_some_and(|widget| widget.sense.senses_drag())
    })
}
