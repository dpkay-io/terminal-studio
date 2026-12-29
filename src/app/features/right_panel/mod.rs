//! The right panel: the files, git changes and Markdown files of the active
//! tab, and the notes under them.

pub(in crate::app) mod actions;
pub(in crate::app) mod data;
pub(in crate::app) mod directory_tab;
mod git_tab;
pub(in crate::app) mod markdown_tab;
pub(in crate::app) mod notes_section;
pub(in crate::app) mod size;
pub(in crate::app) mod state;
pub(in crate::app) mod tabs;
pub(in crate::app) mod view;

use crate::app::pane::RightTab;
use crate::app::App;

impl App {
    /// Goes back to the files when the panel's tab has nothing to show.
    pub(in crate::app) fn drop_stale_right_tab(&mut self) {
        let keep = match &self.right_panel.view.tab {
            RightTab::Directory => true,
            // Kept until the folder was read: after a restart, or a `cd`.
            RightTab::GitDiff => self.is_in_repository() != Some(false),
            RightTab::Markdown(path) => self
                .right_panel
                .view
                .md_tabs
                .get(&self.active_group)
                .is_some_and(|tabs| tabs.contains(path)),
        };
        if !keep {
            self.right_panel.view.tab = RightTab::Directory;
        }
    }
}
