//! Each terminal's grid follows the pane it was drawn in, once the pane keeps a
//! new size (`pty_resize`).

use std::time::Instant;

use super::pty_resize;
use crate::app::pane::PaneContent;
use crate::app::App;
use crate::pty::SessionManager;
use crate::renderer::terminal_pass::grid_size_for_rect;

impl App {
    /// Measures the panes drawn at `rects`, in a font with cells of `cell`,
    /// and resizes the terminals whose size has settled.
    pub(super) fn resize_terminals(
        &mut self,
        rects: Vec<(u32, egui::Rect)>,
        cell: egui::Vec2,
        ctx: &egui::Context,
    ) {
        self.drop_pane_rects.clear();
        self.drop_pane_rects.extend_from_slice(&rects);
        let now = crate::clock::now();
        self.measure_terminals(rects, cell, now);
        self.apply_settled_sizes(now, ctx);
    }

    fn measure_terminals(&mut self, rects: Vec<(u32, egui::Rect)>, cell: egui::Vec2, now: Instant) {
        for (pane_id, content_rect) in rects {
            let Some(pane) = self.pane_state.find(pane_id) else {
                continue;
            };
            let PaneContent::Terminal(sid) = pane.content else {
                continue;
            };
            // Size the grid from the exact rect the renderer draws into, via
            // the shared helper — keeps cols/rows in lockstep with
            // visible_cols/visible_rows so no content is clipped.
            let (cols, rows) = grid_size_for_rect(content_rect, cell.x, cell.y);
            let target = pty_resize::grid_size(cols, rows);
            self.resize_debounce
                .measure(sid, pane.last_size, target, now);
        }
    }

    fn apply_settled_sizes(&mut self, now: Instant, ctx: &egui::Context) {
        let settled = self.resize_debounce.take_settled(now);
        if !settled.is_empty() {
            // They were drawn before they got their new size.
            ctx.request_repaint();
        }
        for (sid, (cols, rows)) in settled {
            self.terminal.wheel_left_over.remove(&sid);
            if let Some(pane) = self
                .pane_state
                .panes
                .iter_mut()
                .find(|p| matches!(p.content, PaneContent::Terminal(s) if s == sid))
            {
                pane.last_size = (cols, rows);
            }
            if let Some(entry) = self.session_state.find(sid) {
                SessionManager::resize(&entry.master, cols, rows);
                entry.session.write().resize(cols, rows);
            }
        }
        // Keep repainting while a resize waits, so it lands once it settles.
        if !self.resize_debounce.is_empty() {
            ctx.request_repaint_after(pty_resize::REPAINT_AFTER);
        }
    }
}
