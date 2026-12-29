//! The right panel: its tabs and what the chosen one shows, over the notes.

use super::actions::RightPanelAction;
use super::data::RightPanelData;
use super::state::RightPanelState;
use super::{directory_tab, git_tab, markdown_tab, notes_section, size, tabs};
use crate::app::drag::DragState;
use crate::app::next_frame::NextFrame;
use crate::app::pane::RightTab;
use crate::app::ui::side_panel;
use crate::app::window_id;
use crate::file_search_worker::FileSearchWorker;
use crate::notes::NoteStore;
use crate::shortcuts::ShortcutRegistry;
use crate::theme;
use crate::workspace::{WindowId, WorkspaceStore};

/// The rest of the app the panel reads or changes while it is drawn.
pub(in crate::app) struct RightPanelParts<'a> {
    /// The window being drawn, for its widgets' ids.
    pub window: Option<&'a WindowId>,
    pub shortcuts: &'a ShortcutRegistry,
    pub workspaces: &'a WorkspaceStore,
    pub notes: &'a NoteStore,
    pub drag: &'a mut DragState,
    pub file_search: &'a FileSearchWorker,
    pub next_frame: &'a mut NextFrame,
    pub git: git_tab::GitSource<'a>,
}

impl RightPanelParts<'_> {
    pub(super) fn id(&self, base: &str) -> egui::Id {
        window_id(self.window, base)
    }
}

pub(in crate::app) fn show(
    ui: &mut egui::Ui,
    data: &RightPanelData,
    parts: &mut RightPanelParts<'_>,
    state: &mut RightPanelState,
) -> Vec<RightPanelAction> {
    let mut actions = Vec::new();
    let panel = egui::Panel::right(parts.id("right_panel"))
        // Beside the left panel, so `available_width` is the space the right
        // panel shares with the middle panes.
        .size_range(size::right_panel_width_range(ui.available_width()))
        .resizable(true)
        .frame(egui::Frame::NONE.inner_margin(egui::Margin::ZERO));
    let (mut open, mut width) = (state.view.shown, state.view.width);
    side_panel::show_snap_to_hide(ui, panel, &mut open, &mut width, |ui| {
        contents(ui, data, parts, state, &mut actions);
    });
    (state.view.shown, state.view.width) = (open, width);
    actions
}

fn contents(
    ui: &mut egui::Ui,
    data: &RightPanelData,
    parts: &mut RightPanelParts<'_>,
    state: &mut RightPanelState,
    actions: &mut Vec<RightPanelAction>,
) {
    let panel = ui.max_rect();
    let heights = notes_section::Heights::of(&state.view, panel.height());

    ui.allocate_rect(panel, egui::Sense::hover());

    // ── Top: directory / git / markdown tabs ─────────────────────
    let top = egui::Rect::from_min_size(panel.min, egui::vec2(panel.width(), heights.tabs));
    ui.scope_builder(egui::UiBuilder::new().max_rect(top), |ui| {
        tabs::show(ui, data, parts, actions);
        ui.separator();
        tab_content(ui, data, parts, state, actions);
    });

    let notes_top = notes_section::divider(ui, parts, &mut state.view, panel, heights);
    let notes = egui::Rect::from_min_size(
        egui::pos2(panel.left(), notes_top),
        egui::vec2(panel.width(), heights.notes),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(notes), |ui| {
        notes_section::show(ui, data, parts, &mut state.view, actions);
    });
}

fn tab_content(
    ui: &mut egui::Ui,
    data: &RightPanelData,
    parts: &mut RightPanelParts<'_>,
    state: &mut RightPanelState,
    actions: &mut Vec<RightPanelAction>,
) {
    let outer_w = ui.available_width();
    egui::ScrollArea::both()
        .id_salt(parts.id("right_content"))
        .show(ui, |ui| {
            let margin = theme::margin_xy(theme::SP_3, 0.0);
            egui::Frame::NONE.inner_margin(margin).show(ui, |ui| {
                let w = (outer_w - margin.sum().x).max(0.0);
                ui.set_min_width(0.0);
                ui.set_max_width(w);
                match &data.tab {
                    RightTab::Directory => directory_tab::show(ui, data, parts, state, actions),
                    RightTab::GitDiff => {
                        if let Some(place) = &data.git_place {
                            git_tab::show(ui, place, &parts.git, parts.drag, actions);
                        }
                    }
                    RightTab::Markdown(path) => {
                        markdown_tab::show(ui, path, &mut state.markdown_texts, actions);
                    }
                }
            });
        });
}
