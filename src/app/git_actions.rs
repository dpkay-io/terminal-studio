//! What the git panel's buttons do, and what comes back from the git threads.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::feedback::{FlashKind, FlashTarget};
use super::git_change::{Change, Outcome};
use super::git_dialogs::{FileQuestion, RevertQuestion};
use super::git_worker::{Changed, GitPlace};
use super::pane::{FileDiffState, PaneContent, PaneEntry};
use super::ui::git_panel::{GitPanel, GitProblem, PanelAction};
use super::App;
use crate::pane_tree::PaneNode;
use crate::theme;

/// A second click within this opens the file instead of its diff.
const DOUBLE_CLICK_WINDOW: Duration = Duration::from_millis(350);

impl App {
    /// The repository of the active tab, for what is asked in its panel.
    pub(super) fn active_git_place(&self) -> Option<GitPlace> {
        Some(GitPlace {
            cwd: self.active_pane_cwd()?,
            root: self.active_git_base()?,
        })
    }

    pub(super) fn show_git_panel(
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

    /// Does what was asked for in the panel of `place`.
    pub(super) fn run_git_action(
        &mut self,
        action: PanelAction,
        place: &GitPlace,
        ctx: &egui::Context,
    ) {
        match action {
            PanelAction::Refresh => self.workers.git_worker.refresh(&place.cwd),
            PanelAction::Change(change) => self.change_repository(place.clone(), change),
            PanelAction::Commit if self.git_dialogs.commit.is_none() => {
                self.open_commit_dialog(place);
            }
            PanelAction::Push if self.git_dialogs.push.is_none() => {
                self.open_push_dialog(place.clone());
            }
            PanelAction::Commit | PanelAction::Push => {}
            PanelAction::Revert { path, staged } => {
                let place = place.clone();
                let file = FileQuestion { place, path };
                self.git_dialogs.revert = Some(RevertQuestion { file, staged });
            }
            PanelAction::Delete(path) => {
                let place = place.clone();
                self.git_dialogs.delete = Some(FileQuestion { place, path });
            }
            PanelAction::ShowDiff(file) => {
                self.next_frame.diff = Some((file, crate::clock::now()));
                ctx.request_repaint_after(DOUBLE_CLICK_WINDOW);
            }
            PanelAction::OpenFile(file) => {
                self.next_frame
                    .diff
                    .take_if(|(clicked, _)| *clicked == file);
                let preview = self.default_editor_preview(&file);
                self.open_file_in_editor(file, preview, ctx);
            }
            PanelAction::ResolveConflicts(file) => self.open_conflict_resolver(&place.root, file),
            PanelAction::DismissProblem => {
                self.git_problems.remove(&place.root);
            }
        }
        // The title bar is drawn already, and may name the tab before.
        ctx.request_repaint();
    }

    pub(super) fn change_repository(&mut self, place: GitPlace, change: Change) {
        self.git_problems.remove(&place.root);
        let moved = match &change {
            Change::Stage(path) => Some((path, true)),
            Change::Unstage { path, .. } => Some((path, false)),
            _ => None,
        };
        if let Some((path, staged)) = moved {
            let files = self
                .files_being_staged
                .entry(place.root.clone())
                .or_default();
            files.insert(path.clone(), staged);
        }
        self.workers.git_worker.change(place, change);
    }

    /// Takes in what the git threads found out and did.
    pub(super) fn apply_git_results(&mut self) {
        let results = self.workers.git_worker.take_results();
        // Asked after the results are taken: a state read later is still to
        // come then.
        if !results.states.is_empty() && !self.workers.git_worker.is_staging() {
            self.files_being_staged.clear();
        }
        for (cwd, state) in results.states {
            if let Some(watched) = &mut self.watch_state {
                watched.apply_git_state(&cwd, state);
            }
            self.read_shown_diffs_again(&cwd);
        }
        if let Some(watched) = &mut self.watch_state {
            for (cwd, commits) in results.unpushed {
                watched.apply_unpushed(&cwd, commits);
            }
        }
        for pane in &mut self.pane_state.panes {
            if let PaneContent::FileDiff(state) = &mut pane.content {
                if let Some(diff) = results.diffs.get(&state.path) {
                    state.show(diff);
                }
            }
        }
        for changed in results.changes {
            self.report_change(changed);
        }
        for result in results.commits {
            let kind = match result {
                Ok(()) => FlashKind::Success,
                Err(failed) => {
                    log::error!("git commit failed: {}", failed.reason);
                    self.failed_commits.keep(failed);
                    FlashKind::Error
                }
            };
            self.flash.trigger(FlashTarget::Global, kind);
        }
        self.recolour_diffs();
    }

    fn report_change(&mut self, changed: Changed) {
        let Changed {
            place,
            change,
            outcome,
        } = changed;
        let shows_by_itself = change.is_staging() || matches!(change, Change::Delete(_));
        match outcome {
            Ok(Outcome::Done) if shows_by_itself => {}
            Ok(Outcome::Done | Outcome::StoppedAgain) => {
                self.flash.trigger(FlashTarget::Global, FlashKind::Success);
            }
            Err(reason) => {
                log::error!("{}: {reason}", change.failed());
                self.report_git_problem(&place.root, change.failed(), reason);
                self.flash.trigger(FlashTarget::Global, FlashKind::Error);
            }
        }
    }

    pub(super) fn report_git_problem(&mut self, root: &Path, title: String, reason: String) {
        let problem = GitProblem { title, reason };
        self.git_problems.insert(root.to_path_buf(), problem);
    }

    /// Something changed in the repository around `cwd`: so may have what the
    /// diffs of its files show.
    fn read_shown_diffs_again(&self, cwd: &Path) {
        let watched = self.watch_state.as_ref();
        let data = watched.and_then(|watched| watched.dir_data.get(cwd));
        let root = data
            .and_then(|data| data.git_root.as_deref())
            .unwrap_or(cwd);
        for file in self.diffs() {
            if file.path.starts_with(root) {
                self.workers.git_worker.diff(&file.path);
            }
        }
    }

    fn diffs(&self) -> impl Iterator<Item = &FileDiffState> {
        self.pane_state
            .panes
            .iter()
            .filter_map(|pane| match &pane.content {
                PaneContent::FileDiff(state) => Some(state),
                _ => None,
            })
    }

    /// After a change of theme the lines are coloured anew.
    fn recolour_diffs(&mut self) {
        let theme = theme::active().id;
        for pane in &mut self.pane_state.panes {
            let PaneContent::FileDiff(state) = &mut pane.content else {
                continue;
            };
            let Some(diff) = &mut state.diff else {
                continue;
            };
            if diff.highlight_theme != theme {
                diff.highlight_theme = theme;
                self.workers.git_worker.diff(&state.path);
            }
        }
    }

    /// Opens the diff of a file clicked in the panel, once a second click
    /// can't come any more.
    pub(super) fn open_clicked_diff(&mut self, ctx: &egui::Context) {
        let due = |(_, clicked): &mut (PathBuf, Instant)| {
            crate::clock::elapsed(*clicked) >= DOUBLE_CLICK_WINDOW
        };
        let Some((file, _)) = self.next_frame.diff.take_if(due) else {
            return;
        };
        let open = self.pane_state.panes.iter().find(
            |pane| matches!(&pane.content, PaneContent::FileDiff(state) if state.path == file),
        );
        let pane_id = match open.map(|pane| pane.id) {
            Some(pane_id) => {
                self.workers.git_worker.diff(&file);
                pane_id
            }
            None => {
                let pane_id = self.create_diff_pane(file);
                self.pane_state.pane_trees.insert(
                    pane_id,
                    PaneNode::Leaf {
                        pane_id,
                        last_size: (0, 0),
                    },
                );
                let split = self.pane_state.focused_group_id;
                self.pane_state.add_pane_to_group(split, pane_id, None);
                pane_id
            }
        };
        self.activate_and_scroll_to_pane(pane_id);
        ctx.request_repaint();
    }

    /// Adds a pane for the changes to `file`, in no split yet.
    pub(super) fn create_diff_pane(&mut self, file: PathBuf) -> u32 {
        let entry = self.new_diff_pane(file);
        let pane_id = entry.id;
        self.pane_state.panes.push(entry);
        pane_id
    }

    /// A pane for the changes to `file`, which are asked for.
    pub(super) fn new_diff_pane(&mut self, file: PathBuf) -> PaneEntry {
        self.workers.git_worker.diff(&file);
        let id = self.pane_state.next_pane_id;
        self.pane_state.next_pane_id += 1;
        PaneEntry {
            id,
            content: PaneContent::FileDiff(FileDiffState::loading(
                file,
                self.settings.diff_view_mode,
                self.active_group,
            )),
            manual_width: None,
            last_size: (0, 0),
            labels: vec![],
            last_active_at: crate::util::now_millis(),
            workspace_id: self.active_group,
        }
    }
}
