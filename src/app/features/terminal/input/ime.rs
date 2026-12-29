//! Input methods in a terminal: composing Japanese, Chinese, Korean, accents
//! by dead key, … The text being composed is drawn at the terminal's cursor
//! and typed once it is chosen.

use crate::app::App;
use crate::renderer::terminal_pass::TerminalGeometry;
use crate::theme;

/// The text being composed, and in which terminal.
#[derive(Debug, Default)]
pub(in crate::app) struct TerminalIme {
    composing: Option<(u32, String)>,
    /// Whether a terminal took part in the input method in this frame.
    listening: bool,
}

impl TerminalIme {
    /// The input method shows `text` as being composed in `sid`; none when
    /// it is empty.
    fn compose(&mut self, sid: u32, text: &str) {
        self.composing = (!text.is_empty()).then(|| (sid, text.to_owned()));
    }

    fn text_in(&self, sid: u32) -> Option<&str> {
        self.composing
            .as_ref()
            .filter(|(composing_in, _)| *composing_in == sid)
            .map(|(_, text)| text.as_str())
    }

    /// Whether the text being composed belongs to a terminal other than
    /// `sid`: the keyboard moved on, so it is given up.
    fn is_elsewhere(&self, sid: u32) -> bool {
        self.composing
            .as_ref()
            .is_some_and(|(composing_in, _)| *composing_in != sid)
    }

    /// At the end of a window's frame. With no terminal listening (a dialog,
    /// a menu or a text box took the keyboard) the system ends what was being
    /// composed, and says nothing.
    pub(in crate::app) fn end_frame(&mut self) {
        if !std::mem::take(&mut self.listening) {
            self.composing = None;
        }
    }
}

/// Whether the terminal takes an input method's text now. On macOS Option
/// is a terminal's Meta key: with an input method listening, Option+E would
/// wait for a letter to put an accent on instead.
fn takes_composed_text(modifiers: &egui::Modifiers, composing: bool) -> bool {
    !cfg!(target_os = "macos") || !modifiers.alt || composing
}

impl App {
    /// An input method's event for terminal `sid`.
    pub(in crate::app) fn terminal_ime_event(&mut self, sid: u32, event: &egui::ImeEvent) {
        match event {
            egui::ImeEvent::Preedit { text, .. } => self.terminal.window.ime.compose(sid, text),
            egui::ImeEvent::Commit(text) => {
                self.terminal.window.ime.compose(sid, "");
                if !text.is_empty() {
                    self.cancel_terminal_selection();
                    self.type_into_terminal(sid, text.as_bytes().to_vec());
                }
            }
            _ => {}
        }
    }

    /// While terminal `sid` has the keyboard: tells the input method where
    /// its cursor is and draws the text being composed there.
    pub(in crate::app) fn show_terminal_ime(&mut self, ui: &egui::Ui, sid: u32) {
        let Some(geo) = self.drawn_terminal(sid) else {
            return;
        };
        let caret = geo.caret_rect().unwrap_or_else(|| below_the_output(geo));
        let moved_on = self.terminal.window.ime.is_elsewhere(sid);
        let text = self.terminal.window.ime.text_in(sid);
        let modifiers = ui.input(|i| i.modifiers);
        let listening = takes_composed_text(&modifiers, text.is_some());
        if listening {
            ui.output_mut(|out| {
                out.ime = Some(egui::output::IMEOutput {
                    purpose: egui::IMEPurpose::Terminal,
                    rect: geo.rect,
                    cursor_rect: caret,
                    should_interrupt_composition: moved_on,
                });
            });
        }
        if let Some(text) = text {
            paint_composing(ui, geo, caret, text, self.settings.font_size);
        }
        if moved_on {
            self.terminal.window.ime = TerminalIme::default();
        }
        self.terminal.window.ime.listening = listening;
    }
}

/// Where text is composed while the view is scrolled away from the cursor:
/// its last line. The view goes to the cursor once the text is typed.
fn below_the_output(geo: &TerminalGeometry) -> egui::Rect {
    let size = egui::vec2(geo.cell_w, geo.cell_h);
    egui::Rect::from_min_size(geo.rect.left_bottom() - egui::vec2(0.0, size.y), size)
}

/// Draws `text` over the terminal from its cursor on, underlined, moved left
/// when it would run past the right edge.
#[expect(clippy::disallowed_methods, reason = "restructure: Task 17")]
fn paint_composing(
    ui: &egui::Ui,
    geo: &TerminalGeometry,
    caret: egui::Rect,
    text: &str,
    font_size: f32,
) {
    let t = theme::active();
    let painter = ui.painter().with_clip_rect(geo.rect);
    let font = egui::FontId::monospace(font_size);
    let galley = painter.layout_no_wrap(text.to_owned(), font, t.text);
    let left = caret
        .left()
        .min(geo.rect.right() - galley.size().x)
        .max(geo.rect.left());
    let area = egui::Rect::from_min_size(
        egui::pos2(left, caret.top()),
        egui::vec2(galley.size().x, geo.cell_h),
    );
    painter.rect_filled(area, 0.0, t.bg_term);
    painter.galley(area.min, galley, t.text);
    painter.hline(
        area.x_range(),
        area.bottom() - 1.0,
        egui::Stroke::new(1.0, t.accent),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composed_text_belongs_to_the_terminal_it_is_typed_in() {
        let mut ime = TerminalIme::default();
        ime.compose(1, "に");
        assert_eq!(ime.text_in(1), Some("に"));
        assert_eq!(ime.text_in(2), None);
        assert!(ime.is_elsewhere(2) && !ime.is_elsewhere(1));
        ime.compose(1, "");
        assert_eq!(ime.text_in(1), None);
        assert!(!ime.is_elsewhere(2));
    }

    /// The bug: the text stayed painted over the terminal after a dialog
    /// had taken the keyboard.
    #[test]
    fn composed_text_is_given_up_once_no_terminal_listens() {
        let mut ime = TerminalIme::default();
        ime.compose(1, "に");
        ime.listening = true;
        ime.end_frame();
        assert_eq!(ime.text_in(1), Some("に"));
        ime.end_frame();
        assert_eq!(ime.text_in(1), None);
    }

    #[test]
    fn option_stays_the_meta_key_on_a_mac() {
        let alt = egui::Modifiers::ALT;
        assert!(takes_composed_text(&egui::Modifiers::NONE, false));
        assert!(takes_composed_text(&alt, true));
        assert_eq!(takes_composed_text(&alt, false), !cfg!(target_os = "macos"));
    }
}
