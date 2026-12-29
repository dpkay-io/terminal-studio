//! Copy and paste in the terminals.

use alacritty_terminal::grid::Scroll;
use alacritty_terminal::term::TermMode;

use super::typing::submits_a_command;
use crate::app::{feedback, input, App};

/// The clipboard's text, if it holds any.
pub(in crate::app) fn read_clipboard_text() -> Option<String> {
    crate::desktop::desktop()
        .clipboard()
        .map_err(|e| log::debug!("clipboard read failed: {e}"))
        .ok()
}

/// Where ⌘C / Ctrl+C goes in the terminals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CopyKeyTarget {
    /// Copy the selection, which is in this terminal.
    Selection(u32),
    /// No selection: the focused terminal gets the key.
    Focused(u32),
    Nothing,
}

/// The selection's own terminal first (it may not be the focused one),
/// else the focused terminal.
fn copy_key_target(selection: Option<u32>, focused: Option<u32>) -> CopyKeyTarget {
    match (selection, focused) {
        (Some(sid), _) => CopyKeyTarget::Selection(sid),
        (None, Some(sid)) => CopyKeyTarget::Focused(sid),
        (None, None) => CopyKeyTarget::Nothing,
    }
}

impl App {
    /// ⌘C / Ctrl+C, which egui-winit hands over as Copy, not as a key: copies
    /// the terminal selection, else sends the focused terminal ^C where the
    /// key is that too.
    pub(super) fn copy_in_terminal(&mut self, ctx: &egui::Context, focused: Option<u32>) {
        match copy_key_target(self.selection_session(), focused) {
            CopyKeyTarget::Selection(sid) => {
                self.copy_terminal_selection(ctx, sid);
            }
            CopyKeyTarget::Focused(sid) if input::COPY_KEY_INTERRUPTS => {
                self.type_into_terminal(sid, vec![input::INTERRUPT_BYTE]);
            }
            CopyKeyTarget::Focused(_) | CopyKeyTarget::Nothing => {}
        }
    }

    /// Copies `sid`'s selection to the clipboard, flashes the pane and
    /// clears the selection. Returns false (and does nothing) when `sid` has
    /// no selection.
    pub(in crate::app) fn copy_terminal_selection(
        &mut self,
        ctx: &egui::Context,
        sid: u32,
    ) -> bool {
        if !self.has_selection_in(sid) {
            return false;
        }
        let text = self.selected_text(sid);
        if !text.is_empty() {
            ctx.copy_text(text);
            self.flash_terminal_pane(sid);
        }
        self.terminal.selection.clear_range();
        true
    }

    fn selected_text(&self, sid: u32) -> String {
        match (&self.terminal.selection.range, self.session_state.find(sid)) {
            (Some(selection), Some(entry)) => {
                crate::terminal::selection::selected_text(&entry.session.read().term, selection)
            }
            _ => String::new(),
        }
    }

    /// Pastes `text` into `sid` (bracketed when the program asked for it),
    /// scrolled to the bottom, and flashes the pane. egui-winit hands Ctrl+V
    /// over as Paste.
    pub(in crate::app) fn paste_into_terminal(&mut self, sid: u32, text: &str) {
        self.terminal.wheel_left_over.remove(&sid);
        let Some(entry) = self.session_state.find(sid) else {
            return;
        };
        let bracketed = {
            let mut session = entry.session.write();
            session.term.scroll_display(Scroll::Bottom);
            let bracketed = session.term.mode().contains(TermMode::BRACKETED_PASTE);
            if !bracketed && submits_a_command(text.as_bytes()) {
                session.prompt_ready = false;
            }
            bracketed
        };
        let _ = entry.pty_tx.try_send(input::paste_bytes(text, bracketed));
        self.flash_terminal_pane(sid);
    }

    /// Flashes the pane showing terminal `sid`: the one copied from or
    /// pasted into, which need not be the focused one.
    fn flash_terminal_pane(&mut self, sid: u32) {
        if let Some(pid) = self.pane_state.terminal_pane_of(sid) {
            self.flash.trigger(
                feedback::FlashTarget::Pane(pid),
                feedback::FlashKind::Neutral,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_takes_the_selection_from_its_own_terminal() {
        // A selection in terminal 2 while terminal 1 has the keyboard.
        assert_eq!(
            copy_key_target(Some(2), Some(1)),
            CopyKeyTarget::Selection(2)
        );
        assert_eq!(copy_key_target(Some(2), None), CopyKeyTarget::Selection(2));
        assert_eq!(
            copy_key_target(Some(1), Some(1)),
            CopyKeyTarget::Selection(1)
        );
    }

    #[test]
    fn copy_without_a_selection_goes_to_the_focused_terminal() {
        assert_eq!(copy_key_target(None, Some(1)), CopyKeyTarget::Focused(1));
        assert_eq!(copy_key_target(None, None), CopyKeyTarget::Nothing);
    }
}
