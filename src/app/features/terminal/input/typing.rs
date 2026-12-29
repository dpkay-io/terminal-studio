//! Sending a terminal what the user typed.

use alacritty_terminal::grid::Scroll;
use alacritty_terminal::term::TermMode;

use crate::app::input::key_to_pty_bytes;
use crate::app::App;

/// Whether typing `bytes` hands the shell a command: Enter is among them.
pub(in crate::app) fn submits_a_command(bytes: &[u8]) -> bool {
    bytes.iter().any(|b| matches!(b, b'\r' | b'\n'))
}

impl App {
    /// Types `bytes` into terminal `sid`: its view goes back to the live
    /// screen, and Enter starts the clock of a command (`command_start_times`)
    /// that runs until the shell's next prompt.
    pub(in crate::app) fn type_into_terminal(&mut self, sid: u32, bytes: Vec<u8>) {
        self.terminal.wheel_left_over.remove(&sid);
        let Some(entry) = self
            .session_state
            .sessions
            .iter_mut()
            .find(|entry| entry.id == sid)
        else {
            return;
        };
        entry.restore_scroll_ready = false;
        entry.restore_scroll_lines = None;
        {
            let mut session = entry.session.write();
            session.unlock_title();
            session.term.scroll_display(Scroll::Bottom);
            if submits_a_command(&bytes) {
                session.prompt_ready = false;
            }
        }
        let _ = entry.pty_tx.try_send(bytes);
    }

    /// Sends terminal `sid` a key press, if it is one a terminal knows.
    pub(in crate::app) fn press_terminal_key(
        &mut self,
        sid: Option<u32>,
        key: &egui::Key,
        modifiers: &egui::Modifiers,
    ) {
        let Some(entry) = sid.and_then(|sid| self.session_state.find(sid)) else {
            return;
        };
        let app_cursor_keys = entry
            .session
            .read()
            .term
            .mode()
            .contains(TermMode::APP_CURSOR);
        let sid = entry.id;
        if let Some(bytes) = key_to_pty_bytes(key, modifiers, app_cursor_keys) {
            self.type_into_terminal(sid, bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_enter_submits_a_command() {
        assert!(submits_a_command(b"\r"));
        assert!(submits_a_command(b"ls\r"));
        assert!(submits_a_command(b"\n"));
        assert!(!submits_a_command(b"ls"));
        assert!(!submits_a_command(b"\x1b[A"));
        assert!(!submits_a_command(b""));
    }
}
