//! What the panes' own buttons and the splits' tab bars ask for.

use crate::app::close_guard::TabClose;
use crate::app::ui::PaneContextAction;
use crate::app::App;

impl App {
    /// What was done in the splits' tab bars: the same handling as a
    /// session-list row, except that closing a tab closes it as its split's ✖
    /// does.
    pub(super) fn apply_tab_bar_actions(&mut self) {
        let mut actions = std::mem::take(&mut self.tab_bar_actions);
        self.next_frame.duplicate = actions.duplicate.or(self.next_frame.duplicate);
        self.process_tab_actions(&mut actions, TabClose::Pane);
    }

    pub(super) fn apply_pane_context_actions(&mut self, actions: Vec<PaneContextAction>) {
        for action in actions {
            match action {
                PaneContextAction::StartAgain(pane_id) => self.not_started.forget(pane_id),
                PaneContextAction::ConflictResolve { pane_id, action } => {
                    self.resolve_conflict(pane_id, action);
                }
            }
        }
    }

    pub(super) fn toggle_previews(&mut self, pane_ids: Vec<u32>) {
        for pane_id in pane_ids {
            self.toggle_pane_preview(pane_id);
        }
    }
}
