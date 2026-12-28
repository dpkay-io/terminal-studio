//! What the git panel's buttons do, and what comes back from the git threads.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::feedback::{FlashKind, FlashTarget};
use super::git_change::{Change, Outcome};
use super::git_dialogs::{FileQuestion, RevertQuestion};
use super::git_worker::{Changed, GitPlace};
use super::pane::{FileDiffState, PaneContent, PaneEntry, RightTab};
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

    /// Whether the active tab's folder is in a repository; `None` while the
    /// watcher has not read it.
    pub(super) fn is_in_repository(&self) -> Option<bool> {
        let Some(cwd) = self.active_pane_cwd() else {
            return Some(false);
        };
        let watched = self.watch_state.as_ref()?;
        watched.dir_data.get(&cwd).map(|data| data.is_git())
    }

    /// The right panel's tab to draw: the files for as long as it is not
    /// known whether there are git changes to show.
    pub(super) fn drawn_right_tab(&self) -> RightTab {
        match &self.right_tab {
            RightTab::GitDiff if self.is_in_repository().is_none() => RightTab::Directory,
            tab => tab.clone(),
        }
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
            PanelAction::ResolveConflicts(file) => self.open_conflict_resolver(place, file),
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
            Change::Stage(path) | Change::MarkResolved(path) => Some((path, true)),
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
        for read in results.states {
            if let Some(watched) = &mut self.watch_state {
                watched.apply_git_state(&read.place, &read.state);
            }
            let root = read.place.root;
            // Asked after the results are taken: a state read later is still
            // to come then.
            if !self.workers.git_worker.is_staging(&root) {
                self.files_being_staged.remove(&root);
            }
            // Something changed there: so may have what the diffs show.
            for diff in self.diffs_mut().filter(|diff| diff.path.starts_with(&root)) {
                diff.to_read = true;
            }
        }
        if let Some(watched) = &mut self.watch_state {
            for (cwd, commits) in results.unpushed {
                watched.apply_unpushed(&cwd, commits);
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
                let anyway = change.anyway(&reason);
                let problem = GitProblem::new(change.failed(), reason);
                self.report_git_problem(&place.root, GitProblem { anyway, ..problem });
                self.flash.trigger(FlashTarget::Global, FlashKind::Error);
            }
        }
    }

    pub(super) fn report_git_problem(&mut self, root: &Path, problem: GitProblem) {
        self.git_problems.insert(root.to_path_buf(), problem);
    }

    fn diffs_mut(&mut self) -> impl Iterator<Item = &mut FileDiffState> {
        let panes = self.pane_state.panes.iter_mut();
        panes.filter_map(|pane| match &mut pane.content {
            PaneContent::FileDiff(state) => Some(state),
            _ => None,
        })
    }

    /// After a change of theme the lines are coloured anew.
    fn recolour_diffs(&mut self) {
        let theme = theme::active().id;
        for state in self.diffs_mut() {
            let Some(diff) = &mut state.diff else {
                continue;
            };
            if diff.highlight_theme != theme {
                diff.highlight_theme = theme;
                state.to_read = true;
            }
        }
    }

    /// Shows the diffs that were read, and has those on screen in this window
    /// read that may be out of date. The others wait until they are shown.
    pub(super) fn read_shown_diffs(&mut self) {
        for pane in &mut self.pane_state.panes {
            let PaneContent::FileDiff(state) = &mut pane.content else {
                continue;
            };
            state.take_answer();
            let mut splits = self.pane_state.groups.values();
            if state.wants_to_be_read() && splits.any(|split| split.active_pane_id == Some(pane.id))
            {
                state.read_by(&self.workers.git_worker);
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
                // The file may have changed where nobody watches.
                self.diffs_mut()
                    .filter(|diff| diff.path == file)
                    .for_each(|diff| diff.to_read = true);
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

    /// A pane for the changes to `file`, which are read once it is shown.
    pub(super) fn new_diff_pane(&mut self, file: PathBuf) -> PaneEntry {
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
