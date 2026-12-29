//! The Git Diff tab: the git panel of the active tab's repository.

use crate::app::git_worker::GitPlace;
use crate::app::ui::git_panel::{GitPanel, PanelAction};
use crate::app::App;

impl App {
    pub(in crate::app) fn show_git_panel(
        &mut self,
        ui: &mut egui::Ui,
        place: &GitPlace,
    ) -> Vec<PanelAction> {
        let watched = self.watch_state.as_ref();
        let data = watched.and_then(|watched| watched.dir_data.get(&place.cwd));
        let panel = GitPanel {
            state: data.and_then(|data| data.git.as_ref()),
            unpushed: data.map_or(&[], |data| &data.git_unpushed),
            under_way: &self.workers.git_worker.under_way(&place.root),
            problem: self.git_problems.get(&place.root),
            refreshing: self.workers.git_worker.is_refreshing(&place.cwd),
            staging: self.files_being_staged.get(&place.root),
            root: &place.root,
        };
        panel.show(ui, &mut self.drag_state)
    }
}
