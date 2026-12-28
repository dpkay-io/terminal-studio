//! The Save Workspace and Workspace Settings dialogs.

use super::super::workspace_ui::{WorkspaceDialog, WorkspaceEditDialog};
use super::super::App;
use super::color_choice::color_choices;
use crate::theme;
use crate::ui_kit;
use crate::workspace::{Workspace, WorkspaceStore};

/// What was chosen in a frame of one of these dialogs.
#[derive(Default)]
struct Answer {
    save: bool,
    delete: bool,
    cancel: bool,
}

/// Whether a workspace can be called `name`; `own` is the one being renamed.
fn can_be_named(store: &WorkspaceStore, name: &str, own: Option<u64>) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty() && !store.is_name_taken(trimmed, own)
}

/// The name, with what is wrong with it under it.
fn name_field(
    ui: &mut egui::Ui,
    name: &mut String,
    hint: &str,
    store: &WorkspaceStore,
    own: Option<u64>,
) {
    ui.label("Name");
    let field = ui.add(ui_kit::name_box(name).hint_text(hint));
    if ui_kit::just_shown(ui.ctx(), field.id) {
        field.request_focus();
    }
    if !name.trim().is_empty() && !can_be_named(store, name, own) {
        ui.label(
            egui::RichText::new("A workspace with this name already exists")
                .size(theme::FONT_UI_SM)
                .color(theme::active().error),
        );
    }
}

fn save_fields(
    ui: &mut egui::Ui,
    dlg: &mut WorkspaceDialog,
    store: &WorkspaceStore,
    answer: &mut Answer,
) {
    ui_kit::dialog_header(ui, "Save Workspace");

    name_field(ui, &mut dlg.name, "e.g. My Project", store, None);
    ui.add_space(theme::SP_4);

    ui.label(
        egui::RichText::new(theme::short_path(&dlg.path))
            .monospace()
            .size(theme::FONT_UI_SM)
            .color(theme::active().fg_path),
    )
    .on_hover_text(dlg.path.display().to_string());
    ui.add_space(theme::SP_4);

    ui.label("Color");
    color_choices(ui, &mut dlg.color);

    let can_save = can_be_named(store, &dlg.name, None);
    ui_kit::dialog_footer(ui, |ui| {
        if ui_kit::action_button(ui, "Save", can_save, ui_kit::ActionButtonStyle::Primary).clicked()
        {
            answer.save = true;
        }
        if ui_kit::action_button(ui, "Cancel", true, ui_kit::ActionButtonStyle::Cancel).clicked() {
            answer.cancel = true;
        }
    });
}

#[expect(clippy::disallowed_methods, reason = "restructure: Task 14")]
fn edit_fields(
    ui: &mut egui::Ui,
    dlg: &mut WorkspaceEditDialog,
    store: &WorkspaceStore,
    answer: &mut Answer,
) {
    ui_kit::dialog_header(ui, "Workspace Settings");

    name_field(
        ui,
        &mut dlg.name,
        "Workspace name",
        store,
        Some(dlg.workspace_id),
    );
    ui.add_space(theme::SP_4);

    ui.label("Color");
    color_choices(ui, &mut dlg.color);

    ui.add_space(theme::SP_5);
    ui.separator();
    ui.add_space(theme::SP_4);

    if dlg.confirm_delete {
        ui.colored_label(
            theme::active().error,
            "Are you sure? This cannot be undone.",
        );
        ui.add_space(theme::SP_4);
        ui.horizontal(|ui| {
            if ui_kit::action_button(
                ui,
                "Delete Workspace",
                true,
                ui_kit::ActionButtonStyle::Danger,
            )
            .clicked()
            {
                answer.delete = true;
            }
            if ui_kit::action_button(ui, "Cancel", true, ui_kit::ActionButtonStyle::Cancel)
                .clicked()
            {
                dlg.confirm_delete = false;
            }
        });
    } else {
        let can_save = can_be_named(store, &dlg.name, Some(dlg.workspace_id));
        ui_kit::dialog_footer(ui, |ui| {
            if ui_kit::action_button(ui, "Save", can_save, ui_kit::ActionButtonStyle::Primary)
                .clicked()
            {
                answer.save = true;
            }
            if ui_kit::action_button(ui, "Cancel", true, ui_kit::ActionButtonStyle::Cancel)
                .clicked()
            {
                answer.cancel = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let t = theme::active();
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("Delete")
                                .color(ui_kit::on_plain_button(ui, t.error)),
                        )
                        .stroke(egui::Stroke::new(1.0_f32, t.error)),
                    )
                    .clicked()
                {
                    dlg.confirm_delete = true;
                }
            });
        });
    }
}

impl App {
    pub(in crate::app) fn render_workspace_save_dialog(&mut self, ctx: &egui::Context) {
        if self.workspace_dialog.is_none() {
            return;
        }

        let mut answer = Answer::default();
        let config = ui_kit::DialogConfig {
            width: ui_kit::DialogWidth::Responsive {
                pct: 0.4,
                min: 300.0,
                max: 480.0,
            },
            max_height: 280.0,
            ..Default::default()
        };

        let resp = ui_kit::dialog(ctx, self.vp_id("ws_dialog"), config, |ui| {
            if let Some(dlg) = &mut self.workspace_dialog {
                save_fields(ui, dlg, &self.workspace_store, &mut answer);
            }
        });

        // Enter shortcut (outside dialog closure)
        let enter = ui_kit::enter_answers(ctx, self.vp_id("ws_dialog"));
        if enter
            && self
                .workspace_dialog
                .as_ref()
                .is_some_and(|d| can_be_named(&self.workspace_store, &d.name, None))
        {
            answer.save = true;
        }

        if answer.save {
            if let Some(dlg) = self.workspace_dialog.take() {
                let id = self.workspace_store.next_id();
                self.workspace_store.workspaces.push(Workspace {
                    id,
                    name: dlg.name.trim().to_string(),
                    path: dlg.path,
                    color: dlg.color.color(),
                    host_window_id: None,
                    last_activated: 0,
                });
                self.workspace_store.save();
                self.navigate_to_workspace(id);
            }
        } else if resp.dismissed || answer.cancel {
            self.workspace_dialog = None;
        }
    }

    pub(in crate::app) fn render_workspace_edit_dialog(&mut self, ctx: &egui::Context) {
        if self.workspace_edit_dialog.is_none() {
            return;
        }

        let mut answer = Answer::default();
        let config = ui_kit::DialogConfig {
            width: ui_kit::DialogWidth::Responsive {
                pct: 0.4,
                min: 300.0,
                max: 480.0,
            },
            max_height: 280.0,
            ..Default::default()
        };

        let resp = ui_kit::dialog(ctx, self.vp_id("ws_edit"), config, |ui| {
            if let Some(dlg) = &mut self.workspace_edit_dialog {
                edit_fields(ui, dlg, &self.workspace_store, &mut answer);
            }
        });

        // Enter shortcut (outside dialog closure)
        let enter = ui_kit::enter_answers(ctx, self.vp_id("ws_edit"));
        if enter
            && self.workspace_edit_dialog.as_ref().is_some_and(|d| {
                !d.confirm_delete
                    && can_be_named(&self.workspace_store, &d.name, Some(d.workspace_id))
            })
        {
            answer.save = true;
        }

        if answer.save {
            if let Some(dlg) = self.workspace_edit_dialog.take() {
                let new_name = dlg.name.trim().to_string();
                // A rename moves the workspace's note file on the next
                // frame (`NoteStore::sync` sees the new name).
                if let Some(ws) = self
                    .workspace_store
                    .workspaces
                    .iter_mut()
                    .find(|w| w.id == dlg.workspace_id)
                {
                    ws.name = new_name.clone();
                    ws.color = dlg.color.color();
                }
                self.workspace_store.save();
                if let Some(ew) = self
                    .extra_windows
                    .iter_mut()
                    .find(|ew| ew.workspace_id == dlg.workspace_id)
                {
                    ew.title = format!("{} \u{2014} Terminal Studio", new_name);
                }
            }
        } else if answer.delete {
            if let Some(dlg) = self.workspace_edit_dialog.take() {
                self.close_extra_window_for_workspace(dlg.workspace_id);
                self.workspace_store
                    .workspaces
                    .retain(|w| w.id != dlg.workspace_id);
                self.workspace_store.save();
            }
        } else if resp.dismissed || answer.cancel {
            self.workspace_edit_dialog = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::{key_pressed, run_pass};
    use std::path::PathBuf;

    const TAKEN: &str = "taken";

    fn store() -> WorkspaceStore {
        WorkspaceStore {
            workspaces: vec![Workspace {
                id: 1,
                name: TAKEN.to_owned(),
                path: PathBuf::from("/projects/taken"),
                color: [0, 0, 0],
                host_window_id: None,
                last_activated: 0,
            }],
            ..Default::default()
        }
    }

    /// Enter on the dialog `fields` draws, then a `2` typed.
    fn enter_then_type(mut fields: impl FnMut(&mut egui::Ui)) {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("workspace");
        let mut draw = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            run_pass(&ctx, input, |ctx| {
                ui_kit::dialog(ctx, id, Default::default(), &mut fields);
                ui_kit::enter_answers(ctx, id);
            });
        };
        draw(Vec::new());
        draw(Vec::new());
        draw(vec![key_pressed(egui::Key::Enter)]);
        draw(vec![egui::Event::Text("2".into())]);
    }

    #[test]
    fn save_workspace_keeps_the_keyboard_after_enter_on_a_taken_name() {
        let store = store();
        let mut dlg = WorkspaceDialog::new(PathBuf::from("/projects/new"), &store);
        dlg.name = TAKEN.to_owned();
        enter_then_type(|ui| save_fields(ui, &mut dlg, &store, &mut Answer::default()));
        assert!(dlg.name.contains('2'), "typed into the box: {:?}", dlg.name);
    }

    #[test]
    fn workspace_settings_keeps_the_keyboard_after_enter_on_a_taken_name() {
        let store = store();
        let mut dlg = WorkspaceEditDialog::new(2, TAKEN.to_owned(), [0, 0, 0]);
        enter_then_type(|ui| edit_fields(ui, &mut dlg, &store, &mut Answer::default()));
        assert!(dlg.name.contains('2'), "typed into the box: {:?}", dlg.name);
    }
}
