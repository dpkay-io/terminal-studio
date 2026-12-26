//! Starting restored sessions.
//!
//! A session restored from the last run waits as a
//! [`PaneContent::DeferredTerminal`] until it is on screen, so a long list of
//! saved sessions doesn't start dozens of shells at launch. "On screen" means
//! the tab a split shows, in every split — not only the focused one — or a
//! split would sit blank until clicked.
//!
//! One that can't start keeps its tab with its folder, name and saved output,
//! says why ([`NotStarted`]) and starts later.

use std::time::Instant;

use super::not_started::NotStarted;
use super::pane::PaneContent;
use super::saved_output::HeldOutput;
use super::spawn_guard::NextSpawn;
use super::state;
use super::App;

impl App {
    /// Start every restored session a split is showing in this window. The
    /// focused one becomes the active session; the rest start beside it.
    pub(super) fn start_shown_restored_sessions(&mut self, ctx: &egui::Context) {
        let focused = self.pane_state.active_pane_id;
        // Reused: this runs every frame, and nearly always starts nothing.
        let mut shown = std::mem::take(&mut self.shown_panes_buf);
        self.pane_state.shown_pane_ids_into(&mut shown);
        shown.retain(|&pid| {
            self.pane_state.find(pid).is_some_and(|pane| {
                matches!(pane.content, PaneContent::DeferredTerminal { .. })
                    && self.pane_passes_tab_filter(pane)
            })
        });
        self.not_started.keep_shown(&shown);
        for &pid in &shown {
            if self.not_started.may_try(pid) {
                match self.try_restored_session(pid, focused == Some(pid), ctx) {
                    Ok(()) => {
                        self.not_started.forget(pid);
                        ctx.request_repaint();
                    }
                    Err(why) => {
                        if self.not_started.note(pid, why) {
                            log::warn!("restored session (pane {pid}) not started: {why:?}");
                            ctx.request_repaint();
                        }
                    }
                }
            }
            if focused == Some(pid)
                && self.not_started.get(pid).is_some()
                && self.session_state.active_id.take().is_some()
            {
                // The terminal used before it is no longer the active one.
                self.update_is_active_flags();
            }
        }
        self.shown_panes_buf = shown;
    }

    /// Start the restored session of `pid` unless a limit holds it back;
    /// then its turn is waited for, without a refusal.
    fn try_restored_session(
        &mut self,
        pid: u32,
        focused: bool,
        ctx: &egui::Context,
    ) -> Result<(), NotStarted> {
        let next = self.spawn_guard.next(Instant::now());
        if let Some(why) = NotStarted::before_starting(self.session_state.sessions.len(), next) {
            if let NextSpawn::In(wait) = next {
                ctx.request_repaint_after(wait);
            }
            return Err(why);
        }
        if self.start_restored_session(pid, focused) {
            Ok(())
        } else {
            Err(NotStarted::Failed)
        }
    }

    /// Start the shell of one restored session with its saved output, name
    /// and pending command. Whether it runs; if not, the tab is as before.
    fn start_restored_session(&mut self, pid: u32, focused: bool) -> bool {
        let Some(pane_idx) = self.pane_state.panes.iter().position(|p| p.id == pid) else {
            return false;
        };
        let PaneContent::DeferredTerminal {
            cwd,
            pending_command,
            saved_title,
            title_pinned,
            scrollback_file,
        } = &self.pane_state.panes[pane_idx].content
        else {
            return false;
        };
        let cwd = cwd.clone();
        let pending_command = pending_command.clone();
        let saved_title = saved_title.clone();
        let title_pinned = *title_pinned;
        let scrollback_file = scrollback_file.clone();
        let scrollback = scrollback_file
            .clone()
            .and_then(|file| self.workers.scrollback_saver.hold(file))
            .and_then(HeldOutput::read);
        let shell = self.configured_shell();
        let (cols, rows) = state::RESTORED_TERMINAL_SIZE;

        let Some(sid) =
            self.spawn_session_with_scrollback(&shell, cols, rows, cwd, scrollback.as_deref())
        else {
            return false;
        };
        if let Some(file) = scrollback_file.filter(|_| scrollback.is_some()) {
            self.workers.scrollback_saver.adopt(sid, file);
        }
        if let Some(entry) = self.session_state.find_mut(sid) {
            if let Some(cmd) = pending_command {
                entry.pending_command = Some(cmd);
            }
            if let Some(t) = saved_title.filter(|t| !t.is_empty()) {
                let session = entry.session.read();
                if title_pinned {
                    session.pin_title(Some(t));
                } else {
                    session.set_title(t);
                }
            }
        }

        self.pane_state.panes[pane_idx].content = PaneContent::Terminal(sid);
        self.pane_state.panes[pane_idx].last_size = (0, 0);
        if focused {
            self.session_state.active_id = Some(sid);
        }
        self.update_is_active_flags();
        true
    }
}
