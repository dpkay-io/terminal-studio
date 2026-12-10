use super::super::pane::{PaneContent, RightTab};
use super::super::window_state;
use super::super::App;
use super::update_pill::{self, PillAction};
use crate::shortcuts::AppAction;
use crate::theme;
use crate::ui_kit;
use std::time::Duration;

/// Shown wherever a binding is listed that the OS takes first.
pub(in crate::app) const OS_RESERVED_NOTE: &str = "used by the system";
/// Hover text explaining how to resolve an OS-reserved binding.
pub(in crate::app) const OS_RESERVED_HELP: &str = "The operating system takes this shortcut before Terminal Studio sees it. Turn it off in the system's keyboard shortcut settings, or change it in keybindings.json.";

fn paint_titlebar_title(
    ui: &egui::Ui,
    clipped: &egui::Painter,
    r: egui::Rect,
    session_title: &Option<String>,
    ws_name: &Option<String>,
    git_branch: &Option<String>,
    text: TitlebarText,
) {
    let title_font = egui::FontId::proportional(theme::FONT_UI_MD);
    let branch_font = egui::FontId::proportional(theme::FONT_UI_SM);
    let (bright, dim, extra_dim) = (text.primary, text.secondary, text.tertiary);

    let branch_text = git_branch
        .as_ref()
        .filter(|b| !b.is_empty())
        .map(|b| format!("  \u{2387} {b}"));

    let mut segments: Vec<(std::sync::Arc<egui::Galley>, egui::Color32)> = Vec::new();

    match (session_title, ws_name) {
        (Some(session), Some(ws)) => {
            segments.push((
                ui.fonts_mut(|f| f.layout_no_wrap(session.clone(), title_font.clone(), bright)),
                bright,
            ));
            segments.push((
                ui.fonts_mut(|f| f.layout_no_wrap(" \u{00b7} ".into(), title_font.clone(), dim)),
                dim,
            ));
            segments.push((
                ui.fonts_mut(|f| f.layout_no_wrap(ws.clone(), title_font.clone(), dim)),
                dim,
            ));
            if let Some(ref bt) = branch_text {
                segments.push((
                    ui.fonts_mut(|f| f.layout_no_wrap(bt.clone(), branch_font.clone(), extra_dim)),
                    extra_dim,
                ));
            }
        }
        (Some(session), None) => {
            segments.push((
                ui.fonts_mut(|f| f.layout_no_wrap(session.clone(), title_font.clone(), bright)),
                bright,
            ));
        }
        (None, Some(ws)) => {
            segments.push((
                ui.fonts_mut(|f| {
                    f.layout_no_wrap("Terminal Studio".into(), title_font.clone(), dim)
                }),
                dim,
            ));
            segments.push((
                ui.fonts_mut(|f| f.layout_no_wrap(" \u{00b7} ".into(), title_font.clone(), dim)),
                dim,
            ));
            segments.push((
                ui.fonts_mut(|f| f.layout_no_wrap(ws.clone(), title_font.clone(), bright)),
                bright,
            ));
            if let Some(ref bt) = branch_text {
                segments.push((
                    ui.fonts_mut(|f| f.layout_no_wrap(bt.clone(), branch_font.clone(), extra_dim)),
                    extra_dim,
                ));
            }
        }
        (None, None) => {
            segments.push((
                ui.fonts_mut(|f| {
                    f.layout_no_wrap("Terminal Studio".into(), title_font.clone(), dim)
                }),
                dim,
            ));
        }
    }

    let total_w: f32 = segments.iter().map(|(g, _)| g.size().x).sum();
    let mut x = r.center().x - total_w / 2.0;
    for (galley, color) in segments {
        let y = r.center().y - galley.size().y / 2.0;
        let w = galley.size().x;
        clipped.galley(egui::pos2(x, y), galley, color);
        x += w;
    }
}

/// The title bar's text colours on its background, every one readable
/// there (`theme::CONTRAST_AA`) whatever colour the workspace has.
#[derive(Clone, Copy, Debug)]
struct TitlebarText {
    /// The session title, icons and the system monitor.
    primary: egui::Color32,
    /// The workspace name, the button hints and the network rate.
    secondary: egui::Color32,
    /// The git branch.
    tertiary: egui::Color32,
}

impl TitlebarText {
    /// Text on `bg`, starting from `preferred` for the main text.
    fn new(bg: [u8; 3], preferred: egui::Color32) -> Self {
        let primary = theme::faded_text_on(preferred, bg, 0.0);
        Self {
            primary,
            secondary: theme::faded_text_on(primary, bg, theme::TEXT_FADE_SECONDARY),
            tertiary: theme::faded_text_on(primary, bg, theme::TEXT_FADE_TERTIARY),
        }
    }

    /// The icon and hint colours of a title bar button whose own
    /// background (`surface1`, while hovered or open) shows by `on_button`
    /// (0 = the title bar's colour, 1 = the button's): the theme's colours
    /// for that surface, not the workspace's.
    fn on_button(&self, on_button: f32) -> (egui::Color32, egui::Color32) {
        let t = theme::active();
        (
            theme::lerp_color(self.primary, t.fg_secondary, on_button),
            theme::lerp_color(self.secondary, t.subtext0, on_button),
        )
    }
}

/// The colour the title bar takes: the active workspace's, unless the user
/// turned that off (`workspace_color_on_titlebar`); None = the theme's.
fn titlebar_tint(workspace_color: Option<[u8; 3]>, enabled: bool) -> Option<[u8; 3]> {
    workspace_color.filter(|_| enabled)
}

impl App {
    pub(in crate::app) fn shortcut_tooltip(&self, desc: &str, action: AppAction) -> String {
        match self.shortcut_registry.label_for(action) {
            Some(label) if self.shortcut_registry.is_os_reserved(action) => {
                format!("{desc} ({label}, {OS_RESERVED_NOTE})")
            }
            Some(label) => format!("{desc} ({label})"),
            None => desc.to_string(),
        }
    }
    pub(in crate::app) fn render_titlebar(&mut self, root_ui: &mut egui::Ui) {
        let ctx = &root_ui.ctx().clone();
        // Request an extra repaint the frame after the window gains focus so that
        // any stale wgpu surface frames (visible as a distorted first frame after
        // restoring from the taskbar) are immediately replaced with a correct one.
        // Per-window: each viewport tracks its own focus state.
        {
            let focused = ctx.input(|i| i.focused);
            if focused && !self.was_focused {
                ctx.request_repaint_after(Duration::from_millis(16));
            }
            self.was_focused = focused;
        }

        // ── Track last active pane per group ───────────────────────────────
        self.track_active_pane_group();

        // Validate current right_tab; fall back to Directory if stale
        {
            let keep = match &self.right_tab {
                RightTab::Directory => true,
                RightTab::GitDiff => self
                    .active_pane_cwd()
                    .and_then(|cwd| self.watch_state.as_ref()?.dir_data.get(&cwd))
                    .map(|d| d.is_git())
                    .unwrap_or(false),
                RightTab::Markdown(p) => self
                    .shown_md_tabs
                    .get(&self.active_group)
                    .is_some_and(|tabs| tabs.contains(p)),
            };
            if !keep {
                self.right_tab = RightTab::Directory;
            }
        }

        // ── Update window title with active session + workspace ────────────
        let active_session_title: Option<String> = self
            .pane_state
            .active_pane_id
            .and_then(|pid| self.pane_state.find(pid))
            .and_then(|pane| match &pane.content {
                PaneContent::Terminal(sid) => {
                    let sid = *sid;
                    self.session_state
                        .sessions
                        .iter()
                        .find(|e| e.id == sid)
                        .map(|e| self.session_label(e))
                }
                PaneContent::FileEditor(ed) => ed
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned()),
                PaneContent::FileDiff(d) => d
                    .path
                    .file_name()
                    .map(|n| format!("diff: {}", n.to_string_lossy())),
                PaneContent::NoteEditor(ne) => Some(self.note_title(ne.workspace_id)),
                PaneContent::ConflictResolver(cr) => cr
                    .path
                    .file_name()
                    .map(|n| format!("conflict: {}", n.to_string_lossy())),
                PaneContent::DeferredTerminal { .. } => None,
            });
        // The focused tab's workspace, the one its row, tab and split header
        // show (`App::shown_workspace`); read once for the whole title bar.
        let shown_ws: Option<(u64, String, [u8; 3])> = self
            .shown_workspace()
            .map(|w| (w.id, w.name.clone(), w.color));
        let ws_name_for_title = shown_ws.as_ref().map(|(_, name, _)| name.clone());
        let ws_title: String = match (&active_session_title, &ws_name_for_title) {
            (Some(session), Some(ws)) => format!("{session} — {ws}"),
            (Some(session), None) => session.clone(),
            (None, Some(ws)) => format!("Terminal Studio — {ws}"),
            (None, None) => "Terminal Studio".to_string(),
        };
        let active_ws_color = titlebar_tint(
            shown_ws.as_ref().map(|&(_, _, color)| color),
            self.settings.workspace_color_on_titlebar,
        );
        // Only send the title command when it changes. Sending every frame
        // produces a SetWindowTextW syscall on Windows for no reason.
        if self.last_title_sent.as_deref() != Some(ws_title.as_str()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(ws_title.clone()));
            self.last_title_sent = Some(ws_title.clone());
        }

        // ── Custom titlebar ─────────────────────────────────────────────────
        let tb_bg = match active_ws_color {
            Some(c) => theme::from_rgb(c),
            None => theme::active().bg_panel_fill,
        };
        let tb_text = TitlebarText::new(
            [tb_bg.r(), tb_bg.g(), tb_bg.b()],
            active_ws_color
                .map(theme::text_on)
                .unwrap_or(theme::active().subtext1),
        );
        let tb_fg = tb_text.primary;

        egui::Panel::top(self.vp_id("titlebar"))
            .exact_size(theme::TITLEBAR_H)
            .frame(egui::Frame::NONE.fill(tb_bg))
            .show(root_ui, |ui| {
                let r = ui.max_rect();
                let painter = ui.painter().clone();

                // Bottom border
                painter.line_segment(
                    [egui::pos2(r.min.x, r.max.y), egui::pos2(r.max.x, r.max.y)],
                    egui::Stroke::new(theme::STROKE_THIN, theme::active().border_subtle),
                );

                // Drag the whole bar to move the window; double-click to maximize/restore
                let drag_resp =
                    ui.interact(r, self.vp_id("tb_drag"), egui::Sense::click_and_drag());
                let fullscreen = ctx.input(|i| window_state::is_fullscreen(i.viewport()));
                if drag_resp.dragged() && !fullscreen {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if drag_resp.double_clicked() && !fullscreen {
                    window_state::toggle_maximized(ctx);
                }

                // ── macOS: traffic lights on the left ──────────────────────
                #[cfg(target_os = "macos")]
                {
                    let btn_y = r.center().y;
                    // hover_any: show colour only when any circle is hovered
                    let hover_pos = ctx.input(|i| i.pointer.hover_pos());
                    let hover_any = hover_pos
                        .map(|p| {
                            [18.0_f32, 38.0, 58.0].iter().any(|&ox| {
                                (p.x - (r.min.x + ox)).abs() < 8.0 && (p.y - btn_y).abs() < 8.0
                            })
                        })
                        .unwrap_or(false);

                    let circles: &[(f32, egui::Color32, usize)] = &[
                        (r.min.x + 18.0, egui::Color32::from_rgb(255, 96, 89), 0), // close
                        (r.min.x + 38.0, egui::Color32::from_rgb(255, 189, 68), 1), // minimize
                        (r.min.x + 58.0, egui::Color32::from_rgb(39, 201, 63), 2), // maximize
                    ];
                    for &(cx, color, idx) in circles {
                        let pos = egui::pos2(cx, btn_y);
                        let brect = egui::Rect::from_center_size(pos, egui::vec2(14.0, 14.0));
                        let resp = ui.interact(
                            brect,
                            self.vp_id("tb_mac").with(idx),
                            egui::Sense::click(),
                        );
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        let fill = if hover_any {
                            color
                        } else {
                            theme::active().overlay0
                        };
                        painter.circle_filled(pos, 6.0, fill);
                        if resp.clicked() {
                            match idx {
                                0 => {
                                    if self.current_window_id.is_some() {
                                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                    } else if self.session_state.sessions.is_empty() {
                                        self.quit_app(ctx);
                                    } else {
                                        self.show_quit_confirm = true;
                                    }
                                }
                                1 => window_state::minimize(ctx),
                                _ if ctx.input(|i| i.modifiers.alt) => {
                                    // Option+green is the macOS convention for zoom.
                                    window_state::toggle_maximized(ctx);
                                }
                                _ => window_state::toggle_fullscreen(ctx),
                            }
                        }
                    }
                    // Left panel toggle (after traffic lights)
                    let mac_btn_w = 28.0_f32;
                    let mac_icon_sz = theme::FONT_UI_LG;
                    let left_tbr = egui::Rect::from_min_size(
                        egui::pos2(r.min.x + 72.0, r.min.y),
                        egui::vec2(mac_btn_w, r.height()),
                    );
                    let left_resp = ui_kit::icon_button(
                        ui,
                        self.vp_id("tb_left_toggle"),
                        left_tbr,
                        "≡",
                        mac_icon_sz,
                        tb_fg,
                        ui_kit::IconButtonStyle::Toggle {
                            active: self.show_left_panel,
                        },
                    );
                    if left_resp.clicked() {
                        self.toggle_view(AppAction::ToggleLeftSidebar);
                    }
                    left_resp.on_hover_text(
                        self.shortcut_tooltip("Toggle sidebar", AppAction::ToggleLeftSidebar),
                    );

                    // Switcher button (after left toggle)
                    {
                        let hint_text = self
                            .shortcut_registry
                            .label_for(AppAction::OpenQuickSwitcher)
                            .unwrap_or("");
                        let hint_font = egui::FontId::proportional(theme::FONT_UI_XS);
                        let hint_galley =
                            painter.layout_no_wrap(hint_text.to_string(), hint_font.clone(), tb_fg);
                        let hint_w = if self.show_quick_switcher {
                            0.0
                        } else {
                            hint_galley.size().x + theme::SP_3
                        };
                        let total_w = mac_btn_w + hint_w;
                        let sw_tbr = egui::Rect::from_min_size(
                            egui::pos2(r.min.x + 72.0 + mac_btn_w, r.min.y),
                            egui::vec2(total_w, r.height()),
                        );
                        let sw_resp =
                            ui.interact(sw_tbr, self.vp_id("tb_switcher"), egui::Sense::click());
                        if sw_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        let sw_hover_t = crate::app::ui::animation::animated_hover(
                            ui.ctx(),
                            self.vp_id("tb_switcher"),
                            sw_resp.hovered(),
                        );
                        let sw_bg = if self.show_quick_switcher {
                            theme::active().surface2
                        } else {
                            theme::lerp_color(
                                egui::Color32::TRANSPARENT,
                                theme::active().surface1,
                                sw_hover_t,
                            )
                        };
                        painter.rect_filled(sw_tbr, theme::R_MD, sw_bg);
                        let icon_center =
                            egui::pos2(sw_tbr.min.x + mac_btn_w * 0.5, sw_tbr.center().y);
                        // Open, the button shows its own background.
                        let sw_on_button = if self.show_quick_switcher {
                            1.0
                        } else {
                            sw_hover_t
                        };
                        let (sw_icon_color, sw_hint_color) = tb_text.on_button(sw_on_button);
                        painter.text(
                            icon_center,
                            egui::Align2::CENTER_CENTER,
                            "\u{21C6}",
                            egui::FontId::proportional(mac_icon_sz),
                            sw_icon_color,
                        );
                        if !self.show_quick_switcher {
                            let hint_x = sw_tbr.min.x + mac_btn_w + theme::SP_1;
                            painter.text(
                                egui::pos2(hint_x, sw_tbr.center().y),
                                egui::Align2::LEFT_CENTER,
                                hint_text,
                                hint_font,
                                sw_hint_color,
                            );
                        }
                        if sw_resp.clicked() {
                            self.toggle_view(AppAction::OpenQuickSwitcher);
                        }
                        sw_resp.on_hover_text(
                            self.shortcut_tooltip("Switcher", AppAction::OpenQuickSwitcher),
                        );
                    }

                    // Recently Closed Sessions button (macOS, after settings from right)
                    {
                        let rc_mac_x = r.max.x - mac_btn_w * 3.0;
                        let rc_tbr = egui::Rect::from_min_size(
                            egui::pos2(rc_mac_x, r.min.y),
                            egui::vec2(mac_btn_w, r.height()),
                        );
                        let rc_resp = ui_kit::icon_button(
                            ui,
                            self.vp_id("tb_closed_sessions"),
                            rc_tbr,
                            "\u{23EA}",
                            mac_icon_sz,
                            tb_fg,
                            ui_kit::IconButtonStyle::Toggle {
                                active: self.show_closed_sessions,
                            },
                        );
                        if rc_resp.clicked() {
                            self.toggle_view(AppAction::ReopenClosedSession);
                        }
                        rc_resp.on_hover_text(self.shortcut_tooltip(
                            "Recently closed sessions",
                            AppAction::ReopenClosedSession,
                        ));
                    }

                    // Gear / Settings (rightmost on macOS)
                    let gear_mac_tbr = egui::Rect::from_min_size(
                        egui::pos2(r.max.x - mac_btn_w, r.min.y),
                        egui::vec2(mac_btn_w, r.height()),
                    );
                    let gear_mac_resp = ui_kit::icon_button(
                        ui,
                        self.vp_id("tb_settings"),
                        gear_mac_tbr,
                        "⚙",
                        mac_icon_sz,
                        tb_fg,
                        ui_kit::IconButtonStyle::Toggle {
                            active: self.show_settings,
                        },
                    );
                    if gear_mac_resp.clicked() {
                        self.toggle_view(AppAction::OpenSettings);
                    }
                    gear_mac_resp
                        .on_hover_text(self.shortcut_tooltip("Settings", AppAction::OpenSettings));

                    // Right panel toggle (macOS) — just before settings
                    let mac_right_toggle_x = r.max.x - mac_btn_w * 2.0;
                    {
                        let right_tbr = egui::Rect::from_min_size(
                            egui::pos2(mac_right_toggle_x, r.min.y),
                            egui::vec2(mac_btn_w, r.height()),
                        );
                        let right_resp = ui_kit::icon_button(
                            ui,
                            self.vp_id("tb_right_toggle"),
                            right_tbr,
                            "⊞",
                            mac_icon_sz,
                            tb_fg,
                            ui_kit::IconButtonStyle::Toggle {
                                active: self.show_right_panel,
                            },
                        );
                        if right_resp.clicked() {
                            self.toggle_view(AppAction::ToggleRightSidebar);
                        }
                        right_resp.on_hover_text(
                            self.shortcut_tooltip("Toggle explorer", AppAction::ToggleRightSidebar),
                        );
                    }

                    // Keyboard shortcuts button (macOS) with hint label
                    let mac_kb_btn_x;
                    {
                        let hint_text = self
                            .shortcut_registry
                            .label_for(AppAction::ToggleShortcutHelp)
                            .unwrap_or("");
                        let hint_font = egui::FontId::proportional(theme::FONT_UI_XS);
                        let hint_galley =
                            painter.layout_no_wrap(hint_text.to_string(), hint_font.clone(), tb_fg);
                        let hint_w = if self.show_shortcut_help {
                            0.0
                        } else {
                            hint_galley.size().x + theme::SP_3
                        };
                        let total_w = mac_btn_w + hint_w;
                        let kb_x = mac_right_toggle_x - total_w;
                        mac_kb_btn_x = kb_x;
                        let kb_tbr = egui::Rect::from_min_size(
                            egui::pos2(kb_x, r.min.y),
                            egui::vec2(total_w, r.height()),
                        );
                        let kb_resp =
                            ui.interact(kb_tbr, self.vp_id("tb_shortcuts"), egui::Sense::click());
                        let kb_hover_t = crate::app::ui::animation::animated_hover(
                            ui.ctx(),
                            self.vp_id("tb_shortcuts"),
                            kb_resp.hovered(),
                        );
                        let bg = if self.show_shortcut_help {
                            theme::active().surface1
                        } else {
                            theme::lerp_color(
                                egui::Color32::TRANSPARENT,
                                theme::active().surface1,
                                kb_hover_t,
                            )
                        };
                        painter.rect_filled(kb_tbr, theme::R_MD, bg);
                        let icon_center =
                            egui::pos2(kb_tbr.max.x - mac_btn_w * 0.5, kb_tbr.center().y);
                        // Open, the button shows its own background.
                        let kb_on_button = if self.show_shortcut_help {
                            1.0
                        } else {
                            kb_hover_t
                        };
                        let (kb_icon_color, kb_hint_color) = tb_text.on_button(kb_on_button);
                        painter.text(
                            icon_center,
                            egui::Align2::CENTER_CENTER,
                            "⌨",
                            egui::FontId::proportional(mac_icon_sz),
                            kb_icon_color,
                        );
                        if !self.show_shortcut_help {
                            let hint_x = kb_tbr.min.x + theme::SP_2;
                            painter.text(
                                egui::pos2(hint_x, kb_tbr.center().y),
                                egui::Align2::LEFT_CENTER,
                                hint_text,
                                hint_font,
                                kb_hint_color,
                            );
                        }
                        if kb_resp.clicked() {
                            self.toggle_view(AppAction::ToggleShortcutHelp);
                        }
                        kb_resp.on_hover_text(
                            self.shortcut_tooltip(
                                "Keyboard shortcuts",
                                AppAction::ToggleShortcutHelp,
                            ),
                        );
                    }

                    // System monitor widget — before keyboard shortcuts
                    let sysmon_w = if self.settings.show_sys_monitor {
                        theme::SYSMON_W
                    } else {
                        0.0
                    };
                    let sysmon_mac_x = mac_kb_btn_x - sysmon_w;
                    if self.settings.show_sys_monitor {
                        let sr = egui::Rect::from_min_size(
                            egui::pos2(sysmon_mac_x, r.min.y),
                            egui::vec2(theme::SYSMON_W, r.height()),
                        );
                        self.paint_sys_monitor(&painter, sr, tb_fg, tb_text.secondary);
                    }

                    // Update pill (macOS) — left of sys monitor when visible
                    self.paint_update_pill(ui, &painter, r, sysmon_mac_x);

                    // Title centered — clipped to avoid overlapping traffic lights and right buttons
                    let mac_clip_min_x =
                        r.min.x + 72.0 + mac_btn_w * 2.0 + theme::TITLEBAR_ICON_GAP;
                    let mac_clip_max_x = sysmon_mac_x - theme::TITLEBAR_ICON_GAP;
                    let mac_clip_rect = egui::Rect::from_min_max(
                        egui::pos2(mac_clip_min_x, r.min.y),
                        egui::pos2(mac_clip_max_x, r.max.y),
                    );
                    let mac_clipped = painter.with_clip_rect(mac_clip_rect);
                    let ws_name = ws_name_for_title.clone();
                    let ws_id = shown_ws.as_ref().map(|&(id, _, _)| id);
                    let git_branch = ws_id
                        .and_then(|id| self.workers.workspace_git_worker.get(id).map(|i| i.branch));
                    paint_titlebar_title(
                        ui,
                        &mac_clipped,
                        r,
                        &active_session_title,
                        &ws_name,
                        &git_branch,
                        tb_text,
                    );
                }

                // ── Windows / Linux: controls on the right ─────────────────
                #[cfg(not(target_os = "macos"))]
                {
                    let btn_w = theme::TITLEBAR_BTN_W;
                    let icon_sz = theme::FONT_UI_LG;
                    // right-to-left: close(0), maximize(1), minimize(2)
                    let btns: &[(&str, usize, bool)] = &[
                        ("×", 0, true),  // close   — danger colour on hover
                        ("□", 1, false), // maximize
                        ("–", 2, false), // minimize
                    ];

                    // Left panel toggle — leftmost button
                    {
                        let br = egui::Rect::from_min_size(
                            egui::pos2(r.min.x, r.min.y),
                            egui::vec2(btn_w, r.height()),
                        );
                        let resp = ui_kit::icon_button(
                            ui,
                            self.vp_id("tb_left_toggle"),
                            br,
                            "≡",
                            icon_sz,
                            tb_fg,
                            ui_kit::IconButtonStyle::Toggle {
                                active: self.show_left_panel,
                            },
                        );
                        if resp.clicked() {
                            self.toggle_view(AppAction::ToggleLeftSidebar);
                        }
                        resp.on_hover_text(
                            self.shortcut_tooltip("Toggle sidebar", AppAction::ToggleLeftSidebar),
                        );
                    }

                    // Switcher button (after left toggle)
                    let switcher_end_x;
                    {
                        let hint_text = self
                            .shortcut_registry
                            .label_for(AppAction::OpenQuickSwitcher)
                            .unwrap_or("");
                        let hint_font = egui::FontId::proportional(theme::FONT_UI_XS);
                        let hint_galley =
                            painter.layout_no_wrap(hint_text.to_string(), hint_font.clone(), tb_fg);
                        let hint_w = if self.show_quick_switcher {
                            0.0
                        } else {
                            hint_galley.size().x + theme::SP_3
                        };
                        let total_w = btn_w + hint_w;
                        let sw_x = r.min.x + btn_w;
                        switcher_end_x = sw_x + total_w;
                        let br = egui::Rect::from_min_size(
                            egui::pos2(sw_x, r.min.y),
                            egui::vec2(total_w, r.height()),
                        );
                        let resp = ui.interact(br, self.vp_id("tb_switcher"), egui::Sense::click());
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        let sw_hover_t = crate::app::ui::animation::animated_hover(
                            ui.ctx(),
                            self.vp_id("tb_switcher"),
                            resp.hovered(),
                        );
                        let bg = if self.show_quick_switcher {
                            theme::active().surface2
                        } else {
                            theme::lerp_color(
                                egui::Color32::TRANSPARENT,
                                theme::active().surface1,
                                sw_hover_t,
                            )
                        };
                        painter.rect_filled(br, theme::R_MD, bg);
                        let icon_center = egui::pos2(br.min.x + btn_w * 0.5, br.center().y);
                        // Open, the button shows its own background.
                        let sw_on_button = if self.show_quick_switcher {
                            1.0
                        } else {
                            sw_hover_t
                        };
                        let (sw_icon_color, sw_hint_color) = tb_text.on_button(sw_on_button);
                        painter.text(
                            icon_center,
                            egui::Align2::CENTER_CENTER,
                            "\u{21C6}",
                            egui::FontId::proportional(icon_sz),
                            sw_icon_color,
                        );
                        if !self.show_quick_switcher {
                            let hint_x = br.min.x + btn_w + theme::SP_1;
                            painter.text(
                                egui::pos2(hint_x, br.center().y),
                                egui::Align2::LEFT_CENTER,
                                hint_text,
                                hint_font,
                                sw_hint_color,
                            );
                        }
                        if resp.clicked() {
                            self.toggle_view(AppAction::OpenQuickSwitcher);
                        }
                        resp.on_hover_text(
                            self.shortcut_tooltip("Switcher", AppAction::OpenQuickSwitcher),
                        );
                    }

                    // Recently Closed Sessions button (after switcher)
                    {
                        let rc_x = switcher_end_x;
                        let rc_br = egui::Rect::from_min_size(
                            egui::pos2(rc_x, r.min.y),
                            egui::vec2(btn_w, r.height()),
                        );
                        let rc_resp = ui_kit::icon_button(
                            ui,
                            self.vp_id("tb_closed_sessions"),
                            rc_br,
                            "\u{23EA}",
                            icon_sz,
                            tb_fg,
                            ui_kit::IconButtonStyle::Toggle {
                                active: self.show_closed_sessions,
                            },
                        );
                        if rc_resp.clicked() {
                            self.toggle_view(AppAction::ReopenClosedSession);
                        }
                        rc_resp.on_hover_text(self.shortcut_tooltip(
                            "Recently closed sessions",
                            AppAction::ReopenClosedSession,
                        ));
                    }

                    // Gear / Settings button — just before window controls
                    {
                        let gear_x = r.max.x - btn_w * (btns.len() as f32 + 1.0);
                        let br = egui::Rect::from_min_size(
                            egui::pos2(gear_x, r.min.y),
                            egui::vec2(btn_w, r.height()),
                        );
                        let resp = ui_kit::icon_button(
                            ui,
                            self.vp_id("tb_settings"),
                            br,
                            "⚙",
                            icon_sz,
                            tb_fg,
                            ui_kit::IconButtonStyle::Toggle {
                                active: self.show_settings,
                            },
                        );
                        if resp.clicked() {
                            self.toggle_view(AppAction::OpenSettings);
                        }
                        resp.on_hover_text(
                            self.shortcut_tooltip("Settings", AppAction::OpenSettings),
                        );
                    }

                    // Right panel toggle — just before settings
                    let right_toggle_x = r.max.x - btn_w * (btns.len() as f32 + 2.0);
                    {
                        let br = egui::Rect::from_min_size(
                            egui::pos2(right_toggle_x, r.min.y),
                            egui::vec2(btn_w, r.height()),
                        );
                        let resp = ui_kit::icon_button(
                            ui,
                            self.vp_id("tb_right_toggle"),
                            br,
                            "⊞",
                            icon_sz,
                            tb_fg,
                            ui_kit::IconButtonStyle::Toggle {
                                active: self.show_right_panel,
                            },
                        );
                        if resp.clicked() {
                            self.toggle_view(AppAction::ToggleRightSidebar);
                        }
                        resp.on_hover_text(
                            self.shortcut_tooltip("Toggle explorer", AppAction::ToggleRightSidebar),
                        );
                    }

                    // Keyboard shortcuts button with hint label
                    let kb_btn_x;
                    {
                        let hint_text = self
                            .shortcut_registry
                            .label_for(AppAction::ToggleShortcutHelp)
                            .unwrap_or("");
                        let hint_font = egui::FontId::proportional(theme::FONT_UI_XS);
                        let hint_galley =
                            painter.layout_no_wrap(hint_text.to_string(), hint_font.clone(), tb_fg);
                        let hint_w = if self.show_shortcut_help {
                            0.0
                        } else {
                            hint_galley.size().x + theme::SP_3
                        };
                        let total_w = btn_w + hint_w;
                        let kb_x = right_toggle_x - total_w;
                        kb_btn_x = kb_x;
                        let br = egui::Rect::from_min_size(
                            egui::pos2(kb_x, r.min.y),
                            egui::vec2(total_w, r.height()),
                        );
                        let resp =
                            ui.interact(br, self.vp_id("tb_shortcuts"), egui::Sense::click());
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        let kb_hover_t = crate::app::ui::animation::animated_hover(
                            ui.ctx(),
                            self.vp_id("tb_shortcuts"),
                            resp.hovered(),
                        );
                        let bg = if self.show_shortcut_help {
                            theme::active().surface1
                        } else {
                            theme::lerp_color(
                                egui::Color32::TRANSPARENT,
                                theme::active().surface1,
                                kb_hover_t,
                            )
                        };
                        painter.rect_filled(br, theme::R_MD, bg);
                        let icon_center = egui::pos2(br.max.x - btn_w * 0.5, br.center().y);
                        // Open, the button shows its own background.
                        let kb_on_button = if self.show_shortcut_help {
                            1.0
                        } else {
                            kb_hover_t
                        };
                        let (kb_icon_color, kb_hint_color) = tb_text.on_button(kb_on_button);
                        painter.text(
                            icon_center,
                            egui::Align2::CENTER_CENTER,
                            "⌨",
                            egui::FontId::proportional(icon_sz),
                            kb_icon_color,
                        );
                        if !self.show_shortcut_help {
                            let hint_x = br.min.x + theme::SP_2;
                            painter.text(
                                egui::pos2(hint_x, br.center().y),
                                egui::Align2::LEFT_CENTER,
                                hint_text,
                                hint_font,
                                kb_hint_color,
                            );
                        }
                        if resp.clicked() {
                            self.toggle_view(AppAction::ToggleShortcutHelp);
                        }
                        resp.on_hover_text(
                            self.shortcut_tooltip(
                                "Keyboard shortcuts",
                                AppAction::ToggleShortcutHelp,
                            ),
                        );
                    }

                    // System monitor widget — before keyboard shortcuts
                    let sysmon_w = if self.settings.show_sys_monitor {
                        theme::SYSMON_W
                    } else {
                        0.0
                    };
                    let sysmon_x = kb_btn_x - sysmon_w;
                    if self.settings.show_sys_monitor {
                        let sr = egui::Rect::from_min_size(
                            egui::pos2(sysmon_x, r.min.y),
                            egui::vec2(theme::SYSMON_W, r.height()),
                        );
                        self.paint_sys_monitor(&painter, sr, tb_fg, tb_text.secondary);
                    }

                    // Update pill — while an update is available, in progress, or installed
                    let update_btn_end_x = self
                        .paint_update_pill(ui, &painter, r, sysmon_x)
                        .unwrap_or(sysmon_x);

                    for &(symbol, idx, is_danger) in btns {
                        let x = r.max.x - btn_w * (idx as f32 + 1.0);
                        let br = egui::Rect::from_min_size(
                            egui::pos2(x, r.min.y),
                            egui::vec2(btn_w, r.height()),
                        );
                        let style = if is_danger {
                            ui_kit::IconButtonStyle::Danger
                        } else {
                            ui_kit::IconButtonStyle::Default
                        };
                        let resp = ui_kit::icon_button(
                            ui,
                            self.vp_id("tb_btn").with(idx),
                            br,
                            symbol,
                            theme::FONT_UI_MD,
                            tb_fg,
                            style,
                        );
                        if resp.clicked() {
                            match idx {
                                0 => {
                                    if self.current_window_id.is_some() {
                                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                    } else if self.session_state.sessions.is_empty() {
                                        self.quit_app(ctx);
                                    } else {
                                        self.show_quit_confirm = true;
                                    }
                                }
                                1 => window_state::toggle_maximized(ctx),
                                2 => window_state::minimize(ctx),
                                _ => {}
                            }
                        }
                    }
                    // Title between switcher button and update button (or sys monitor)
                    let clip_min_x = switcher_end_x + theme::TITLEBAR_ICON_GAP;
                    let clip_max_x = update_btn_end_x - theme::TITLEBAR_ICON_GAP;
                    let clip_rect = egui::Rect::from_min_max(
                        egui::pos2(clip_min_x, r.min.y),
                        egui::pos2(clip_max_x, r.max.y),
                    );
                    let clipped = painter.with_clip_rect(clip_rect);
                    let ws_name = ws_name_for_title.clone();
                    let ws_id = shown_ws.as_ref().map(|&(id, _, _)| id);
                    let git_branch = ws_id
                        .and_then(|id| self.workers.workspace_git_worker.get(id).map(|i| i.branch));
                    paint_titlebar_title(
                        ui,
                        &clipped,
                        r,
                        &active_session_title,
                        &ws_name,
                        &git_branch,
                        tb_text,
                    );
                }
            });
    }
}

impl App {
    /// Paint the update pill (see `update_pill`) ending just left of
    /// `right_x` in titlebar row `row`. Returns its left edge when shown.
    fn paint_update_pill(
        &mut self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        row: egui::Rect,
        right_x: f32,
    ) -> Option<f32> {
        let status = self.workers.update_checker.as_ref()?.state().status;
        let pill = update_pill::pill_for(&status)?;
        let x = right_x - theme::UPDATE_BTN_W - theme::TITLEBAR_ICON_GAP;
        let rect = egui::Rect::from_min_size(
            egui::pos2(x, row.min.y + theme::SP_2),
            egui::vec2(theme::UPDATE_BTN_W, row.height() - theme::SP_4),
        );
        let resp = ui.interact(rect, self.vp_id("tb_update_btn"), egui::Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let t = theme::active();
        let bg = if resp.hovered() { t.green } else { t.surface2 };
        let fg = theme::text_on([bg.r(), bg.g(), bg.b()]);
        painter.rect_filled(rect, theme::R_MD, bg);

        // Long labels (brew's step) end in an ellipsis; hover shows them whole.
        let galley = crate::ui_kit::one_line_elided(
            ui,
            &pill.label,
            egui::FontId::proportional(theme::FONT_UI_SM),
            fg,
            rect.width() - 2.0 * theme::SP_2,
        );
        let elided = galley.elided;
        painter.galley(rect.center() - galley.size() / 2.0, galley, fg);
        let resp = if elided {
            resp.on_hover_text(&pill.label)
        } else {
            resp
        };

        if resp.clicked() {
            match pill.action {
                PillAction::OpenSettings => self.show_settings = true,
                PillAction::Restart => self.request_restart(ui.ctx()),
            }
        }
        Some(x)
    }
}

#[cfg(test)]
mod tests {
    use super::{titlebar_tint, TitlebarText};
    use crate::theme;

    /// Background colours a workspace may have: every preset and a sweep
    /// of the colour cube (custom colours can be anything).
    fn workspace_colours() -> Vec<[u8; 3]> {
        const LEVELS: [u8; 9] = [0, 32, 64, 96, 128, 160, 192, 224, 255];
        let mut colours: Vec<[u8; 3]> = crate::app::workspace_colors::PRESET_COLORS.to_vec();
        for r in LEVELS {
            for g in LEVELS {
                for b in LEVELS {
                    colours.push([r, g, b]);
                }
            }
        }
        colours
    }

    fn assert_readable(text: TitlebarText, bg: [u8; 3], what: &str) {
        for (name, colour) in [
            ("title", text.primary),
            ("workspace name", text.secondary),
            ("branch", text.tertiary),
        ] {
            let ratio = theme::contrast_between(colour, bg);
            assert!(
                ratio >= theme::CONTRAST_AA,
                "{what}: {name} {colour:?} on {bg:?} is {ratio:.2}:1"
            );
        }
    }

    #[test]
    fn title_text_reads_on_every_workspace_colour_in_every_theme() {
        for t in theme::all_themes() {
            for bg in workspace_colours() {
                let text = TitlebarText::new(bg, theme::text_on_with(bg, t.text));
                assert_readable(text, bg, &format!("{:?}", t.id));
            }
        }
    }

    #[test]
    fn title_text_reads_on_every_theme_without_a_tint() {
        for t in theme::all_themes() {
            let bg = [
                t.bg_panel_fill.r(),
                t.bg_panel_fill.g(),
                t.bg_panel_fill.b(),
            ];
            assert_readable(
                TitlebarText::new(bg, t.subtext1),
                bg,
                &format!("{:?}", t.id),
            );
        }
    }

    #[test]
    fn titlebar_takes_the_workspace_colour_only_when_enabled() {
        let colour = Some([10, 20, 30]);
        assert_eq!(titlebar_tint(colour, true), colour);
        assert_eq!(titlebar_tint(colour, false), None);
        assert_eq!(titlebar_tint(None, true), None);
    }
}
