//! Telling a program that asked for it (`?1004h`) when its terminal gets or
//! loses the keyboard.

use alacritty_terminal::term::TermMode;

use crate::app::App;

const FOCUS_IN: &[u8] = b"\x1b[I";
const FOCUS_OUT: &[u8] = b"\x1b[O";

impl App {
    /// Reports the keyboard's move to `session`: first to the terminal it
    /// left, then to the one it reached.
    pub(super) fn report_focus_change(&mut self, session: Option<u32>) {
        let before = self.terminal.window.last_focused_sid;
        if session == before {
            return;
        }
        for (sid, report) in [(before, FOCUS_OUT), (session, FOCUS_IN)] {
            if let Some(sid) = sid {
                self.send_focus_report(sid, report);
            }
        }
        self.terminal.window.last_focused_sid = session;
    }

    fn send_focus_report(&self, sid: u32, report: &[u8]) {
        let Some(entry) = self.session_state.find(sid) else {
            return;
        };
        let asked = entry
            .session
            .read()
            .term
            .mode()
            .contains(TermMode::FOCUS_IN_OUT);
        if asked {
            let _ = entry.pty_tx.try_send(report.to_vec());
        }
    }
}
