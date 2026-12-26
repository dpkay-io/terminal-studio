use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::renderer::terminal_pass::TerminalGeometry;
use crate::workspace::WindowId;

use super::pane::RightTab;
use super::workspace_ui::{WorkspaceDialog, WorkspaceEditDialog};

pub(super) struct WindowView {
    pub(super) active_group: Option<u64>,
    pub(super) active_pane_id: Option<u32>,
    pub(super) active_id: Option<u32>,
    pub(super) last_pane_per_group: HashMap<Option<u64>, u32>,
    pub(super) last_focused_sid: Option<u32>,

    pub(super) right_tab: RightTab,
    pub(super) shown_md_tabs: HashMap<Option<u64>, HashSet<PathBuf>>,

    pub(super) workspace_panel_ratio: f32,
    pub(super) workspace_panel_collapsed: bool,
    pub(super) notes_panel_ratio: f32,
    pub(super) notes_panel_collapsed: bool,
    pub(super) notes_panel_preview: bool,

    pub(super) left_panel_width: f32,
    pub(super) right_panel_width: f32,

    pub(super) show_left_panel: bool,
    pub(super) show_right_panel: bool,
    pub(super) show_settings: bool,
    pub(super) show_shortcut_help: bool,
    pub(super) show_quick_switcher: bool,
    pub(super) quick_switcher_query: String,
    pub(super) quick_switcher_selected_ws: Option<usize>,
    pub(super) quick_switcher_search_active: bool,

    pub(super) workspace_dialog: Option<WorkspaceDialog>,
    pub(super) workspace_edit_dialog: Option<WorkspaceEditDialog>,

    pub(super) active_term_geo: Option<TerminalGeometry>,
    pub(super) active_term_ui_id: Option<egui::Id>,
    pub(super) was_focused: bool,
    pub(super) next_frame: super::next_frame::NextFrame,
    pub(super) widget_with_keyboard: Option<egui::Id>,
    pub(super) session_workspace_filter: Option<Option<u64>>,
    pub(super) focused_group_id: Option<crate::editor_group::GroupId>,
    /// Per window: every viewport renders its own session list in the same
    /// frame, so a shared order would let the window without the pointer
    /// move rows the hovered window is trying to hold still.
    pub(super) nav_order: crate::app::ui::left_panel::nav_order::NavOrder,
    pub(super) nav_list_hovered: bool,
    /// Per window, like `nav_order`: the workspace list's row order.
    pub(super) workspace_order: crate::app::ui::left_panel::nav_order::NavOrder<u64>,
    pub(super) workspace_list_hovered: bool,
    /// Per window, like `nav_order`: how the lists are sorted.
    pub(super) session_sort: crate::app::ui::left_panel::list_sort::SessionSort,
    pub(super) workspace_sort: crate::app::ui::left_panel::list_sort::WorkspaceSort,
    pub(super) session_time_order: crate::app::ui::left_panel::nav_order::NavOrder,
    pub(super) workspace_time_order: crate::app::ui::left_panel::nav_order::NavOrder<u64>,
    /// Per window: Back walks the tabs focused in this window.
    pub(super) focus_history: crate::app::focus_history::FocusHistory,
    /// Per window: with one for all, two windows with different titles would
    /// each find the other's here, send their own again in every frame, and
    /// with it ask for the next frame.
    pub(super) last_title_sent: Option<String>,
    /// Per window: what it shows is what it starts.
    pub(super) not_started: crate::app::not_started::NotStartedTabs,
}

impl WindowView {
    pub(super) fn new_for_workspace(ws_id: u64) -> Self {
        WindowView {
            active_group: Some(ws_id),
            active_pane_id: None,
            active_id: None,
            last_pane_per_group: HashMap::new(),
            last_focused_sid: None,
            right_tab: RightTab::Directory,
            shown_md_tabs: HashMap::new(),
            workspace_panel_ratio: 0.35,
            workspace_panel_collapsed: false,
            notes_panel_ratio: 0.30,
            notes_panel_collapsed: false,
            notes_panel_preview: false,
            left_panel_width: crate::theme::LEFT_SIDEBAR_W,
            right_panel_width: crate::theme::RIGHT_SIDEBAR_W,
            show_left_panel: true,
            show_right_panel: true,
            show_settings: false,
            show_shortcut_help: false,
            show_quick_switcher: false,
            quick_switcher_query: String::new(),
            quick_switcher_selected_ws: None,
            quick_switcher_search_active: false,
            workspace_dialog: None,
            workspace_edit_dialog: None,
            active_term_geo: None,
            active_term_ui_id: None,
            was_focused: true,
            next_frame: Default::default(),
            widget_with_keyboard: None,
            session_workspace_filter: None,
            focused_group_id: None,
            nav_order: Default::default(),
            nav_list_hovered: false,
            workspace_order: Default::default(),
            workspace_list_hovered: false,
            session_sort: Default::default(),
            workspace_sort: Default::default(),
            session_time_order: Default::default(),
            workspace_time_order: Default::default(),
            focus_history: Default::default(),
            last_title_sent: None,
            not_started: Default::default(),
        }
    }
}

pub(super) struct PendingWindowFocus {
    pub(super) target_viewport_id: egui::ViewportId,
    /// `None` = main window, `Some(idx)` = extra window at that index.
    pub(super) target_window_idx: Option<usize>,
    pub(super) pane_id: u32,
    pub(super) group: Option<u64>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct SavedExtraWindow {
    pub(super) id: WindowId,
    pub(super) workspace_id: u64,
    #[serde(default = "default_inner_size")]
    pub(super) inner_size: [f32; 2],
    #[serde(default)]
    pub(super) workspace_panel_ratio: Option<f32>,
    #[serde(default)]
    pub(super) workspace_panel_collapsed: Option<bool>,
    #[serde(default)]
    pub(super) notes_panel_ratio: Option<f32>,
    #[serde(default)]
    pub(super) notes_panel_collapsed: Option<bool>,
    #[serde(default)]
    pub(super) notes_panel_preview: Option<bool>,
    #[serde(default)]
    pub(super) left_panel_width: Option<f32>,
    #[serde(default)]
    pub(super) right_panel_width: Option<f32>,
}

pub(super) fn default_inner_size() -> [f32; 2] {
    [1280.0, 800.0]
}

pub(super) struct ExtraWindow {
    pub(super) id: WindowId,
    pub(super) workspace_id: u64,
    pub(super) viewport_id: egui::ViewportId,
    pub(super) title: String,
    pub(super) inner_size: [f32; 2],
    pub(super) view: WindowView,
    pub(super) close_requested: bool,
}

/// Which file a save writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SaveKind {
    /// `session.json` (`App::save_session`).
    Session,
    /// `windows.json` (`App::save_windows`).
    Windows,
}

/// The saves waiting for an extra window's frame to end.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct PendingSaves {
    pub(super) session: bool,
    pub(super) windows: bool,
}

/// Saves asked for while an extra window's view is swapped into `App`
/// (`App::with_window_view`). `App`'s per-window fields hold that window's
/// view then, and the main window's sit in a local the save can't reach, so
/// saving at once would write one window's state as another's. They run
/// once the view is swapped back. A `Cell`, because the saves take `&self`.
#[derive(Debug, Default)]
pub(super) struct DeferredSaves(Cell<PendingSaves>);

impl DeferredSaves {
    /// Whether a save of `kind` may run now. Inside a window's frame it may
    /// not: it is remembered for [`Self::take`] instead.
    pub(super) fn may_save_now(&self, in_window_frame: bool, kind: SaveKind) -> bool {
        if !in_window_frame {
            return true;
        }
        let mut pending = self.0.get();
        match kind {
            SaveKind::Session => pending.session = true,
            SaveKind::Windows => pending.windows = true,
        }
        self.0.set(pending);
        false
    }

    /// The saves waiting, cleared.
    pub(super) fn take(&self) -> PendingSaves {
        self.0.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_outside_a_window_frame_runs_now() {
        let saves = DeferredSaves::default();
        assert!(saves.may_save_now(false, SaveKind::Session));
        assert_eq!(saves.take(), PendingSaves::default());
    }

    #[test]
    fn a_save_inside_a_window_frame_waits() {
        let saves = DeferredSaves::default();
        assert!(!saves.may_save_now(true, SaveKind::Session));
        assert_eq!(
            saves.take(),
            PendingSaves {
                session: true,
                windows: false
            }
        );
    }

    #[test]
    fn waiting_saves_are_kept_per_kind_and_taken_once() {
        let saves = DeferredSaves::default();
        assert!(!saves.may_save_now(true, SaveKind::Windows));
        assert!(!saves.may_save_now(true, SaveKind::Session));
        assert!(!saves.may_save_now(true, SaveKind::Session));
        assert_eq!(
            saves.take(),
            PendingSaves {
                session: true,
                windows: true
            }
        );
        assert_eq!(saves.take(), PendingSaves::default());
    }
}
