//! Back / Forward through the window's focused tabs (`FocusHistory`): the
//! title bar's ←, ⌘[ / ⌘] (Ctrl+Alt+[ / ] off macOS) and the mouse's
//! back / forward buttons. Nothing closes; each press focuses a tab in
//! whichever split it is in.

use super::App;

/// Which way a press walks the history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HistoryStep {
    Back,
    Forward,
}

impl HistoryStep {
    /// The mouse button that walks this way.
    const fn mouse_button(self) -> egui::PointerButton {
        match self {
            Self::Back => egui::PointerButton::Extra1,
            Self::Forward => egui::PointerButton::Extra2,
        }
    }
}

impl App {
    /// Once per window frame, before anything reads the focus: records the
    /// focused tab, then runs the mouse's back / forward buttons.
    pub(super) fn track_focus_history(&mut self, ctx: &egui::Context) {
        self.focus_history.observe(self.pane_state.active_pane_id);
        for step in [HistoryStep::Back, HistoryStep::Forward] {
            if ctx.input(|i| i.pointer.button_pressed(step.mouse_button())) {
                self.go(step);
            }
        }
    }

    /// Focuses the tab one step back or forward, if there is one.
    pub(super) fn go(&mut self, step: HistoryStep) {
        if let Some(pane_id) = self.history_target(step) {
            self.activate_pane(pane_id);
            self.sync_active_group_from_pane(pane_id);
        }
    }

    /// The tab a press would focus, moving the history there: the nearest
    /// one still open and shown by the session list's filters. Closed tabs
    /// leave the history here, at a press, so every way a tab can go (and
    /// every window's history) is covered.
    pub(super) fn history_target(&mut self, step: HistoryStep) -> Option<u32> {
        let panes = &self.pane_state.panes;
        self.focus_history
            .forget(|id| !panes.iter().any(|p| p.id == id));
        let shown = self.tab_cycle_candidates();
        let usable = |id: u32| shown.contains(&id);
        match step {
            HistoryStep::Back => self.focus_history.back(usable),
            HistoryStep::Forward => self.focus_history.forward(usable),
        }
    }

    /// Whether ← has somewhere to go (read every frame by the title bar, so
    /// nothing is collected: the nearest earlier entry usually answers it).
    pub(super) fn can_go_back(&self) -> bool {
        self.focus_history
            .can_go_back(|id| self.tab_shown_in_list(id))
    }

    fn tab_shown_in_list(&self, id: u32) -> bool {
        self.pane_state
            .panes
            .iter()
            .any(|p| p.id == id && self.pane_passes_tab_filter(p))
    }
}
