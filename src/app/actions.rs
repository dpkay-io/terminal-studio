//! Running an action, wherever it was asked for: a shortcut in a terminal, an
//! editor, the notes or with no tab open, or the command palette. One place,
//! so an action does the same from everywhere.

use super::layout_shortcuts::LayoutRequests;
use super::next_frame::SearchBox;
use super::pane::{PaneContent, RightTab};
use super::{window_state, window_zoom, App};
use crate::editor_group::NavigationDir;
use crate::shortcuts::AppAction;

/// The neighbour a list step goes to.
#[derive(Clone, Copy)]
enum Step {
    Next,
    Previous,
}

/// The split a "focus group" or "move tab to group" action is about.
fn split_direction(action: AppAction) -> Option<NavigationDir> {
    Some(match action {
        AppAction::FocusNextGroup | AppAction::MoveTabToNextGroup => NavigationDir::Right,
        AppAction::FocusPrevGroup | AppAction::MoveTabToPrevGroup => NavigationDir::Left,
        AppAction::FocusGroupUp | AppAction::MoveTabToUpGroup => NavigationDir::Up,
        AppAction::FocusGroupDown | AppAction::MoveTabToDownGroup => NavigationDir::Down,
        _ => return None,
    })
}

/// The entry `step` away from `current` in `ids`, around the ends. From one
/// that is not listed, the first is where it starts.
fn neighbour(ids: &[u64], current: Option<u64>, step: Step) -> Option<u64> {
    if ids.is_empty() {
        return None;
    }
    let at = ids
        .iter()
        .position(|id| Some(*id) == current)
        .unwrap_or_default();
    let next = match step {
        Step::Next => at + 1,
        Step::Previous => at + ids.len() - 1,
    };
    ids.get(next % ids.len()).copied()
}

impl App {
    /// Runs `action`. A split, a close or an unsplit happens in the window's
    /// next frame.
    pub(super) fn run_action(&mut self, action: AppAction, ctx: &egui::Context) {
        if self.toggle_view(action) || window_zoom::run(ctx, action) {
            return;
        }
        if action.arranges_layout() {
            self.run_layout_action(action, ctx);
            return;
        }
        match action {
            AppAction::FocusTerminal => {
                // Its box would take the keyboard back.
                self.close_find();
                Self::release_keyboard(ctx);
            }
            AppAction::CopySelection => {
                if let Some(session_id) = self.selection_session() {
                    self.copy_terminal_selection(ctx, session_id);
                }
            }
            AppAction::NewTerminalTab => self.next_frame.spawn = Some(self.configured_shell()),
            AppAction::NewFile => self.next_frame.new_file = true,
            AppAction::ZoomPane => {
                self.zoomed_pane_id = match self.zoomed_pane_id {
                    Some(_) => None,
                    None => self.pane_state.active_pane_id,
                };
            }
            AppAction::CommandPalette | AppAction::OpenFileFinder => {
                self.toggle_palette(action == AppAction::CommandPalette);
            }
            AppAction::FocusSessionSearch => {
                // Its box is not drawn while the search in all sessions is.
                self.close_global_search();
                self.show_left_panel = true;
                self.next_frame.search_box = Some(SearchBox::Sessions);
            }
            AppAction::FocusFileSearch | AppAction::RightTabDirectory => {
                self.show_right_tab(RightTab::Directory);
                self.next_frame.search_box = Some(SearchBox::Files);
            }
            AppAction::RightTabGitDiff => self.show_right_tab(RightTab::GitDiff),
            AppAction::RevealInExplorer => {
                if let Some(path) = self.active_pane_file_path() {
                    self.next_frame.reveal_file = Some(path);
                    self.show_right_tab(RightTab::Directory);
                }
            }
            AppAction::ToggleNotes => {
                self.notes_panel_collapsed = !self.notes_panel_collapsed;
            }
            AppAction::ToggleMarkdownPreview => self.toggle_markdown_preview(ctx),
            AppAction::SearchTerminal => self.toggle_find(),
            AppAction::SearchAllSessions => self.toggle_global_search(),
            AppAction::ToggleFullscreen => window_state::toggle_fullscreen(ctx),
            AppAction::DuplicateSession => self.next_frame.duplicate = true,
            AppAction::NextWorkspace => self.step_workspace(Step::Next),
            AppAction::PrevWorkspace => self.step_workspace(Step::Previous),
            AppAction::FocusNextGroup
            | AppAction::FocusPrevGroup
            | AppAction::FocusGroupUp
            | AppAction::FocusGroupDown => {
                if let Some(dir) = split_direction(action) {
                    self.focus_split_towards(dir, ctx);
                }
            }
            AppAction::MoveTabToNextGroup
            | AppAction::MoveTabToPrevGroup
            | AppAction::MoveTabToUpGroup
            | AppAction::MoveTabToDownGroup => {
                if let Some(dir) = split_direction(action) {
                    self.move_tab_towards(dir, ctx);
                }
            }
            _ => {}
        }
    }

    fn run_layout_action(&mut self, action: AppAction, ctx: &egui::Context) {
        let mut requests = LayoutRequests::default();
        self.apply_layout_shortcut(action, &mut requests);
        let LayoutRequests {
            split,
            unsplit,
            close_pane,
            activate_pane,
        } = requests;
        if split.is_some() {
            self.next_frame.split = split;
        }
        self.next_frame.close_pane |= close_pane;
        if let Some(request) = unsplit {
            self.request_unsplit(request, ctx);
        }
        if let Some(pane_id) = activate_pane {
            self.activate_pane(pane_id);
            self.sync_active_group_from_pane(pane_id);
        }
    }

    /// Takes the keyboard from the box or button that has it, so that it is
    /// the focused tab's again.
    fn release_keyboard(ctx: &egui::Context) {
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
    }

    fn show_right_tab(&mut self, tab: RightTab) {
        self.show_right_panel = true;
        self.right_tab = tab;
    }

    /// Switches the main window to the workspace beside the active one,
    /// passing those another window shows.
    fn step_workspace(&mut self, step: Step) {
        if self.current_window_id.is_some() {
            return;
        }
        let ids: Vec<u64> = self
            .workspace_store
            .workspaces
            .iter()
            .map(|w| w.id)
            .filter(|&id| self.window_of_workspace(Some(id)).is_none())
            .collect();
        if let Some(id) = neighbour(&ids, self.active_group, step) {
            self.next_frame.open_workspace = Some(id);
        }
    }

    /// Focuses the split beside the focused one; false when there is none.
    pub(super) fn focus_split_towards(&mut self, dir: NavigationDir, ctx: &egui::Context) -> bool {
        let state = &mut self.pane_state;
        let Some(target) = state
            .group_layout
            .spatial_neighbor(state.focused_group_id, dir)
        else {
            return false;
        };
        state.focused_group_id = target;
        if let Some(group) = state.groups.get(&target) {
            state.active_pane_id = group.active_pane_id;
        }
        let shown = state.active_pane_id.and_then(|pid| state.find(pid));
        if let Some(PaneContent::Terminal(sid)) = shown.map(|pane| &pane.content) {
            self.session_state.active_id = Some(*sid);
        }
        self.update_is_active_flags();
        // From the notes or a file it goes to the split as well.
        Self::release_keyboard(ctx);
        ctx.request_repaint();
        true
    }

    fn move_tab_towards(&mut self, dir: NavigationDir, ctx: &egui::Context) {
        let state = &mut self.pane_state;
        let target = state
            .group_layout
            .spatial_neighbor(state.focused_group_id, dir);
        let (Some(pane_id), Some(target)) = (state.active_pane_id, target) else {
            return;
        };
        state.move_pane_to_group(pane_id, target, None);
        state.focused_group_id = target;
        if let Some(group) = state.groups.get(&target) {
            state.active_pane_id = group.active_pane_id;
        }
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspaces_step_around_the_ends() {
        let ids = [4, 7, 9];
        assert_eq!(neighbour(&ids, Some(7), Step::Next), Some(9));
        assert_eq!(neighbour(&ids, Some(9), Step::Next), Some(4));
        assert_eq!(neighbour(&ids, Some(4), Step::Previous), Some(9));
        assert_eq!(neighbour(&ids, None, Step::Next), Some(7));
        assert_eq!(neighbour(&[], Some(4), Step::Next), None);
        assert_eq!(neighbour(&[4], Some(4), Step::Previous), Some(4));
    }

    #[test]
    fn every_split_action_has_its_direction_and_nothing_else_has_one() {
        let with_one = [
            AppAction::FocusNextGroup,
            AppAction::FocusPrevGroup,
            AppAction::FocusGroupUp,
            AppAction::FocusGroupDown,
            AppAction::MoveTabToNextGroup,
            AppAction::MoveTabToPrevGroup,
            AppAction::MoveTabToUpGroup,
            AppAction::MoveTabToDownGroup,
        ];
        assert!(with_one.iter().all(|a| split_direction(*a).is_some()));
        assert!(split_direction(AppAction::SplitHorizontal).is_none());
    }
}
