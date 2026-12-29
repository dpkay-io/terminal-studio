//! Where the focus goes once the panes are drawn: to the split clicked, or to
//! the tab a key asked for.

use crate::app::App;
use crate::editor_group::{EditorGroup, GroupId};

/// The tab brought to the front: the one a key asked for, over the one the
/// clicked split shows.
fn pane_in_front(clicked: Option<&EditorGroup>, asked: Option<u32>) -> Option<u32> {
    asked.or_else(|| clicked?.active_pane_id)
}

impl App {
    /// Focuses the split `clicked`, or the tab `asked` for by key.
    pub(super) fn focus_after_click(&mut self, clicked: Option<GroupId>, asked: Option<u32>) {
        // A split the click closed (✖ on its only tab) is gone: it takes no
        // focus, and the close already moved it.
        let clicked = clicked.filter(|&split| self.pane_state.focus_clicked_split(split));
        let split = clicked.and_then(|split| self.pane_state.groups.get_mut(&split));
        let front = pane_in_front(split.as_deref(), asked);
        if let (Some(split), Some(pane_id)) = (split, asked) {
            split.activate(pane_id);
        }
        if let Some(pane_id) = front {
            self.activate_pane(pane_id);
            self.sync_active_group_from_pane(pane_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_wins_over_the_click_and_a_click_shows_what_the_split_shows() {
        let split = EditorGroup::new(1, 3);
        assert_eq!(pane_in_front(Some(&split), Some(7)), Some(7));
        assert_eq!(pane_in_front(Some(&split), None), Some(3));
        assert_eq!(pane_in_front(None, Some(7)), Some(7));
        assert_eq!(pane_in_front(None, None), None);
        let mut empty = EditorGroup::new(2, 4);
        empty.active_pane_id = None;
        assert_eq!(pane_in_front(Some(&empty), None), None);
    }
}
