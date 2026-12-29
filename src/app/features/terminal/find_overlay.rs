//! The find bar over a terminal, and the marks on what it found.

use std::ops::Range;

use alacritty_terminal::grid::{Dimensions, Scroll};
use parking_lot::RwLock;

use crate::app::ui::find_bar::{FindBar, FindStep};
use crate::app::App;
use crate::renderer::terminal_pass::TerminalGeometry;
use crate::search::SearchState;
use crate::terminal::Session;
use crate::theme;

impl App {
    /// Draws the find of the active terminal, when it is open: the marks and
    /// the bar over them.
    pub(in crate::app) fn show_terminal_find(&mut self, ui: &mut egui::Ui) {
        if !self.terminal.window.search.active {
            return;
        }
        let Some(sid) = self.session_state.active_id else {
            return;
        };
        let Some(geo) = self.drawn_terminal(sid).cloned() else {
            return;
        };
        let modal_open = self.any_modal_open();
        let Some(entry) = self.session_state.find(sid) else {
            return;
        };
        let search = &mut self.terminal.window.search;
        // Before the marks are drawn: they are this terminal's.
        search.keep_up_with(sid, &entry.session);
        if !search.matches.is_empty() {
            paint_marks(ui.painter(), search, &entry.session, &geo);
        }

        let bar = FindBar::show(ui, geo.rect, &mut search.query, None, modal_open);
        if bar.changed {
            search.search(&entry.session);
        }
        match bar.step {
            Some(FindStep::Previous) => search.prev_match(),
            Some(FindStep::Next) => search.next_match(),
            None => {}
        }
        if bar.changed || bar.step.is_some() {
            if let Some(found) = search.current_match() {
                reveal(found.line, &entry.session);
            }
        }
        bar.show_count(
            ui,
            &search.query,
            search.current_index,
            search.matches.len(),
        );
    }
}

/// Marks every match in view, the one gone to in its own colour.
fn paint_marks(
    painter: &egui::Painter,
    search: &SearchState,
    session: &RwLock<Session>,
    geo: &TerminalGeometry,
) {
    let (display_offset, cols) = {
        let session = session.read();
        (session.term.grid().display_offset(), session.term.columns())
    };
    for (i, found) in search.matches.iter().enumerate() {
        let colour = theme::find_mark(Some(i) == search.current_index);
        for (line, covered) in found.rows(cols) {
            if let Some(mark) = mark_area(geo, line, covered, display_offset) {
                painter.rect_filled(mark, 0.0, colour);
            }
        }
    }
}

/// Where the mark over the columns `covered` of grid line `line` goes; `None`
/// for a line out of view.
fn mark_area(
    geo: &TerminalGeometry,
    line: i32,
    covered: Range<usize>,
    display_offset: usize,
) -> Option<egui::Rect> {
    let visible_rows = (geo.rect.height() / geo.cell_h) as usize;
    let row = line + display_offset as i32;
    if row < 0 || row >= visible_rows as i32 {
        return None;
    }
    let y = geo.rect.min.y + row as f32 * geo.cell_h;
    let x = |col: usize| geo.rect.min.x + col as f32 * geo.cell_w;
    Some(egui::Rect::from_min_max(
        egui::pos2(x(covered.start), y),
        egui::pos2(x(covered.end), y + geo.cell_h),
    ))
}

/// Scrolls the terminal to the match on grid line `line`, if it is not in view.
fn reveal(line: i32, session: &RwLock<Session>) {
    let mut session = session.write();
    let screen_lines = session.term.screen_lines() as i32;
    let display_offset = session.term.grid().display_offset() as i32;
    if let Some(delta) = scroll_to_reveal(line, screen_lines, display_offset) {
        session.term.scroll_display(Scroll::Delta(delta));
    }
}

/// The lines to scroll (up is positive) so that grid line `line` comes to the
/// middle of the view; `None` when it is in view already.
fn scroll_to_reveal(line: i32, screen_lines: i32, display_offset: i32) -> Option<i32> {
    let top = -display_offset;
    let bottom = top + screen_lines - 1;
    if line >= top && line <= bottom {
        return None;
    }
    let target_offset = -(line - screen_lines / 2);
    Some(target_offset - display_offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_match_in_view_is_not_scrolled_to() {
        // 10 lines, 5 scrolled up: grid lines -5 to 4 are in view.
        for line in [-5, 0, 4] {
            assert_eq!(scroll_to_reveal(line, 10, 5), None, "{line}");
        }
    }

    #[test]
    fn a_match_out_of_view_is_brought_to_the_middle() {
        assert_eq!(scroll_to_reveal(-6, 10, 5), Some(6));
        assert_eq!(scroll_to_reveal(5, 10, 5), Some(-5));
        assert_eq!(scroll_to_reveal(-30, 10, 0), Some(35));
    }

    #[test]
    fn a_mark_covers_its_cells_and_none_out_of_view_is_drawn() {
        let geo = TerminalGeometry {
            session_id: None,
            rect: egui::Rect::from_min_max(egui::pos2(10.0, 20.0), egui::pos2(110.0, 120.0)),
            cell_w: 10.0,
            cell_h: 20.0,
            caret: None,
            scrollbar_hovered: false,
            scrollbar_drag_offset: None,
        };
        assert_eq!(
            mark_area(&geo, -2, 1..3, 3),
            Some(egui::Rect::from_min_max(
                egui::pos2(20.0, 40.0),
                egui::pos2(40.0, 60.0)
            ))
        );
        assert_eq!(mark_area(&geo, -4, 1..3, 3), None, "above");
        assert_eq!(mark_area(&geo, 2, 1..3, 3), None, "below the fifth row");
    }
}
