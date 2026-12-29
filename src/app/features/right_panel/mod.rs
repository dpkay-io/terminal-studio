//! The right panel: the files, git changes and Markdown files of the active
//! tab, and the notes under them.

pub(in crate::app) mod actions;
pub(in crate::app) mod data;
mod directory_tab;
mod git_tab;
mod markdown_tab;
mod notes_section;
pub(in crate::app) mod size;
pub(in crate::app) mod state;
mod tabs;
mod view;

use crate::app::pane::RightTab;
use crate::app::App;
use actions::RightPanelAction;
use data::RightPanelData;
use git_tab::GitSource;
use view::RightPanelParts;

impl App {
    /// Draws the panel of the window being drawn; what it asks for goes to
    /// `apply_right_panel`.
    pub(in crate::app) fn show_right_panel(
        &mut self,
        ui: &mut egui::Ui,
        data: &RightPanelData,
    ) -> Vec<RightPanelAction> {
        let mut parts = RightPanelParts {
            window: self.current_window_id.as_ref(),
            shortcuts: &self.shortcut_registry,
            workspaces: &self.workspace_store,
            notes: &self.note_store,
            drag: &mut self.drag_state,
            file_search: &self.workers.file_search_worker,
            next_frame: &mut self.next_frame,
            git: GitSource {
                watched: self.watch_state.as_ref(),
                worker: &self.workers.git_worker,
                problems: &self.git_problems,
                staging: &self.files_being_staged,
            },
        };
        view::show(ui, data, &mut parts, &mut self.right_panel)
    }

    /// Asks for the git state of a folder as soon as the panel goes to it.
    pub(in crate::app) fn read_git_of_followed_folder(&mut self) {
        let cwd = self.active_pane_cwd();
        if cwd != self.right_panel.followed_cwd {
            if let Some(new) = &cwd {
                self.workers.git_worker.read(new);
            }
            self.right_panel.followed_cwd = cwd;
        }
    }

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
