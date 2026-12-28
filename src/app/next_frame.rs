//! What a shortcut, a menu or the command palette asked for that a window
//! does in its next frame, where the panels that do it are drawn.

use super::duplicate_tab::DuplicateOf;
use super::unsplit::Unsplit;
use crate::pane_tree::SplitDir;
use crate::pty::ShellKind;
use std::path::PathBuf;
use std::time::Instant;

/// The search boxes a shortcut goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SearchBox {
    /// The filter of the session list.
    Sessions,
    /// The search in all sessions.
    AllSessions,
    /// The file search of the directory tab.
    Files,
}

/// Each window has its own (`WindowView`), so what is asked for in one never
/// happens in another.
#[derive(Default)]
pub(super) struct NextFrame {
    /// A new terminal.
    pub(super) spawn: Option<ShellKind>,
    pub(super) new_file: bool,
    pub(super) duplicate: Option<DuplicateOf>,
    pub(super) split: Option<SplitDir>,
    pub(super) close_pane: bool,
    pub(super) unsplit: Option<Unsplit>,
    pub(super) open_workspace: Option<u64>,
    /// The box that takes the keyboard as it is drawn; only in the next frame
    /// (`App::panels_are_drawn`).
    pub(super) search_box: Option<SearchBox>,
    /// A file clicked in the git panel, and when: its diff opens, unless a
    /// second click opens the file.
    pub(super) diff: Option<(PathBuf, Instant)>,
    /// A file picked in the command palette.
    pub(super) open_file: Option<PathBuf>,
    /// The file to show in the directory tree: its folders open, itself lit
    /// up and scrolled to. Set by a pane switch or the shortcut, consumed
    /// once its entry is drawn.
    pub(super) reveal_file: Option<PathBuf>,
}

impl NextFrame {
    /// Whether `search_box`, about to be drawn, was asked for.
    pub(super) fn search_box_takes_keyboard(&mut self, search_box: SearchBox) -> bool {
        self.search_box
            .take_if(|asked| *asked == search_box)
            .is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_search_box_asked_for_takes_the_keyboard_and_once() {
        let mut next = NextFrame {
            search_box: Some(SearchBox::Files),
            ..Default::default()
        };
        assert!(!next.search_box_takes_keyboard(SearchBox::Sessions));
        assert!(next.search_box_takes_keyboard(SearchBox::Files));
        assert!(!next.search_box_takes_keyboard(SearchBox::Files));
    }
}
