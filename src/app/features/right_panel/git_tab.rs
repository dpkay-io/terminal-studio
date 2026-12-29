//! The Git Diff tab: the git panel of the active tab's repository.

use std::collections::HashMap;
use std::path::PathBuf;

use super::actions::RightPanelAction;
use crate::app::drag::DragState;
use crate::app::git_worker::{GitPlace, GitWorker};
use crate::app::ui::git_panel::{GitPanel, GitProblem};
use crate::app::watcher::WatchState;

/// What the app knows of git, for the panel to show.
pub(in crate::app) struct GitSource<'a> {
    pub watched: Option<&'a WatchState>,
    pub worker: &'a GitWorker,
    pub problems: &'a HashMap<PathBuf, GitProblem>,
    pub staging: &'a HashMap<PathBuf, HashMap<String, bool>>,
}

pub(super) fn show(
    ui: &mut egui::Ui,
    place: &GitPlace,
    git: &GitSource<'_>,
    drag: &mut DragState,
    actions: &mut Vec<RightPanelAction>,
) {
    let data = git
        .watched
        .and_then(|watched| watched.dir_data.get(&place.cwd));
    let panel = GitPanel {
        state: data.and_then(|data| data.git.as_ref()),
        unpushed: data.map_or(&[], |data| &data.git_unpushed),
        under_way: &git.worker.under_way(&place.root),
        problem: git.problems.get(&place.root),
        refreshing: git.worker.is_refreshing(&place.cwd),
        staging: git.staging.get(&place.root),
        root: &place.root,
    };
    let asked = panel.show(ui, drag);
    actions.extend(asked.into_iter().map(RightPanelAction::Git));
}
