//! What the panes' own buttons and the splits' tab bars ask for.

use crate::app::close_guard::TabClose;
use crate::app::duplicate_tab::DuplicateOf;
use crate::app::ui::PaneContextAction;
use crate::app::App;

/// The duplicate made next frame: the tab bar's over one asked for earlier.
fn later_duplicate(
    tab_bar: Option<DuplicateOf>,
    earlier: Option<DuplicateOf>,
) -> Option<DuplicateOf> {
    tab_bar.or(earlier)
}

impl App {
    /// What was done in the splits' tab bars: the same handling as a
    /// session-list row, except that closing a tab closes it as its split's ✖
    /// does.
    pub(super) fn apply_tab_bar_actions(&mut self) {
        let mut actions = std::mem::take(&mut self.tab_bar_actions);
        self.next_frame.duplicate = later_duplicate(actions.duplicate, self.next_frame.duplicate);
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

    pub(super) fn toggle_previews(&mut self, pane_ids: &[u32]) {
        for &pane_id in pane_ids {
            self.toggle_pane_preview(pane_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tab_bars_duplicate_wins_and_an_earlier_one_is_kept() {
        let (bar, earlier) = (Some(DuplicateOf::Tab(2)), Some(DuplicateOf::Front));
        assert_eq!(later_duplicate(bar, earlier), bar);
        assert_eq!(later_duplicate(None, earlier), earlier);
        assert_eq!(later_duplicate(bar, None), bar);
        assert_eq!(later_duplicate(None, None), None);
    }
}
