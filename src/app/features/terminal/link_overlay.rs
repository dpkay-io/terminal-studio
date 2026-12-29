//! Underlining and opening the links of a terminal while the link key is
//! held, and the Markdown file just written.

use std::path::PathBuf;

use super::links::{was_just_written, Link, Target, View};
use crate::app::{input, App};
use crate::renderer::terminal_pass::TerminalGeometry;
use crate::theme;

const UNDERLINE_WIDTH: f32 = 1.5;

impl App {
    /// Finds the links the terminals show, underlines the one under the
    /// pointer and opens it on a click. Returns the Markdown file to open in
    /// an editor.
    pub(in crate::app) fn show_terminal_links(&mut self, ui: &egui::Ui) -> Option<PathBuf> {
        self.open_markdown_just_written(ui.ctx());

        if !ui.input(|i| input::is_link_modifier(&i.modifiers)) {
            return None;
        }
        // The terminal under the pointer, which need not be the active one.
        let pos = ui.input(|i| i.pointer.hover_pos())?;
        let geo = self.terminal.drawn.iter().find(|g| g.rect.contains(pos))?;
        // Not through a dialog or menu over it.
        if !ui.rect_contains_pointer(geo.rect) {
            return None;
        }
        let (geo, sid) = (geo.clone(), geo.session_id?);
        self.read_terminal_links(sid, &geo);
        let (col, row) = geo.to_cell(pos)?;
        let scrolled_by = self.terminal.links.scrolled_by(sid)?;
        let line = crate::terminal::selection::grid_line(row, scrolled_by);
        let (link, view) = self.terminal.links.at(sid, line, usize::from(col))?;

        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        let t = theme::active();
        let colour = match link.target {
            Target::Url(_) => t.blue,
            Target::Markdown(_) => t.green,
        };
        underline(ui.painter(), &geo, link, view, colour);

        if !ui.input(|i| i.pointer.button_clicked(egui::PointerButton::Primary)) {
            return None;
        }
        match &link.target {
            Target::Url(url) => {
                if let Err(e) = crate::desktop::desktop().open(url.as_ref()) {
                    log::warn!("could not open a link: {e}");
                }
                None
            }
            Target::Markdown(path) => Some(path.clone()),
        }
    }

    /// Reads the links of terminal `sid`. Whether it shows something new.
    fn read_terminal_links(&mut self, sid: u32, geo: &TerminalGeometry) -> bool {
        let sessions = &self.session_state;
        self.terminal
            .links
            .retain(|seen| sessions.find(seen).is_some());
        let Some(session) = sessions.find(sid).and_then(|e| e.session.try_read()) else {
            return false;
        };
        let rows = (geo.rect.height() / geo.cell_h) as usize;
        self.terminal.links.read(sid, &session, rows)
    }

    /// Opens a Markdown file that was just written, and that new output of
    /// the active terminal names, in the side panel by itself, once.
    fn open_markdown_just_written(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.session_state.active_id else {
            return;
        };
        let Some(geo) = self.drawn_terminal(sid).cloned() else {
            return;
        };
        if !self.read_terminal_links(sid, &geo) {
            return;
        }

        let tabs = self.right_panel.view.md_tabs.get(&self.active_group);
        let just_written = self.terminal.links.markdown_files(sid).find(|path| {
            !self.terminal.links.was_opened(path)
                && !tabs.is_some_and(|tabs| tabs.contains(*path))
                && was_just_written(path)
        });
        if let Some(path) = just_written.cloned() {
            self.terminal.links.remember_opened(path.clone());
            self.load_named_markdown(path, ctx);
        }
    }
}

/// Underlines the rows of `link` that are in view.
fn underline(
    painter: &egui::Painter,
    geo: &TerminalGeometry,
    link: &Link,
    view: &View,
    colour: egui::Color32,
) {
    let shown = view.lines();
    for (line, cols) in link.run.rows(view.cols) {
        if !shown.contains(&line) {
            continue;
        }
        let row = (line - shown.start) as f32;
        let y = geo.rect.min.y + (row + 1.0) * geo.cell_h - UNDERLINE_WIDTH;
        let x = |col: usize| geo.rect.min.x + col as f32 * geo.cell_w;
        painter.line_segment(
            [egui::pos2(x(cols.start), y), egui::pos2(x(cols.end), y)],
            egui::Stroke::new(UNDERLINE_WIDTH, colour),
        );
    }
}
