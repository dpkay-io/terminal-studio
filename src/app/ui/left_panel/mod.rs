mod context_menu;
pub(in crate::app) mod list_sort;
pub(in crate::app) mod nav_order;
pub(in crate::app) mod sections;
mod session_list;
pub(in crate::app) use session_list::SessionListBufs;
mod sort_menu;
pub(in crate::app) use session_list::BADGE_R;
mod workspace_section;
pub(in crate::app) use workspace_section::WorkspaceListBufs;

use super::super::App;
use crate::app::duplicate_tab::DuplicateOf;
use crate::app::pane::PaneContent;
use crate::editor_group::GroupId;
use crate::pty::foreground::ForegroundProcess;
use crate::pty::ShellKind;
use crate::theme;
use crate::ui_kit;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

/// How narrow or wide the left panel may be dragged (and a saved width is
/// clamped to on restore).
pub(in crate::app) const LEFT_PANEL_WIDTH_RANGE: RangeInclusive<f32> = 80.0..=400.0;

/// Shows the left panel while `*open`, `*width` wide, and returns the width
/// it was shown at (`None` while closed; dragged past its minimum it snaps
/// shut, `side_panel::show_snap_to_hide`). Widths are its OUTER width
/// (margins included), which is what egui's `default_width` takes: egui
/// falls back to it whenever it has no panel state of its own — at launch,
/// and after `App` clears egui's memory (every 30 minutes, and on a version
/// change). Keeping the inner width instead made the panel 12 px narrower
/// each time.
fn show_sessions_panel(
    root_ui: &mut egui::Ui,
    id: egui::Id,
    open: &mut bool,
    width: &mut f32,
    add_contents: impl FnOnce(&mut egui::Ui),
) -> Option<f32> {
    let panel = egui::Panel::left(id)
        .size_range(LEFT_PANEL_WIDTH_RANGE)
        .resizable(true)
        .frame(egui::Frame::NONE.inner_margin(theme::margin_xy(theme::SP_3, theme::SP_0)));
    super::side_panel::show_snap_to_hide(root_ui, panel, open, width, add_contents)
}

/// Deferred actions collected while rendering the session list section.
#[derive(Default)]
pub(in crate::app) struct SessionListActions {
    pub spawn_new_session: Option<ShellKind>,
    pub spawn_new_session_cwd: Option<(ShellKind, PathBuf)>,
    pub new_file: bool,
    /// The split `spawn_new_session` or `new_file` opens in (a split
    /// header's + or menu); None = the focused split.
    pub new_in_split: Option<GroupId>,
    pub duplicate: Option<DuplicateOf>,
    pub quit_pane_id: Option<u32>,
    pub clicked_sidebar_pane_id: Option<u32>,
    pub toggle_label: Option<(u32, u32)>,
    pub show_new_label_for_pane: Option<u32>,
    pub start_rename_pane_id: Option<u32>,
    pub copy_path_pane_id: Option<u32>,
    pub open_in_explorer_pane_id: Option<u32>,
    pub commit_rename: Option<(u32, String)>,
    /// Where `start_rename_pane_id`'s box opens.
    pub rename_site: RenameSite,
}

/// Where a rename's box opens: on the row (or copy of it) whose menu asked,
/// or on the tab in its tab bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum RenameSite {
    /// A session list row: `copy` of it (a row under two labels is drawn
    /// twice, `list_sort::Listed`).
    List {
        copy: usize,
    },
    TabBar,
}

impl Default for RenameSite {
    fn default() -> Self {
        Self::List { copy: 0 }
    }
}

/// Deferred actions collected while rendering the workspace section.
pub(in crate::app) struct WorkspaceSectionActions {
    pub open_workspace_id: Option<u64>,
    pub edit_workspace_id: Option<u64>,
    pub new_window_workspace_id: Option<u64>,
    /// Open this workspace in the current window, taking its tabs from the others.
    pub reclaim_workspace_id: Option<u64>,
    /// Close all sessions belonging to this workspace (with confirmation).
    pub close_all_workspace_id: Option<Option<u64>>,
}

impl App {
    pub(in crate::app) fn render_left_panel(&mut self, root_ui: &mut egui::Ui) {
        let ctx = &root_ui.ctx().clone();
        // ── Foreground process detection (background worker, 500 ms poll) ────
        // Update the worker's session list so it polls the right PIDs, then
        // read instantly from the shared cache — never blocks the UI thread.
        {
            let pids: Vec<(u32, u32, String)> = self
                .session_state
                .sessions
                .iter()
                .filter(|e| e.alive.load(Ordering::Relaxed))
                .map(|e| {
                    let cwd = e.session.read().cwd.to_string_lossy().to_string();
                    (e.id, e.shell_pid, cwd)
                })
                .collect();
            self.workers.foreground_worker.set_sessions(pids);
        }
        // The program in the terminal in front: what Duplicate would start.
        let front = self
            .pane_state
            .active_pane_id
            .and_then(|id| self.pane_state.find(id));
        let active_fg: Option<ForegroundProcess> = match front.map(|p| &p.content) {
            Some(PaneContent::Terminal(sid)) => self.workers.foreground_worker.get(*sid),
            _ => None,
        };

        // ── Left panel: sessions (top) + workspaces (bottom) ───────────────
        let mut sess_actions = SessionListActions {
            spawn_new_session: self.next_frame.spawn.take(),
            duplicate: self.next_frame.duplicate.take(),
            ..Default::default()
        };
        if let Some(ws_id) = self.next_frame.open_workspace.take() {
            self.navigate_to_workspace(ws_id);
        }
        let mut ws_actions = WorkspaceSectionActions {
            open_workspace_id: None,
            edit_workspace_id: None,
            new_window_workspace_id: None,
            reclaim_workspace_id: None,
            close_all_workspace_id: None,
        };

        {
            let panel_id = self.vp_id("sessions");
            let (mut open, mut width) = (self.show_left_panel, self.left_panel_width);
            show_sessions_panel(root_ui, panel_id, &mut open, &mut width, |ui| {
                let panel_rect = ui.max_rect();
                let panel_w = panel_rect.width();
                let total_h = panel_rect.height();

                const COLLAPSED_H: f32 = theme::HEADER_H;

                // ── Height allocation ──────────────────────────────────────
                let (sess_h, ws_h) = if self.workspace_panel_collapsed {
                    (total_h - COLLAPSED_H - theme::PANEL_DIV_H, COLLAPSED_H)
                } else {
                    let wh = (total_h * self.workspace_panel_ratio).max(60.0);
                    let sh = (total_h - wh - theme::PANEL_DIV_H).max(60.0);
                    (sh, wh)
                };

                // Claim the full panel rect so egui's layout system doesn't
                // re-use this space for anything else.
                ui.allocate_rect(panel_rect, egui::Sense::hover());

                // ── Sessions section ───────────────────────────────────────
                let sess_rect =
                    egui::Rect::from_min_size(panel_rect.min, egui::vec2(panel_w, sess_h));
                ui.scope_builder(egui::UiBuilder::new().max_rect(sess_rect), |ui| {
                    self.render_session_section(ctx, ui, &active_fg, &mut sess_actions);
                });

                // ── Draggable divider ──────────────────────────────────────
                let div_top = panel_rect.min.y + sess_h;
                let div_rect = egui::Rect::from_min_size(
                    egui::pos2(panel_rect.left(), div_top),
                    egui::vec2(panel_w, theme::PANEL_DIV_H),
                );
                let delta = ui_kit::drag_divider(
                    ui,
                    self.vp_id("ws_panel_divider"),
                    div_rect,
                    theme::active().border_subtle,
                    theme::active().border_focus,
                );
                if !self.workspace_panel_collapsed && delta != 0.0 {
                    let new_ws_h = (ws_h - delta).clamp(60.0, total_h - 60.0 - theme::PANEL_DIV_H);
                    self.workspace_panel_ratio = new_ws_h / total_h;
                }

                // ── Workspaces section ─────────────────────────────────────
                let ws_top = div_top + theme::PANEL_DIV_H;
                let ws_rect = egui::Rect::from_min_size(
                    egui::pos2(panel_rect.left(), ws_top),
                    egui::vec2(panel_w, ws_h),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(ws_rect), |ui| {
                    self.render_workspace_section(ui, ws_rect, &mut ws_actions);
                });
            });
            (self.show_left_panel, self.left_panel_width) = (open, width);
        } // end left panel

        // Workspace drag → NewWindow default target (overridden if pointer is
        // over the tab bar or pane area later in the render order).
        if self.drag_state.is_active()
            && matches!(
                &self.drag_state.payload,
                Some(crate::app::drag::DragPayload::Workspace(_))
            )
            && ctx.input(|i| i.pointer.hover_pos()).is_some()
        {
            self.drag_state.drop_target = Some(crate::app::drag::DropTarget::NewWindow);
        }

        // Drop an unconsumed scroll request. The row clears it when it draws,
        // but a target that is filtered out, sitting in a section with no
        // visible rows, or hidden behind the global-search view never gets the
        // chance — and a value left here would re-scroll on every later frame.
        // Must run before the deferred actions below, which can set a fresh one.
        // ponytail: the first window to render wins; a pane only visible in
        // another viewport loses its scroll. Key it per window if that bites.
        self.scroll_to_pane = None;

        // ── Process deferred actions ──────────────────────────────────────────
        self.process_left_panel_actions(ctx, sess_actions, ws_actions);
    }
}

#[cfg(test)]
mod width_tests {
    use super::*;

    fn frame(ctx: &egui::Context, width: f32) -> f32 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1200.0, 800.0),
            )),
            ..Default::default()
        };
        let (mut open, mut width) = (true, width);
        let _ = crate::egui_test_frames::run_ui(ctx, input, |ui| {
            show_sessions_panel(
                ui,
                egui::Id::unique("sessions"),
                &mut open,
                &mut width,
                |ui| {
                    // Like the real panel: its sections fill the whole panel.
                    ui.allocate_rect(ui.max_rect(), egui::Sense::hover());
                },
            );
        });
        width
    }

    #[test]
    fn width_survives_egui_forgetting_the_panel() {
        let ctx = egui::Context::default();
        let first = frame(&ctx, 168.0);
        assert_eq!(first, 168.0);
        // What App's periodic egui memory trim and version reset do.
        ctx.memory_mut(|mem| mem.data.clear());
        let after_clear = frame(&ctx, first);
        assert_eq!(
            after_clear, first,
            "the panel must not shrink by its margins"
        );
        // And again, so a drift could not hide in one step.
        ctx.memory_mut(|mem| mem.data.clear());
        assert_eq!(frame(&ctx, after_clear), first);
    }

    #[test]
    fn width_kept_while_egui_remembers_the_panel() {
        let ctx = egui::Context::default();
        let first = frame(&ctx, 200.0);
        assert_eq!(frame(&ctx, first), 200.0);
    }
}
