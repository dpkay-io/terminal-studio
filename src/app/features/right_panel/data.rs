//! What is read of the app before the right panel is drawn.

use std::path::PathBuf;

use crate::app::folder_listings::Listing;
use crate::app::git_worker::GitPlace;
use crate::app::pane::RightTab;
use crate::app::App;

pub(in crate::app) struct RightPanelData {
    /// The folder of the tab in front, whatever that tab is.
    pub cwd: Option<PathBuf>,
    pub git_place: Option<GitPlace>,
    /// The tab to draw (`App::drawn_right_tab`).
    pub tab: RightTab,
    pub is_git: bool,
    pub git_changes: usize,
    /// `None` until the folder was read.
    pub listing: Option<Listing>,
    /// The Markdown tabs of the workspace, by file name.
    pub md_tabs: Vec<PathBuf>,
    /// The workspace of the window being drawn: whose notes are shown.
    pub workspace: Option<u64>,
    /// Whether any tab is in front, with a folder or not.
    pub has_tab: bool,
}

impl RightPanelData {
    pub(in crate::app) fn collect(app: &App) -> Self {
        let cwd = app.active_pane_cwd();
        let git_place = app.active_git_place();
        let tab = app.drawn_right_tab();

        let watched = cwd
            .as_ref()
            .zip(app.watch_state.as_ref())
            .and_then(|(cwd, watched)| watched.dir_data.get(cwd));
        let is_git = watched.is_some_and(|data| data.is_git());
        let git_changes = match watched.and_then(|data| data.git.as_ref()) {
            Some(Ok(state)) => state.files.len(),
            _ => 0,
        };
        let listing = watched.map(|data| data.listing.clone());

        let ws_tabs = app.right_panel.view.md_tabs.get(&app.active_group);
        let mut md_tabs: Vec<PathBuf> = ws_tabs.into_iter().flatten().cloned().collect();
        md_tabs.sort_by(|a, b| a.file_name().cmp(&b.file_name()));

        Self {
            cwd,
            git_place,
            tab,
            is_git,
            git_changes,
            listing,
            md_tabs,
            workspace: app.active_group,
            has_tab: app.pane_state.active_pane_id.is_some(),
        }
    }
}
