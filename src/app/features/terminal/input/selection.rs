//! Selecting text in a terminal with the mouse: what presses in a row select
//! (`Clicks`, `selection_of_press`), which terminal holds the selection, and
//! dragging it. Every frame while the primary button is held, the selection's
//! end follows the pointer, and past the terminal's top or bottom edge the
//! view scrolls (`SelectionAutoscroll`) so the selection can take in more than
//! the visible rows. The drag is measured against the selecting terminal's own
//! geometry (`drawn_terminal`), wherever the pointer is.

use std::time::{Duration, Instant};

use alacritty_terminal::grid::Scroll;
use alacritty_terminal::term::Term;

use crate::app::pane::TermSelection;
use crate::app::App;
use crate::renderer::terminal_pass::TerminalGeometry;
use crate::terminal::selection::{line_at, word_at, GridPoint, SelectionAutoscroll};

/// Presses further apart than this are each a single click.
const MULTI_CLICK_WITHIN: Duration = Duration::from_millis(400);
/// The second click in a row selects a word, the third a line; one more counts
/// as the third again.
const WORD_CLICKS: u8 = 2;
const LINE_CLICKS: u8 = 3;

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
    pub(super) fn press(&mut self, cell: (u16, u16), now: Instant) -> u8 {
        let again = self.last_cell == cell && now.duration_since(self.last_at) < MULTI_CLICK_WITHIN;
        self.count = if again {
            (self.count + 1).min(LINE_CLICKS)
        } else {
            1
        };
        self.last_at = now;
        self.last_cell = cell;
        self.count
    }

    /// Of the last press.
    pub(super) fn count(&self) -> u8 {
        self.count
    }
}

impl SelectionState {
    /// Drops what is selected. A drag going on stays one.
    pub(super) fn clear_range(&mut self) {
        self.range = None;
        self.session = None;
    }
}

/// What the `clicks`th press in a row on `cell` selects, and whether a drag
/// from it extends that. `None`, on a line the grid doesn't hold, leaves the
/// selection as it is.
fn selection_of_press<T>(
    term: &Term<T>,
    clicks: u8,
    cell: (u16, u16),
) -> Option<(TermSelection, bool)> {
    let at = GridPoint::from_screen(cell.0, cell.1, term.grid().display_offset());
    match clicks {
        WORD_CLICKS => word_at(term, at).map(|word| (word, false)),
        LINE_CLICKS => Some((line_at(term, at), false)),
        _ => Some((TermSelection::at(at), true)),
    }
}

impl App {
    /// A primary press on `cell` of terminal `sid`. A drag from there selects,
    /// but not where the terminal meets a divider or the edge of a panel,
    /// which can be grabbed a little beside them: that drag is theirs, also
    /// one that is over before egui sees it begin.
    pub(super) fn select_by_press(&mut self, ctx: &egui::Context, sid: u32, cell: (u16, u16)) {
        let clicks = self.terminal.clicks.press(cell, crate::clock::now());
        let Some(entry) = self.session_state.find(sid) else {
            return;
        };
        let selected = selection_of_press(&entry.session.read().term, clicks, cell);
        if let Some((range, dragging)) = selected {
            if dragging && a_widget_would_be_dragged(ctx) {
                self.cancel_terminal_selection();
                return;
            }
            self.terminal.selection.range = Some(range);
            self.terminal.selection.dragging = dragging;
            self.terminal.selection.session = Some(sid);
        }
    }

    /// The primary button let go: a single click that dragged nowhere selects
    /// nothing.
    pub(super) fn end_selection_press(&mut self) {
        self.terminal.selection.dragging = false;
        let clicked_only = self.terminal.clicks.count() <= 1
            && self
                .terminal
                .selection
                .range
                .as_ref()
                .is_some_and(TermSelection::is_single_cell);
        if clicked_only {
            self.terminal.selection.clear_range();
        }
    }

    /// Whether `sid` has a terminal selection.
    pub(in crate::app) fn has_selection_in(&self, sid: u32) -> bool {
        self.selection_session() == Some(sid)
    }

    /// The terminal holding the selection, if there is one.
    pub(in crate::app) fn selection_session(&self) -> Option<u32> {
        self.terminal
            .selection
            .session
            .filter(|_| self.terminal.selection.range.is_some())
    }

    /// Follows the pointer with the selection being dragged, if any.
    /// Before the frame's pointer events, so a press this frame starts a
    /// new drag only from the next frame on.
    pub(super) fn drag_terminal_selection(&mut self, ctx: &egui::Context) {
        if !self.terminal.selection.dragging {
            self.terminal.selection.autoscroll.stop();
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
        let range = self.terminal.selection.range.as_mut();
        if let (Some((col, row)), Some(range)) = (geo.nearest_cell(pointer), range) {
            range.head = GridPoint::from_screen(col, row, display_offset);
        }
    }

    /// Drops the terminal selection and any drag of it.
    pub(super) fn cancel_terminal_selection(&mut self) {
        self.terminal.selection.dragging = false;
        self.terminal.selection.clear_range();
        self.terminal.selection.autoscroll.stop();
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

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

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

    fn shown(text: &str) -> crate::terminal::Session {
        let mut session = crate::terminal::Session::new_for_test(1, 20, 4);
        let mut processor: Processor<StdSyncHandler> = Processor::new();
        processor.advance(&mut session.term, text.as_bytes());
        session
    }

    #[test]
    fn the_second_press_selects_a_word_the_third_a_line_others_begin_a_drag() {
        let session = shown("two words");
        let picked = |clicks, col| {
            selection_of_press(&session.term, clicks, (col, 0)).map(|(range, dragging)| {
                let text = crate::terminal::selection::selected_text(&session.term, &range);
                (text, dragging)
            })
        };
        assert_eq!(picked(1, 5), Some(("o".to_owned(), true)));
        assert_eq!(picked(2, 5), Some(("words".to_owned(), false)));
        assert_eq!(picked(3, 5), Some(("two words".to_owned(), false)));
        assert_eq!(picked(2, 25), None, "past the last column");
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
