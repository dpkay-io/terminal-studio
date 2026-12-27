//! A new terminal in a split beside a tab: ⊞ ⊟ in the info bar, a tab's
//! menu, the split shortcuts.

use super::feedback::{FlashKind, FlashTarget};
use super::pane::{PaneContent, PaneEntry};
use super::App;
use crate::pane_tree::{PaneNode, SplitDir};
use crate::pty::ShellKind;

/// A tab's size before it was ever drawn.
const SIZE_NOT_DRAWN: (u16, u16) = (80, 24);

impl App {
    /// Splits the split of tab `beside`, with a new terminal in the new one.
    /// It starts in that tab's folder (a tab without one: where any new tab
    /// starts), and in the shell that runs there, else the one set as default.
    pub(super) fn split_beside(&mut self, beside: u32, dir: SplitDir, ctx: &egui::Context) {
        let Some(tab) = self.pane_state.find(beside) else {
            return;
        };
        let (cols, rows) = match tab.last_size {
            (0, _) | (_, 0) => SIZE_NOT_DRAWN,
            drawn => drawn,
        };
        let shell = self.shell_of(tab);
        let scope = self.new_pane_scope();
        let cwd = self
            .pane_folder(tab)
            .or_else(|| self.workspace_path(scope.workspace_id));
        let Some(sid) = self.spawn_session_no_pane(&shell, cols, rows, cwd) else {
            return;
        };
        let pane_id = self.pane_state.next_pane_id;
        self.pane_state.next_pane_id += 1;
        self.pane_state.panes.push(PaneEntry {
            id: pane_id,
            content: PaneContent::Terminal(sid),
            manual_width: None,
            last_size: (cols, rows),
            labels: scope.labels,
            last_active_at: crate::util::now_millis(),
            workspace_id: scope.workspace_id,
        });
        self.pane_state.pane_trees.insert(
            pane_id,
            PaneNode::Leaf {
                pane_id,
                last_size: (cols, rows),
            },
        );
        if let Some(group_id) = self.pane_state.group_of(beside) {
            self.pane_state.focused_group_id = group_id;
        }
        self.pane_state.split_focused_group(pane_id, dir, false);
        self.let_filters_show(pane_id);
        self.focus_tab(pane_id);
        self.flash
            .trigger(FlashTarget::Pane(pane_id), FlashKind::Success);
        ctx.request_repaint();
    }

    fn shell_of(&self, tab: &PaneEntry) -> ShellKind {
        let running = match tab.content {
            PaneContent::Terminal(sid) => self.session_state.find(sid),
            _ => None,
        };
        running
            .map(|entry| entry.shell.clone())
            .unwrap_or_else(|| self.configured_shell())
    }
}
