use super::super::super::open_paths::PathPick;
use super::super::super::pane::PaneContent;
use super::super::super::unsplit::{Unsplit, UNSPLIT_ALL_LABEL, UNSPLIT_LABEL};
use super::super::super::{App, CloseAllTarget};
use super::list_sort::{
    self, GroupHeader, RowDrop, SectionName, SortInput, SortSource, SortedRows,
};
use super::sort_menu;
use super::{sections, RenameSite, SessionListActions};
use crate::app::ui::search_bar::{search_bar, search_bar_persistent};
use crate::editor_group::GroupId;
use crate::pty::foreground::ForegroundProcess;
use crate::shortcuts::AppAction;
use crate::theme;
use crate::ui_kit;
use crate::ui_kit::TextEditFontHint as _;
use fuzzy_matcher::FuzzyMatcher;
use std::collections::HashMap;

/// Shown in an emptied rename box: leaving it empty brings back the name the
/// shell or program sets. Short, so it fits the narrowest sidebar.
const RENAME_HINT: &str = "Automatic name";
/// Row text for a restored session with neither a name nor a folder.
const RESTORED_ROW_LABEL: &str = "(restored)";

/// Radius of the completed-process dot. Bounded by the gutter between the
/// left-edge markers and the title text — see the placement comment in
/// `render_session_row`.
pub(in crate::app) const BADGE_R: f32 = 2.5;

/// Display data for one session-list row, computed once per row per frame.
///
/// The label computation takes a read lock on the terminal session, so it must
/// not be repeated for filtering and again for drawing.
struct RowLabel {
    label: String,
    ws_color: Option<[u8; 3]>,
    dimmed: bool,
    pane_ws: Option<u64>,
}

/// What the session list reuses from frame to frame (`App.session_list_bufs`),
/// so sorting and grouping its rows builds no lists or maps once these have
/// grown. The text each row shows is still built per frame.
#[derive(Default)]
pub(in crate::app) struct SessionListBufs {
    /// The rows the filters let through, in the list's own order: (pane
    /// index, what the row shows).
    visible: Vec<(usize, RowLabel)>,
    /// Pane index by pane id.
    pane_index: HashMap<u32, usize>,
    /// The tab each split shows (`PaneState::shown_pane_ids_into`).
    shown: Vec<u32>,
    /// The split sections' names (`sections::section_labels_into`).
    section_names: Vec<(GroupId, SectionName)>,
    sorted: SortedRows,
    /// A heading's text, copied out of what the sort reads so the heading can
    /// be drawn while the app is borrowed mutably.
    heading: String,
}

/// The rows the filters let through, as the sorts read them: in place, so
/// sorting copies no names or labels.
struct ListRows<'a> {
    visible: &'a [(usize, RowLabel)],
    panes: &'a [crate::app::pane::PaneEntry],
    /// Pane id → its split section (`PaneState::pane_sections_into`).
    sections: &'a HashMap<u32, GroupId>,
    layout: &'a crate::editor_group::GroupNode,
    groups: &'a HashMap<GroupId, crate::editor_group::EditorGroup>,
    workspaces: &'a crate::workspace::WorkspaceStore,
    labels: &'a crate::app::labels::LabelRegistry,
}

impl SortSource for ListRows<'_> {
    fn len(&self) -> usize {
        self.visible.len()
    }
    fn id(&self, row: usize) -> u32 {
        self.panes[self.visible[row].0].id
    }
    fn name(&self, row: usize) -> &str {
        &self.visible[row].1.label
    }
    fn workspace(&self, row: usize) -> Option<u64> {
        self.visible[row]
            .1
            .pane_ws
            .filter(|&ws| self.workspaces.find(ws).is_some())
    }
    fn workspace_name(&self, workspace: u64) -> &str {
        self.workspaces
            .find(workspace)
            .map_or(list_sort::OTHER, |w| w.name.as_str())
    }
    fn labels(&self, row: usize) -> &[u32] {
        &self.panes[self.visible[row].0].labels
    }
    fn label_name(&self, label: u32) -> &str {
        self.labels.get(label).map_or("", |l| l.name.as_str())
    }
    fn split(&self, row: usize) -> Option<GroupId> {
        self.sections.get(&self.id(row)).copied()
    }
    fn for_each_split(&self, visit: &mut dyn FnMut(&[u32])) {
        self.layout.for_each_group_id(&mut |gid| {
            if let Some(group) = self.groups.get(&gid) {
                visit(&group.pane_ids);
            }
        });
    }
    fn for_each_label(&self, visit: &mut dyn FnMut(u32)) {
        for label in self.labels.all() {
            visit(label.id);
        }
    }
}

/// Which copy of a row this is, and whether its rename box is up there.
#[derive(Clone, Copy)]
struct RowCopy {
    copy: usize,
    renaming: bool,
}
/// Thickness of the line showing where a dragged row will land.
const NAV_DROP_LINE_W: f32 = 2.0;
const NEW_MENU_LABEL: &str = "+ New \u{25be}";
const OPEN_FOLDER_MENU_LABEL: &str = "Open Folder\u{2026}";
const OPEN_FOLDER_MENU_TOOLTIP: &str = "Pick one or more folders; each opens in its own terminal";
const OPEN_FILE_MENU_LABEL: &str = "Open File\u{2026}";
const OPEN_FILE_MENU_TOOLTIP: &str = "Pick one or more files to open in the editor";
/// No "…": it asks nothing, the empty buffer opens at once (Save asks for
/// its name).
const NEW_FILE_MENU_LABEL: &str = "New File";
const NEW_FILE_MENU_TOOLTIP: &str = "An empty Untitled file; saving asks where to keep it";
/// The + at the end of a split's header: a new terminal in that split.
const NEW_IN_SPLIT_ICON: &str = "+";

/// The split header +'s hover text, naming the split.
fn new_in_split_tooltip(split: &str) -> String {
    format!("New terminal in {split}\nRight-click the header for other shells or a new file")
}
/// Holds Duplicate and Close All when the sidebar is too narrow for them.
const HEADER_MORE_LABEL: &str = "\u{22ef}";
const HEADER_MORE_TOOLTIP: &str = "More session actions";

fn session_header_title(count: usize) -> String {
    format!("Sessions ({count})")
}

/// Width of a header text at the header's font, plus the gap after it.
fn header_text_width(ui: &egui::Ui, text: &str) -> f32 {
    let font = egui::FontId::proportional(theme::FONT_UI_MD);
    let w = ui.fonts_mut(|f| {
        f.layout_no_wrap(text.to_string(), font, egui::Color32::PLACEHOLDER)
            .size()
            .x
    });
    w + ui.spacing().item_spacing.x
}

/// Width a header button with this label takes, gap included.
fn header_button_width(ui: &egui::Ui, label: &str) -> f32 {
    header_text_width(ui, label) + ui.spacing().button_padding.x * 2.0
}

/// A session-header action that gives way to the title when space runs out.
enum HeaderExtra {
    CloseAll {
        target: CloseAllTarget,
        filtered: bool,
    },
    Duplicate {
        program: String,
    },
}

impl HeaderExtra {
    fn label(&self) -> &'static str {
        match self {
            Self::CloseAll { filtered: true, .. } => "Close Shown",
            Self::CloseAll {
                filtered: false, ..
            } => "Close All",
            Self::Duplicate { .. } => "Duplicate",
        }
    }

    fn tooltip(&self, app: &App) -> String {
        match self {
            Self::CloseAll { .. } => "Close all visible sessions".to_string(),
            Self::Duplicate { program } => app.shortcut_tooltip(
                &format!("Duplicate: {program}"),
                AppAction::DuplicateSession,
            ),
        }
    }
}

impl App {
    /// The header actions that apply now, in the order they are drawn from
    /// the right: Close All needs more than one tab, Duplicate a program to
    /// duplicate.
    fn session_header_extras(&self, active_fg: &Option<ForegroundProcess>) -> Vec<HeaderExtra> {
        let mut extras = Vec::new();
        let (target, visible_count) = if let Some(ws_filter) = self.session_workspace_filter {
            let cnt = self
                .pane_state
                .panes
                .iter()
                .filter(|p| {
                    Self::pane_group(&self.session_state.sessions, &self.workspace_store, p)
                        == ws_filter
                })
                .count();
            (CloseAllTarget::Group(ws_filter), cnt)
        } else {
            (CloseAllTarget::All, self.pane_state.panes.len())
        };
        if visible_count > 1 {
            extras.push(HeaderExtra::CloseAll {
                target,
                filtered: self.session_workspace_filter.is_some(),
            });
        }
        if let Some(fp) = active_fg {
            extras.push(HeaderExtra::Duplicate {
                program: fp.name.clone(),
            });
        }
        extras
    }

    fn run_session_header_extra(&mut self, extra: &HeaderExtra, actions: &mut SessionListActions) {
        match extra {
            HeaderExtra::CloseAll { target, .. } => self.request_close_all(*target),
            HeaderExtra::Duplicate { .. } => actions.duplicate_session = true,
        }
    }

    /// Render the sessions section: header with "+ New" menu, search bars,
    /// workspace filter dropdown, and either global search results or the
    /// normal session list.
    pub(in crate::app) fn render_session_section(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        active_fg: &Option<ForegroundProcess>,
        actions: &mut SessionListActions,
    ) {
        // ── Header row ───────────────────────────────────────────────
        self.render_session_header(ui, active_fg, actions);
        ui.separator();

        // ── Session search bar (always visible) ─────────────────────
        if !self.show_global_search {
            let focus = self.session_search_active;
            let search_id = self.vp_id("session_search_input");
            let sb = search_bar_persistent(
                ui,
                &mut self.session_search_query,
                "\u{1f50d}",
                "Filter sessions\u{2026}",
                search_id,
                focus,
            );
            if focus {
                self.session_search_active = false;
            }
            if sb.escaped {
                self.session_search_query.clear();
            }
            ui.add_space(theme::SP_1);
        }

        // ── Global search bar (search across all sessions) ──────────
        if self.show_global_search {
            let search_id = self.vp_id("global_search_input");
            let sb = search_bar(
                ui,
                &mut self.global_search_query,
                "\u{1f50d}",
                "Search in all sessions\u{2026}",
                search_id,
            );
            if sb.response.changed() {
                self.global_search_debouncer
                    .update(&self.global_search_query);
                self.global_search_selected = 0;
            }
            if sb.escaped {
                self.show_global_search = false;
                self.global_search_query.clear();
                self.global_search_debouncer.reset();
                self.global_search_selected = 0;
                self.workers.search_worker.cancel();
            }

            // Status line
            {
                let results = self.workers.search_worker.results();
                let status = if results.query.is_empty() {
                    String::new()
                } else if !results.completed {
                    "Searching\u{2026}".to_string()
                } else {
                    let n = results.matches.len();
                    if n == 0 {
                        "No matches".to_string()
                    } else {
                        format!("{} match{}", n, if n == 1 { "" } else { "es" })
                    }
                };
                if !status.is_empty() {
                    ui.label(
                        egui::RichText::new(&status)
                            .size(theme::FONT_UI_SM)
                            .color(theme::active().subtext0),
                    );
                }
            }
            ui.add_space(theme::SP_1);
        }

        let session_filter = self.session_search_query.clone();

        // ── Filter dropdowns ─────────────────────────────────────────
        let show_label_filter = self.pane_state.panes.iter().any(|p| !p.labels.is_empty())
            || self.session_label_filter.is_some();
        let filters_w = ui.available_width();
        if show_label_filter {
            let gap = theme::SP_2;
            let half_w = (filters_w - gap) / 2.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                self.render_workspace_filter_dropdown(ui, half_w);
                self.render_label_filter_dropdown(ui, half_w);
            });
        } else {
            self.render_workspace_filter_dropdown(ui, filters_w);
        }
        ui.add_space(theme::SP_1);

        // ── Session content (global search results or normal list) ───
        if self.show_global_search {
            self.render_global_search_results(ctx, ui, actions);
        } else {
            self.render_normal_session_list(ui, &session_filter, actions);
        }

        // ── New custom label dialog ──────────────────────────────
        if let Some(target_pane_id) = self.show_new_label_dialog {
            // Use egui::Id-keyed booleans to communicate button results out of the closure.
            let create_id = egui::Id::unique("new_label_dialog_create");
            let cancel_id = egui::Id::unique("new_label_dialog_cancel");

            egui::Window::new("New Label")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Name:");
                        ui.text_edit_singleline(&mut self.new_label_name);
                    });
                    ui.add_space(theme::SP_2);
                    ui.label("Icon:");
                    ui.horizontal_wrapped(|ui| {
                        for (i, &icon) in crate::app::labels::CUSTOM_ICON_PALETTE.iter().enumerate()
                        {
                            let is_selected = self.new_label_icon_idx == i;
                            let btn = ui.selectable_label(
                                is_selected,
                                egui::RichText::new(icon).size(theme::FONT_HEADING_2),
                            );
                            if btn.clicked() {
                                self.new_label_icon_idx = i;
                            }
                        }
                    });
                    ui.add_space(theme::SP_3);
                    ui.horizontal(|ui| {
                        let can_create = !ui
                            .data(|d| d.get_temp::<String>(create_id))
                            .as_deref()
                            .unwrap_or("")
                            .is_empty();
                        let _ = can_create;
                        if ui.button("Create").clicked() && !self.new_label_name.trim().is_empty() {
                            ui.data_mut(|d| d.insert_temp(create_id, true));
                        }
                        if ui.button("Cancel").clicked() {
                            ui.data_mut(|d| d.insert_temp(cancel_id, true));
                        }
                    });
                });

            let created = ctx
                .data_mut(|d| d.remove_temp::<bool>(create_id))
                .unwrap_or(false);
            let cancelled = ctx
                .data_mut(|d| d.remove_temp::<bool>(cancel_id))
                .unwrap_or(false);

            if created {
                let name = self.new_label_name.trim().to_string();
                let icon = crate::app::labels::CUSTOM_ICON_PALETTE
                    .get(self.new_label_icon_idx)
                    .unwrap_or(&"\u{25CF}")
                    .to_string();
                let id = self
                    .label_registry
                    .add_custom(name, icon, theme::active().accent);
                self.label_registry.save();
                if let Some(pane) = self
                    .pane_state
                    .panes
                    .iter_mut()
                    .find(|p| p.id == target_pane_id)
                {
                    pane.labels.push(id);
                }
                self.save_session();
                self.show_new_label_dialog = None;
                self.new_label_name.clear();
                self.new_label_icon_idx = 0;
            } else if cancelled {
                self.show_new_label_dialog = None;
                self.new_label_name.clear();
                self.new_label_icon_idx = 0;
            }
        }
    }

    /// Render the session header row with "+ New", "Close All", and "Duplicate" buttons.
    fn render_session_header(
        &mut self,
        ui: &mut egui::Ui,
        active_fg: &Option<ForegroundProcess>,
        actions: &mut SessionListActions,
    ) {
        // Buttons are laid out first (right to left) so the title only gets the
        // width that is left and truncates with an ellipsis instead of being
        // drawn underneath them in a narrow sidebar.
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), theme::HEADER_H),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                {
                    ui.menu_button(
                        egui::RichText::new(NEW_MENU_LABEL).size(theme::FONT_UI_MD),
                        |ui| {
                            self.new_tab_menu_items(ui, actions);
                            ui.separator();
                            if ui
                                .button(OPEN_FILE_MENU_LABEL)
                                .on_hover_text(OPEN_FILE_MENU_TOOLTIP)
                                .clicked()
                            {
                                let start_in = self.active_pane_cwd();
                                self.pick_paths_async(PathPick::Files { start_in }, ui.ctx());
                                ui.close();
                            }
                            if ui
                                .button(OPEN_FOLDER_MENU_LABEL)
                                .on_hover_text(OPEN_FOLDER_MENU_TOOLTIP)
                                .clicked()
                            {
                                self.pick_paths_async(PathPick::Folders, ui.ctx());
                                ui.close();
                            }
                        },
                    )
                    .response
                    .on_hover_text("New terminal");
                    let extras = self.session_header_extras(active_fg);
                    let title_text = session_header_title(self.pane_state.panes.len());
                    // Side by side only while the title still fits whole next
                    // to them; otherwise they move into a "more" menu, so a
                    // narrow sidebar never squeezes the title down to "…".
                    let inline = header_button_width(ui, NEW_MENU_LABEL)
                        + header_button_width(ui, sort_menu::SORT_ICON)
                        + extras
                            .iter()
                            .map(|e| header_button_width(ui, e.label()))
                            .sum::<f32>()
                        + header_text_width(ui, &title_text)
                        <= ui.max_rect().width();
                    if inline {
                        for extra in &extras {
                            let resp = ui
                                .button(egui::RichText::new(extra.label()).size(theme::FONT_UI_MD))
                                .on_hover_text(extra.tooltip(self));
                            if resp.clicked() {
                                self.run_session_header_extra(extra, actions);
                            }
                        }
                    } else if !extras.is_empty() {
                        ui.menu_button(
                            egui::RichText::new(HEADER_MORE_LABEL).size(theme::FONT_UI_MD),
                            |ui| {
                                for extra in &extras {
                                    let resp =
                                        ui.button(extra.label()).on_hover_text(extra.tooltip(self));
                                    if resp.clicked() {
                                        self.run_session_header_extra(extra, actions);
                                        ui.close();
                                    }
                                }
                            },
                        )
                        .response
                        .on_hover_text(HEADER_MORE_TOOLTIP);
                    }
                    // Before Duplicate (this row is laid out right to left).
                    // Always in the header: the title truncates first.
                    if sort_menu::sort_menu_button(
                        ui,
                        &mut self.session_sort,
                        &list_sort::SessionSort::ALL,
                        list_sort::SessionSort::label,
                    ) {
                        self.save_session();
                    }
                }
                let title_text = session_header_title(self.pane_state.panes.len());
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(title_text)
                                .strong()
                                .size(theme::FONT_UI_MD),
                        )
                        .truncate(),
                    );
                });
            },
        );
    }

    /// The menu entries that open a new tab: every shell (the configured
    /// one first, with its shortcut), then New File. Shared by the "+ New"
    /// menu and each split header's menu, which also sets the split they
    /// open in. Closes the menu and returns true once one is picked.
    fn new_tab_menu_items(&self, ui: &mut egui::Ui, actions: &mut SessionListActions) -> bool {
        let default_shell = self.configured_shell();
        // The registry is the single source of a chord; an unbound action
        // shows no key, like the other shells.
        let with_chord = |label: &str, action: crate::shortcuts::AppAction| match self
            .shortcut_registry
            .find_shortcut(action)
        {
            Some(s) => format!("{label}    {}", s.label()),
            None => label.to_string(),
        };
        let mut picked = false;
        let default_label = with_chord(
            default_shell.display_name(),
            crate::shortcuts::AppAction::NewTerminalTab,
        );
        if ui.button(default_label).clicked() {
            actions.spawn_new_session = Some(default_shell.clone());
            picked = true;
        }
        let mut others = self
            .available_shells
            .iter()
            .filter(|s| **s != default_shell)
            .peekable();
        if others.peek().is_some() {
            ui.separator();
            for shell in others {
                if ui.button(shell.display_name()).clicked() {
                    actions.spawn_new_session = Some(shell.clone());
                    picked = true;
                }
            }
        }
        ui.separator();
        let new_file_label = with_chord(NEW_FILE_MENU_LABEL, crate::shortcuts::AppAction::NewFile);
        if ui
            .button(new_file_label)
            .on_hover_text(NEW_FILE_MENU_TOOLTIP)
            .clicked()
        {
            actions.new_file = true;
            picked = true;
        }
        if picked {
            ui.close();
        }
        picked
    }

    /// Render the workspace filter dropdown at the top of the session list.
    fn render_workspace_filter_dropdown(&mut self, ui: &mut egui::Ui, width: f32) {
        let ws_names: Vec<(Option<Option<u64>>, String)> = {
            let mut items: Vec<(Option<Option<u64>>, String)> =
                vec![(None, "All Workspaces".to_string())];
            for w in &self.workspace_store.workspaces {
                items.push((Some(Some(w.id)), w.name.clone()));
            }
            items.push((Some(None), list_sort::OTHER.to_string()));
            items
        };
        let selected_label = match self.session_workspace_filter {
            None => "All Workspaces".to_string(),
            Some(None) => list_sort::OTHER.to_string(),
            Some(Some(id)) => self
                .workspace_store
                .workspaces
                .iter()
                .find(|w| w.id == id)
                .map(|w| w.name.clone())
                .unwrap_or_else(|| {
                    self.session_workspace_filter = None;
                    "All Workspaces".to_string()
                }),
        };

        let t = theme::active();
        let full_w = width;
        let popup_id = self.vp_id("ws_filter_popup");
        let is_open = egui::Popup::is_id_open(ui.ctx(), popup_id);

        let (rect, resp) = ui.allocate_exact_size(
            egui::vec2(full_w, theme::SEARCH_BAR_H),
            egui::Sense::click(),
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        let border_color = if is_open {
            t.border_focus
        } else {
            t.border_subtle
        };
        ui.painter().rect_filled(rect, theme::R_SM, t.bg_input);
        ui.painter().rect_stroke(
            rect,
            theme::R_SM,
            egui::Stroke::new(theme::STROKE_THIN, border_color),
            egui::StrokeKind::Middle,
        );

        let inner = rect.shrink2(egui::vec2(theme::SP_3, theme::SP_0));
        let chevron = if is_open { "\u{25b4}" } else { "\u{25be}" };
        let chevron_galley = ui.fonts_mut(|f| {
            f.layout_no_wrap(
                chevron.to_string(),
                egui::FontId::proportional(theme::FONT_UI_SM),
                t.fg_muted,
            )
        });
        let chevron_w = chevron_galley.size().x;
        let chevron_x = inner.right() - chevron_w;
        let chevron_y = inner.center().y - chevron_galley.size().y / 2.0;
        ui.painter()
            .galley(egui::pos2(chevron_x, chevron_y), chevron_galley, t.fg_muted);

        let text_clip =
            egui::Rect::from_min_max(inner.min, egui::pos2(chevron_x - theme::SP_2, inner.max.y));
        let text_galley = ui.fonts_mut(|f| {
            f.layout_no_wrap(
                selected_label,
                egui::FontId::proportional(theme::FONT_UI_MD),
                t.text,
            )
        });
        let text_y = inner.center().y - text_galley.size().y / 2.0;
        ui.painter().with_clip_rect(text_clip).galley(
            egui::pos2(inner.left(), text_y),
            text_galley,
            t.text,
        );

        show_filter_dropdown(&resp, popup_id, full_w, |ui| {
            for (val, name) in &ws_names {
                let is_selected = self.session_workspace_filter == *val;
                if ui.selectable_label(is_selected, name).clicked() {
                    self.session_workspace_filter = *val;
                }
            }
        });
        self.ensure_active_pane_visible();
    }

    fn render_label_filter_dropdown(&mut self, ui: &mut egui::Ui, width: f32) {
        let assigned: std::collections::HashSet<u32> = self
            .pane_state
            .panes
            .iter()
            .flat_map(|p| p.labels.iter().copied())
            .collect();

        let selected_label_text = match self.session_label_filter {
            None => "All Labels".to_string(),
            Some(id) => self
                .label_registry
                .get(id)
                .map(|l| format!("{} {}", l.icon, l.name))
                .unwrap_or_else(|| {
                    self.session_label_filter = None;
                    "All Labels".to_string()
                }),
        };

        let t = theme::active();
        let full_w = width;
        let popup_id = self.vp_id("label_filter_popup");
        let is_open = egui::Popup::is_id_open(ui.ctx(), popup_id);

        let (rect, resp) = ui.allocate_exact_size(
            egui::vec2(full_w, theme::SEARCH_BAR_H),
            egui::Sense::click(),
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        let border_color = if is_open {
            t.border_focus
        } else {
            t.border_subtle
        };
        ui.painter().rect_filled(rect, theme::R_SM, t.bg_input);
        ui.painter().rect_stroke(
            rect,
            theme::R_SM,
            egui::Stroke::new(theme::STROKE_THIN, border_color),
            egui::StrokeKind::Middle,
        );

        let inner = rect.shrink2(egui::vec2(theme::SP_3, theme::SP_0));
        let chevron = if is_open { "\u{25b4}" } else { "\u{25be}" };
        let chevron_galley = ui.fonts_mut(|f| {
            f.layout_no_wrap(
                chevron.to_string(),
                egui::FontId::proportional(theme::FONT_UI_SM),
                t.fg_muted,
            )
        });
        let chevron_w = chevron_galley.size().x;
        let chevron_x = inner.right() - chevron_w;
        let chevron_y = inner.center().y - chevron_galley.size().y / 2.0;
        ui.painter()
            .galley(egui::pos2(chevron_x, chevron_y), chevron_galley, t.fg_muted);

        let text_clip =
            egui::Rect::from_min_max(inner.min, egui::pos2(chevron_x - theme::SP_2, inner.max.y));
        let text_galley = ui.fonts_mut(|f| {
            f.layout_no_wrap(
                selected_label_text,
                egui::FontId::proportional(theme::FONT_UI_MD),
                t.text,
            )
        });
        let text_y = inner.center().y - text_galley.size().y / 2.0;
        ui.painter().with_clip_rect(text_clip).galley(
            egui::pos2(inner.left(), text_y),
            text_galley,
            t.text,
        );

        show_filter_dropdown(&resp, popup_id, full_w, |ui| {
            let is_all = self.session_label_filter.is_none();
            if ui.selectable_label(is_all, "All Labels").clicked() {
                self.session_label_filter = None;
            }
            let popup_bg = t.base_rgb;
            for ldef in self.label_registry.all() {
                if !assigned.contains(&ldef.id) {
                    continue;
                }
                let is_selected = self.session_label_filter == Some(ldef.id);
                let color = theme::ensure_readable(
                    [ldef.color().r(), ldef.color().g(), ldef.color().b()],
                    popup_bg,
                );
                let text = format!("{} {}", ldef.icon, ldef.name);
                if ui
                    .selectable_label(is_selected, egui::RichText::new(text).color(color))
                    .clicked()
                {
                    self.session_label_filter = Some(ldef.id);
                }
            }
        });
        self.ensure_active_pane_visible();
    }

    /// Render the global search results list with keyboard navigation.
    fn render_global_search_results(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        actions: &mut SessionListActions,
    ) {
        let results = self.workers.search_worker.results();
        let matches = results.matches.clone();
        drop(results);

        // Arrow key nav + Enter
        if !matches.is_empty() {
            let (up, down, enter) = ctx.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                )
            });
            if up && self.global_search_selected > 0 {
                self.global_search_selected -= 1;
            }
            if down && self.global_search_selected + 1 < matches.len() {
                self.global_search_selected += 1;
            }
            if enter {
                let sel = self.global_search_selected.min(matches.len() - 1);
                let m = &matches[sel];
                actions.clicked_sidebar_pane_id = self.pane_state.terminal_pane_of(m.session_id);
                self.show_global_search = false;
                self.global_search_query.clear();
                self.global_search_debouncer.reset();
                self.global_search_selected = 0;
                self.workers.search_worker.cancel();
            }
        }

        egui::ScrollArea::vertical()
            .id_salt(self.vp_id("global_search_scroll"))
            .show(ui, |ui| {
                let t = theme::active();
                let mut current_session: Option<u32> = None;
                for (i, m) in matches.iter().enumerate() {
                    if current_session != Some(m.session_id) {
                        current_session = Some(m.session_id);
                        if i > 0 {
                            ui.add_space(theme::SP_2);
                        }
                        ui.label(
                            egui::RichText::new(&m.session_title)
                                .size(theme::FONT_UI_SM)
                                .strong()
                                .color(t.blue),
                        );
                        ui.add_space(theme::SP_1);
                    }

                    let selected = i == self.global_search_selected;
                    let bg = if selected {
                        t.bg_row_active
                    } else {
                        egui::Color32::TRANSPARENT
                    };

                    let (resp, painter) = ui.allocate_painter(
                        egui::vec2(ui.available_width(), 20.0),
                        egui::Sense::click(),
                    );
                    let row_rect = resp.rect;
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }

                    if selected || resp.hovered() {
                        let hover_bg = if selected { bg } else { t.bg_row_hover };
                        painter.rect_filled(row_rect, theme::R_SM, hover_bg);
                    }

                    let text = &m.line_text;
                    let max_chars = ((row_rect.width() / 7.0) as usize).max(20);
                    let display = if text.chars().count() > max_chars {
                        let byte_end = text
                            .char_indices()
                            .nth(max_chars)
                            .map(|(i, _)| i)
                            .unwrap_or(text.len());
                        format!("{}\u{2026}", &text[..byte_end])
                    } else {
                        text.clone()
                    };
                    painter.with_clip_rect(row_rect).text(
                        egui::pos2(row_rect.min.x + 4.0, row_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        &display,
                        egui::FontId::monospace(theme::FONT_UI_SM),
                        if selected { t.text } else { t.subtext0 },
                    );

                    if resp.clicked() {
                        actions.clicked_sidebar_pane_id =
                            self.pane_state.terminal_pane_of(m.session_id);
                        self.show_global_search = false;
                        self.global_search_query.clear();
                        self.global_search_debouncer.reset();
                        self.global_search_selected = 0;
                        self.workers.search_worker.cancel();
                    }
                }
            });
    }

    /// Render the normal (non-search) session list.
    fn render_normal_session_list(
        &mut self,
        ui: &mut egui::Ui,
        session_filter: &str,
        actions: &mut SessionListActions,
    ) {
        let outer_w = ui.available_width();
        ui.spacing_mut().scroll.bar_width = 0.0;
        ui.spacing_mut().scroll.floating_allocated_width = 0.0;
        ui.spacing_mut().scroll.floating_width = 0.0;
        // Visible viewport of the list, measured on the OUTER ui: the scroll
        // area fills the remaining panel space, whereas the inner ui's
        // `max_rect` is the virtual content area and can extend far past what
        // is on screen. `rect_contains_pointer` also honours the clip rect and
        // any layer painted on top, so an open menu does not count as "inside".
        let list_rect = ui.available_rect_before_wrap();
        let pointer_inside = ui.rect_contains_pointer(list_rect);
        egui::ScrollArea::vertical()
            .id_salt(self.vp_id("sessions_scroll"))
            .show(ui, |ui| {
                let outer_w = outer_w.max(0.0);
                ui.set_min_width(outer_w);
                ui.set_max_width(outer_w);
                // Refreshed at the start of the frame; held on the next one
                // while the pointer is over the list.
                self.nav_list_hovered = pointer_inside;
                if !pointer_inside && self.nav_order.held() {
                    ui.ctx().request_repaint();
                }
                // Panes currently on screen — one per split. Computed once per
                // frame, not once per row: this list redraws every frame.
                let mut bufs = std::mem::take(&mut self.session_list_bufs);
                self.pane_state.shown_pane_ids_into(&mut bufs.shown);

                // Pass 1: compute each row's label and apply the filters, in
                // the list's own order, so a section with no surviving rows
                // never draws its header.
                bufs.pane_index.clear();
                bufs.pane_index.extend(
                    self.pane_state
                        .panes
                        .iter()
                        .enumerate()
                        .map(|(i, p)| (p.id, i)),
                );
                bufs.visible.clear();
                for id in self.nav_order.order() {
                    let Some(&i) = bufs.pane_index.get(id) else {
                        continue;
                    };
                    if let Some(row) = self.row_label(i, session_filter) {
                        bufs.visible.push((i, row));
                    }
                }

                // Pass 2: group and order the visible rows by the window's
                // sort (`list_sort`; Auto is the nav order in split
                // sections). A pane in no on-screen split (see
                // `PaneState::pane_sections_into`) would be unreachable —
                // the left nav is the only navigator — so it lands in "Other".
                let sort = self.session_sort;
                if sort.shows_splits() {
                    sections::section_labels_into(
                        &self.pane_state.group_layout,
                        &mut bufs.section_names,
                    );
                } else {
                    bufs.section_names.clear();
                }
                self.pane_state
                    .pane_sections_into(&mut self.nav_sections_buf);
                let rows = self.list_rows(&bufs.visible);
                bufs.sorted.sort(
                    sort,
                    &SortInput {
                        rows: &rows,
                        auto_order: self.nav_order.order(),
                        time_order: self.session_time_order.order(),
                        split_names: &bufs.section_names,
                    },
                );

                // Pass 3: draw. A row listed again (under a second label)
                // gets its own widget ids (`copy`); its rename box opens in
                // the copy whose menu asked for it.
                let rename_copy = match self.rename_site {
                    RenameSite::List { copy } => copy,
                    RenameSite::TabBar => 0,
                };
                let renaming_in_list = !self.renaming_in_tab_bar();
                for (header, listed) in bufs.sorted.groups() {
                    if let Some(header) = header {
                        bufs.heading.clear();
                        bufs.heading.push_str(
                            SortInput {
                                rows: &self.list_rows(&bufs.visible),
                                auto_order: &[],
                                time_order: &[],
                                split_names: &bufs.section_names,
                            }
                            .header_name(header),
                        );
                        let split = match header {
                            GroupHeader::Split(gid) => Some(gid),
                            _ => None,
                        };
                        self.render_section_header(ui, split, &bufs.heading, actions);
                    }
                    for entry in listed {
                        let (pane_idx, ref row) = bufs.visible[entry.row];
                        let renaming = renaming_in_list
                            && self.rename_pane_id == Some(self.pane_state.panes[pane_idx].id)
                            && entry.copy
                                == list_sort::rename_copy(
                                    rename_copy,
                                    bufs.sorted.copies_of(entry.row),
                                );
                        self.render_session_row(
                            ui,
                            pane_idx,
                            row,
                            &bufs.shown,
                            RowCopy {
                                copy: entry.copy,
                                renaming,
                            },
                            actions,
                        );
                    }
                }
                self.session_list_bufs = bufs;
            });
    }

    /// The rows `visible` names, as the sorts read them.
    fn list_rows<'a>(&'a self, visible: &'a [(usize, RowLabel)]) -> ListRows<'a> {
        ListRows {
            visible,
            panes: &self.pane_state.panes,
            sections: &self.nav_sections_buf,
            layout: &self.pane_state.group_layout,
            groups: &self.pane_state.groups,
            workspaces: &self.workspace_store,
            labels: &self.label_registry,
        }
    }

    /// Section header naming one split. `group_id` is `None` for the trailing
    /// "Other" section, which has no group to compare against the focus.
    fn render_section_header(
        &mut self,
        ui: &mut egui::Ui,
        group_id: Option<GroupId>,
        label: &str,
        actions: &mut SessionListActions,
    ) {
        let t = theme::active();
        let is_focused = group_id == Some(self.pane_state.focused_group_id);
        // Clicks only for a split's own header, whose right-click menu
        // unsplits it; "Other" stays hover-only.
        let sense = if group_id.is_some() {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        };
        let (resp, painter) =
            ui.allocate_painter(egui::vec2(ui.available_width(), theme::HEADER_H), sense);
        let rect = resp.rect;

        // Dropping on a header moves the payload into that split. Resolves
        // through the existing GroupArea target, so no new drag action is
        // needed. "Other" has no group, so it cannot accept a drop.
        //
        // `contains_pointer`, not `hovered`: egui reports nothing as hovered
        // while a widget is being dragged, which is exactly when a drop zone
        // needs to light up.
        if let Some(gid) = group_id {
            if self.drag_state.is_active() && resp.contains_pointer() {
                let target = crate::app::drag::DropTarget::GroupArea(gid);
                // Same no-op check the pane areas use: only light up a header
                // the payload would actually move into.
                let accepts = self
                    .drag_state
                    .payload
                    .clone()
                    .filter(|p| !matches!(p, crate::app::drag::DragPayload::Workspace(_)))
                    .is_some_and(|p| {
                        !matches!(
                            crate::app::drag::resolve_group(p, target.clone(), &self.pane_state),
                            crate::app::drag::DragAction::Noop
                        )
                    });
                if accepts {
                    painter.rect_filled(rect, theme::R_SM, t.accent.gamma_multiply(0.25));
                    self.drag_state.drop_target = Some(target);
                }
            }
        }

        if is_focused {
            painter.rect_filled(
                egui::Rect::from_min_size(rect.min, egui::vec2(2.0, rect.height())),
                0.0,
                t.accent,
            );
        }
        // A split's own header ends in + (a new terminal in that split).
        let new_button = group_id.map(|_| {
            egui::Rect::from_min_max(egui::pos2(rect.max.x - theme::BTN_W, rect.min.y), rect.max)
        });
        // Workspace and label names can be long: one line, ending in …, the
        // whole name on hover when it was cut.
        let text_x = rect.min.x + theme::SP_3;
        let text_end = new_button.map_or(rect.max.x, |b| b.min.x);
        let color = if is_focused { t.text } else { t.subtext0 };
        let galley = ui_kit::one_line_elided(
            ui,
            label,
            egui::FontId::proportional(theme::FONT_UI_SM),
            color,
            text_end - theme::SP_3 - text_x,
        );
        let elided = galley.elided;
        painter.galley(
            egui::pos2(text_x, rect.center().y - galley.rect.height() / 2.0),
            galley,
            color,
        );
        let resp = if elided {
            ui_kit::full_hover_text(resp, label)
        } else {
            resp
        };

        if let (Some(gid), Some(button)) = (group_id, new_button) {
            let new_resp = ui_kit::icon_button(
                ui,
                ui.scope_id().with(("split_header_new", gid)),
                button,
                NEW_IN_SPLIT_ICON,
                theme::FONT_UI_LG,
                color,
                ui_kit::IconButtonStyle::Default,
            )
            .on_hover_text(new_in_split_tooltip(label));
            if new_resp.clicked() {
                actions.spawn_new_session = Some(self.configured_shell());
                actions.new_in_split = Some(gid);
            }
            self.section_header_menu(&resp, gid, actions);
        }
    }

    /// A split section header's right-click menu: a new terminal (any
    /// shell) or file in that split, then leave split mode for that split
    /// or for all of them, keeping every tab open.
    fn section_header_menu(
        &mut self,
        resp: &egui::Response,
        group_id: GroupId,
        actions: &mut SessionListActions,
    ) {
        let mut picked = None;
        resp.context_menu(|ui| {
            if self.new_tab_menu_items(ui, actions) {
                actions.new_in_split = Some(group_id);
            }
            ui.separator();
            if ui.button(UNSPLIT_LABEL).clicked() {
                picked = Some(Unsplit::Split(group_id));
                ui.close();
            }
            if ui.button(UNSPLIT_ALL_LABEL).clicked() {
                picked = Some(Unsplit::All);
                ui.close();
            }
        });
        if let Some(request) = picked {
            self.request_unsplit(request, &resp.ctx);
        }
    }

    /// Whether the session list shows this pane's row right now (its text,
    /// workspace and label filters) — the one test ⌘1–9 share with the list.
    pub(in crate::app) fn pane_shown_in_list(&self, pane_idx: usize) -> bool {
        self.row_label(pane_idx, &self.session_search_query)
            .is_some()
    }

    /// Compute a row's display data and apply the three list filters.
    /// `None` means the row is filtered out and must not be drawn.
    fn row_label(&self, pane_idx: usize, session_filter: &str) -> Option<RowLabel> {
        let pane = &self.pane_state.panes[pane_idx];
        // The same text every other place shows for this tab, including the
        // unsaved (`*`) and failed-save (`!`) marks on files.
        let mut label = self.tab_display_text(pane_idx);
        if label.is_empty() {
            label = RESTORED_ROW_LABEL.to_string();
        }
        let ws_color = self.ws_color_for_pane(pane_idx);
        let dimmed = self.pane_is_dormant(pane_idx);

        if !session_filter.is_empty() {
            // The row's text, then its labels' names: built only for a row
            // with labels, while a filter is typed.
            let mut label_names = pane
                .labels
                .iter()
                .filter_map(|&lid| self.label_registry.get(lid))
                .map(|l| l.name.as_str())
                .peekable();
            let searchable = if label_names.peek().is_none() {
                std::borrow::Cow::Borrowed(label.as_str())
            } else {
                let mut text = label.clone();
                for name in label_names {
                    text.push(' ');
                    text.push_str(name);
                }
                std::borrow::Cow::Owned(text)
            };
            self.list_matcher.fuzzy_match(&searchable, session_filter)?;
        }

        let pane_ws = Self::pane_group(&self.session_state.sessions, &self.workspace_store, pane);

        if let Some(ws_filter) = self.session_workspace_filter {
            if pane_ws != ws_filter {
                return None;
            }
        }

        if let Some(label_filter) = self.session_label_filter {
            if !pane.labels.contains(&label_filter) {
                return None;
            }
        }

        Some(RowLabel {
            label,
            ws_color,
            dimmed,
            pane_ws,
        })
    }

    /// Render one row of the session list.
    fn render_session_row(
        &mut self,
        ui: &mut egui::Ui,
        pane_idx: usize,
        row: &RowLabel,
        visible_pane_ids: &[u32],
        row_copy: RowCopy,
        actions: &mut SessionListActions,
    ) {
        let RowCopy { copy, renaming } = row_copy;
        let pane = &self.pane_state.panes[pane_idx];
        let pane_id = pane.id;
        let label = &row.label;
        let ws_color = row.ws_color;
        let dimmed = row.dimmed;
        let pane_ws = row.pane_ws;

        let in_other_window = pane_ws.is_some_and(|ws_id| {
            let owned_by_extra = self.extra_windows.iter().any(|ew| ew.workspace_id == ws_id);
            if owned_by_extra {
                // Workspace has a dedicated extra window — "other" if
                // that window isn't the one we're currently rendering.
                self.extra_windows.iter().any(|ew| {
                    ew.workspace_id == ws_id && self.current_window_id.as_ref() != Some(&ew.id)
                })
            } else {
                // Workspace lives in the main window — "other" only
                // when we're rendering from an extra window.
                self.current_window_id.is_some()
            }
        });

        let state = sections::row_state(pane.id, self.pane_state.active_pane_id, visible_pane_ids);
        let is_active = state == sections::RowState::Focused;
        // While the inline rename field is up it owns the row: clicking or
        // dragging inside it must not also activate the pane or start a
        // session drag, and a tooltip would sit on top of what is being typed.
        // A row listed twice (under two labels) is renamed in the copy whose
        // menu asked (`renaming`, worked out by the caller).

        let (resp, painter) = ui.allocate_painter(
            egui::vec2(ui.available_width(), theme::SESSION_ROW_H),
            egui::Sense::click_and_drag(),
        );
        let row_rect = resp.rect;
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        // Title text x: consistent left padding regardless of workspace bar.
        // Bound early — the completed badge below is positioned off it.
        let text_x = row_rect.min.x + theme::SP_4 + theme::WS_BORDER_W;

        // Scroll a freshly activated pane into view. The list is the only
        // session navigator, so this is the sole consumer; the field is
        // cleared unconditionally in `render_left_panel` for the frames where
        // the target row is filtered out and this never runs.
        if self.scroll_to_pane == Some(pane.id) {
            ui.scroll_to_rect(row_rect, Some(egui::Align::Center));
            self.scroll_to_pane = None;
        }

        // Paint background — animated hover transition
        let row_hovered = resp.hovered();
        let hover_id = egui::Id::unique(("sess_row_hover", pane.id, copy));
        let hover_t = crate::app::ui::animation::animated_hover(ui.ctx(), hover_id, row_hovered);
        let t = theme::active();
        let bg = match state {
            sections::RowState::Focused => t.bg_row_active,
            // Half-strength active fill. gamma_multiply scales only alpha, so
            // the hue survives — lerping toward Color32::TRANSPARENT would
            // drag the RGB channels toward black too, darkening the fill
            // instead of softening it, which is worst in the light themes.
            sections::RowState::Visible => t.bg_row_active.gamma_multiply(0.5),
            sections::RowState::Background => {
                theme::lerp_color(egui::Color32::TRANSPARENT, t.bg_row_hover, hover_t)
            }
        };
        painter.rect_filled(row_rect, theme::R_MD, bg);

        // Row flash (copy path, session spawned into this row, …). The tab bar
        // used to be the only render site for `FlashTarget::Tab`.
        self.flash.render_on_rect(
            &painter,
            row_rect,
            crate::app::feedback::FlashTarget::Tab(pane.id),
        );

        // Full-height workspace color bar on the left edge
        if let Some(c) = ws_color {
            let bar_rect = egui::Rect::from_min_size(
                egui::pos2(row_rect.min.x, row_rect.min.y),
                egui::vec2(theme::WS_BORDER_W - 1.0, row_rect.height()),
            );
            let left_rounding = egui::CornerRadius {
                nw: theme::R_MD,
                sw: theme::R_MD,
                ne: theme::R_NONE,
                se: theme::R_NONE,
            };
            painter.rect_filled(bar_rect, left_rounding, theme::from_rgb(c));
        }

        // On screen but in an unfocused split — mark it, since with the tab bar
        // off nothing else distinguishes it from a background session. Drawn after
        // the workspace colour bar and offset past it, so neither hides the
        // other; the label starts at SP_4 + WS_BORDER_W, clear of both.
        if state == sections::RowState::Visible {
            let x = row_rect.min.x + ws_color.map_or(0.0, |_| theme::WS_BORDER_W - 1.0);
            painter.rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(x, row_rect.min.y),
                    egui::vec2(2.0, row_rect.height()),
                ),
                0.0,
                t.accent.gamma_multiply(0.6),
            );
        }

        // Close button — hidden when row is idle, fades in on hover/active
        let show_close = is_active || row_hovered;
        let close_anim_t = crate::app::ui::animation::animated_hover(
            ui.ctx(),
            egui::Id::unique(("sess_close_anim", pane.id, copy)),
            show_close,
        );
        let quit_resp = if close_anim_t > 0.01 {
            let quit_rect = egui::Rect::from_min_size(
                egui::pos2(row_rect.max.x - theme::BTN_W, row_rect.min.y),
                egui::vec2(theme::BTN_W, row_rect.height()),
            );
            let close_color = t.danger_fg.gamma_multiply(close_anim_t);
            let result = ui_kit::icon_button(
                ui,
                egui::Id::unique(("pane_quit", pane.id, copy)),
                quit_rect,
                "\u{00d7}",
                theme::FONT_TERM,
                close_color,
                ui_kit::IconButtonStyle::Danger,
            );
            Some((result, quit_rect))
        } else {
            None
        };
        let (quit_rect_opt, quit_clicked) = match &quit_resp {
            Some((r, rect)) => (Some(*rect), r.clicked()),
            None => (None, false),
        };

        let win_icon_w: f32 = if in_other_window {
            theme::FONT_TERM
        } else {
            0.0
        };

        if in_other_window {
            let icon_x = row_rect.max.x
                - quit_rect_opt.map_or(0.0, |_| theme::BTN_W)
                - win_icon_w / 2.0
                - 1.0;
            painter.text(
                egui::pos2(icon_x, row_rect.center().y),
                egui::Align2::CENTER_CENTER,
                "\u{2197}",
                egui::FontId::proportional(theme::FONT_UI_SM),
                theme::active().blue,
            );
        }

        // ── Label icons ──────────────────────────────────────
        let effective_btn_w = if close_anim_t > 0.01 {
            theme::BTN_W
        } else {
            0.0
        };
        let max_visible_labels: usize = 4;
        let label_icon_size = theme::ICON_SM;
        let label_gap = theme::SP_1;
        let pane_labels = &pane.labels;
        let has_overflow = pane_labels.len() > max_visible_labels;
        let icons_to_show = if has_overflow {
            max_visible_labels - 1
        } else {
            pane_labels.len()
        };
        let rendered_slots = icons_to_show + if has_overflow { 1 } else { 0 };
        let labels_total_w = if rendered_slots > 0 {
            rendered_slots as f32 * (label_icon_size + label_gap) + label_gap
        } else {
            0.0
        };
        let labels_right = row_rect.max.x - effective_btn_w - win_icon_w - theme::SP_1;

        if !pane_labels.is_empty() {
            let row_bg_rgb = if is_active {
                t.surface0_rgb
            } else {
                t.base_rgb
            };
            for (i, &lid) in pane_labels.iter().take(icons_to_show).enumerate() {
                if let Some(ldef) = self.label_registry.get(lid) {
                    let x = labels_right - labels_total_w
                        + (i as f32) * (label_icon_size + label_gap)
                        + label_gap;
                    let icon_pos = egui::pos2(x, row_rect.center().y);
                    let color = theme::ensure_readable(
                        [ldef.color().r(), ldef.color().g(), ldef.color().b()],
                        row_bg_rgb,
                    );
                    painter.text(
                        icon_pos,
                        egui::Align2::LEFT_CENTER,
                        &ldef.icon,
                        egui::FontId::proportional(label_icon_size),
                        color,
                    );
                    let icon_rect = egui::Rect::from_min_size(
                        egui::pos2(x, row_rect.min.y),
                        egui::vec2(label_icon_size + label_gap, row_rect.height()),
                    );
                    if ui.rect_contains_pointer(icon_rect) {
                        crate::ui_kit::tooltip_at_pointer(
                            ui,
                            egui::Id::unique(("label_tip", pane.id, lid, copy)),
                            |ui| {
                                ui.label(&ldef.name);
                            },
                        );
                    }
                }
            }
            if has_overflow {
                let x = labels_right - label_icon_size - label_gap;
                painter.text(
                    egui::pos2(x, row_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    "\u{2026}",
                    egui::FontId::proportional(label_icon_size),
                    theme::active().subtext0,
                );
                let overflow_rect = egui::Rect::from_min_size(
                    egui::pos2(x, row_rect.min.y),
                    egui::vec2(label_icon_size + label_gap, row_rect.height()),
                );
                if ui.rect_contains_pointer(overflow_rect) {
                    let remaining: Vec<String> = pane_labels
                        .iter()
                        .skip(icons_to_show)
                        .filter_map(|&lid| self.label_registry.get(lid))
                        .map(|l| format!("{} {}", l.icon, l.name))
                        .collect();
                    crate::ui_kit::tooltip_at_pointer(
                        ui,
                        egui::Id::unique(("label_overflow_tip", pane.id, copy)),
                        |ui| {
                            ui.label(remaining.join("\n"));
                        },
                    );
                }
            }
        }

        // Completed-process badge, in the gutter between the left-edge markers
        // and the title. That gutter is exactly 5px wide in the worst case:
        // the workspace bar owns [min.x, min.x + WS_BORDER_W - 1] = 3px, the
        // visible-split marker is drawn immediately after it and owns 2px
        // more, and the title starts at SP_4 + WS_BORDER_W = 12px. So the dot
        // spans [min.x + 5, min.x + 10] — flush against the marker, SP_1 clear
        // of the text — and BADGE_R cannot grow past 2.5 without overlapping.
        if let PaneContent::Terminal(sid) = &pane.content {
            if self.completed_badges.contains(sid) {
                painter.circle_filled(
                    egui::pos2(text_x - theme::SP_1 - BADGE_R, row_rect.center().y),
                    BADGE_R,
                    t.green,
                );
            }
        }

        let clip_max = labels_right - labels_total_w;
        let is_being_dragged = matches!(
            &self.drag_state.payload,
            Some(crate::app::drag::DragPayload::Tab(pid)) if *pid == pane.id
        );
        let text_color = if dimmed {
            theme::active().overlay0
        } else {
            match state {
                sections::RowState::Focused => theme::active().text,
                sections::RowState::Visible => theme::active().subtext1,
                sections::RowState::Background => theme::active().subtext0,
            }
        };
        let text_color = if is_being_dragged {
            text_color.gamma_multiply(0.4)
        } else {
            text_color
        };
        if renaming {
            // `clip_max` can fall left of `text_x` in a very narrow panel; an
            // inverted rect would hand TextEdit a negative desired_width.
            let edit_rect = egui::Rect::from_min_max(
                egui::pos2(text_x, row_rect.min.y + theme::SP_1),
                egui::pos2(clip_max.max(text_x), row_rect.max.y - theme::SP_1),
            );
            self.render_rename_field(ui, edit_rect, text_color, pane_id, actions);
        } else {
            let galley = ui_kit::one_line_elided(
                ui,
                label,
                egui::FontId::proportional(theme::FONT_UI_MD),
                text_color,
                clip_max - text_x,
            );
            painter.galley(
                egui::pos2(text_x, row_rect.center().y - galley.rect.height() / 2.0),
                galley,
                text_color,
            );
        }

        // Full title + CWD + workspace. Built only for the hovered row: it
        // takes a session read lock and formats a title, and this list redraws
        // every frame.
        let resp = if resp.hovered() && !renaming {
            let mut tip = self.tab_tooltip_text(pane_idx);
            if in_other_window {
                tip.push_str(" (switch window)");
            }
            ui_kit::full_hover_text(resp, &tip)
        } else {
            resp
        };

        if quit_clicked || (!renaming && resp.clicked_by(egui::PointerButton::Middle)) {
            actions.quit_pane_id = Some(pane_id);
        } else if !renaming && resp.clicked() {
            actions.clicked_sidebar_pane_id = Some(pane_id);
        }

        // ── Right-click context menu ────────────────────────
        resp.context_menu(|ui| self.pane_menu(ui, pane_idx, RenameSite::List { copy }, actions));

        self.hit_test_nav_row_drop(ui, &painter, &resp, pane_id);

        // Drag source: every row in this list is an already-open pane, so it
        // drags as a Tab. A Session payload only covered terminal rows, and
        // even those resolved to FocusExistingTab — the pane it looks for is
        // the row itself — so the drop moved nothing.
        if !renaming && resp.drag_started() {
            let origin = resp.interact_pointer_pos().unwrap_or_default();
            self.drag_state
                .set_payload(crate::app::drag::DragPayload::Tab(pane_id), origin, label);
        }
    }
    /// While a row of this list is dragged over `anchor`'s row (same split
    /// section), the gap it would land in: above the row's middle, the gap
    /// above it; below, the gap below. Draws the line there and arms the
    /// drop, unless the drop would leave the order as it is.
    fn hit_test_nav_row_drop(
        &mut self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        row: &egui::Response,
        anchor: u32,
    ) {
        if !self.drag_state.is_active() {
            return;
        }
        let Some(crate::app::drag::DragPayload::Tab(dragged)) = self.drag_state.payload else {
            return;
        };
        // `contains_pointer`, not `hovered`: egui reports nothing as hovered
        // while something is being dragged.
        if !row.contains_pointer() {
            return;
        }
        let Some(pos) = ui.ctx().input(|i| i.pointer.hover_pos()) else {
            return;
        };
        let rect = row.rect;
        let after = pos.y > rect.center().y;
        let Some(target) = self.nav_row_drop_target(dragged, anchor, after) else {
            return;
        };
        self.drag_state.drop_target = Some(target);
        let y = if after { rect.max.y } else { rect.min.y };
        // Above the rows, which would otherwise paint over half the line at
        // the gap they share; the painter's clip keeps it inside the list.
        let line_layer =
            egui::LayerId::new(egui::Order::Foreground, ui.scope_id().with("nav_drop_line"));
        painter.clone().with_layer_id(line_layer).hline(
            rect.x_range(),
            y,
            egui::Stroke::new(NAV_DROP_LINE_W, theme::active().accent),
        );
    }

    /// Where a row dragged onto `anchor`'s row (above it, or below with
    /// `after`) lands under the window's sort (`list_sort::row_drop`), or
    /// `None` when that drop would change nothing. A tab moved in its split
    /// or into another one goes through the tab bar's drop
    /// (`DropTarget::GroupTabBar`), so both move tabs the same way.
    fn nav_row_drop_target(
        &self,
        dragged: u32,
        anchor: u32,
        after: bool,
    ) -> Option<crate::app::drag::DropTarget> {
        use crate::app::drag::{resolve_group, DragAction, DragPayload, DropTarget};
        // Filled when the list was drawn this frame.
        let sections = &self.nav_sections_buf;
        let anchor_split = sections.get(&anchor).copied();
        let same_section = sections.get(&dragged).copied() == anchor_split;
        match list_sort::row_drop(self.session_sort, same_section, anchor_split.is_some()) {
            RowDrop::Nothing => None,
            RowDrop::ListOnly => self
                .nav_order
                .would_move(dragged, anchor, after)
                .then_some(DropTarget::NavRow { anchor, after }),
            RowDrop::Tabs => {
                let group_id = anchor_split?;
                let at = self
                    .pane_state
                    .groups
                    .get(&group_id)?
                    .pane_ids
                    .iter()
                    .position(|&id| id == anchor)?;
                let target = DropTarget::GroupTabBar {
                    group_id,
                    position: at + usize::from(after),
                };
                let action =
                    resolve_group(DragPayload::Tab(dragged), target.clone(), &self.pane_state);
                (!matches!(action, DragAction::Noop)).then_some(target)
            }
        }
    }

    /// Whether the rename box is up in a tab bar rather than in the list.
    pub(in crate::app) fn renaming_in_tab_bar(&self) -> bool {
        self.rename_pane_id.is_some()
            && self.rename_site == RenameSite::TabBar
            && self.settings.show_tab_bar
    }

    /// The inline box that renames a tab, drawn over its label in the
    /// session list or the tab bar (whichever the rename started from). It
    /// takes the keyboard at once; Enter or clicking away commits, Escape
    /// cancels.
    pub(in crate::app) fn render_rename_field(
        &mut self,
        ui: &mut egui::Ui,
        edit_rect: egui::Rect,
        text_color: egui::Color32,
        pane_id: u32,
        actions: &mut SessionListActions,
    ) {
        let t = theme::active();
        let edit_id = egui::Id::unique(("sess_rename_edit", pane_id));
        ui.painter().rect_filled(edit_rect, theme::R_SM, t.surface1);
        // The buffer lives on `self`, which the closure below cannot also
        // borrow mutably — edit a local and write it straight back.
        let mut buf = std::mem::take(&mut self.rename_text);
        // A child that takes no room in `ui`'s layout: in the tab bar's row,
        // allocating the box would move every later tab onto it.
        let r = ui
            .new_child(
                egui::UiBuilder::new()
                    .max_rect(edit_rect)
                    .layout(*ui.layout()),
            )
            .add(
                egui::TextEdit::singleline(&mut buf)
                    .id(edit_id)
                    .desired_width(edit_rect.width())
                    .font_with_hint(egui::FontId::proportional(theme::FONT_UI_MD), RENAME_HINT)
                    .text_color(text_color),
            );
        self.rename_text = buf;
        // Consumed, not just read: the box closes this frame, and the
        // terminal reads keys after the sidebar, so an unconsumed Enter
        // would also run whatever is typed at the active prompt.
        let (esc, enter) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
            )
        });
        let lost = r.lost_focus() && !esc;
        // Read `lost_focus` before requesting: `request_focus` writes the
        // focus id live, so calling it first would mask the very loss that
        // commits a click-away — leaving focus trapped in the field.
        if !(enter || esc || lost || r.has_focus()) {
            r.request_focus();
        }
        if enter || lost {
            actions.commit_rename = Some((pane_id, self.rename_text.trim().to_string()));
            self.rename_pane_id = None;
            self.rename_text.clear();
        } else if esc {
            self.rename_pane_id = None;
            self.rename_text.clear();
        }
    }

    /// Not running: a restored session not started yet, or a terminal whose
    /// session is gone. Its name is drawn dimmed.
    pub(in crate::app) fn pane_is_dormant(&self, pane_idx: usize) -> bool {
        match &self.pane_state.panes[pane_idx].content {
            PaneContent::Terminal(sid) => self.session_state.find(*sid).is_none(),
            PaneContent::DeferredTerminal { .. } => true,
            _ => false,
        }
    }

    /// Whether a tab's name can be changed: only a terminal has a title to
    /// set, so other tabs don't offer a rename that would do nothing.
    pub(in crate::app) fn can_rename_pane(&self, pane_idx: usize) -> bool {
        matches!(
            &self.pane_state.panes[pane_idx].content,
            PaneContent::Terminal(_) | PaneContent::DeferredTerminal { .. }
        )
    }

    /// A tab's right-click menu, the same in the session list and the tab
    /// bar. `site` says where a Rename opens its box.
    pub(in crate::app) fn pane_menu(
        &self,
        ui: &mut egui::Ui,
        pane_idx: usize,
        site: RenameSite,
        actions: &mut SessionListActions,
    ) {
        let pane = &self.pane_state.panes[pane_idx];
        let pane_id = pane.id;
        if self.can_rename_pane(pane_idx) && ui.button("Rename").clicked() {
            actions.start_rename_pane_id = Some(pane_id);
            actions.rename_site = site;
            ui.close();
        }
        if ui.button("Duplicate").clicked() {
            actions.duplicate_session = true;
            ui.close();
        }
        // Built here rather than hoisted: the menu is open on at most one
        // row, and this takes a session read lock plus a PathBuf clone.
        if self.pane_cwd(pane_idx).is_some() {
            ui.separator();
            if ui.button("Copy path").clicked() {
                actions.copy_path_pane_id = Some(pane_id);
                ui.close();
            }
            if ui
                .button(crate::util::REVEAL_IN_FILE_MANAGER_LABEL)
                .clicked()
            {
                actions.open_in_explorer_pane_id = Some(pane_id);
                ui.close();
            }
        }
        ui.separator();

        // Ticking labels keeps the list open, so several can be set in one
        // go; a click outside closes it, and "+ New label…" closes the menu.
        egui::menu::SubMenuButton::new("Labels")
            .config(
                egui::menu::MenuConfig::new()
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
            )
            .ui(ui, |ui| {
                ui.set_min_width(160.0);
                let mut current_cat: Option<crate::app::labels::LabelCategory> = None;
                for ldef in self.label_registry.all() {
                    if current_cat.as_ref() != Some(&ldef.category) {
                        if current_cat.is_some() {
                            ui.separator();
                        }
                        let header = match &ldef.category {
                            crate::app::labels::LabelCategory::Status => "Status",
                            crate::app::labels::LabelCategory::Intent => "Intent",
                            crate::app::labels::LabelCategory::Priority => "Priority",
                            crate::app::labels::LabelCategory::Custom => "Custom",
                        };
                        ui.label(
                            egui::RichText::new(header)
                                .size(theme::FONT_UI_SM)
                                .strong()
                                .color(theme::active().subtext0),
                        );
                        current_cat = Some(ldef.category.clone());
                    }
                    let is_set = pane.labels.contains(&ldef.id);
                    let check = if is_set { "\u{2713} " } else { "    " };
                    let menu_bg = theme::active().base_rgb;
                    let color = theme::ensure_readable(
                        [ldef.color().r(), ldef.color().g(), ldef.color().b()],
                        menu_bg,
                    );
                    let label_text = format!("{}{} {}", check, ldef.icon, ldef.name);
                    let btn = ui.button(
                        egui::RichText::new(label_text)
                            .size(theme::FONT_UI_MD)
                            .color(color),
                    );
                    if btn.clicked() {
                        actions.toggle_label = Some((pane_id, ldef.id));
                    }
                }
                ui.separator();
                if ui
                    .button(
                        egui::RichText::new("+ New label\u{2026}")
                            .size(theme::FONT_UI_MD)
                            .color(theme::active().accent),
                    )
                    .clicked()
                {
                    actions.show_new_label_for_pane = Some(pane_id);
                    ui.close();
                }
            });

        ui.separator();
        if ui
            .button(egui::RichText::new("Close").color(theme::active().danger_fg))
            .clicked()
        {
            actions.quit_pane_id = Some(pane_id);
            ui.close();
        }
    }
}

/// The open list of a filter dropdown (workspace, label) under its field:
/// a click on the field opens or closes it, a pick or a click elsewhere
/// closes it. `field_w` is the field's width; the list is at least as wide
/// as the field's text area.
fn show_filter_dropdown(
    field: &egui::Response,
    popup_id: egui::Id,
    field_w: f32,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    crate::ui_kit::popup_below(
        field,
        popup_id,
        field.clicked().then_some(egui::SetOpenCommand::Toggle),
        egui::PopupCloseBehavior::CloseOnClick,
        |ui| {
            ui.set_min_width((field_w - 2.0 * theme::SP_3).max(0.0));
            add_contents(ui);
        },
    );
}
