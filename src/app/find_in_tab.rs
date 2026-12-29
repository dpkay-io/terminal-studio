//! Find in the focused tab (⌘F / Ctrl+F, the command palette): the find bar
//! of a terminal, or that of a file or note.

use super::pane::PaneContent;
use super::App;
use crate::search::{SearchState, TextSearchState};

/// What there is to find in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FindTarget {
    Terminal,
    Text,
    /// No tab, or a restored terminal whose shell is not running: nothing to
    /// find in yet, and a find bar opened now would hold the keyboard unseen.
    Nothing,
}

impl FindTarget {
    fn of(focused: Option<&PaneContent>) -> Self {
        match focused {
            Some(PaneContent::Terminal(_)) => FindTarget::Terminal,
            None | Some(PaneContent::DeferredTerminal { .. }) => FindTarget::Nothing,
            Some(_) => FindTarget::Text,
        }
    }
}

/// Opens the terminal's find, from ⌘F or the right-click menu. A window has
/// one find at a time: that of a file or note closes.
pub(super) fn open_terminal_find(term: &mut SearchState, text: &mut TextSearchState) {
    text.clear();
    term.active = true;
}

impl App {
    pub(super) fn find_is_open(&self) -> bool {
        self.terminal.window.search.active || self.text_search.active
    }

    /// Closes whichever find bar is open.
    pub(super) fn close_find(&mut self) {
        self.terminal.window.search = SearchState::new();
        self.text_search.clear();
    }

    /// Opens the find bar of the focused tab, or closes it when it is open.
    /// That of the other kind closes.
    pub(super) fn toggle_find(&mut self) {
        let focused = self
            .pane_state
            .active_pane_id
            .and_then(|pid| self.pane_state.find(pid));
        let target = FindTarget::of(focused.map(|pane| &pane.content));

        if target == FindTarget::Terminal && !self.terminal.window.search.active {
            open_terminal_find(&mut self.terminal.window.search, &mut self.text_search);
            return;
        }
        self.terminal.window.search = SearchState::new();
        let text = target == FindTarget::Text && !self.text_search.active;
        if text {
            self.text_search.active = true;
        } else {
            self.text_search.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bug: right-click → Search left a file's find open behind the
    /// terminal's.
    #[test]
    fn opening_the_terminals_find_closes_that_of_a_text() {
        let (mut term, mut text) = (SearchState::new(), TextSearchState::new());
        text.active = true;
        text.query = "needle".to_owned();
        open_terminal_find(&mut term, &mut text);
        assert!(term.active);
        assert!(!text.active && text.query.is_empty());
    }

    #[test]
    fn each_kind_of_tab_has_its_find_bar_and_a_waiting_terminal_none() {
        assert_eq!(FindTarget::of(None), FindTarget::Nothing);
        assert_eq!(
            FindTarget::of(Some(&PaneContent::Terminal(1))),
            FindTarget::Terminal
        );
        let waiting = PaneContent::DeferredTerminal {
            cwd: None,
            pending_command: None,
            saved_title: None,
            title_pinned: false,
            scrollback_file: None,
        };
        assert_eq!(FindTarget::of(Some(&waiting)), FindTarget::Nothing);
        let note = PaneContent::NoteEditor(crate::app::pane::NoteEditorState {
            workspace_id: None,
            show_preview: false,
        });
        assert_eq!(FindTarget::of(Some(&note)), FindTarget::Text);
    }
}
