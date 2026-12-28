//! The "New Label" dialog: a name and an icon for a label of the user's own,
//! put on the tab it was asked from.

use super::super::labels::CUSTOM_ICON_PALETTE;
use super::super::App;
use crate::theme;
use crate::ui_kit;

const DIALOG_W: f32 = 340.0;
const DIALOG_MAX_H: f32 = 240.0;

pub(in crate::app) struct NewLabelDialog {
    pane_id: u32,
    name: String,
    icon_index: usize,
}

impl NewLabelDialog {
    pub(in crate::app) fn for_pane(pane_id: u32) -> Self {
        Self {
            pane_id,
            name: String::new(),
            icon_index: 0,
        }
    }

    fn can_create(&self) -> bool {
        !self.name.trim().is_empty()
    }

    fn fields(&mut self, ui: &mut egui::Ui) {
        ui.label("Name");
        let name = ui_kit::TextField::new(&mut self.name).show(ui);
        if ui_kit::just_shown(ui.ctx(), name.id) {
            name.request_focus();
        }
        ui.add_space(theme::SP_4);
        ui.label("Icon");
        ui.horizontal_wrapped(|ui| {
            for (index, icon) in CUSTOM_ICON_PALETTE.iter().enumerate() {
                let text = egui::RichText::new(*icon).size(theme::FONT_HEADING_2);
                if ui
                    .selectable_label(self.icon_index == index, text)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.icon_index = index;
                }
            }
        });
    }
}

impl App {
    pub(in crate::app) fn render_new_label_dialog(&mut self, ctx: &egui::Context) {
        let id = self.vp_id("new_label");
        let Some(dialog) = &mut self.new_label_dialog else {
            return;
        };
        let mut create = false;
        let mut cancel = false;
        let config = ui_kit::DialogConfig {
            width: ui_kit::DialogWidth::Fixed(DIALOG_W),
            max_height: DIALOG_MAX_H,
            ..Default::default()
        };
        let response = ui_kit::dialog(ctx, id, config, |ui| {
            // The name box fills the width there is.
            ui.set_max_width(DIALOG_W);
            ui_kit::dialog_header(ui, "New Label");
            dialog.fields(ui);
            ui_kit::dialog_footer(ui, |ui| {
                let style = ui_kit::ButtonKind::Primary;
                create = ui_kit::Button::new("Create")
                    .kind(style)
                    .enabled(dialog.can_create())
                    .clicked(ui);
                let style = ui_kit::ButtonKind::Secondary;
                cancel = ui_kit::Button::new("Cancel").kind(style).clicked(ui);
            });
        });
        if ui_kit::enter_answers(ctx, id) {
            create |= dialog.can_create();
        }

        if create {
            if let Some(dialog) = self.new_label_dialog.take() {
                self.create_label(dialog);
            }
        } else if cancel || response.dismissed {
            self.new_label_dialog = None;
        }
    }

    fn create_label(&mut self, dialog: NewLabelDialog) {
        let icon = CUSTOM_ICON_PALETTE
            .get(dialog.icon_index)
            .copied()
            .unwrap_or_default()
            .to_owned();
        let name = dialog.name.trim().to_owned();
        let label = self
            .label_registry
            .add_custom(name, icon, theme::active().accent);
        self.label_registry.save();
        let panes = &mut self.pane_state.panes;
        if let Some(pane) = panes.iter_mut().find(|p| p.id == dialog.pane_id) {
            pane.labels.push(label);
        }
        self.save_session();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::{key_pressed, run_ui};

    #[test]
    fn enter_without_a_name_leaves_the_keyboard_in_the_box() {
        let ctx = egui::Context::default();
        let mut dialog = NewLabelDialog::for_pane(1);
        let enter = key_pressed(egui::Key::Enter);
        let typed = egui::Event::Text("X".into());
        for events in [vec![], vec![], vec![enter], vec![typed]] {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            run_ui(&ctx, input, |ui| {
                dialog.fields(ui);
            });
        }
        assert_eq!(dialog.name, "X");
    }
}
