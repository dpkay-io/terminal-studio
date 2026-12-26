//! The folders the right panels are about: that of each window's focused tab.
//! They are read by the watcher along with the terminals' folders, and asked
//! for as soon as they are on show: a file's tab may be the only one in its
//! folder, and the app may be at rest from then on.

use std::path::PathBuf;

use super::App;

impl App {
    /// Each window's, with the main window's view in place.
    pub(super) fn folders_on_show(&self) -> Vec<PathBuf> {
        let others = self.extra_windows.iter().map(|w| w.view.active_pane_id);
        std::iter::once(self.pane_state.active_pane_id)
            .chain(others)
            .filter_map(|focused| self.pane_folder(self.pane_state.find(focused?)?))
            .collect()
    }

    /// Whether the watcher has yet to be told of one of them.
    pub(super) fn a_folder_on_show_is_not_asked_for(&self) -> bool {
        self.watch_state.as_ref().is_some_and(|watched| {
            self.folders_on_show()
                .iter()
                .any(|folder| !watched.was_asked_for(folder))
        })
    }
}
