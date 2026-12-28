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
    pub(super) git_dialogs: crate::app::git_dialogs::GitDialogs,

    pub(super) active_term_geo: Option<TerminalGeometry>,
    pub(super) active_term_ui_id: Option<egui::Id>,
    pub(super) was_focused: bool,
    pub(super) next_frame: super::next_frame::NextFrame,
    pub(super) widget_with_keyboard: Option<egui::Id>,
    pub(super) session_workspace_filter: Option<Option<u64>>,
    /// The window's own splits and their tabs.
    pub(super) splits: super::window_splits::WindowSplits,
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
    /// Per window: what it shows is what it starts.
    pub(super) not_started: crate::app::not_started::NotStartedTabs,
    /// Per window: with one for all, two windows with different titles would
    /// each find the other's here, send their own again in every frame, and
    /// with it ask for the next frame.
    pub(super) last_title_sent: Option<String>,
    /// Per window, as its own pointer holds the buttons.
    pub(super) mouse_reports: super::term_mouse::MouseReports,
    /// Per window, as its own terminal has the keyboard.
    pub(super) terminal_ime: super::term_ime::TerminalIme,
    /// Per window: the find bar of a terminal, and that of a file or note.
    pub(super) term_search: crate::search::SearchState,
    pub(super) text_search: crate::search::TextSearchState,
}

impl WindowView {
    /// A find bar or a dialog of this window's own is up.
    fn is_busy(&self) -> bool {
        self.term_search.active
            || self.text_search.active
            || self.workspace_dialog.is_some()
            || self.workspace_edit_dialog.is_some()
            || self.show_settings
            || self.show_shortcut_help
            || self.show_quick_switcher
            || self.git_dialogs.any_open()
    }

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
            git_dialogs: Default::default(),
            active_term_geo: None,
            active_term_ui_id: None,
            was_focused: true,
            next_frame: Default::default(),
            widget_with_keyboard: None,
            session_workspace_filter: None,
            splits: Default::default(),
            nav_order: Default::default(),
            nav_list_hovered: false,
            workspace_order: Default::default(),
            workspace_list_hovered: false,
            session_sort: Default::default(),
            workspace_sort: Default::default(),
            session_time_order: Default::default(),
            workspace_time_order: Default::default(),
            focus_history: Default::default(),
            not_started: Default::default(),
            last_title_sent: None,
            mouse_reports: Default::default(),
            terminal_ime: Default::default(),
            term_search: crate::search::SearchState::new(),
            text_search: crate::search::TextSearchState::new(),
        }
    }
}

/// A window to bring forward (`App::focus_asked_window`).
pub(super) struct PendingWindowFocus {
    /// `None` = the main window.
    pub(super) window: Option<WindowId>,
    /// The tab to focus there; `None` when the workspace has none yet.
    pub(super) pane_id: Option<u32>,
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
    /// Asked for on every frame, so it must stay what it was: egui asks the
    /// system for another size when it changes, against the user's resizing.
    pub(super) opened_with_size: [f32; 2],
    /// As it is now, to be saved.
    pub(super) inner_size: [f32; 2],
    pub(super) view: WindowView,
    /// Just opened, or saved before windows had splits of their own: it gets
    /// the tabs of its workspace (`App::settle_windows`).
    pub(super) wants_tabs: bool,
    /// Not drawn again, and gone once the frame is over ([`take_closing`]).
    pub(super) close_requested: bool,
}

/// Asks the window of workspace `ws_id`, if it has one, to close. It stays in
/// the list until the frame is over, also when it is the one being drawn:
/// a frame goes through the windows by their place in the list.
pub(super) fn ask_to_close(windows: &mut [ExtraWindow], ws_id: u64) {
    for window in windows.iter_mut().filter(|w| w.workspace_id == ws_id) {
        window.close_requested = true;
    }
}

/// Takes the windows asked to close out of the list, between two frames.
pub(super) fn take_closing(windows: &mut Vec<ExtraWindow>) -> Vec<ExtraWindow> {
    windows.extract_if(.., |w| w.close_requested).collect()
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

/// Whether a window other than the main one has a find bar or a dialog up,
/// which egui's memory must not be cleared under.
pub(super) fn any_window_is_busy(windows: &[ExtraWindow]) -> bool {
    windows.iter().any(|window| window.view.is_busy())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn windows_of(workspaces: &[u64]) -> Vec<ExtraWindow> {
        let window = |&workspace_id| ExtraWindow {
            id: WindowId(workspace_id),
            workspace_id,
            viewport_id: egui::ViewportId::from_hash_of(workspace_id),
            title: String::new(),
            opened_with_size: default_inner_size(),
            inner_size: default_inner_size(),
            view: WindowView::new_for_workspace(workspace_id),
            wants_tabs: false,
            close_requested: false,
        };
        workspaces.iter().map(window).collect()
    }

    fn workspaces(windows: &[ExtraWindow]) -> Vec<u64> {
        windows.iter().map(|w| w.workspace_id).collect()
    }

    #[test]
    fn a_window_asked_to_close_keeps_its_place_until_the_frame_is_over() {
        let mut windows = windows_of(&[1, 2, 3]);
        ask_to_close(&mut windows, 1);
        ask_to_close(&mut windows, 9);
        assert_eq!(workspaces(&windows), [1, 2, 3]);
        let asked: Vec<bool> = windows.iter().map(|w| w.close_requested).collect();
        assert_eq!(asked, [true, false, false]);

        assert_eq!(workspaces(&take_closing(&mut windows)), [1]);
        assert_eq!(workspaces(&windows), [2, 3]);
        assert!(take_closing(&mut windows).is_empty());
    }

    /// Find belonged to the app: its bar showed in every window, and the
    /// main window's tab took the scroll meant for another.
    #[test]
    fn each_window_has_its_own_find() {
        let view = WindowView::new_for_workspace(1);
        assert!(!view.term_search.active && !view.text_search.active);
    }

    /// What a window's view holds is only the window's while `swap_view`
    /// swaps it.
    #[test]
    fn every_field_of_a_windows_view_is_swapped() {
        let view = include_str!("multi_window.rs");
        let fields = view
            .split_once("struct WindowView {")
            .and_then(|(_, rest)| rest.split_once("\n}"))
            .expect("the struct")
            .0;
        let swap = include_str!("state.rs")
            .split_once("fn swap_view(")
            .and_then(|(_, rest)| rest.split_once("\n    }"))
            .expect("swap_view")
            .0;
        let names = fields
            .lines()
            .filter_map(|line| line.trim().strip_prefix("pub(super) "))
            .filter_map(|line| line.split_once(':'))
            .map(|(name, _)| name);
        for name in names {
            let used = [")", ",", "\n"].map(|end| format!("&mut view.{name}{end}"));
            assert!(
                used.iter().any(|u| swap.contains(u)),
                "{name} is not swapped"
            );
        }
    }

    /// The bug: the clear of egui's memory looked at the main window only.
    #[test]
    fn a_window_with_find_or_a_dialog_up_is_busy() {
        let busy = |change: fn(&mut WindowView)| {
            let mut windows = windows_of(&[1, 2]);
            change(&mut windows[1].view);
            any_window_is_busy(&windows)
        };
        assert!(!busy(|_| {}));
        assert!(busy(|view| view.term_search.active = true));
        assert!(busy(|view| view.text_search.active = true));
        assert!(busy(|view| view.show_settings = true));
        assert!(busy(|view| view.show_quick_switcher = true));
        assert!(busy(|view| {
            view.workspace_edit_dialog =
                Some(WorkspaceEditDialog::new(1, "a".to_owned(), [0, 0, 0]))
        }));
    }

    #[test]
    fn several_windows_close_after_one_frame() {
        let mut windows = windows_of(&[1, 2, 3]);
        ask_to_close(&mut windows, 3);
        ask_to_close(&mut windows, 1);
        assert_eq!(workspaces(&take_closing(&mut windows)), [1, 3]);
        assert_eq!(workspaces(&windows), [2]);
    }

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
