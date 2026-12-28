use super::super::back_navigation::HistoryStep;
use super::super::pane::{PaneContent, RightTab};
use super::super::window_state;
use super::super::App;
use super::titlebar_icons::{ButtonIcon, PanelSide};
use super::titlebar_layout::{TitlebarLayout, TitlebarNeeds, BUTTON_COUNT};
use super::update_pill::{self, PillAction};
use crate::shortcuts::AppAction;
use crate::theme;
use std::time::Duration;

/// Shown wherever a binding is listed that the OS takes first.
pub(in crate::app) const OS_RESERVED_NOTE: &str = "used by the system";
/// Hover text explaining how to resolve an OS-reserved binding.
pub(in crate::app) const OS_RESERVED_HELP: &str = "The operating system takes this shortcut before Terminal Studio sees it. Turn it off in the system's keyboard shortcut settings, or change it in keybindings.json.";

/// Where a button's shortcut hint goes beside its icon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::app) enum HintSide {
    After,
    Before,
}

/// A title bar button's hover text.
#[derive(Clone, Copy, Debug)]
pub(in crate::app) enum ButtonTip {
    /// The same whether its view is showing or not.
    Fixed(&'static str),
    /// What a click does now: hide a panel that is shown, show a hidden one.
    ShowHide {
        shown: &'static str,
        hidden: &'static str,
    },
}

impl ButtonTip {
    /// The text while its view is `open`.
    pub(in crate::app) fn text(self, open: bool) -> &'static str {
        match self {
            Self::Fixed(text) => text,
            Self::ShowHide { shown, hidden } => {
                if open {
                    shown
                } else {
                    hidden
                }
            }
        }
    }
}

/// One title bar button: its widget id, icon, hover text, the view it shows
/// and hides, and where its shortcut hint goes (None = no hint).
#[derive(Clone, Copy, Debug)]
pub(in crate::app) struct TitlebarButton {
    pub(in crate::app) id: &'static str,
    pub(in crate::app) icon: ButtonIcon,
    pub(in crate::app) tooltip: ButtonTip,
    pub(in crate::app) action: AppAction,
    pub(in crate::app) hint: Option<HintSide>,
}

/// The title bar's buttons, in `TitlebarLayout::buttons` order.
/// Back ← and Forward →: actions with no open/closed state, drawn apart
/// from the view toggles in `TITLEBAR_BUTTONS`.
#[derive(Clone, Copy, Debug)]
struct HistoryButton {
    id: &'static str,
    icon: &'static str,
    tooltip: &'static str,
    /// While there is nowhere to go that way.
    disabled_tooltip: &'static str,
    /// The shortcut it shares, shown in its hover text.
    action: AppAction,
}

impl HistoryButton {
    const fn of(step: HistoryStep) -> Self {
        match step {
            HistoryStep::Back => Self {
                id: "tb_back",
                icon: "\u{2190}",
                tooltip: "Back to the tab you were in",
                disabled_tooltip: "Back: no earlier tab to go to",
                action: AppAction::GoBack,
            },
            HistoryStep::Forward => Self {
                id: "tb_forward",
                icon: "\u{2192}",
                tooltip: "Forward to the tab you went back from",
                disabled_tooltip: "Forward: no later tab to go to",
                action: AppAction::GoForward,
            },
        }
    }
}

/// Left to right: the sidebar toggle in the left corner, then switcher and
/// recently closed; at the right shortcuts, settings, and the explorer
/// toggle in the right corner, so each panel's toggle is at its own edge.
pub(in crate::app) const TITLEBAR_BUTTONS: [TitlebarButton; BUTTON_COUNT] = [
    TitlebarButton {
        id: "tb_left_toggle",
        icon: ButtonIcon::Panel(PanelSide::Left),
        tooltip: ButtonTip::ShowHide {
            shown: "Hide sidebar",
            hidden: "Show sidebar",
        },
        action: AppAction::ToggleLeftSidebar,
        hint: None,
    },
    TitlebarButton {
        id: "tb_switcher",
        icon: ButtonIcon::Glyph("\u{21C6}"),
        tooltip: ButtonTip::Fixed("Switcher"),
        action: AppAction::OpenQuickSwitcher,
        hint: Some(HintSide::After),
    },
    TitlebarButton {
        id: "tb_closed_sessions",
        icon: ButtonIcon::WallClock,
        tooltip: ButtonTip::Fixed("Recently closed sessions"),
        action: AppAction::ReopenClosedSession,
        hint: None,
    },
    TitlebarButton {
        id: "tb_shortcuts",
        icon: ButtonIcon::Glyph("⌨"),
        tooltip: ButtonTip::Fixed("Keyboard shortcuts"),
        action: AppAction::ToggleShortcutHelp,
        hint: Some(HintSide::Before),
    },
    TitlebarButton {
        id: "tb_settings",
        icon: ButtonIcon::Glyph("⚙"),
        tooltip: ButtonTip::Fixed("Settings"),
        action: AppAction::OpenSettings,
        hint: None,
    },
    TitlebarButton {
        id: "tb_right_toggle",
        icon: ButtonIcon::Panel(PanelSide::Right),
        tooltip: ButtonTip::ShowHide {
            shown: "Hide explorer",
            hidden: "Show explorer",
        },
        action: AppAction::ToggleRightSidebar,
        hint: None,
    },
];

const TITLEBAR_ICON_SIZE: f32 = theme::FONT_UI_LG;

#[cfg(target_os = "macos")]
const TITLEBAR_BUTTON_W: f32 = theme::MAC_TITLEBAR_BTN_W;
#[cfg(not(target_os = "macos"))]
const TITLEBAR_BUTTON_W: f32 = theme::TITLEBAR_BTN_W;
/// The traffic lights at the left on macOS.
#[cfg(target_os = "macos")]
const WINDOW_CONTROLS_LEFT: f32 = theme::MAC_TRAFFIC_LIGHTS_W;
#[cfg(not(target_os = "macos"))]
const WINDOW_CONTROLS_LEFT: f32 = 0.0;
/// Minimize, maximize and close at the right elsewhere.
#[cfg(target_os = "macos")]
const WINDOW_CONTROLS_RIGHT: f32 = 0.0;
#[cfg(not(target_os = "macos"))]
const WINDOW_CONTROLS_RIGHT: f32 = 3.0 * theme::TITLEBAR_BTN_W;

/// The title's pieces, laid out, in their colours: the session, its
/// workspace and git branch.
type TitleSegments = Vec<(std::sync::Arc<egui::Galley>, egui::Color32)>;

#[expect(clippy::disallowed_methods, reason = "restructure: Task 25")]
fn titlebar_title_segments(
    ui: &egui::Ui,
    session_title: &Option<String>,
    ws_name: &Option<String>,
    git_branch: &Option<String>,
    text: TitlebarText,
) -> TitleSegments {
    let title_font = egui::FontId::proportional(theme::FONT_UI_MD);
    let branch_font = egui::FontId::proportional(theme::FONT_UI_SM);
    let (bright, dim, extra_dim) = (text.primary, text.secondary, text.tertiary);

    let branch_text = git_branch
        .as_ref()
        .filter(|b| !b.is_empty())
        .map(|b| format!("  \u{2387} {b}"));

    let mut segments: TitleSegments = Vec::new();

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

    segments
}

fn title_width(segments: &TitleSegments) -> f32 {
    segments.iter().map(|(g, _)| g.size().x).sum()
}

/// Draws `segments` from `title`'s left edge, centred on its height. What
/// doesn't fit ends in "…"; the whole title is then on hover.
fn show_titlebar_title(ui: &egui::Ui, id: egui::Id, title: egui::Rect, segments: TitleSegments) {
    let whole: String = segments.iter().map(|(galley, _)| galley.text()).collect();
    let clipped = ui.painter().with_clip_rect(title);
    let mut x = title.min.x;
    let mut cut_short = false;
    for (galley, color) in segments {
        let room = title.max.x - x;
        let galley = if galley.size().x > room + theme::SP_1 {
            cut_short = true;
            let mut job = (*galley.job).clone();
            job.wrap = crate::ui_kit::one_line_wrap(room);
            ui.fonts_mut(|f| f.layout_job(job))
        } else {
            galley
        };
        let y = title.center().y - galley.size().y / 2.0;
        let w = galley.size().x;
        clipped.galley(egui::pos2(x, y), galley, color);
        x += w;
        if cut_short {
            break;
        }
    }
    if cut_short {
        let resp = ui.interact(title, id, egui::Sense::hover());
        crate::ui_kit::full_hover_text(resp, &whole);
    }
}

/// How much of an open toggle's accent fill (`theme::ALPHA_BTN_FILL`) shows
/// over what is under it.
const OPEN_FILL_SHARE: f32 = theme::ALPHA_BTN_FILL as f32 / u8::MAX as f32;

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
    /// The bar's colour they are on.
    bg: [u8; 3],
}

impl TitlebarText {
    /// Text on `bg`, starting from `preferred` for the main text.
    fn new(bg: [u8; 3], preferred: egui::Color32) -> Self {
        let tiers = theme::TextTiers::on(bg, preferred);
        Self {
            primary: tiers.primary,
            secondary: tiers.secondary,
            tertiary: tiers.tertiary,
            bg,
        }
    }

    /// The icon and hint colours of a title bar button whose own
    /// background (`surface1`, while hovered or open) shows by `on_button`
    /// (0 = the title bar's colour, 1 = the button's): the theme's colours
    /// for that surface, not the workspace's.
    /// ← and →'s colour: the icon colour while there is a tab to go to
    /// (`hover_t` as in `on_button`), else faded as far as an icon may
    /// (3:1): a bar whose text only just reaches AA leaves no room to fade
    /// text.
    fn history_icon(&self, enabled: bool, hover_t: f32) -> egui::Color32 {
        if enabled {
            self.on_button(hover_t).0
        } else {
            theme::faded_icon_on(self.primary, self.bg, theme::FADE_DISABLED)
        }
    }

    /// A plain title bar button's icon colour, `hover_t` as in
    /// `on_button`; `open` = its view is showing.
    fn toggle_icon(&self, open: bool, hover_t: f32) -> egui::Color32 {
        self.toggle_icon_in(theme::active(), open, hover_t)
    }

    /// [`Self::toggle_icon`] in theme `t`: the icon colour, or while open
    /// the accent, made readable on the accent fill it sits on.
    fn toggle_icon_in(&self, t: &theme::Theme, open: bool, hover_t: f32) -> egui::Color32 {
        if open {
            theme::faded_text_on(t.accent, self.toggle_bg_in(t, open, hover_t), 0.0)
        } else {
            self.on_button_in(t, hover_t).0
        }
    }

    /// What a plain button's icon sits on: the bar, the hover fill over it
    /// by `hover_t`, and the accent fill over that while `open`.
    fn toggle_bg_in(&self, t: &theme::Theme, open: bool, hover_t: f32) -> [u8; 3] {
        let under = theme::lerp_color(theme::from_rgb(self.bg), t.surface1, hover_t);
        let shown = if open {
            theme::blend_colors(under, t.accent, OPEN_FILL_SHARE)
        } else {
            under
        };
        [shown.r(), shown.g(), shown.b()]
    }

    fn on_button(&self, on_button: f32) -> (egui::Color32, egui::Color32) {
        self.on_button_in(theme::active(), on_button)
    }

    /// [`Self::on_button`] in theme `t`. The hover end is the theme's
    /// colours made readable on its `surface1` (some themes' secondary text
    /// falls short of AA there).
    fn on_button_in(&self, t: &theme::Theme, on_button: f32) -> (egui::Color32, egui::Color32) {
        let surface = [t.surface1.r(), t.surface1.g(), t.surface1.b()];
        (
            theme::lerp_color(
                self.primary,
                theme::faded_text_on(t.fg_secondary, surface, 0.0),
                on_button,
            ),
            theme::lerp_color(
                self.secondary,
                theme::faded_text_on(t.subtext0, surface, 0.0),
                on_button,
            ),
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
    #[expect(clippy::too_many_lines, reason = "restructure: Task 25")]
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
                // Kept until the folder was read: after a restart, or a `cd`.
                RightTab::GitDiff => self.is_in_repository() != Some(false),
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
                let drag_resp = ui.interact(
                    r,
                    self.vp_id("tb_drag"),
                    egui::Sense::CLICK | egui::Sense::DRAG,
                );
                let fullscreen = ctx.input(|i| window_state::is_fullscreen(i.viewport()));
                if drag_resp.dragged() && !fullscreen {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if drag_resp.double_clicked() && !fullscreen {
                    window_state::toggle_maximized(ctx);
                }

                let hints = TITLEBAR_BUTTONS.map(|b| self.titlebar_hint(&painter, &b, tb_fg));
                let hint_w = |action: AppAction| {
                    TITLEBAR_BUTTONS
                        .iter()
                        .zip(&hints)
                        .find(|(b, _)| b.action == action)
                        .and_then(|(_, h)| h.as_ref())
                        .map_or(0.0, |h| h.size().x + theme::SP_3)
                };
                let ws_id = shown_ws.as_ref().map(|&(id, _, _)| id);
                let git_branch = ws_id
                    .and_then(|id| self.workers.workspace_git_worker.get(id).map(|i| i.branch));
                let title = titlebar_title_segments(
                    ui,
                    &active_session_title,
                    &ws_name_for_title,
                    &git_branch,
                    tb_text,
                );
                let layout = TitlebarLayout::new(&TitlebarNeeds {
                    row: r,
                    controls_left: WINDOW_CONTROLS_LEFT,
                    controls_right: WINDOW_CONTROLS_RIGHT,
                    button_w: TITLEBAR_BUTTON_W,
                    switcher_hint_w: hint_w(AppAction::OpenQuickSwitcher),
                    shortcuts_hint_w: hint_w(AppAction::ToggleShortcutHelp),
                    sys_monitor: self.settings.show_sys_monitor,
                    update_pill: self.update_pill_shown(),
                    title_w: title_width(&title),
                });

                self.paint_window_controls(ui, r, tb_text);
                for (step, rect) in [
                    (HistoryStep::Back, layout.back),
                    (HistoryStep::Forward, layout.forward),
                ] {
                    self.titlebar_history_button(ui, &painter, step, rect, tb_text);
                }
                for ((button, rect), hint) in
                    TITLEBAR_BUTTONS.iter().zip(layout.buttons()).zip(hints)
                {
                    let hint = hint.filter(|_| layout.hints);
                    self.titlebar_button(ui, &painter, button, rect, hint, tb_text);
                }
                if let Some(rect) = layout.sys_monitor {
                    self.paint_sys_monitor(ui, &painter, rect, tb_fg);
                }
                if let Some(rect) = layout.update_pill {
                    self.paint_update_pill(ui, &painter, rect);
                }

                // Centred with ← → before it, cut at the buttons.
                show_titlebar_title(ui, self.vp_id("tb_title"), layout.title, title);
            });
    }

    /// The shortcut hint beside `button`, laid out; None when it has none,
    /// the chord is unbound, or its view is open (the button then shows its
    /// open state instead).
    #[expect(clippy::disallowed_methods, reason = "restructure: Task 25")]
    fn titlebar_hint(
        &self,
        painter: &egui::Painter,
        button: &TitlebarButton,
        fg: egui::Color32,
    ) -> Option<std::sync::Arc<egui::Galley>> {
        button.hint?;
        if self.view_is_open(button.action).unwrap_or(false) {
            return None;
        }
        let label = self.shortcut_registry.label_for(button.action)?;
        Some(painter.layout_no_wrap(
            label.to_string(),
            egui::FontId::proportional(theme::FONT_UI_SM),
            fg,
        ))
    }

    /// Draw `button` in `rect`, with `hint` beside its icon when given, and
    /// toggle its view on a click.
    fn titlebar_button(
        &mut self,
        ui: &mut egui::Ui,
        painter: &egui::Painter,
        button: &TitlebarButton,
        rect: egui::Rect,
        hint: Option<std::sync::Arc<egui::Galley>>,
        text: TitlebarText,
    ) {
        let resp = match (button.hint, hint) {
            (Some(side), Some(hint)) => {
                self.titlebar_hinted_toggle(ui, painter, button, rect, side, hint, text)
            }
            _ => self.titlebar_toggle(ui, painter, button, rect, text),
        };
        // Read before the click toggles it: the hover text says what the
        // next click does.
        let open = self.view_is_open(button.action).unwrap_or(false);
        if resp.clicked() {
            self.toggle_view(button.action);
        }
        resp.on_hover_text(self.shortcut_tooltip(button.tooltip.text(open), button.action));
    }

    /// ← Back or → Forward, greyed out (no pointer, no click) while there
    /// is no tab to go to that way.
    #[expect(clippy::disallowed_methods, reason = "restructure: Task 25")]
    fn titlebar_history_button(
        &mut self,
        ui: &mut egui::Ui,
        painter: &egui::Painter,
        step: HistoryStep,
        rect: egui::Rect,
        text: TitlebarText,
    ) {
        let button = HistoryButton::of(step);
        let enabled = self.can_go(step);
        let (resp, hover_t) = button_face(ui, painter, self.vp_id(button.id), rect, enabled);
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            button.icon,
            egui::FontId::proportional(TITLEBAR_ICON_SIZE),
            text.history_icon(enabled, hover_t),
        );
        if enabled && resp.clicked() {
            self.go(step);
        }
        resp.on_hover_text(if enabled {
            self.shortcut_tooltip(button.tooltip, button.action)
        } else {
            button.disabled_tooltip.to_owned()
        });
    }

    /// A title bar button that is its icon alone.
    fn titlebar_toggle(
        &self,
        ui: &mut egui::Ui,
        painter: &egui::Painter,
        button: &TitlebarButton,
        rect: egui::Rect,
        text: TitlebarText,
    ) -> egui::Response {
        let face = IconFace {
            icon: button.icon,
            size: TITLEBAR_ICON_SIZE,
            open: self.view_is_open(button.action).unwrap_or(false),
        };
        titlebar_icon(ui, painter, self.vp_id(button.id), rect, face, text)
    }

    /// A title bar button with its shortcut written beside the icon.
    #[allow(clippy::too_many_arguments)]
    fn titlebar_hinted_toggle(
        &self,
        ui: &mut egui::Ui,
        painter: &egui::Painter,
        button: &TitlebarButton,
        rect: egui::Rect,
        side: HintSide,
        hint: std::sync::Arc<egui::Galley>,
        text: TitlebarText,
    ) -> egui::Response {
        let (resp, hover_t) = button_face(ui, painter, self.vp_id(button.id), rect, true);
        let (icon_color, hint_color) = text.on_button(hover_t);
        let icon_w = rect.width() - hint.size().x - theme::SP_3;
        let (icon_x, hint_x) = match side {
            HintSide::After => (rect.min.x + icon_w * 0.5, rect.min.x + icon_w + theme::SP_1),
            HintSide::Before => (rect.max.x - icon_w * 0.5, rect.min.x + theme::SP_2),
        };
        button.icon.paint(
            painter,
            egui::pos2(icon_x, rect.center().y),
            TITLEBAR_ICON_SIZE,
            icon_color,
            false,
        );
        let hint_pos = egui::pos2(hint_x, rect.center().y - hint.size().y * 0.5);
        painter.galley_with_override_text_color(hint_pos, hint, hint_color);
        resp
    }

    /// What a click on the window's close button does: an extra window
    /// closes; the main window quits, asking first while sessions are open.
    fn close_window_clicked(&mut self, ctx: &egui::Context) {
        if self.current_window_id.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if self.session_state.sessions.is_empty() {
            self.quit_app(ctx);
        } else {
            self.show_quit_confirm = true;
        }
    }

    /// The traffic lights at the bar's left end.
    #[cfg(target_os = "macos")]
    #[expect(clippy::disallowed_methods, reason = "restructure: Task 25")]
    fn paint_window_controls(&mut self, ui: &mut egui::Ui, r: egui::Rect, _text: TitlebarText) {
        let ctx = &ui.ctx().clone();
        let painter = ui.painter().clone();
        let btn_y = r.center().y;
        // hover_any: show colour only when any circle is hovered
        let hover_pos = ctx.input(|i| i.pointer.hover_pos());
        let hover_any = hover_pos
            .map(|p| {
                [18.0_f32, 38.0, 58.0]
                    .iter()
                    .any(|&ox| (p.x - (r.min.x + ox)).abs() < 8.0 && (p.y - btn_y).abs() < 8.0)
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
            let resp = ui.interact(brect, self.vp_id("tb_mac").with(idx), egui::Sense::click());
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
                    0 => self.close_window_clicked(ctx),
                    1 => window_state::minimize(ctx),
                    _ if ctx.input(|i| i.modifiers.alt) => {
                        // Option+green is the macOS convention for zoom.
                        window_state::toggle_maximized(ctx);
                    }
                    _ => window_state::toggle_fullscreen(ctx),
                }
            }
        }
    }

    /// Minimize, maximize and close at the bar's right end: – and □ in the
    /// bar's colours, × red, the close button's usual warning.
    #[cfg(not(target_os = "macos"))]
    fn paint_window_controls(&mut self, ui: &mut egui::Ui, r: egui::Rect, text: TitlebarText) {
        let ctx = &ui.ctx().clone();
        let painter = ui.painter().clone();
        let btn_w = theme::TITLEBAR_BTN_W;
        // right-to-left: close(0), maximize(1), minimize(2)
        let btns: [(&'static str, usize); 3] = [("×", 0), ("□", 1), ("–", 2)];
        for (symbol, idx) in btns {
            let x = r.max.x - btn_w * (idx as f32 + 1.0);
            let br =
                egui::Rect::from_min_size(egui::pos2(x, r.min.y), egui::vec2(btn_w, r.height()));
            let id = self.vp_id("tb_btn").with(idx);
            let resp = if idx == 0 {
                crate::ui_kit::icon_button(
                    ui,
                    id,
                    br,
                    symbol,
                    theme::FONT_UI_MD,
                    text.primary,
                    crate::ui_kit::IconButtonStyle::Danger,
                )
            } else {
                let face = IconFace {
                    icon: ButtonIcon::Glyph(symbol),
                    size: theme::FONT_UI_MD,
                    open: false,
                };
                titlebar_icon(ui, &painter, id, br, face, text)
            };
            if resp.clicked() {
                match idx {
                    0 => self.close_window_clicked(ctx),
                    1 => window_state::toggle_maximized(ctx),
                    2 => window_state::minimize(ctx),
                    _ => {}
                }
            }
        }
    }

    /// Whether the update pill has something to show.
    fn update_pill_shown(&self) -> bool {
        self.workers
            .update_checker
            .as_ref()
            .is_some_and(|c| update_pill::pill_for(&c.state().status).is_some())
    }
}

impl App {
    /// Paint the update pill (see `update_pill`) in `slot`, a full-height
    /// title bar slot from `TitlebarLayout`.
    #[expect(clippy::disallowed_methods, reason = "restructure: Task 25")]
    fn paint_update_pill(&mut self, ui: &egui::Ui, painter: &egui::Painter, slot: egui::Rect) {
        let Some(checker) = self.workers.update_checker.as_ref() else {
            return;
        };
        let Some(pill) = update_pill::pill_for(&checker.state().status) else {
            return;
        };
        let rect = slot.shrink2(egui::vec2(0.0, theme::SP_2));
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
    }
}

/// A title bar button's clickable area and hover fill; returns its
/// response and how far its hover fill shows (0–1). It always takes the
/// pointer, enabled or not, so a click on a greyed-out button never reaches
/// the drag area behind it (a double-click there zooms the window); only an
/// enabled one shows the pointing hand and the fill.
/// What a plain title bar button shows: its icon, at `size`, and whether
/// its view is open (the accent fill).
#[derive(Clone, Copy)]
struct IconFace {
    icon: ButtonIcon,
    size: f32,
    open: bool,
}

/// A title bar button that is its icon alone, in the bar's own colours
/// (`TitlebarText::toggle_icon`), so it reads on every workspace colour.
fn titlebar_icon(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    id: egui::Id,
    rect: egui::Rect,
    face: IconFace,
    text: TitlebarText,
) -> egui::Response {
    let (resp, hover_t) = button_face(ui, painter, id, rect, true);
    if face.open {
        painter.rect_filled(
            rect,
            theme::R_MD,
            theme::with_alpha(theme::active().accent, theme::ALPHA_BTN_FILL),
        );
    }
    face.icon.paint(
        painter,
        rect.center(),
        face.size,
        text.toggle_icon(face.open, hover_t),
        face.open,
    );
    resp
}

fn button_face(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    id: egui::Id,
    rect: egui::Rect,
    enabled: bool,
) -> (egui::Response, f32) {
    let resp = ui.interact(rect, id, egui::Sense::click());
    let hovered = enabled && resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let hover_t = crate::app::ui::animation::animated_hover(ui.ctx(), id, hovered);
    let bg = theme::lerp_color(
        egui::Color32::TRANSPARENT,
        theme::active().surface1,
        hover_t,
    );
    painter.rect_filled(rect, theme::R_MD, bg);
    (resp, hover_t)
}

#[cfg(test)]
mod tests {
    use super::{titlebar_tint, TitlebarText, TITLEBAR_BUTTONS};
    use crate::app::view_toggles::VIEW_TOGGLES;
    use crate::shortcuts::AppAction;
    use crate::theme;

    /// Each button toggles its own view through `App::toggle_view`, in the
    /// order `TitlebarLayout::buttons` places them.
    #[test]
    fn every_titlebar_button_is_a_view_toggle() {
        let ids: std::collections::HashSet<&str> = TITLEBAR_BUTTONS.iter().map(|b| b.id).collect();
        assert_eq!(ids.len(), TITLEBAR_BUTTONS.len());
        let actions: Vec<AppAction> = TITLEBAR_BUTTONS.iter().map(|b| b.action).collect();
        assert_eq!(actions, VIEW_TOGGLES[..TITLEBAR_BUTTONS.len()]);
        assert!(actions.contains(&AppAction::ReopenClosedSession));
        for b in &TITLEBAR_BUTTONS {
            for open in [false, true] {
                assert!(!b.tooltip.text(open).is_empty(), "{}", b.id);
            }
            if let super::ButtonIcon::Glyph(glyph) = b.icon {
                assert!(!glyph.is_empty(), "{}", b.id);
            }
        }
    }

    use crate::app::workspace_colors::sample_workspace_colours as workspace_colours;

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

    /// ← and → read on every bar: AA while it can be clicked, an icon's 3:1
    /// (WCAG 1.4.11) while greyed out, never less.
    #[test]
    fn history_arrows_read_on_every_workspace_colour_in_every_theme() {
        for t in theme::all_themes() {
            for bg in workspace_colours() {
                let text = TitlebarText::new(bg, theme::text_on_with(bg, t.text));
                for (enabled, floor) in [
                    (true, theme::CONTRAST_AA),
                    (false, theme::CONTRAST_NON_TEXT),
                ] {
                    let colour = text.history_icon(enabled, 0.0);
                    let ratio = theme::contrast_between(colour, bg);
                    assert!(
                        ratio >= floor,
                        "{:?} enabled={enabled}: {colour:?} on {bg:?} is {ratio:.2}:1",
                        t.id
                    );
                }
            }
        }
    }

    /// The panel toggles, clock, ⚙ (and – □ off macOS) read on the bar whatever its colour,
    /// idle or hovered, open (on the accent fill) or not: they used the
    /// theme's muted grey, which nearly vanished on some workspace colours.
    #[test]
    fn plain_toggles_read_on_every_workspace_colour() {
        for t in theme::all_themes() {
            for bg in workspace_colours() {
                let text = TitlebarText::new(bg, theme::text_on_with(bg, t.text));
                for open in [false, true] {
                    for hover_t in [0.0, 1.0] {
                        let under = text.toggle_bg_in(t, open, hover_t);
                        let colour = text.toggle_icon_in(t, open, hover_t);
                        let ratio = theme::contrast_between(colour, under);
                        assert!(
                            ratio >= theme::CONTRAST_AA,
                            "{:?} open={open} hover={hover_t}: {colour:?} on {under:?} \
                             (bar {bg:?}) is {ratio:.2}:1",
                            t.id
                        );
                    }
                }
            }
        }
    }

    /// ← and → are told apart: their own id, arrow and hover texts, and the
    /// shortcut each runs.
    #[test]
    fn back_and_forward_are_their_own_buttons() {
        use super::HistoryStep::{Back, Forward};
        let b = super::HistoryButton::of(Back);
        let f = super::HistoryButton::of(Forward);
        assert_ne!(b.id, f.id);
        assert_eq!((b.icon, f.icon), ("\u{2190}", "\u{2192}"));
        assert_ne!(b.tooltip, f.tooltip);
        assert_ne!(b.disabled_tooltip, f.disabled_tooltip);
        assert_eq!(
            (b.action, f.action),
            (AppAction::GoBack, AppAction::GoForward)
        );
    }

    /// Without a workspace tint there is room to fade: greyed out looks it.
    #[test]
    fn history_arrows_dim_when_there_is_nowhere_to_go() {
        for t in theme::all_themes() {
            let bg = [
                t.bg_panel_fill.r(),
                t.bg_panel_fill.g(),
                t.bg_panel_fill.b(),
            ];
            let text = TitlebarText::new(bg, t.subtext1);
            let (on, off) = (text.history_icon(true, 0.0), text.history_icon(false, 0.0));
            assert!(
                theme::contrast_between(on, bg) > theme::contrast_between(off, bg),
                "{:?}",
                t.id
            );
        }
    }

    /// A greyed-out ← still takes its clicks: they never reach the title
    /// bar's drag area behind it, where a double-click zooms the window.
    #[test]
    fn a_disabled_button_never_lets_a_click_through() {
        use egui::{pos2, Rect};
        let bar = Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 30.0));
        let button = Rect::from_min_max(pos2(10.0, 0.0), pos2(40.0, 30.0));
        let ctx = egui::Context::default();
        let at = button.center();
        let click = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let frames = [
            vec![egui::Event::PointerMoved(at)],
            vec![click(true)],
            vec![click(false)],
            vec![click(true)],
            vec![click(false)],
        ];
        let mut bar_double_clicked = false;
        let mut cursor = egui::CursorIcon::Default;
        for events in frames {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let out = crate::egui_test_frames::run_ui(&ctx, input, |ui| {
                let drag = ui.interact(bar, egui::Id::unique("bar"), egui::Sense::click_and_drag());
                let painter = ui.painter().clone();
                let _ = super::button_face(ui, &painter, egui::Id::unique("back"), button, false);
                bar_double_clicked |= drag.double_clicked();
            });
            if out.platform_output.cursor_icon != egui::CursorIcon::Default {
                cursor = out.platform_output.cursor_icon;
            }
        }
        assert!(!bar_double_clicked, "the click went through to the bar");
        assert_eq!(cursor, egui::CursorIcon::Default, "no pointing hand");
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
