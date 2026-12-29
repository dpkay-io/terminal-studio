mod layout;

use layout::{info_bar_layout, reveal_zone, InfoBarLayout};

use super::super::settings::InfoBarPosition;
use super::super::unsplit::{Unsplit, UNSPLIT_ALL_LABEL, UNSPLIT_LABEL};
use super::super::App;
use crate::editor_group::GroupId;
use crate::pane_tree::SplitDir;
use crate::shortcuts::AppAction;
use crate::theme;
use crate::ui_kit::{self, IconButton, IconButtonStyle, MenuItem};

/// Width of the "…" patch painted over overflowing header text.
const ELLIPSIS_W: f32 = 16.0;

/// The accent line of the focused split.
const FOCUS_LINE_H: f32 = 2.0;
const CLOSE_ALL_LABEL: &str = "Close All Tabs in This Split";
const CLOSE_ALL_HINT: &str = "Right-click to close all tabs in this split";
const HIDE_TOOLTIP: &str = "Hide info bar (point at a pane's top-right corner to show it again)";

/// One box: what is left once the split is gone (⊞ ⊟ are its split buttons).
const UNSPLIT_ICON: &str = "\u{22A1}";

/// One box over another: the other splits are behind this one.
const SHOW_SPLITS_ICON: &str = "\u{2750}";
const SHOW_SPLITS_LABEL: &str = "Show all splits";
const UNSPLIT_HINT: &str = "Its tabs join the split beside it; nothing is closed.\n\
                            Right-click to unsplit all";

/// Where a bar comes back to when new splits open theirs at `default`.
fn revealed_position(default: InfoBarPosition) -> InfoBarPosition {
    match default {
        InfoBarPosition::Hidden => InfoBarPosition::default(),
        shown => shown,
    }
}

/// The icon and hover text of the button that moves the bar to the other edge.
fn move_face(is_top: bool) -> (&'static str, &'static str) {
    if is_top {
        ("▼", "Move to bottom")
    } else {
        ("▲", "Move to top")
    }
}

pub(in crate::app) enum InfoBarAction {
    None,
    /// Move or hide one split's info bar; the others keep theirs.
    SetPosition(GroupId, InfoBarPosition),
    /// Close the tab the split is showing, and only that one.
    CloseTab(u32),
    Split(GroupId, SplitDir),
    /// Leave split mode: this split's tabs, or every split's, join one
    /// split. Nothing is closed.
    Unsplit(Unsplit),
    /// The zoomed split no longer fills the window.
    ShowAllSplits,
    CloseAllInGroup(GroupId),
}

impl App {
    /// Where a split's info bar sits: the split's own choice, else the
    /// app-wide default. The single source for layout and painting.
    pub(in crate::app) fn info_bar_position(&self, group_id: GroupId) -> InfoBarPosition {
        self.pane_state
            .info_bar_position(group_id, self.settings.info_bar_position)
    }

    /// Where a revealed info bar goes: where new splits open theirs, or the
    /// default place when an older settings file made hidden the default.
    pub(in crate::app) fn revealed_info_bar_position(&self) -> InfoBarPosition {
        revealed_position(self.settings.info_bar_position)
    }

    /// The user moved or hid one split's info bar. Moving it also makes that
    /// the default for new splits, saved so it holds after a restart.
    pub(in crate::app) fn choose_info_bar_position(
        &mut self,
        group_id: GroupId,
        position: InfoBarPosition,
    ) {
        let default = self.settings.info_bar_position;
        if let Some(new_default) = self
            .pane_state
            .choose_info_bar_position(group_id, position, default)
        {
            self.settings.info_bar_position = new_default;
            self.settings.save();
            log::debug!("info bar default: {new_default:?}");
        }
    }

    pub(in crate::app) fn render_info_bar(
        &self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        active_pane_id: Option<u32>,
        group_id: GroupId,
        is_focused: bool,
    ) -> InfoBarAction {
        let t = theme::active();
        let (session_title, ws_name, ws_color, git_branch) = self.info_bar_data(active_pane_id);

        // The info bar is the only focus indicator now that the tab bar is gone.
        let has_multiple_groups = self.pane_state.groups.len() > 1;
        let marks_focus = is_focused && has_multiple_groups;
        let (bg, text) = info_bar_colours(t, ws_color, marks_focus);
        ui.painter().rect_filled(rect, theme::R_NONE, bg);
        if marks_focus {
            // On whichever edge faces the pane's content, so that it reads as
            // that split's rather than its neighbour's.
            let below = self.info_bar_position(group_id) == InfoBarPosition::Bottom;
            paint_focus_line(ui, rect, below);
        }

        let layout = info_bar_layout(rect, has_multiple_groups);
        let parts = identity_parts(session_title, ws_name, git_branch, &text);
        paint_identity(ui, layout.text, &parts, bg, text.secondary, group_id);

        let buttons = BarButtons {
            group_id,
            colour: text.primary,
        };
        let mut action = InfoBarAction::None;
        self.split_buttons(ui, &layout, buttons, &mut action);
        self.close_button(ui, &layout, buttons, active_pane_id, &mut action);
        self.place_buttons(ui, &layout, buttons, &mut action);
        action
    }

    /// ⊞ ⊟, and ⊡ or the way back from a zoomed split.
    fn split_buttons(
        &self,
        ui: &mut egui::Ui,
        layout: &InfoBarLayout,
        buttons: BarButtons,
        action: &mut InfoBarAction,
    ) {
        let group_id = buttons.group_id;
        if let Some(rect) = layout.split_h {
            let tip = self.shortcut_tooltip("Split horizontal", AppAction::SplitHorizontal);
            let split = buttons.show(ui, "info_bar_split_h", rect, "⊞");
            if split.on_hover_text(tip).clicked() {
                *action = InfoBarAction::Split(group_id, SplitDir::Horizontal);
            }
        }

        if let Some(rect) = layout.split_v {
            let tip = self.shortcut_tooltip("Split vertical", AppAction::SplitVertical);
            let split = buttons.show(ui, "info_bar_split_v", rect, "⊟");
            if split.on_hover_text(tip).clicked() {
                *action = InfoBarAction::Split(group_id, SplitDir::Vertical);
            }
        }

        let Some(rect) = layout.unsplit else {
            return;
        };
        if self.pane_state.zoomed_split() == Some(group_id) {
            // The way back, where the button for splits is: they are out of
            // sight.
            let tip = self.shortcut_tooltip(SHOW_SPLITS_LABEL, AppAction::ZoomPane);
            let show = buttons.show(ui, "info_bar_show_splits", rect, SHOW_SPLITS_ICON);
            if show.on_hover_text(tip).clicked() {
                *action = InfoBarAction::ShowAllSplits;
            }
        } else {
            let tip = self.shortcut_tooltip(UNSPLIT_LABEL, AppAction::Unsplit);
            let unsplit = buttons.show(ui, "info_bar_unsplit", rect, UNSPLIT_ICON);
            unsplit_answers(
                &unsplit.on_hover_text(format!("{tip}\n{UNSPLIT_HINT}")),
                group_id,
                action,
            );
        }
    }

    /// ✖: the tab the split shows, or from its menu all of them.
    fn close_button(
        &self,
        ui: &mut egui::Ui,
        layout: &InfoBarLayout,
        buttons: BarButtons,
        active_pane_id: Option<u32>,
        action: &mut InfoBarAction,
    ) {
        let Some(rect) = layout.close else {
            return;
        };
        let tip = self.shortcut_tooltip("Close tab", AppAction::CloseCurrentPane);
        let close = buttons
            .styled("✖", IconButtonStyle::Danger)
            .show_at(ui, buttons.id(ui, "info_bar_close"), rect)
            .on_hover_text(format!("{tip}\n{CLOSE_ALL_HINT}"));
        if close.clicked() {
            if let Some(pane_id) = active_pane_id {
                *action = InfoBarAction::CloseTab(pane_id);
            }
        }
        close.context_menu(|ui| {
            if MenuItem::new(CLOSE_ALL_LABEL).clicked(ui) {
                *action = InfoBarAction::CloseAllInGroup(buttons.group_id);
                ui.close();
            }
        });
    }

    /// Move to the other edge, and hide.
    fn place_buttons(
        &self,
        ui: &mut egui::Ui,
        layout: &InfoBarLayout,
        buttons: BarButtons,
        action: &mut InfoBarAction,
    ) {
        let group_id = buttons.group_id;
        let is_top = self.info_bar_position(group_id) == InfoBarPosition::Top;
        if let Some(rect) = layout.toggle {
            let (icon, tip) = move_face(is_top);
            let toggle = buttons.show(ui, "info_bar_toggle", rect, icon);
            if toggle.on_hover_text(tip).clicked() {
                let new_pos = if is_top {
                    InfoBarPosition::Bottom
                } else {
                    InfoBarPosition::Top
                };
                *action = InfoBarAction::SetPosition(group_id, new_pos);
            }
        }

        if let Some(rect) = layout.hide {
            let hide = buttons.show(ui, "info_bar_hide", rect, "−");
            if hide.on_hover_text(HIDE_TOOLTIP).clicked() {
                *action = InfoBarAction::SetPosition(group_id, InfoBarPosition::Hidden);
            }
        }
    }

    /// Button that re-shows a hidden info bar. It only appears while the
    /// pointer is in the pane's top-right corner: drawn all the time, it sat
    /// on top of the last characters of the terminal's first rows.
    pub(in crate::app) fn render_info_bar_show_toggle(
        &self,
        ui: &mut egui::Ui,
        content_rect: egui::Rect,
    ) -> bool {
        let (zone, btn_rect) = reveal_zone(content_rect);
        if !ui.rect_contains_pointer(zone) {
            return false;
        }
        let t = theme::active();
        // Opaque backing so the icon reads over whatever text is under it.
        ui.painter()
            .rect_filled(btn_rect.expand(theme::ICON_PAD), theme::R_MD, t.surface0);
        IconButton::new("ℹ")
            .tooltip("Show info bar")
            .show_at(ui, ui.scope_id().with("info_bar_show"), btn_rect)
            .clicked()
    }

    fn info_bar_data(
        &self,
        active_pane_id: Option<u32>,
    ) -> (
        Option<String>,
        Option<String>,
        Option<[u8; 3]>,
        Option<String>,
    ) {
        let Some(pid) = active_pane_id else {
            return (None, None, None, None);
        };
        let Some(pane) = self.pane_state.panes.iter().find(|p| p.id == pid) else {
            return (None, None, None, None);
        };

        // The same workspace the tab is grouped under, the sidebar and the
        // titlebar show: by the pane's folder, not the workspace that was
        // active when it was opened.
        let ws = Self::pane_workspace(&self.session_state.sessions, &self.workspace_store, pane);
        let ws_name = ws.map(|w| w.name.clone());
        let ws_color = ws.map(|w| w.color);

        let git_branch = ws
            .and_then(|w| self.workers.workspace_git_worker.get(w.id))
            .map(|info| info.branch);

        // The tab's own text, the same the session list shows, so an
        // unsaved file reads `* name` here too.
        let session_title = self
            .pane_state
            .panes
            .iter()
            .position(|p| p.id == pid)
            .map(|idx| self.tab_display_text(idx))
            .filter(|t| !t.is_empty());

        (session_title, ws_name, ws_color, git_branch)
    }
}

/// What the buttons of one split's bar share. Their ids carry the split:
/// sibling splits draw two bars in one frame.
#[derive(Clone, Copy)]
struct BarButtons {
    group_id: GroupId,
    colour: egui::Color32,
}

impl BarButtons {
    fn id(self, ui: &egui::Ui, name: &str) -> egui::Id {
        ui.scope_id().with((name, self.group_id))
    }

    fn styled<'a>(self, icon: &'a str, style: IconButtonStyle) -> IconButton<'a> {
        IconButton::new(icon).colour(self.colour).style(style)
    }

    fn show(self, ui: &mut egui::Ui, name: &str, rect: egui::Rect, icon: &str) -> egui::Response {
        self.styled(icon, IconButtonStyle::Default)
            .show_at(ui, self.id(ui, name), rect)
    }
}

/// ⊡'s click, and its right-click menu.
fn unsplit_answers(unsplit: &egui::Response, group_id: GroupId, action: &mut InfoBarAction) {
    if unsplit.clicked() {
        *action = InfoBarAction::Unsplit(Unsplit::Split(group_id));
    }
    unsplit.context_menu(|ui| {
        if MenuItem::new(UNSPLIT_LABEL).clicked(ui) {
            *action = InfoBarAction::Unsplit(Unsplit::Split(group_id));
            ui.close();
        }
        if MenuItem::new(UNSPLIT_ALL_LABEL).clicked(ui) {
            *action = InfoBarAction::Unsplit(Unsplit::All);
            ui.close();
        }
    });
}

/// The accent line that marks the focused split, on the bar's top edge
/// (`at_top`) or its bottom one.
fn paint_focus_line(ui: &egui::Ui, bar: egui::Rect, at_top: bool) {
    let y = if at_top {
        bar.min.y
    } else {
        bar.max.y - FOCUS_LINE_H
    };
    let line = egui::Rect::from_min_size(
        egui::pos2(bar.min.x, y),
        egui::vec2(bar.width(), FOCUS_LINE_H),
    );
    let accent = theme::active().accent.gamma_multiply(theme::BLEND_MEDIUM);
    ui.painter().rect_filled(line, theme::R_NONE, accent);
}

/// What the bar says, each piece in its colour: tab · workspace  ⎇ branch.
/// What is painted and what hovering shows both come from it.
fn identity_parts(
    title: Option<String>,
    workspace: Option<String>,
    branch: Option<String>,
    text: &theme::TextTiers,
) -> Vec<(String, egui::Color32)> {
    let mut parts = Vec::new();
    if let Some(title) = title {
        parts.push((title, text.primary));
    }
    if let Some(workspace) = workspace {
        if !parts.is_empty() {
            parts.push((" · ".into(), text.secondary));
        }
        parts.push((workspace, text.secondary));
    }
    if let Some(branch) = branch.filter(|b| !b.is_empty()) {
        parts.push((format!("  \u{2387} {branch}"), text.tertiary));
    }
    parts
}

fn segment(ui: &egui::Ui, text: &str, colour: egui::Color32) -> std::sync::Arc<egui::Galley> {
    ui_kit::unwrapped_sized(ui, text.to_owned(), theme::FONT_UI_SM, colour)
}

/// Paints `parts` in a row in `rect`. What doesn't fit is covered by a "…",
/// and hovering then shows all of it.
fn paint_identity(
    ui: &egui::Ui,
    rect: egui::Rect,
    parts: &[(String, egui::Color32)],
    bar: egui::Color32,
    ellipsis: egui::Color32,
    group_id: GroupId,
) {
    let segments: Vec<_> = parts
        .iter()
        .map(|(text, colour)| (segment(ui, text, *colour), *colour))
        .collect();
    let total_w: f32 = segments.iter().map(|(g, _)| g.size().x).sum();
    let avail_w = rect.width();
    let mut x = rect.min.x;
    let clipped = ui.painter().with_clip_rect(rect);
    for (galley, colour) in &segments {
        if x - rect.min.x > avail_w {
            break;
        }
        let y = rect.center().y - galley.size().y / 2.0;
        clipped.galley(egui::pos2(x, y), galley.clone(), *colour);
        x += galley.size().x;
    }

    if total_w <= avail_w {
        return;
    }
    let full_text: String = parts.iter().map(|(text, _)| text.as_str()).collect();
    let id = ui.scope_id().with(("info_bar_text", group_id));
    ui.interact(rect, id, egui::Sense::hover())
        .on_hover_text(full_text);
    let patch = egui::Rect::from_min_size(
        egui::pos2(rect.max.x - ELLIPSIS_W, rect.min.y),
        egui::vec2(ELLIPSIS_W, rect.height()),
    );
    ui.painter().rect_filled(patch, theme::R_NONE, bar);
    let glyph = segment(ui, "…", ellipsis);
    let end = egui::pos2(rect.max.x - theme::SP_1, rect.center().y);
    let at = egui::Align2::RIGHT_CENTER.anchor_size(end, glyph.size());
    ui.painter().galley(at.min, glyph, ellipsis);
}

/// A split's info bar colour — its workspace's, else the theme's
/// `surface0`, a little lighter while it is the focused one of several —
/// and the text and icon colours that read on exactly that colour.
fn info_bar_colours(
    t: &theme::Theme,
    ws_color: Option<[u8; 3]>,
    focused_split: bool,
) -> (egui::Color32, theme::TextTiers) {
    let (base, preferred) = match ws_color {
        Some(c) => (theme::from_rgb(c), theme::text_on_with(c, t.text)),
        None => (t.surface0, t.subtext1),
    };
    let bg = if focused_split {
        theme::lerp_color(base, t.surface1, theme::BLEND_SUBTLE)
    } else {
        base
    };
    (
        bg,
        theme::TextTiers::on([bg.r(), bg.g(), bg.b()], preferred),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::workspace_colors::sample_workspace_colours;
    use crate::ui_kit::{icon_color, IconButtonStyle};

    /// The reported bug: on a purple (or any mid-tone) workspace the split,
    /// move and hide icons vanished while ✖ stayed. Every icon and every
    /// piece of text now reads (AA) on the bar's own colour, focused or
    /// not, in every theme, and hovered on the hover fill.
    #[test]
    fn icons_and_text_read_on_every_workspace_colour() {
        for t in theme::all_themes() {
            let colours = sample_workspace_colours().into_iter().map(Some);
            for ws in colours.chain([None]) {
                for focused in [false, true] {
                    let (bg, text) = info_bar_colours(t, ws, focused);
                    let bg = [bg.r(), bg.g(), bg.b()];
                    for (what, colour) in [
                        ("title and icons", text.primary),
                        ("workspace", text.secondary),
                        ("branch", text.tertiary),
                        (
                            "idle icon",
                            icon_color(t, IconButtonStyle::Default, text.primary, 0.0),
                        ),
                    ] {
                        let ratio = theme::contrast_between(colour, bg);
                        assert!(
                            ratio >= theme::CONTRAST_AA,
                            "{:?} {ws:?} focused={focused}: {what} {colour:?} on {bg:?} \
                             is {ratio:.2}:1",
                            t.id
                        );
                    }
                    let hovered = icon_color(t, IconButtonStyle::Default, text.primary, 1.0);
                    let fill = [t.surface1.r(), t.surface1.g(), t.surface1.b()];
                    assert!(
                        theme::contrast_between(hovered, fill) >= theme::CONTRAST_AA,
                        "{:?}: hovered icon on surface1",
                        t.id
                    );
                }
            }
        }
    }

    /// The bar is the workspace's colour, the theme's surface without one,
    /// a little lighter on the focused split.
    #[test]
    fn the_bar_takes_its_workspace_colour() {
        let t = &theme::all_themes()[0];
        let purple = [128, 64, 192];
        assert_eq!(
            info_bar_colours(t, Some(purple), false).0,
            theme::from_rgb(purple)
        );
        assert_eq!(info_bar_colours(t, None, false).0, t.surface0);
        assert_ne!(
            info_bar_colours(t, Some(purple), true).0,
            theme::from_rgb(purple)
        );
    }

    #[test]
    fn the_bar_says_tab_workspace_and_branch_each_in_its_tier() {
        let t = &theme::all_themes()[0];
        let (_, text) = info_bar_colours(t, None, false);
        let said = |title: Option<&str>, ws: Option<&str>, branch: Option<&str>| {
            let own = |s: Option<&str>| s.map(str::to_owned);
            identity_parts(own(title), own(ws), own(branch), &text)
        };
        assert_eq!(
            said(Some("zsh"), Some("api"), Some("main")),
            [
                ("zsh".to_owned(), text.primary),
                (" · ".to_owned(), text.secondary),
                ("api".to_owned(), text.secondary),
                ("  \u{2387} main".to_owned(), text.tertiary),
            ]
        );
        assert_eq!(
            said(None, Some("api"), Some("")),
            [("api".to_owned(), text.secondary)]
        );
        assert!(said(None, None, None).is_empty());
    }

    #[test]
    fn a_hidden_bar_comes_back_where_splits_open_theirs_or_at_the_bottom() {
        use InfoBarPosition::{Bottom, Hidden, Top};
        assert_eq!(revealed_position(Top), Top);
        assert_eq!(revealed_position(Bottom), Bottom);
        assert_eq!(revealed_position(Hidden), Bottom);
    }

    #[test]
    fn info_bar_position_default_is_bottom() {
        assert_eq!(InfoBarPosition::default(), InfoBarPosition::Bottom);
    }

    #[test]
    fn info_bar_position_serde_roundtrip() {
        for pos in [
            InfoBarPosition::Top,
            InfoBarPosition::Bottom,
            InfoBarPosition::Hidden,
        ] {
            let json = serde_json::to_string(&pos).unwrap();
            let restored: InfoBarPosition = serde_json::from_str(&json).unwrap();
            assert_eq!(restored, pos);
        }
    }
}
