//! "Zoom pane": the focused split fills the window, the others wait behind
//! it. It ends when the focus goes to another split, so nothing chosen stays
//! out of sight, and with the splits themselves. Each window has its own; it
//! is not saved.

use super::pane_state::PaneState;
use crate::editor_group::{GroupId, GroupNode};

impl PaneState {
    /// The split that fills the window. Only while it is the focused one of
    /// several.
    pub(super) fn zoomed_split(&self) -> Option<GroupId> {
        let several = matches!(self.group_layout, GroupNode::Split { .. });
        self.zoomed_group_id.filter(|&zoomed| {
            several
                && zoomed == self.focused_group_id
                && self.groups.contains_key(&zoomed)
                && self.group_layout.contains_group(zoomed)
        })
    }

    /// Fills the window with the focused split, or shows them all again.
    pub(super) fn toggle_zoomed_split(&mut self) {
        self.zoomed_group_id = match self.zoomed_split() {
            Some(_) => None,
            None => Some(self.focused_group_id),
        };
        self.settle_zoomed_split();
    }

    /// Once a frame, before the splits are drawn: a zoom that ended does not
    /// come back when the focus does.
    pub(super) fn settle_zoomed_split(&mut self) {
        self.zoomed_group_id = self.zoomed_split();
    }

    pub(super) fn end_zoom(&mut self) {
        self.zoomed_group_id = None;
    }

    /// The splits to draw.
    pub(super) fn drawn_layout(&self) -> GroupNode {
        match self.zoomed_split() {
            Some(group_id) => GroupNode::Leaf { group_id },
            None => self.group_layout.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::pane::{PaneContent, PaneEntry};
    use crate::pane_tree::SplitDir;

    fn tab(state: &mut PaneState, id: u32) {
        state.panes.push(PaneEntry {
            id,
            content: PaneContent::Terminal(id),
            manual_width: None,
            last_size: (80, 24),
            labels: vec![],
            last_active_at: 0,
            workspace_id: None,
        });
    }

    /// Tab 1 in the first split, tab 2 in the second, which has the focus.
    fn two_splits() -> (PaneState, GroupId, GroupId) {
        let mut state = PaneState::new();
        tab(&mut state, 1);
        let first = state.create_group(1);
        state.group_layout = GroupNode::Leaf { group_id: first };
        state.focused_group_id = first;
        tab(&mut state, 2);
        state.split_focused_group(2, SplitDir::Horizontal, false);
        let second = state.focused_group_id;
        assert_ne!(first, second);
        (state, first, second)
    }

    fn shown(state: &PaneState) -> Vec<u32> {
        let mut shown = Vec::new();
        state.shown_pane_ids_into(&mut shown);
        shown
    }

    #[test]
    fn the_focused_split_fills_the_window_until_asked_again() {
        let (mut state, _, second) = two_splits();
        assert_eq!(shown(&state), [1, 2]);

        state.toggle_zoomed_split();
        assert_eq!(state.drawn_layout().group_ids(), [second]);
        assert_eq!(shown(&state), [2], "the other tab is not on screen");

        state.toggle_zoomed_split();
        assert_eq!(state.drawn_layout().group_ids().len(), 2);
        assert_eq!(shown(&state), [1, 2]);
    }

    #[test]
    fn it_ends_when_another_split_gets_the_focus() {
        let (mut state, first, second) = two_splits();
        state.toggle_zoomed_split();
        state.focused_group_id = first;
        assert_eq!(state.zoomed_split(), None);
        state.settle_zoomed_split();
        state.focused_group_id = second;
        assert_eq!(state.zoomed_split(), None, "and stays ended");
    }

    #[test]
    fn a_split_made_from_it_is_seen() {
        let (mut state, ..) = two_splits();
        state.toggle_zoomed_split();
        tab(&mut state, 3);
        state.split_focused_group(3, SplitDir::Vertical, false);
        assert_eq!(shown(&state), [1, 2, 3]);
    }

    #[test]
    fn a_split_that_is_alone_or_gone_is_not_zoomed() {
        let mut alone = PaneState::new();
        tab(&mut alone, 1);
        let only = alone.create_group(1);
        alone.group_layout = GroupNode::Leaf { group_id: only };
        alone.focused_group_id = only;
        alone.toggle_zoomed_split();
        assert_eq!(alone.zoomed_group_id, None);

        let (mut state, _, second) = two_splits();
        state.toggle_zoomed_split();
        state.groups.remove(&second);
        assert_eq!(state.drawn_layout().group_ids().len(), 2);
    }
}
