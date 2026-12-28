use super::super::settings::{self, CursorStyle, STABLE_ROWS_MAX};
use super::super::App;
use crate::shortcuts::AppAction;
use crate::theme;
use crate::ui_kit;
use crate::updater::UpdateStatus;

const TITLEBAR_COLOR_LABEL: &str = "Show workspace color on the title bar";
const TITLEBAR_COLOR_HINT: &str = "Tints the title bar with the active workspace's color. \
     Tabs and the session list show each workspace's color either way.";
const NAV_STABLE_ROWS_LABEL: &str = "Session list rows that stay in place:";
const NAV_STABLE_ROWS_HINT: &str =
    "The top rows of each section in the session list never move on their own. \
     A session you use from below them moves to the top. 0 sorts by most recent.";
const WORKSPACE_STABLE_ROWS_LABEL: &str = "Workspace list rows that stay in place:";
const WORKSPACE_STABLE_ROWS_HINT: &str =
    "The top rows of the workspace list never move on their own. \
     A workspace you switch to from below them moves to the top. 0 sorts by most recent.";

/// One "rows that stay in place" setting: label, number box, shared hint.
/// Returns whether `rows` changed.
fn stable_rows_setting(ui: &mut egui::Ui, label: &str, hint: &str, rows: &mut usize) -> bool {
    ui.horizontal(|ui| {
        ui.label(label).on_hover_text(hint);
        ui.add(
            egui::DragValue::new(rows)
                .range(0..=STABLE_ROWS_MAX)
                .speed(1.0),
        )
        .on_hover_text(hint)
        .changed()
    })
    .inner
}

impl App {
    #[expect(
        clippy::too_many_lines,
        clippy::disallowed_methods,
        reason = "restructure: Task 25"
    )]
    pub(in crate::app) fn render_settings_overlay(&mut self, ctx: &egui::Context) {
        if self.show_settings {
            let mut settings_changed = false;
            let mut close_settings = false;
            let dialog_h = (ctx.content_rect().height() * 0.85).clamp(300.0, 520.0);

            let dialog_resp = ui_kit::dialog(
                ctx,
                self.vp_id("settings"),
                ui_kit::DialogConfig {
                    width: ui_kit::DialogWidth::Responsive {
                        pct: 0.38,
                        min: 320.0,
                        max: 520.0,
                    },
                    max_height: dialog_h,
                    anchor: ui_kit::DialogAnchor::Center,
                    ..Default::default()
                },
                |ui| {
                    if ui_kit::dialog_header_with_close(ui, "Settings") {
                        close_settings = true;
                    }
                    if crate::app::settings::AppSettings::are_unsaved() {
                        ui.label(
                            egui::RichText::new("\u{26a0} Not saved")
                                .size(theme::FONT_UI_SM)
                                .color(theme::active().dialog_error_text()),
                        );
                    } else if let Some(saved_at) = self.settings_saved {
                        if crate::clock::elapsed(saved_at) < std::time::Duration::from_secs(2) {
                            ui.label(
                                egui::RichText::new("\u{2713} Saved")
                                    .size(theme::FONT_UI_SM)
                                    .color(theme::active().success),
                            );
                        }
                    }

                    egui::ScrollArea::vertical()
                        .id_salt("settings_main_scroll")
                        .max_height(dialog_h - 60.0)
                        .show(ui, |ui| {
                            ui.add_space(theme::SP_4);

                            // Restore last session
                            let mut restore = self.settings.restore_last_session;
                            if ui_kit::Toggle::new(&mut restore, "Restore last session on launch")
                                .show(ui)
                                .changed()
                            {
                                self.settings.restore_last_session = restore;
                                settings_changed = true;
                            }
                            ui.add_space(theme::SP_2);
                            ui.label(ui_kit::muted(
                                "When disabled, always opens a fresh session on launch.",
                            ));

                            ui.add_space(theme::SP_4);

                            // Save scrollback on exit
                            {
                                let mut save_exit = self.settings.save_scrollback_on_exit;
                                if ui_kit::Toggle::new(
                                    &mut save_exit,
                                    "Save terminal output on exit",
                                )
                                .show(ui)
                                .changed()
                                {
                                    self.settings.save_scrollback_on_exit = save_exit;
                                    self.workers.scrollback_saver.set_enabled(save_exit);
                                    settings_changed = true;
                                }
                                ui.add_space(theme::SP_2);
                                ui.label(ui_kit::muted(
                                    "Preserves terminal scrollback so it is visible when the app restarts.",
                                ));
                            }

                            ui.add_space(theme::SP_4);

                            // Save scrollback on close
                            {
                                let mut save_close = self.settings.save_scrollback_on_close;
                                if ui_kit::Toggle::new(&mut save_close, "Remember closed sessions")
                                    .show(ui)
                                    .changed()
                                {
                                    self.settings.save_scrollback_on_close = save_close;
                                    settings_changed = true;
                                }
                                ui.add_space(theme::SP_2);
                                ui.label(ui_kit::muted(
                                    self.shortcut_tooltip(
                                        "Saves closed terminal sessions so they can be restored later",
                                        AppAction::ReopenClosedSession,
                                    ),
                                ));
                            }

                            ui.add_space(theme::SP_4);

                            // Max closed sessions
                            ui.horizontal(|ui| {
                                ui.label("Max closed sessions to remember:");
                                let mut max = self.settings.max_closed_sessions;
                                if ui
                                    .add(egui::DragValue::new(&mut max).range(settings::CLOSED_SESSIONS_MIN..=settings::CLOSED_SESSIONS_MAX).speed(1.0))
                                    .changed()
                                {
                                    self.settings.max_closed_sessions = max;
                                    settings_changed = true;
                                }
                            });

                            ui.add_space(theme::SP_4);

                            // Tabs above each split. The same toggle as the
                            // View menu and the command palette; it saves
                            // the setting itself.
                            {
                                let mut show = self.settings.show_tab_bar;
                                if ui_kit::Toggle::new(&mut show, "Show tabs above each split")
                                    .show(ui)
                                    .on_hover_text(self.shortcut_tooltip(
                                        "The session list shows every tab either way",
                                        AppAction::ToggleTabBar,
                                    ))
                                    .changed()
                                {
                                    self.toggle_view(AppAction::ToggleTabBar);
                                }
                            }

                            ui.add_space(theme::SP_4);

                            // The title bar in the active workspace's colour.
                            if ui_kit::Toggle::new(
                                &mut self.settings.workspace_color_on_titlebar,
                                TITLEBAR_COLOR_LABEL,
                            )
                            .show(ui)
                            .on_hover_text(TITLEBAR_COLOR_HINT)
                            .changed()
                            {
                                settings_changed = true;
                            }

                            ui.add_space(theme::SP_4);

                            // Left nav and workspace list rows that never
                            // move on their own.
                            settings_changed |= stable_rows_setting(
                                ui,
                                NAV_STABLE_ROWS_LABEL,
                                NAV_STABLE_ROWS_HINT,
                                &mut self.settings.nav_stable_rows,
                            );
                            settings_changed |= stable_rows_setting(
                                ui,
                                WORKSPACE_STABLE_ROWS_LABEL,
                                WORKSPACE_STABLE_ROWS_HINT,
                                &mut self.settings.workspace_stable_rows,
                            );

                            // Show system monitor
                            {
                                let mut show = self.settings.show_sys_monitor;
                                if ui_kit::Toggle::new(&mut show, "Show system monitor in titlebar")
                                    .show(ui)
                                    .changed()
                                {
                                    self.settings.show_sys_monitor = show;
                                    if show {
                                        if self.workers.sys_monitor.is_none() {
                                            self.workers.sys_monitor =
                                                crate::sys_monitor::SysMonitor::spawn(
                                                    ctx.clone(),
                                                    std::time::Duration::from_secs(2),
                                                );
                                        }
                                    } else {
                                        self.workers.sys_monitor = None;
                                    }
                                    settings_changed = true;
                                }
                            }

                            ui.add_space(theme::SP_6);
                            {
                                let sep_rect = ui.allocate_space(egui::vec2(ui.available_width(), 1.0)).1;
                                crate::ui_kit::gradient_separator(ui.painter(), sep_rect);
                            }
                            ui.add_space(theme::SP_4);

                            // Theme picker
                            ui.label(
                                egui::RichText::new("THEME")
                                    .size(theme::FONT_UI_SM)
                                    .color(theme::active().fg_secondary)
                                    .strong(),
                            );
                            ui.add_space(theme::SP_2);
                            let current = self.settings.theme_id;
                            egui::ScrollArea::vertical()
                                .id_salt("settings_theme_scroll")
                                .max_height(160.0)
                                .show(ui, |ui| {
                                    let swatch_outer_w = 52.0 + theme::SP_2 * 2.0;
                                    let swatch_color_h = 20.0;
                                    let label_h = theme::FONT_UI_SM + theme::SP_1;
                                    let swatch_outer_h = swatch_color_h + label_h + theme::SP_2 * 2.0;
                                    let available_w = ui.available_width();
                                    let cols = ((available_w / swatch_outer_w).floor() as usize).max(1);

                                    let themes: Vec<_> = theme::ThemeId::ALL.to_vec();
                                    for row_themes in themes.chunks(cols) {
                                        ui.horizontal(|ui| {
                                            for &id in row_themes {
                                                let t_data = &theme::all_themes()[id.index()];
                                                let is_selected = id == current;
                                                let t_cur = theme::active();

                                                let (outer_rect, resp) = ui.allocate_exact_size(
                                                    egui::vec2(swatch_outer_w, swatch_outer_h),
                                                    egui::Sense::click(),
                                                );

                                                let bg_color = if resp.hovered() {
                                                    t_cur.surface1
                                                } else {
                                                    t_cur.surface0
                                                };
                                                ui.painter().rect_filled(outer_rect, theme::R_MD, bg_color);

                                                if is_selected {
                                                    ui.painter().rect_stroke(
                                                        outer_rect,
                                                        theme::R_MD,
                                                        egui::Stroke::new(theme::STROKE_THIN, t_cur.accent), egui::StrokeKind::Middle,
                                                    );
                                                }

                                                let color_rect = egui::Rect::from_min_size(
                                                    egui::pos2(
                                                        outer_rect.min.x + theme::SP_2,
                                                        outer_rect.min.y + theme::SP_2,
                                                    ),
                                                    egui::vec2(52.0, swatch_color_h),
                                                );
                                                let sw = color_rect.width() / 4.0;
                                                for (i, &color) in [t_data.base, t_data.surface0, t_data.blue, t_data.green]
                                                    .iter()
                                                    .enumerate()
                                                {
                                                    let seg = egui::Rect::from_min_size(
                                                        egui::pos2(
                                                            color_rect.min.x + i as f32 * sw,
                                                            color_rect.min.y,
                                                        ),
                                                        egui::vec2(sw, swatch_color_h),
                                                    );
                                                    let rounding = if i == 0 {
                                                        egui::CornerRadius {
                                                            nw: theme::R_SM,
                                                            sw: theme::R_SM,
                                                            ne: theme::R_NONE,
                                                            se: theme::R_NONE,
                                                        }
                                                    } else if i == 3 {
                                                        egui::CornerRadius {
                                                            nw: theme::R_NONE,
                                                            sw: theme::R_NONE,
                                                            ne: theme::R_SM,
                                                            se: theme::R_SM,
                                                        }
                                                    } else {
                                                        egui::CornerRadius::ZERO
                                                    };
                                                    ui.painter().rect_filled(seg, rounding, color);
                                                }

                                                let name_color = if is_selected {
                                                    t_cur.text
                                                } else {
                                                    t_cur.fg_muted
                                                };
                                                let name_color = theme::readable_on(name_color, bg_color);
                                                let name_pos = egui::pos2(
                                                    color_rect.min.x,
                                                    color_rect.max.y + theme::SP_1,
                                                );
                                                ui.painter().text(
                                                    name_pos,
                                                    egui::Align2::LEFT_TOP,
                                                    id.name(),
                                                    egui::FontId::proportional(theme::FONT_UI_SM),
                                                    name_color,
                                                );

                                                if resp.clicked() && !is_selected {
                                                    self.settings.theme_id = id;
                                                    theme::set_theme(id);
                                                    settings_changed = true;
                                                }
                                            }
                                        });
                                        ui.add_space(theme::SP_1);
                                    }
                                });

                            // ── Terminal ──────────────────────────────────────────
                            ui.add_space(theme::SP_6);
                            {
                                let sep_rect = ui.allocate_space(egui::vec2(ui.available_width(), 1.0)).1;
                                crate::ui_kit::gradient_separator(ui.painter(), sep_rect);
                            }
                            ui.add_space(theme::SP_4);
                            ui.label(
                                egui::RichText::new("TERMINAL")
                                    .size(theme::FONT_UI_SM)
                                    .color(theme::active().fg_secondary)
                                    .strong(),
                            );
                            ui.add_space(theme::SP_2);

                            // Font size
                            ui.horizontal(|ui| {
                                ui.label("Font size:");
                                let mut fs = self.settings.font_size;
                                if ui
                                    .add(egui::DragValue::new(&mut fs).range(8.0..=28.0).speed(0.1))
                                    .changed()
                                {
                                    self.settings.font_size = fs;
                                    settings_changed = true;
                                }
                            });
                            ui.add_space(theme::SP_2);

                            // Scrollback lines
                            ui.horizontal(|ui| {
                                ui.label("Scrollback lines:");
                                let mut sl = self.settings.scrollback_lines;
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut sl)
                                            .range(1_000..=1_000_000)
                                            .speed(1000.0),
                                    )
                                    .changed()
                                {
                                    self.settings.scrollback_lines = sl;
                                    settings_changed = true;
                                }
                            });
                            ui.add_space(theme::SP_2);

                            // Cursor style
                            ui.horizontal(|ui| {
                                ui.label("Cursor:");
                                let styles = [
                                    CursorStyle::Block,
                                    CursorStyle::Underline,
                                    CursorStyle::Beam,
                                ];
                                let names = ["Block", "Underline", "Beam"];
                                for (style, name) in styles.iter().zip(names.iter()) {
                                    if ui
                                        .selectable_label(
                                            self.settings.cursor_style == *style,
                                            *name,
                                        )
                                        .clicked()
                                    {
                                        self.settings.cursor_style = *style;
                                        settings_changed = true;
                                    }
                                }
                            });
                            ui.add_space(theme::SP_2);

                            // Cursor blink
                            {
                                let mut blink = self.settings.cursor_blink;
                                if ui_kit::Toggle::new(&mut blink, "Cursor blink")
                                    .show(ui)
                                    .changed() {
                                    self.settings.cursor_blink = blink;
                                    settings_changed = true;
                                }
                            }
                            ui.add_space(theme::SP_2);

                            // Scroll on output
                            {
                                let mut soo = self.settings.scroll_on_output;
                                if ui_kit::Toggle::new(&mut soo, "Scroll to bottom on new output")
                                    .show(ui)
                                    .changed()
                                {
                                    self.settings.scroll_on_output = soo;
                                    settings_changed = true;
                                }
                            }
                            ui.add_space(theme::SP_2);

                            // Scroll lines per tick
                            ui.horizontal(|ui| {
                                ui.label("Lines per scroll tick:").on_hover_text(
                                    "How far one mouse wheel notch scrolls. A touchpad that reports exact distances (macOS, Wayland) follows your fingers instead.",
                                );
                                let mut sl = self.settings.scroll_lines;
                                if ui
                                    .add(egui::DragValue::new(&mut sl).range(1..=20).speed(0.1))
                                    .changed()
                                {
                                    self.settings.scroll_lines = sl;
                                    settings_changed = true;
                                }
                            });
                            ui.add_space(theme::SP_2);

                            // Default shell
                            {
                                let shell_display = self
                                    .settings
                                    .default_shell
                                    .clone()
                                    .unwrap_or_else(|| "Auto-detect".to_string());
                                let shells: Vec<String> = self
                                    .available_shells
                                    .iter()
                                    .map(|s| s.display_name().to_string())
                                    .collect();
                                ui.horizontal(|ui| {
                                    ui.label("Default shell:");
                                    egui::ComboBox::from_id_salt(self.vp_id("settings_shell"))
                                        .selected_text(&shell_display)
                                        .show_ui(ui, |ui| {
                                            if ui
                                                .selectable_label(
                                                    self.settings.default_shell.is_none(),
                                                    "Auto-detect",
                                                )
                                                .clicked()
                                            {
                                                self.settings.default_shell = None;
                                                settings_changed = true;
                                            }
                                            for name in &shells {
                                                let is_sel = self.settings.default_shell.as_deref()
                                                    == Some(name.as_str());
                                                if ui.selectable_label(is_sel, name).clicked() {
                                                    self.settings.default_shell =
                                                        Some(name.clone());
                                                    settings_changed = true;
                                                }
                                            }
                                        });
                                });
                            }

                            // ── Logging ──────────────────────────────────────────
                            ui.add_space(theme::SP_6);
                            {
                                let sep_rect = ui.allocate_space(egui::vec2(ui.available_width(), 1.0)).1;
                                crate::ui_kit::gradient_separator(ui.painter(), sep_rect);
                            }
                            ui.add_space(theme::SP_4);
                            ui.label(
                                egui::RichText::new("LOGGING")
                                    .size(theme::FONT_UI_SM)
                                    .color(theme::active().fg_secondary)
                                    .strong(),
                            );
                            ui.add_space(theme::SP_2);

                            ui.horizontal(|ui| {
                                ui.label("Log level:");
                                let current_level = self.settings.log_level;
                                egui::ComboBox::from_id_salt(self.vp_id("settings_log_level"))
                                    .selected_text(current_level.name())
                                    .show_ui(ui, |ui| {
                                        for &level in crate::logging::LogLevel::ALL {
                                            let resp = ui.selectable_label(
                                                current_level == level,
                                                format!("{} — {}", level.name(), level.description()),
                                            );
                                            if resp.clicked() && current_level != level {
                                                self.settings.log_level = level;
                                                settings_changed = true;
                                            }
                                        }
                                    });
                            });
                            ui.add_space(theme::SP_2);
                            ui.label(ui_kit::muted(
                                "Changes take effect on restart. Override with RUST_LOG env var.",
                            ));
                            ui.add_space(theme::SP_2);
                            if ui.small_button("Open log folder").clicked() {
                                if let Some(dir) = crate::logging::log_dir() {
                                    let _ = std::fs::create_dir_all(&dir);
                                    let _ = crate::desktop::desktop().open(dir.as_os_str());
                                }
                            }

                            // ── About / Updates ───────────────────────────────────
                            ui.add_space(theme::SP_6);
                            {
                                let sep_rect = ui.allocate_space(egui::vec2(ui.available_width(), 1.0)).1;
                                crate::ui_kit::gradient_separator(ui.painter(), sep_rect);
                            }
                            ui.add_space(theme::SP_4);
                            ui.label(
                                egui::RichText::new("ABOUT")
                                    .size(theme::FONT_UI_SM)
                                    .color(theme::active().fg_secondary)
                                    .strong(),
                            );
                            ui.add_space(theme::SP_2);
                            ui.horizontal(|ui| {
                                ui.label(format!("Version {}", shown_version()));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if let Some(ref uc) = self.workers.update_checker {
                                            let update_state = uc.state();
                                            match &update_state.status {
                                                UpdateStatus::Checking => {
                                                    ui.spinner();
                                                    ui.label("Checking\u{2026}");
                                                }
                                                UpdateStatus::UpToDate => {
                                                    ui.label(
                                                        egui::RichText::new("Up to date")
                                                            .size(theme::FONT_UI_MD)
                                                            .color(theme::active().success),
                                                    );
                                                    if ui.small_button("Check again").clicked() {
                                                        uc.trigger_check();
                                                    }
                                                }
                                                UpdateStatus::UpdateAvailable {
                                                    version, ..
                                                } => {
                                                    if ui
                                                        .button(format!("Update to v{version}"))
                                                        .clicked()
                                                    {
                                                        uc.start_update();
                                                    }
                                                }
                                                UpdateStatus::Downloading { progress_pct } => {
                                                    ui.add(
                                                        egui::ProgressBar::new(
                                                            progress_pct / 100.0,
                                                        )
                                                        .text("Downloading\u{2026}"),
                                                    );
                                                }
                                                #[cfg(target_os = "macos")]
                                                UpdateStatus::Installing { message } => {
                                                    ui.spinner();
                                                    ui.label(*message);
                                                }
                                                UpdateStatus::RestartRequired => {
                                                    if ui
                                                        .button("Restart to finish update")
                                                        .clicked()
                                                    {
                                                        self.request_restart(ui.ctx());
                                                    }
                                                }
                                                UpdateStatus::Error(msg) => {
                                                    // Right-to-left: the button goes first so a long
                                                    // message (e.g. from brew) truncates into the
                                                    // remaining width; egui shows it whole on hover.
                                                    if ui.small_button("Retry").clicked() {
                                                        uc.trigger_check();
                                                    }
                                                    ui.add(
                                                        egui::Label::new(
                                                            egui::RichText::new(msg)
                                                                .size(theme::FONT_UI_SM)
                                                                .color(theme::active().error),
                                                        )
                                                        .truncate(),
                                                    );
                                                }
                                                _ => {
                                                    if ui.button("Check for updates").clicked() {
                                                        uc.trigger_check();
                                                    }
                                                }
                                            }
                                        } else {
                                            ui.label("Update checker unavailable");
                                        }
                                    },
                                );
                            });
                        }); // end ScrollArea
                },
            );
            if dialog_resp.dismissed {
                close_settings = true;
            }

            // Persist last_update_check timestamp
            if let Some(ref uc) = self.workers.update_checker {
                let us = uc.state();
                if us.last_check != self.settings.last_update_check {
                    self.settings.last_update_check = us.last_check;
                    settings_changed = true;
                }
            }

            if settings_changed {
                self.settings_saved = self.settings.save().then(crate::clock::now);
                crate::app::state::apply_theme_visuals(ctx);
                self.cached_cell_size = None;
            }
            if close_settings {
                self.show_settings = false;
            }
        }

        // ── Shortcut help overlay ──────────────────────────────────────────
        if self.show_shortcut_help {
            let mut close_help = false;
            let dialog_h = (ctx.content_rect().height() * 0.72).clamp(300.0, 560.0);

            let help_resp = ui_kit::dialog(
                ctx,
                self.vp_id("shortcut"),
                ui_kit::DialogConfig {
                    width: ui_kit::DialogWidth::Responsive {
                        pct: 0.55,
                        min: 400.0,
                        max: 680.0,
                    },
                    max_height: dialog_h,
                    anchor: ui_kit::DialogAnchor::Center,
                    ..Default::default()
                },
                |ui| {
                    if ui_kit::dialog_header_with_close(ui, "Keyboard Shortcuts") {
                        close_help = true;
                    }
                    ui.add_space(theme::SP_2);

                    egui::ScrollArea::vertical()
                        .id_salt("shortcuts_scroll")
                        .max_height(dialog_h - 60.0)
                        .show(ui, |ui| {
                            let t = theme::active();
                            let groups = self.shortcut_registry.groups();
                            let os_reserved: Vec<AppAction> = groups
                                .iter()
                                .flat_map(|g| g.entries.iter().map(|(a, _)| *a))
                                .filter(|a| self.shortcut_registry.is_os_reserved(*a))
                                .collect();
                            let side_by_side = ui.available_width() >= TWO_COLUMNS_MIN_W;
                            let columns = if side_by_side { 2 } else { 1 };
                            let in_each = groups.len().div_ceil(columns).max(1);

                            ui.columns(columns, |cols| {
                                for (col, groups) in cols.iter_mut().zip(groups.chunks(in_each)) {
                                    for group in groups {
                                        if group.entries.is_empty() {
                                            continue;
                                        }
                                        col.add_space(theme::SP_3);
                                        col.label(
                                            egui::RichText::new(group.name)
                                                .strong()
                                                .size(theme::FONT_UI_MD)
                                                .color(t.fg_path),
                                        );
                                        col.add_space(theme::SP_1);
                                        for (action, shortcut) in &group.entries {
                                            let note = os_reserved.contains(action);
                                            shortcut_row(
                                                col,
                                                action.description(),
                                                &shortcut.label(),
                                                note,
                                            );
                                        }
                                    }
                                }
                            });

                            ui.add_space(theme::SP_4);
                            {
                                let sep_rect =
                                    ui.allocate_space(egui::vec2(ui.available_width(), 1.0)).1;
                                crate::ui_kit::gradient_separator(ui.painter(), sep_rect);
                            }
                            ui.add_space(theme::SP_2);
                            ui.horizontal(|ui| {
                                let t = theme::active();
                                ui_kit::Badge::new(&format!(
                                    "{}Arrow",
                                    crate::shortcuts::alt_modifier_label()
                                ))
                                .show(ui);
                                ui.label(
                                    egui::RichText::new("Move focus between split panes")
                                        .size(theme::FONT_UI_SM)
                                        .color(t.overlay0),
                                );
                            });
                        });
                },
            );
            if help_resp.dismissed {
                close_help = true;
            }
            if close_help {
                self.show_shortcut_help = false;
            }
        }
    }
}

/// The shortcut sheet has two columns from this width on.
const TWO_COLUMNS_MIN_W: f32 = 400.0;

/// One line of the shortcut sheet: what is done, ending in "…" where it has
/// no room, and its keys at the right.
fn shortcut_row(ui: &mut egui::Ui, description: &str, keys: &str, os_reserved: bool) {
    let t = theme::active();
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui_kit::Badge::new(keys).show(ui);
            if os_reserved {
                let warning_fg = theme::ensure_readable(t.yellow_rgb, t.surface0_rgb);
                ui.label(
                    egui::RichText::new(super::titlebar::OS_RESERVED_NOTE)
                        .size(theme::FONT_UI_SM)
                        .color(warning_fg),
                )
                .on_hover_text(super::titlebar::OS_RESERVED_HELP);
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let description = egui::RichText::new(description)
                    .size(theme::FONT_UI_MD)
                    .color(t.text);
                ui.add(egui::Label::new(description).truncate());
            });
        });
    });
}

/// The version the About section gives. Scenarios give a fixed one, so that
/// a release changes none of their recordings.
fn shown_version() -> &'static str {
    #[cfg(feature = "testkit")]
    if crate::app::testkit::is_running() {
        return "0.0.0";
    }
    env!("CARGO_PKG_VERSION")
}
