//! The diffs of files clicked in the git panel, as tabs, and the reading of
//! the ones on show.

use std::path::PathBuf;
use std::time::Instant;

use crate::app::git_actions::DOUBLE_CLICK_WINDOW;
use crate::app::pane::{FileDiffState, PaneContent, PaneEntry};
use crate::app::App;
use crate::pane_tree::PaneNode;

impl App {
    /// Shows the diffs that were read, and has those on screen in this window
    /// read that may be out of date. The others wait until they are shown.
    pub(in crate::app) fn read_shown_diffs(&mut self) {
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
    pub(in crate::app) fn open_clicked_diff(&mut self, ctx: &egui::Context) {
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
    pub(in crate::app) fn create_diff_pane(&mut self, file: PathBuf) -> u32 {
        let entry = self.new_diff_pane(file);
        let pane_id = entry.id;
        self.pane_state.panes.push(entry);
        pane_id
    }

    /// A pane for the changes to `file`, which are read once it is shown.
    pub(in crate::app) fn new_diff_pane(&mut self, file: PathBuf) -> PaneEntry {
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
