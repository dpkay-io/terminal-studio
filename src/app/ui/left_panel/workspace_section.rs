use super::super::super::App;
use super::{list_sort, sort_menu, WorkspaceSectionActions};
use crate::app::ui::search_bar::search_bar_persistent;
use crate::shortcuts::AppAction;
use crate::theme;
use crate::ui_kit;

/// What the workspace list reuses from frame to frame
/// (`App.workspace_list_bufs`), so ordering and filtering it builds no lists
/// once these have grown: names and branches are copied into the cards' own
/// strings. The text each card draws is still built per frame.
#[derive(Default)]
pub(in crate::app) struct WorkspaceListBufs {
    cards: Vec<WorkspaceCardData>,
    /// Workspaces with a tab open in any window.
    open: Vec<u64>,
    /// The order under the Name sort (`list_sort::workspace_order`).
    order: Vec<u64>,
    /// The filter and a card's name, in lower case.
    filter: String,
    name: String,
}

#[derive(Default)]
struct WorkspaceCardData {
    id: u64,
    name: String,
    color: [u8; 3],
    has_note: bool,
    other_window_viewport: Option<egui::ViewportId>,
    has_active_session: bool,
    git_branch: String,
    git_diff_count: usize,
}

impl App {
    /// Render the workspace section: header with collapse toggle, workspace
    /// cards, and the "Other" group.
    pub(in crate::app) fn render_workspace_section(
        &mut self,
        ui: &mut egui::Ui,
        ws_rect: egui::Rect,
        actions: &mut WorkspaceSectionActions,
    ) {
        ui.painter()
            .rect_filled(ws_rect, 0.0, theme::active().bg_workspace_fill);

        let ws_count = self.workspace_store.workspaces.len();
        self.render_workspace_header(ui, ws_count);

        if !self.workspace_panel_collapsed {
            self.render_workspace_list(ui, actions);
        }
    }

    /// Render the workspace header row with collapse/expand toggle.
    fn render_workspace_header(&mut self, ui: &mut egui::Ui, ws_count: usize) {
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), theme::HEADER_H),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(
                    egui::RichText::new(format!("Workspaces ({})", ws_count))
                        .strong()
                        .size(theme::FONT_UI_MD),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let arrow = if self.workspace_panel_collapsed {
                        "\u{25b6}"
                    } else {
                        "\u{25bc}"
                    };
                    let collapse_resp = ui.add(
                        egui::Button::new(egui::RichText::new(arrow).size(theme::FONT_UI_MD))
                            .min_size(egui::vec2(theme::HEADER_H, theme::HEADER_H))
                            .frame(false),
                    );
                    if collapse_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if collapse_resp
                        .on_hover_text(format!(
                            "{} / {} to switch",
                            self.shortcut_registry
                                .label_for(AppAction::PrevWorkspace)
                                .unwrap_or_default(),
                            self.shortcut_registry
                                .label_for(AppAction::NextWorkspace)
                                .unwrap_or_default(),
                        ))
                        .clicked()
                    {
                        self.workspace_panel_collapsed = !self.workspace_panel_collapsed;
                    }
                    // Before the collapse arrow (laid out right to left).
                    if sort_menu::sort_menu_button(
                        ui,
                        &mut self.workspace_sort,
                        &list_sort::WorkspaceSort::ALL,
                        list_sort::WorkspaceSort::label,
                    ) {
                        self.save_session();
                    }
                });
            },
        );
    }

    /// Render the scrollable list of workspace cards and the "Other" group.
    fn render_workspace_list(&mut self, ui: &mut egui::Ui, actions: &mut WorkspaceSectionActions) {
        // Highlighted: the focused tab's workspace, as in the title bar.
        let active_group_snap = self.shown_group();

        // Search bar
        let search_id = self.vp_id("workspace_search_input");
        let sb = search_bar_persistent(
            ui,
            &mut self.workspace_search_query,
            "\u{1f50d}",
            "Filter workspaces\u{2026}",
            search_id,
            false,
        );
        if sb.escaped {
            self.workspace_search_query.clear();
        }
        ui.add_space(theme::SP_1);

        let mut bufs = std::mem::take(&mut self.workspace_list_bufs);
        lower_case_into(&self.workspace_search_query, &mut bufs.filter);

        // Which workspaces have panes open across any window
        bufs.open.clear();
        let mut has_active_other = false;
        for p in &self.pane_state.panes {
            match Self::pane_group(&self.session_state.sessions, &self.workspace_store, p) {
                Some(ws) if !bufs.open.contains(&ws) => bufs.open.push(ws),
                Some(_) => {}
                None => has_active_other = true,
            }
        }

        // Trigger lazy git info fetches for all workspaces
        for w in &self.workspace_store.workspaces {
            self.workers
                .workspace_git_worker
                .request_if_stale(w.id, &w.path);
        }

        // The window's workspace order (`workspace_order_sync`): the top
        // rows stay put, a workspace switched to from below them moves up.
        // Refreshed at the start of the frame, so every workspace is in it;
        // one that is not yet sorts last rather than vanishing.
        // Sorted by the window's choice (`list_sort`); Auto is that order.
        let store = &self.workspace_store;
        let order = list_sort::workspace_order(
            self.workspace_sort,
            self.workspace_order.order(),
            self.workspace_time_order.order(),
            |id| store.find(id).map_or("", |w| w.name.as_str()),
            &mut bufs.order,
        );

        // One card per workspace in that order (every workspace in every
        // window), with its git info and open status; the filter keeps the
        // ones whose name holds it.
        let cur_win = &self.current_window_id;
        let in_order = order
            .iter()
            .filter_map(|&id| store.find(id))
            .chain(store.workspaces.iter().filter(|w| !order.contains(&w.id)));
        let mut shown = 0;
        for w in in_order {
            if !bufs.filter.is_empty() {
                lower_case_into(&w.name, &mut bufs.name);
                if !bufs.name.contains(bufs.filter.as_str()) {
                    continue;
                }
            }
            let other_vp =
                if let Some(ew) = self.extra_windows.iter().find(|ew| ew.workspace_id == w.id) {
                    if cur_win.as_ref() == Some(&ew.id) {
                        None
                    } else {
                        Some(ew.viewport_id)
                    }
                } else if cur_win.is_some() {
                    Some(egui::ViewportId::ROOT)
                } else {
                    None
                };
            if shown == bufs.cards.len() {
                bufs.cards.push(WorkspaceCardData::default());
            }
            let card = &mut bufs.cards[shown];
            shown += 1;
            card.id = w.id;
            card.name.clone_from(&w.name);
            card.color = w.color;
            card.has_note = !self.note_store.get(Some(w.id)).is_empty();
            card.other_window_viewport = other_vp;
            card.has_active_session = bufs.open.contains(&w.id);
            card.git_branch.clear();
            card.git_diff_count = 0;
            self.workers.workspace_git_worker.read(w.id, |info| {
                card.git_branch.push_str(&info.branch);
                card.git_diff_count = info.diff_count;
            });
        }
        bufs.cards.truncate(shown);
        let filtering = !bufs.filter.is_empty();

        let outer_w = ui.available_width();
        // Measured on the outer ui, as in the session list: the visible part
        // of the list, not the scrolled content. Holds the order on the next
        // refresh, so no card moves under the pointer.
        let pointer_inside = ui.rect_contains_pointer(ui.available_rect_before_wrap());
        self.workspace_list_hovered = pointer_inside;
        if !pointer_inside && self.workspace_order.held() {
            // The order was held last frame: one more frame applies what waited.
            ui.ctx().request_repaint();
        }
        ui.spacing_mut().scroll.bar_width = 0.0;
        ui.spacing_mut().scroll.floating_allocated_width = 0.0;
        ui.spacing_mut().scroll.floating_width = 0.0;
        egui::ScrollArea::vertical()
            .id_salt(self.vp_id("ws_panel_scroll"))
            .show(ui, |ui| {
                let outer_w = outer_w.max(0.0);
                ui.set_min_width(outer_w);
                ui.set_max_width(outer_w);
                ui.spacing_mut().item_spacing.y = theme::SP_2;

                if has_active_other && !filtering {
                    self.render_other_group(ui, actions, active_group_snap, has_active_other);
                }

                for card in &bufs.cards {
                    self.render_workspace_card(ui, actions, card, active_group_snap);
                }
            });
        self.workspace_list_bufs = bufs;
    }

    /// Render a single workspace card with name, git info row, and indicators.
    fn render_workspace_card(
        &mut self,
        ui: &mut egui::Ui,
        actions: &mut WorkspaceSectionActions,
        data: &WorkspaceCardData,
        active_group_snap: Option<u64>,
    ) {
        let active = active_group_snap == Some(data.id);
        let has_git_row = !data.git_branch.is_empty() || data.git_diff_count > 0;
        let card_h = if has_git_row {
            theme::HEADER_H + theme::GIT_ROW_H
        } else {
            theme::HEADER_H
        };

        let base_tint_factor = if active {
            theme::TINT_ACTIVE
        } else {
            theme::TINT_INACTIVE
        };

        let full_w = ui.available_width();
        let stroke_val = if active {
            egui::Stroke::new(theme::STROKE_THIN, theme::active().border_subtle)
        } else {
            egui::Stroke::NONE
        };
        let (full_rect, _) =
            ui.allocate_exact_size(egui::vec2(full_w, card_h), egui::Sense::hover());
        let gear_rect = egui::Rect::from_min_size(
            egui::pos2(full_rect.max.x - theme::CARD_GEAR_W, full_rect.min.y),
            egui::vec2(theme::CARD_GEAR_W, theme::HEADER_H),
        );
        let name_rect = egui::Rect::from_min_max(
            full_rect.min,
            egui::pos2(gear_rect.min.x, full_rect.min.y + theme::HEADER_H),
        );
        let name_resp = ui.interact(
            name_rect,
            egui::Id::unique(("ws_name", data.id)),
            egui::Sense::click_and_drag(),
        );
        if name_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let gear_resp = ui.interact(
            gear_rect,
            egui::Id::unique(("ws_gear", data.id)),
            egui::Sense::click(),
        );
        if gear_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        // Animated hover tint: brighten card background when hovered
        let card_hover_id = egui::Id::unique(("ws_card_hover", data.id));
        let card_hovered = name_resp.hovered() || gear_resp.hovered();
        let hover_t =
            crate::app::ui::animation::animated_hover(ui.ctx(), card_hover_id, card_hovered);
        let hover_boost = 0.08_f32;
        let effective_tint = (base_tint_factor + hover_boost * hover_t).min(1.0);
        let fill = theme::from_rgb(theme::tinted(data.color, effective_tint));
        let fg = theme::text_on(theme::tinted(data.color, effective_tint));

        if ui.is_rect_visible(full_rect) {
            let rounding = egui::CornerRadius::same(theme::R_MD);
            ui.painter().rect_filled(full_rect, rounding, fill);
            ui.painter()
                .rect_stroke(full_rect, rounding, stroke_val, egui::StrokeKind::Middle);

            // Active session indicator: colored bar on left edge
            if data.has_active_session {
                let left_rounding = egui::CornerRadius {
                    nw: theme::R_MD,
                    sw: theme::R_MD,
                    ne: theme::R_NONE,
                    se: theme::R_NONE,
                };
                ui_kit::active_bar(ui.painter(), full_rect, left_rounding);
            }

            // Name text
            let name_str = data.name.clone();
            let name_galley = ui.fonts_mut(|f| {
                f.layout_no_wrap(name_str, egui::FontId::proportional(theme::FONT_UI_MD), fg)
            });
            let name_h = name_galley.size().y;
            let name_y = if has_git_row {
                full_rect.min.y + (theme::HEADER_H - name_h) / 2.0 - 1.0
            } else {
                full_rect.center().y - name_h / 2.0
            };
            let name_x = full_rect.left() + theme::SP_4 + theme::CARD_BAR_W;
            ui.painter().with_clip_rect(name_rect).galley(
                egui::pos2(name_x, name_y),
                name_galley,
                fg,
            );

            // Note icon (interactive — supports drag to open as pane)
            if data.has_note {
                let note_galley = ui.fonts_mut(|f| {
                    f.layout_no_wrap(
                        "\u{1f4dd}".to_string(),
                        egui::FontId::proportional(theme::FONT_UI_MD),
                        fg,
                    )
                });
                let note_x = gear_rect.left() - 4.0 - note_galley.size().x;
                let note_y = full_rect.min.y + (theme::HEADER_H - note_galley.size().y) / 2.0;
                let note_rect =
                    egui::Rect::from_min_size(egui::pos2(note_x, note_y), note_galley.size());
                ui.painter()
                    .galley(egui::pos2(note_x, note_y), note_galley, fg);
                let note_resp = ui.interact(
                    note_rect,
                    egui::Id::unique(("ws_note", data.id)),
                    egui::Sense::click_and_drag(),
                );
                if note_resp.drag_started() {
                    let origin = note_resp.interact_pointer_pos().unwrap_or_default();
                    self.drag_state.set_payload(
                        crate::app::drag::DragPayload::Note(data.id),
                        origin,
                        format!("\u{1f4dd} {}", data.name),
                    );
                }
            }

            // Gear icon — always visible (muted), brightens on hover
            {
                let gear_fg = if gear_resp.hovered() {
                    theme::active().text
                } else {
                    fg.gamma_multiply(0.4)
                };
                ui.painter().text(
                    egui::pos2(
                        gear_rect.center().x,
                        full_rect.min.y + theme::HEADER_H / 2.0,
                    ),
                    egui::Align2::CENTER_CENTER,
                    "\u{2699}",
                    egui::FontId::proportional(theme::FONT_UI_MD),
                    gear_fg,
                );
            }

            // Git info row
            if has_git_row {
                let mut git_job = egui::text::LayoutJob::default();
                let git_font = egui::FontId::proportional(theme::GIT_FONT_SZ);
                let muted_fg = fg.gamma_multiply(0.6);
                if !data.git_branch.is_empty() {
                    git_job.append(
                        &data.git_branch,
                        0.0,
                        egui::TextFormat {
                            font_id: git_font.clone(),
                            color: muted_fg,
                            ..Default::default()
                        },
                    );
                }
                if data.git_diff_count > 0 {
                    if !data.git_branch.is_empty() {
                        git_job.append(
                            " \u{00b7} ",
                            0.0,
                            egui::TextFormat {
                                font_id: git_font.clone(),
                                color: muted_fg,
                                ..Default::default()
                            },
                        );
                    }
                    git_job.append(
                        &format!("{} changed", data.git_diff_count),
                        0.0,
                        egui::TextFormat {
                            font_id: git_font.clone(),
                            color: theme::active().warning,
                            ..Default::default()
                        },
                    );
                }
                let git_galley = ui.fonts_mut(|f| f.layout_job(git_job));
                let git_y = full_rect.min.y + theme::HEADER_H - 2.0;
                ui.painter().with_clip_rect(full_rect).galley(
                    egui::pos2(full_rect.left() + theme::SP_4 + theme::CARD_BAR_W, git_y),
                    git_galley,
                    egui::Color32::PLACEHOLDER,
                );
            }
        }

        name_resp.clone().on_hover_text(&data.name);
        if name_resp.drag_started() {
            let origin = name_resp.interact_pointer_pos().unwrap_or_default();
            self.drag_state.set_payload(
                crate::app::drag::DragPayload::Workspace(data.id),
                origin,
                &data.name,
            );
        }
        if name_resp.clicked() {
            if let Some(vp) = data.other_window_viewport {
                actions.focus_extra_window_viewport = Some(vp);
            } else {
                actions.open_workspace_id = Some(data.id);
            }
        }
        if gear_resp.clicked() {
            actions.edit_workspace_id = Some(data.id);
        }
        name_resp.context_menu(|ui| {
            if let Some(vp) = data.other_window_viewport {
                if ui.button("Focus window").clicked() {
                    actions.focus_extra_window_viewport = Some(vp);
                    ui.close();
                }
                if ui.button("Open here").clicked() {
                    actions.reclaim_workspace_id = Some(data.id);
                    ui.close();
                }
            } else {
                if ui.button("Open workspace").clicked() {
                    actions.open_workspace_id = Some(data.id);
                    ui.close();
                }
                if ui.button("Open in new window").clicked() {
                    actions.new_window_workspace_id = Some(data.id);
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Edit workspace\u{2026}").clicked() {
                actions.edit_workspace_id = Some(data.id);
                ui.close();
            }
            if data.has_active_session
                && ui
                    .add(egui::Button::new(
                        egui::RichText::new("Close all sessions").color(theme::active().danger_fg),
                    ))
                    .clicked()
            {
                actions.close_all_workspace_id = Some(Some(data.id));
                ui.close();
            }
        });
    }

    /// Render the "Other" (unaffiliated) workspace group at the top of the list.
    fn render_other_group(
        &self,
        ui: &mut egui::Ui,
        actions: &mut WorkspaceSectionActions,
        active_group_snap: Option<u64>,
        has_active_session: bool,
    ) {
        let other_active = active_group_snap.is_none();
        let other_has_note = !self.note_store.get(None).is_empty();
        let other_fill = if other_active {
            theme::active().surface2
        } else {
            theme::active().surface0
        };
        let other_fg = if other_active {
            theme::active().text
        } else {
            theme::active().subtext0
        };
        let other_stroke = if other_active {
            egui::Stroke::new(theme::STROKE_BOLD, theme::active().text)
        } else {
            egui::Stroke::new(theme::STROKE_THIN, theme::active().overlay0)
        };
        let other_w = ui.available_width();
        let (other_rect, other_resp) =
            ui.allocate_exact_size(egui::vec2(other_w, 28.0), egui::Sense::click());
        if other_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if ui.is_rect_visible(other_rect) {
            let rounding = egui::CornerRadius::same(theme::R_MD);
            ui.painter().rect_filled(other_rect, rounding, other_fill);
            ui.painter()
                .rect_stroke(other_rect, rounding, other_stroke, egui::StrokeKind::Middle);

            if has_active_session {
                let left_rounding = egui::CornerRadius {
                    nw: theme::R_MD,
                    sw: theme::R_MD,
                    ne: theme::R_NONE,
                    se: theme::R_NONE,
                };
                ui_kit::active_bar(ui.painter(), other_rect, left_rounding);
            }

            let other_name = if other_active {
                format!("\u{25b6} {}", list_sort::OTHER)
            } else {
                list_sort::OTHER.to_string()
            };
            let other_galley = ui.fonts_mut(|f| {
                f.layout_no_wrap(
                    other_name,
                    egui::FontId::proportional(theme::FONT_UI_LG),
                    other_fg,
                )
            });
            let text_y = other_rect.center().y - other_galley.size().y / 2.0;
            ui.painter().galley(
                egui::pos2(other_rect.left() + 8.0, text_y),
                other_galley,
                other_fg,
            );

            if other_has_note {
                let note_galley = ui.fonts_mut(|f| {
                    f.layout_no_wrap(
                        "\u{1f4dd}".to_string(),
                        egui::FontId::proportional(theme::FONT_UI_MD),
                        other_fg,
                    )
                });
                let note_x = other_rect.right() - 8.0 - note_galley.size().x;
                ui.painter()
                    .galley(egui::pos2(note_x, text_y), note_galley, other_fg);
            }
        }
        if other_resp.clicked() {
            actions.open_workspace_id = Some(u64::MAX);
        }
        if has_active_session {
            other_resp.context_menu(|ui| {
                if ui
                    .add(egui::Button::new(
                        egui::RichText::new("Close all sessions").color(theme::active().danger_fg),
                    ))
                    .clicked()
                {
                    actions.close_all_workspace_id = Some(None);
                    ui.close();
                }
            });
        }
    }
}

/// `text` in lower case, written into `out` (reused, so a frame that
/// filters builds no new strings).
fn lower_case_into(text: &str, out: &mut String) {
    out.clear();
    out.extend(text.chars().flat_map(char::to_lowercase));
}
