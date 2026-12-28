//! The git panel: what is under way in the repository, its changed files in
//! three lists, and the commits to push. It only draws: what was asked for
//! comes back as [`PanelAction`]s.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::failure_box::{failure_box, failure_box_to_answer, Answer, InView};
use crate::app::drag::{DragPayload, DragState};
use crate::app::git_change::Change;
use crate::app::git_commits::CommitLine;
use crate::app::git_state::{GitState, Operation};
use crate::git::parser::{FileChangeKind, GitFileStatus};
use crate::theme;

const BADGE_SIZE: egui::Vec2 = egui::vec2(16.0, 14.0);
/// How strong a badge's colour is behind its letter.
const BADGE_ALPHA: f32 = 0.25;
/// The room each button at the end of a row takes.
const ROW_BUTTON_W: f32 = 20.0;
/// A file's name keeps this much, however narrow the panel is.
const MIN_NAME_W: f32 = 20.0;
const SPINNER_SIZE: f32 = 14.0;

const STAGE_ICON: &str = "+";
const UNSTAGE_ICON: &str = "\u{2212}";
const REVERT_ICON: &str = "\u{21BA}";
const DELETE_ICON: &str = "\u{2715}";
const REFRESH_ICON: &str = "\u{21BB}";

const UNREADABLE: &str = "Git status can't be read";
const RESOLVE_FIRST: &str = "Resolve all conflicts first";
const MARK_AS_RESOLVED: &str = "Mark as resolved";
const RESOLVED_ANYWAY: &str = "Mark as Resolved Anyway";

/// What git refused, until the next change in that repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::app) struct GitProblem {
    pub(in crate::app) title: String,
    pub(in crate::app) reason: String,
    /// What does it all the same.
    pub(in crate::app) anyway: Option<Change>,
}

impl GitProblem {
    pub(in crate::app) fn new(title: String, reason: String) -> Self {
        Self {
            title,
            reason,
            anyway: None,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(in crate::app) enum PanelAction {
    Refresh,
    Change(Change),
    /// Opens the dialog for it.
    Commit,
    Push,
    Revert {
        path: String,
        /// Its staged changes too.
        staged: bool,
    },
    Delete(String),
    /// A file clicked: its diff, unless it is clicked twice.
    ShowDiff(PathBuf),
    OpenFile(PathBuf),
    ResolveConflicts(PathBuf),
    DismissProblem,
}

/// What a panel shows.
pub(in crate::app) struct GitPanel<'a> {
    /// None until it was read.
    pub(in crate::app) state: Option<&'a Result<GitState, String>>,
    pub(in crate::app) unpushed: &'a [CommitLine],
    /// Changes git is still busy with.
    pub(in crate::app) under_way: &'a [Change],
    pub(in crate::app) problem: Option<&'a GitProblem>,
    pub(in crate::app) refreshing: bool,
    /// Files just staged (true) or unstaged, which `state` does not say yet.
    pub(in crate::app) staging: Option<&'a HashMap<String, bool>>,
    /// The repository's top folder, which the files' names are from.
    pub(in crate::app) root: &'a Path,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum List {
    Conflicts,
    Staged,
    Changes,
}

impl GitPanel<'_> {
    pub(in crate::app) fn show(&self, ui: &mut egui::Ui, drag: &mut DragState) -> Vec<PanelAction> {
        let mut actions = Vec::new();
        let width = ui.available_width();
        ui.set_min_width(0.0);
        ui.set_max_width(width);

        self.refresh_row(ui, &mut actions);
        let nothing_read = GitState::default();
        let state = match self.state {
            Some(Ok(state)) => state,
            _ => &nothing_read,
        };
        let lists = self.lists(state);
        self.operation_box(
            ui,
            &state.operation,
            !lists.conflicts.is_empty(),
            &mut actions,
        );
        // Above the lists: below long ones nobody would see it.
        if let Some(problem) = self.problem {
            let anyway = problem.anyway.as_ref();
            let label = anyway.map(|_| RESOLVED_ANYWAY);
            let answer = failure_box_to_answer(ui, &problem.title, &problem.reason, label);
            match (answer, anyway) {
                (Some(Answer::Anyway), Some(change)) => {
                    actions.push(PanelAction::Change(change.clone()));
                }
                (Some(_), _) => actions.push(PanelAction::DismissProblem),
                (None, _) => {}
            }
            ui.add_space(theme::SP_3);
        }
        if let Some(Err(why)) = self.state {
            failure_box(ui, UNREADABLE, why, InView::Start);
            ui.add_space(theme::SP_3);
        }

        let mut rows = Rows {
            root: self.root,
            width,
            drag,
            actions: &mut actions,
        };
        if !lists.conflicts.is_empty() {
            let title = format!("Conflicts ({})", lists.conflicts.len());
            section_header(ui, &title, Some(theme::active().warning), |_| {});
            rows.show(ui, List::Conflicts, &lists.conflicts);
            section_end(ui);
        }
        self.unpushed_section(ui, width, rows.actions);
        if !lists.staged.is_empty() {
            let title = format!("Staged ({})", lists.staged.len());
            section_header(ui, &title, Some(theme::active().git_added), |ui| {
                let colour = theme::active().git_removed;
                if row_button(ui, UNSTAGE_ICON, colour, "Unstage All") {
                    rows.actions.push(PanelAction::Change(Change::UnstageAll));
                }
                if text_button(ui, "Commit", "Commit staged changes") {
                    rows.actions.push(PanelAction::Commit);
                }
            });
            rows.show(ui, List::Staged, &lists.staged);
            section_end(ui);
        }
        if !lists.changes.is_empty() {
            let title = format!("Changes ({})", lists.changes.len());
            section_header(ui, &title, None, |ui| {
                let colour = theme::active().git_added;
                if row_button(ui, STAGE_ICON, colour, "Stage All") {
                    rows.actions.push(PanelAction::Change(Change::StageAll));
                }
            });
            rows.show(ui, List::Changes, &lists.changes);
        }

        let clean = matches!(self.state, Some(Ok(state)) if state.files.is_empty());
        if clean && self.unpushed.is_empty() && !self.pushing() && self.problem.is_none() {
            nothing_changed(ui);
        }
        actions
    }

    fn pushing(&self) -> bool {
        let is_push = |change: &Change| matches!(change, Change::Push { .. });
        self.under_way.iter().any(is_push)
    }

    fn lists<'s>(&self, state: &'s GitState) -> Lists<'s> {
        let mut lists = Lists::default();
        for file in state.files.iter() {
            if file.kind == FileChangeKind::Conflicted {
                lists.conflicts.push(file);
                continue;
            }
            let staging = self.staging.and_then(|files| files.get(&file.path));
            let staged = staging.copied().unwrap_or(file.staged);
            let same = |f: &GitFileStatus| f.path == file.path && f.staged == staged;
            if staged != file.staged && state.files.iter().any(same) {
                // Its other half is in that list already.
                continue;
            }
            let list = if staged {
                &mut lists.staged
            } else {
                &mut lists.changes
            };
            list.push(file);
        }
        lists
    }

    #[expect(clippy::disallowed_methods, reason = "restructure: Task 28")]
    fn refresh_row(&self, ui: &mut egui::Ui, actions: &mut Vec<PanelAction>) {
        let t = theme::active();
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(theme::SP_2);
                if self.refreshing {
                    busy(ui, "Refreshing\u{2026}");
                    return;
                }
                let icon = egui::RichText::new(REFRESH_ICON)
                    .size(theme::FONT_UI_MD)
                    .color(t.text);
                let button = ui.add(egui::Button::new(icon).frame(false));
                if button.on_hover_text("Refresh git status").clicked() {
                    actions.push(PanelAction::Refresh);
                }
            });
        });
    }

    /// The merge, rebase or cherry-pick under way: what it is, and beneath
    /// it the buttons, which so are in view however narrow the panel is.
    fn operation_box(
        &self,
        ui: &mut egui::Ui,
        operation: &Operation,
        has_conflicts: bool,
        actions: &mut Vec<PanelAction>,
    ) {
        let Some(description) = operation.description() else {
            return;
        };
        let t = theme::active();
        let icon = match operation {
            Operation::Rebase { .. } => "\u{1F504}",
            Operation::CherryPick { .. } => "\u{1F352}",
            Operation::Merge { .. } | Operation::None => "\u{1F500}",
        };
        let fill = theme::blend_colors(t.surface0, t.warning, theme::BLEND_SUBTLE);
        egui::Frame::NONE
            .fill(fill)
            .corner_radius(theme::R_MD)
            .inner_margin(theme::margin_xy(theme::SP_3, theme::SP_2))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let text = egui::RichText::new(format!("{icon} {description}"))
                    .size(theme::FONT_UI_MD)
                    .color(theme::readable_on(t.warning, fill));
                ui.add(egui::Label::new(text).wrap());
                ui.horizontal_wrapped(|ui| {
                    if self.under_way.contains(&Change::Continue) {
                        busy(ui, "Continuing\u{2026}");
                        return;
                    }
                    let go_on = filled_button(ui, "Continue", t.success, !has_conflicts);
                    if go_on.clicked() {
                        actions.push(PanelAction::Change(Change::Continue));
                    }
                    go_on.on_disabled_hover_text(RESOLVE_FIRST);
                    if filled_button(ui, "Abort", t.error, true).clicked() {
                        actions.push(PanelAction::Change(Change::Abort));
                    }
                });
            });
        ui.add_space(theme::SP_2);
    }

    fn unpushed_section(&self, ui: &mut egui::Ui, width: f32, actions: &mut Vec<PanelAction>) {
        let pushing = self.pushing();
        if self.unpushed.is_empty() && !pushing {
            return;
        }
        let t = theme::active();
        let title = match self.unpushed.len() {
            0 => "Committed".to_string(),
            commits => format!("Committed ({commits})"),
        };
        section_header(ui, &title, Some(t.blue), |ui| {
            if pushing {
                busy(ui, "Pushing\u{2026}");
            } else if text_button(ui, "Push", "Push to remote") {
                actions.push(PanelAction::Push);
            }
        });
        for (id, message) in self.unpushed {
            ui.horizontal(|ui| {
                ui.set_max_width(width);
                let small = |text: &str| egui::RichText::new(text).size(theme::FONT_UI_SM);
                ui.label(crate::ui_kit::code(id).color(t.warning));
                ui.add(egui::Label::new(small(message).color(t.text)).truncate());
            });
        }
        section_end(ui);
    }
}

/// The files of a repository, by the list they are shown in.
#[derive(Default)]
struct Lists<'a> {
    conflicts: Vec<&'a GitFileStatus>,
    staged: Vec<&'a GitFileStatus>,
    changes: Vec<&'a GitFileStatus>,
}

/// What a file can be taken back to: git's last version of it.
fn can_revert(file: &GitFileStatus) -> bool {
    !matches!(
        file.kind,
        FileChangeKind::Untracked | FileChangeKind::Added | FileChangeKind::Renamed
    )
}

/// Draws the rows of the file lists.
struct Rows<'a> {
    root: &'a Path,
    width: f32,
    drag: &'a mut DragState,
    actions: &'a mut Vec<PanelAction>,
}

impl Rows<'_> {
    fn show(&mut self, ui: &mut egui::Ui, list: List, files: &[&GitFileStatus]) {
        for file in files {
            ui.horizontal(|ui| {
                ui.set_max_width(self.width);
                badge(ui, file.kind);
                self.name(ui, list, file);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(theme::SP_4);
                    self.buttons(ui, list, file);
                });
            });
        }
    }

    fn name(&mut self, ui: &mut egui::Ui, list: List, file: &GitFileStatus) {
        let buttons = match list {
            List::Conflicts | List::Staged => ROW_BUTTON_W,
            List::Changes => 2.0 * ROW_BUTTON_W,
        };
        let name_width = (ui.available_width() - theme::SP_4 - buttons).max(MIN_NAME_W);
        let sense = match list {
            List::Conflicts => egui::Sense::click(),
            List::Staged | List::Changes => egui::Sense::click_and_drag(),
        };
        let text = egui::RichText::new(&file.path)
            .monospace()
            .size(theme::FONT_UI_MD);
        let name = egui::Label::new(text).truncate().sense(sense);
        let room = egui::vec2(name_width, BADGE_SIZE.y);
        let resp = ui.allocate_ui(room, |ui| ui.add(name)).inner;
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let full = || self.root.join(&file.path);
        if list == List::Conflicts {
            if resp.clicked() {
                self.actions.push(PanelAction::ResolveConflicts(full()));
            }
        } else if resp.double_clicked() {
            self.actions.push(PanelAction::OpenFile(full()));
        } else if resp.clicked() {
            self.actions.push(PanelAction::ShowDiff(full()));
        }
        if resp.drag_started() {
            let origin = resp.interact_pointer_pos().unwrap_or_default();
            let payload = DragPayload::Diff(full());
            self.drag.set_payload(payload, origin, &file.path);
        }
        resp.context_menu(|ui| self.menu(ui, list, file));
    }

    fn buttons(&mut self, ui: &mut egui::Ui, list: List, file: &GitFileStatus) {
        let t = theme::active();
        if list == List::Staged {
            if row_button(ui, UNSTAGE_ICON, t.git_removed, "Unstage") {
                self.actions.push(unstage(file));
            }
            return;
        }
        let tip = match list {
            List::Conflicts => MARK_AS_RESOLVED,
            List::Staged | List::Changes => "Stage",
        };
        if row_button(ui, STAGE_ICON, t.git_added, tip) {
            self.actions.push(stage(file));
        }
        if list == List::Conflicts {
            return;
        }
        if file.kind == FileChangeKind::Untracked {
            if row_button(ui, DELETE_ICON, t.error, "Delete file") {
                self.actions.push(PanelAction::Delete(file.path.clone()));
            }
        } else if can_revert(file) && row_button(ui, REVERT_ICON, t.error, "Revert changes") {
            self.actions.push(revert(file));
        }
    }

    #[expect(clippy::disallowed_methods, reason = "restructure: Task 28")]
    fn menu(&mut self, ui: &mut egui::Ui, list: List, file: &GitFileStatus) {
        let full = self.root.join(&file.path);
        let untracked = file.kind == FileChangeKind::Untracked;
        if list == List::Conflicts {
            if ui.button("Resolve conflicts").clicked() {
                self.actions
                    .push(PanelAction::ResolveConflicts(full.clone()));
            }
        } else if !untracked && ui.button("View diff").clicked() {
            self.actions.push(PanelAction::ShowDiff(full.clone()));
        }
        if ui.button("Open file").clicked() {
            self.actions.push(PanelAction::OpenFile(full.clone()));
        }
        if ui.button("Copy path").clicked() {
            ui.ctx().copy_text(full.display().to_string());
        }
        if ui
            .button(crate::util::REVEAL_IN_FILE_MANAGER_LABEL)
            .clicked()
        {
            crate::desktop::desktop().reveal(&full);
        }
        ui.separator();
        let (label, action): (_, fn(&GitFileStatus) -> PanelAction) = match list {
            List::Conflicts => (MARK_AS_RESOLVED, stage),
            List::Staged => ("Unstage", unstage),
            List::Changes => ("Stage", stage),
        };
        if ui.button(label).clicked() {
            self.actions.push(action(file));
        }
        let red = |text: &str| egui::RichText::new(text).color(theme::active().error);
        if untracked || list == List::Conflicts {
            ui.separator();
            if ui.button(red("Delete file")).clicked() {
                self.actions.push(PanelAction::Delete(file.path.clone()));
            }
        } else if can_revert(file) {
            ui.separator();
            if ui.button(red("Revert changes")).clicked() {
                self.actions.push(revert(file));
            }
        }
        if list != List::Conflicts {
            ui.separator();
            if ui.button("Add to .gitignore").clicked() {
                let ignore = Change::Ignore(file.path.clone());
                self.actions.push(PanelAction::Change(ignore));
            }
        }
    }
}

fn stage(file: &GitFileStatus) -> PanelAction {
    PanelAction::Change(Change::Stage(file.path.clone()))
}

fn unstage(file: &GitFileStatus) -> PanelAction {
    PanelAction::Change(Change::Unstage {
        path: file.path.clone(),
        original: file.original_path.clone(),
    })
}

fn revert(file: &GitFileStatus) -> PanelAction {
    PanelAction::Revert {
        path: file.path.clone(),
        staged: file.staged,
    }
}

/// The letter for what happened to a file.
#[expect(clippy::disallowed_methods, reason = "restructure: Task 28")]
fn badge(ui: &mut egui::Ui, kind: FileChangeKind) {
    let t = theme::active();
    let (letter, colour) = match kind {
        FileChangeKind::Modified => ("M", t.git_modified),
        FileChangeKind::Added => ("A", t.git_added),
        FileChangeKind::Deleted => ("D", t.git_removed),
        FileChangeKind::Renamed => ("R", t.git_renamed),
        FileChangeKind::Untracked => ("?", t.git_untracked),
        FileChangeKind::Conflicted => ("!", t.warning),
    };
    let (rect, _) = ui.allocate_exact_size(BADGE_SIZE, egui::Sense::hover());
    let fill = colour.gamma_multiply(BADGE_ALPHA);
    ui.painter().rect_filled(rect, theme::R_MD, fill);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        letter,
        egui::FontId::monospace(theme::GIT_FONT_SZ),
        theme::readable_on(colour, t.bg_panel_fill.blend(fill)),
    );
}

/// A list's title, with its buttons at the right edge.
fn section_header(
    ui: &mut egui::Ui,
    title: &str,
    colour: Option<egui::Color32>,
    buttons: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        let mut title = egui::RichText::new(title).strong().size(theme::FONT_UI_MD);
        if let Some(colour) = colour {
            title = title.color(colour);
        }
        ui.label(title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(theme::SP_4);
            buttons(ui);
        });
    });
    ui.add_space(theme::SP_2);
}

fn section_end(ui: &mut egui::Ui) {
    ui.add_space(theme::SP_3);
    ui.separator();
    ui.add_space(theme::SP_2);
}

#[expect(clippy::disallowed_methods, reason = "restructure: Task 28")]
fn row_button(ui: &mut egui::Ui, icon: &str, colour: egui::Color32, tip: &str) -> bool {
    let icon = egui::RichText::new(icon)
        .monospace()
        .size(theme::FONT_TERM)
        .color(colour);
    let button = ui.add(egui::Button::new(icon).frame(false));
    button
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
        .clicked()
}

#[expect(clippy::disallowed_methods, reason = "restructure: Task 28")]
fn text_button(ui: &mut egui::Ui, label: &str, tip: &str) -> bool {
    let label =
        egui::RichText::new(label)
            .size(theme::FONT_UI_SM)
            .color(crate::ui_kit::on_plain_button(
                ui,
                theme::active().accent_strong,
            ));
    ui.add(egui::Button::new(label).corner_radius(theme::R_SM))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
        .clicked()
}

#[expect(clippy::disallowed_methods, reason = "restructure: Task 28")]
fn filled_button(
    ui: &mut egui::Ui,
    label: &str,
    fill: egui::Color32,
    enabled: bool,
) -> egui::Response {
    let t = theme::active();
    let fill = if enabled { fill } else { t.surface1 };
    let label = egui::RichText::new(label)
        .size(theme::FONT_UI_SM)
        .color(theme::text_on(theme::rgb(fill)));
    let button = egui::Button::new(label)
        .fill(fill)
        .corner_radius(theme::R_SM);
    ui.add_enabled(enabled, button)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// That git is at it.
fn busy(ui: &mut egui::Ui, what: &str) {
    ui.add(egui::Spinner::new().size(SPINNER_SIZE));
    ui.label(
        egui::RichText::new(what)
            .size(theme::FONT_UI_SM)
            .color(theme::active().subtext0),
    );
}

fn nothing_changed(ui: &mut egui::Ui) {
    let colour = theme::active().overlay0;
    ui.add_space(theme::SP_4);
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new("No changes")
                .italics()
                .color(colour)
                .size(theme::FONT_UI_LG),
        );
        ui.label(
            egui::RichText::new("Working tree is clean")
                .size(theme::FONT_UI_SM)
                .color(colour),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;
    use crate::git::parser::parse_git_status;
    use std::sync::Arc;

    /// As wide as the panel is by default, inside its margins.
    const DEFAULT_W: f32 = theme::RIGHT_SIDEBAR_W - 2.0 * theme::SP_4;

    fn state(status: &str, operation: Operation) -> Result<GitState, String> {
        Ok(GitState {
            files: Arc::new(parse_git_status(status)),
            operation,
            marker_lens: Default::default(),
        })
    }

    fn panel(state: &Result<GitState, String>) -> GitPanel<'_> {
        GitPanel {
            state: Some(state),
            unpushed: &[],
            under_way: &[],
            problem: None,
            refreshing: false,
            staging: None,
            root: Path::new("/repo"),
        }
    }

    /// Where each text is painted, by a panel `width` wide, after `events`.
    fn drawn(
        ctx: &egui::Context,
        panel: &GitPanel<'_>,
        width: f32,
        events: Vec<egui::Event>,
    ) -> (Vec<(String, egui::Rect)>, Vec<PanelAction>) {
        let mut actions = Vec::new();
        let input = egui::RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 600.0),
            )),
            ..Default::default()
        };
        let output = run_ui(ctx, input, |ui| {
            actions.extend(panel.show(ui, &mut DragState::new()));
        });
        let texts = output.shapes.iter().filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => {
                Some((text.galley.text().to_string(), text.visual_bounding_rect()))
            }
            _ => None,
        });
        (texts.collect(), actions)
    }

    fn texts(panel: &GitPanel<'_>) -> Vec<String> {
        let (drawn, _) = drawn(&egui::Context::default(), panel, 400.0, Vec::new());
        drawn.into_iter().map(|(text, _)| text).collect()
    }

    /// What a click on the `nth` `label` asks for.
    fn click(panel: &GitPanel<'_>, label: &str, nth: usize) -> Vec<PanelAction> {
        let ctx = egui::Context::default();
        drawn(&ctx, panel, DEFAULT_W, Vec::new());
        let (shown, _) = drawn(&ctx, panel, DEFAULT_W, Vec::new());
        let mut labels = shown.iter().filter(|(text, _)| text == label);
        let (_, rect) = labels.nth(nth).expect("it is drawn");
        let press = |pressed| egui::Event::PointerButton {
            pos: rect.center(),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let moved = egui::Event::PointerMoved(rect.center());
        drawn(&ctx, panel, DEFAULT_W, vec![moved]);
        drawn(&ctx, panel, DEFAULT_W, vec![press(true), press(false)]).1
    }

    fn merging(status: &str) -> Result<GitState, String> {
        let subject = "Merge branch 'a-branch-with-a-long-name'".to_string();
        state(status, Operation::Merge { subject })
    }

    /// The bug: beside a merge every button of the panel was out of view.
    #[test]
    fn every_button_is_in_view_at_the_default_width() {
        let state = merging("UU a.txt\nM  a/long/way/down/b.txt\n M c.txt\n?? d.txt\n");
        let commits = [("abc1234".to_string(), "a message that is long".to_string())];
        let mut panel = panel(&state);
        panel.unpushed = &commits;
        let ctx = egui::Context::default();
        drawn(&ctx, &panel, DEFAULT_W, Vec::new());
        let (texts, _) = drawn(&ctx, &panel, DEFAULT_W, Vec::new());
        for label in [
            "Continue",
            "Abort",
            "Push",
            "Commit",
            STAGE_ICON,
            REVERT_ICON,
        ] {
            assert!(texts.iter().any(|(text, _)| text == label), "{label}");
        }
        for (text, rect) in &texts {
            assert!(rect.right() <= DEFAULT_W, "{text:?} ends at {rect:?}");
        }
    }

    #[test]
    fn a_merge_goes_on_only_without_conflicts() {
        let conflicted = merging("UU a.txt\n");
        assert_eq!(click(&panel(&conflicted), "Continue", 0), []);
        let abort = [PanelAction::Change(Change::Abort)];
        assert_eq!(click(&panel(&conflicted), "Abort", 0), abort);
        let resolved = merging("M  a.txt\n");
        let go_on = [PanelAction::Change(Change::Continue)];
        assert_eq!(click(&panel(&resolved), "Continue", 0), go_on);
        let mut busy = panel(&resolved);
        busy.under_way = &[Change::Continue];
        assert!(!texts(&busy).iter().any(|t| t == "Abort"));
    }

    /// The bug: a resolved conflict had no button to stage it.
    #[test]
    fn each_list_has_its_buttons() {
        let state = state("UU a.txt\nR  old.txt -> b.txt\n M c.txt\n", Operation::None);
        let panel = panel(&state);
        let stage = |path: &str| [PanelAction::Change(Change::Stage(path.into()))];
        assert_eq!(click(&panel, STAGE_ICON, 0), stage("a.txt"));
        let resolve = [PanelAction::ResolveConflicts("/repo/a.txt".into())];
        assert_eq!(click(&panel, "a.txt", 0), resolve);
        let unstage_all = [PanelAction::Change(Change::UnstageAll)];
        assert_eq!(click(&panel, UNSTAGE_ICON, 0), unstage_all);
        let unstage = PanelAction::Change(Change::Unstage {
            path: "b.txt".into(),
            original: Some("old.txt".into()),
        });
        assert_eq!(click(&panel, UNSTAGE_ICON, 1), [unstage]);
        let stage_all = [PanelAction::Change(Change::StageAll)];
        assert_eq!(click(&panel, STAGE_ICON, 1), stage_all);
        assert_eq!(click(&panel, STAGE_ICON, 2), stage("c.txt"));
        let revert = [PanelAction::Revert {
            path: "c.txt".into(),
            staged: false,
        }];
        assert_eq!(click(&panel, REVERT_ICON, 0), revert);
        let diff = [PanelAction::ShowDiff("/repo/c.txt".into())];
        assert_eq!(click(&panel, "c.txt", 0), diff);
    }

    /// The bug: a repository git could not read was called clean.
    #[test]
    fn only_a_repository_that_was_read_is_clean() {
        const CLEAN: &str = "Working tree is clean";
        let says = |panel: &GitPanel<'_>, what: &str| texts(panel).iter().any(|t| t == what);
        let clean = state("", Operation::None);
        assert!(says(&panel(&clean), CLEAN));
        let broken = Err("fatal: bad config".to_string());
        assert!(!says(&panel(&broken), CLEAN));
        assert!(says(&panel(&broken), UNREADABLE));
        assert!(says(&panel(&broken), "fatal: bad config"));
        let mut unread = panel(&clean);
        unread.state = None;
        assert!(!says(&unread, CLEAN));
    }

    #[test]
    fn a_problem_is_shown_until_it_is_dismissed() {
        let clean = state("", Operation::None);
        let anyway = Change::MarkResolved("a.txt".into());
        let problem = GitProblem {
            anyway: Some(anyway.clone()),
            ..GitProblem::new("Can't stage a.txt".into(), "fatal: locked".into())
        };
        let mut panel = panel(&clean);
        panel.problem = Some(&problem);
        let shown = texts(&panel);
        for text in [&problem.title, &problem.reason] {
            assert!(shown.contains(text), "{shown:?}");
        }
        let dismiss = [PanelAction::DismissProblem];
        assert_eq!(click(&panel, DELETE_ICON, 0), dismiss);
        let all_the_same = [PanelAction::Change(anyway)];
        assert_eq!(click(&panel, RESOLVED_ANYWAY, 0), all_the_same);
    }

    #[test]
    fn a_file_just_staged_is_listed_once() {
        let state = state("MM both.txt\n M one.txt\n", Operation::None);
        let staging = HashMap::from([("both.txt".into(), true), ("one.txt".into(), true)]);
        let mut panel = panel(&state);
        panel.staging = Some(&staging);
        let lists = panel.lists(state.as_ref().unwrap());
        let staged: Vec<&str> = lists.staged.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(staged, ["both.txt", "one.txt"]);
        assert!(lists.changes.is_empty());
    }
}
