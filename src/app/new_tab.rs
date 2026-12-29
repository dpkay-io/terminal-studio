//! Adding a tab that runs no shell yet: its pane, its leaf and its place in
//! the focused split.

use crate::pane_tree::PaneNode;

use super::pane::{PaneContent, PaneEntry};
use super::pane_state::PaneState;

impl PaneState {
    /// A new tab of `content` in the focused split, opened in workspace
    /// `opened_in`. The caller brings it to the front.
    pub(super) fn add_tab(&mut self, content: PaneContent, opened_in: Option<u64>) -> u32 {
        let pane_id = self.next_pane_id;
        self.next_pane_id += 1;
        self.panes.push(PaneEntry {
            id: pane_id,
            content,
            manual_width: None,
            last_size: (0, 0),
            labels: vec![],
            last_active_at: crate::util::now_millis(),
            workspace_id: opened_in,
        });
        self.pane_trees.insert(
            pane_id,
            PaneNode::Leaf {
                pane_id,
                last_size: (0, 0),
            },
        );
        self.add_pane_to_group(self.focused_group_id, pane_id, None);
        pane_id
    }

    /// The tab showing the note of `key`.
    pub(super) fn find_note_pane(&self, key: Option<u64>) -> Option<u32> {
        self.panes
            .iter()
            .find(|p| matches!(&p.content, PaneContent::NoteEditor(ne) if ne.workspace_id == key))
            .map(|p| p.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::pane::NoteEditorState;

    fn note(key: Option<u64>) -> PaneContent {
        PaneContent::NoteEditor(NoteEditorState {
            workspace_id: key,
            show_preview: false,
        })
    }

    #[test]
    fn a_new_tab_is_a_pane_of_its_own_in_the_focused_split() {
        let mut state = PaneState::new();
        let split = state.create_group(state.next_pane_id);
        state.next_pane_id += 1;
        state.focused_group_id = split;

        let id = state.add_tab(note(None), Some(4));
        let other = state.add_tab(note(Some(4)), None);

        assert_ne!(id, other);
        assert_eq!(state.next_pane_id, other + 1);
        let pane = state.find(id).expect("added");
        assert_eq!(pane.workspace_id, Some(4));
        assert!(pane.labels.is_empty() && pane.last_active_at > 0);
        assert!(matches!(
            state.pane_trees.get(&id),
            Some(PaneNode::Leaf { pane_id, .. }) if *pane_id == id
        ));
        assert_eq!(state.group_of(id), Some(split));
        assert_eq!(state.group_of(other), Some(split));
    }

    #[test]
    fn a_notes_tab_is_found_by_whose_note_it_shows() {
        let mut state = PaneState::new();
        assert_eq!(state.find_note_pane(None), None);
        let alpha = state.add_tab(note(Some(1)), None);
        let other = state.add_tab(note(None), None);
        assert_eq!(state.find_note_pane(None), Some(other));
        assert_eq!(state.find_note_pane(Some(1)), Some(alpha));
        assert_eq!(state.find_note_pane(Some(2)), None);
    }
}
