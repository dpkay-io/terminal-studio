//! A new terminal in a split beside a tab: ⊞ ⊟ in the info bar, a tab's
//! menu, the split shortcuts. And what every new terminal's tab is made of.

use super::feedback::{FlashKind, FlashTarget};
use super::new_pane_scope::NewPaneScope;
use super::pane::{PaneContent, PaneEntry};
use super::App;
use crate::pane_tree::{PaneNode, SplitDir};
use crate::pty::ShellKind;

/// A tab's size before it was ever drawn.
pub(super) const SIZE_NOT_DRAWN: (u16, u16) = (80, 24);

/// The size a terminal beside `tab` starts at.
pub(super) fn start_size(tab: &PaneEntry) -> (u16, u16) {
    match tab.last_size {
        (0, _) | (_, 0) => SIZE_NOT_DRAWN,
        drawn => drawn,
    }
}

impl App {
    /// Splits the split of tab `beside`, with a new terminal in the new one.
    /// It starts in that tab's folder (a tab without one: where any new tab
    /// starts), and in the shell that runs there, else the one set as default.
    pub(super) fn split_beside(&mut self, beside: u32, dir: SplitDir, ctx: &egui::Context) {
        let Some(tab) = self.pane_state.find(beside) else {
            return;
        };
        let (cols, rows) = start_size(tab);
        let shell = self.shell_of(tab);
        let scope = self.new_pane_scope();
        let cwd = self
            .pane_folder(tab)
            .or_else(|| self.workspace_path(scope.workspace_id));
        let Some(sid) = self.spawn_session_no_pane(&shell, cols, rows, cwd) else {
            return;
        };
        let pane_id = self.add_terminal_pane(sid, (cols, rows), scope, None);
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

    /// A tab for the terminal `session_id`, listed after tab `after`, else
    /// last. It is in no split yet.
    pub(super) fn add_terminal_pane(
        &mut self,
        session_id: u32,
        size: (u16, u16),
        scope: NewPaneScope,
        after: Option<u32>,
    ) -> u32 {
        let pane_id = self.pane_state.next_pane_id;
        self.pane_state.next_pane_id += 1;
        let panes = &mut self.pane_state.panes;
        let at = after
            .and_then(|id| panes.iter().position(|p| p.id == id))
            .map_or(panes.len(), |i| i + 1);
        panes.insert(
            at,
            PaneEntry {
                id: pane_id,
                content: PaneContent::Terminal(session_id),
                manual_width: None,
                last_size: size,
                labels: scope.labels,
                last_active_at: crate::util::now_millis(),
                workspace_id: scope.workspace_id,
            },
        );
        let leaf = PaneNode::Leaf {
            pane_id,
            last_size: size,
        };
        self.pane_state.pane_trees.insert(pane_id, leaf);
        pane_id
    }

    pub(super) fn shell_of(&self, tab: &PaneEntry) -> ShellKind {
        let running = match tab.content {
            PaneContent::Terminal(sid) => self.session_state.find(sid),
            _ => None,
        };
        running
            .map(|entry| entry.shell.clone())
            .unwrap_or_else(|| self.configured_shell())
    }
}
