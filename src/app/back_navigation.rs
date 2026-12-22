//! Back / Forward through the window's focused tabs (`FocusHistory`): the
//! title bar's ←, ⌘[ / ⌘] (Ctrl+Alt+[ / ] off macOS) and the mouse's
//! back / forward buttons. Nothing closes; each press focuses a tab in
//! whichever split it is in.

use super::focus_history::FocusHistory;
use super::App;
use crate::shortcuts::AppAction;

/// Which way a press walks the history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HistoryStep {
    Back,
    Forward,
}

impl HistoryStep {
    /// The step an action takes: the one mapping for shortcuts, the mouse
    /// and the command palette.
    pub(super) fn for_action(action: AppAction) -> Option<Self> {
        match action {
            AppAction::GoBack => Some(Self::Back),
            AppAction::GoForward => Some(Self::Forward),
            _ => None,
        }
    }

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
        let shown = self.tab_cycle_candidates();
        let panes = &self.pane_state.panes;
        step_history(
            &mut self.focus_history,
            step,
            |id| panes.iter().any(|p| p.id == id),
            |id| shown.contains(&id),
        )
    }

    /// Whether ← (or →) has somewhere to go (read every frame by the title
    /// bar, so nothing is collected: the nearest entry usually answers it).
    pub(super) fn can_go(&self, step: HistoryStep) -> bool {
        let usable = |id| self.tab_shown_in_list(id);
        match step {
            HistoryStep::Back => self.focus_history.can_go_back(usable),
            HistoryStep::Forward => self.focus_history.can_go_forward(usable),
        }
    }

    fn tab_shown_in_list(&self, id: u32) -> bool {
        self.pane_state
            .panes
            .iter()
            .any(|p| p.id == id && self.pane_passes_tab_filter(p))
    }
}

/// One step through `history`: tabs no longer `open` leave it for good,
/// tabs not `shown` (the session list's filters) are skipped but kept.
fn step_history(
    history: &mut FocusHistory,
    step: HistoryStep,
    open: impl Fn(u32) -> bool,
    shown: impl Fn(u32) -> bool,
) -> Option<u32> {
    history.forget(|id| !open(id));
    match step {
        HistoryStep::Back => history.back(shown),
        HistoryStep::Forward => history.forward(shown),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(ids: &[u32]) -> FocusHistory {
        let mut h = FocusHistory::default();
        for &id in ids {
            h.observe(Some(id));
        }
        h
    }

    #[test]
    fn each_history_action_has_its_step() {
        assert_eq!(
            HistoryStep::for_action(AppAction::GoBack),
            Some(HistoryStep::Back)
        );
        assert_eq!(
            HistoryStep::for_action(AppAction::GoForward),
            Some(HistoryStep::Forward)
        );
        assert_eq!(
            HistoryStep::for_action(AppAction::SwitchToLastSession),
            None
        );
        assert_eq!(HistoryStep::for_action(AppAction::PreviousTab), None);
    }

    #[test]
    fn a_closed_tab_is_skipped_and_forgotten() {
        let mut h = seen(&[1, 2, 3]);
        let open = |id| id != 2;
        assert_eq!(
            step_history(&mut h, HistoryStep::Back, open, |_| true),
            Some(1)
        );
        // Gone for good: forward from 1 is 3, never 2.
        assert_eq!(
            step_history(&mut h, HistoryStep::Forward, |_| true, |_| true),
            Some(3)
        );
    }

    #[test]
    fn a_hidden_tab_is_skipped_but_kept() {
        let mut h = seen(&[1, 2, 3]);
        let shown = |id| id != 2;
        assert_eq!(
            step_history(&mut h, HistoryStep::Back, |_| true, shown),
            Some(1)
        );
        // Shown again later: it is still there to go forward to.
        assert_eq!(
            step_history(&mut h, HistoryStep::Forward, |_| true, |_| true),
            Some(2)
        );
    }

    #[test]
    fn only_hidden_or_closed_tabs_leave_nowhere_to_go() {
        let mut h = seen(&[1, 2, 3]);
        assert!(!h.can_go_back(|id| id == 3));
        assert_eq!(
            step_history(&mut h, HistoryStep::Back, |id| id != 1, |id| id != 2),
            None
        );
        assert_eq!(
            step_history(&mut h, HistoryStep::Forward, |_| true, |_| true),
            None
        );
    }
}
