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

    /// Returns the box of the name.
    fn fields(&mut self, ui: &mut egui::Ui) -> egui::Response {
        ui.label("Name");
        let name = ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(f32::INFINITY));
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
        name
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
        let mut name = None;
        let config = ui_kit::DialogConfig {
            width: ui_kit::DialogWidth::Fixed(DIALOG_W),
            max_height: DIALOG_MAX_H,
            ..Default::default()
        };
        let response = ui_kit::dialog(ctx, id, config, |ui| {
            // The name box fills the width there is.
            ui.set_max_width(DIALOG_W);
            ui_kit::dialog_header(ui, "New Label");
            name = Some(dialog.fields(ui));
            ui_kit::dialog_footer(ui, |ui| {
                let style = ui_kit::ActionButtonStyle::Primary;
                create = ui_kit::action_button(ui, "Create", dialog.can_create(), style).clicked();
                let style = ui_kit::ActionButtonStyle::Cancel;
                cancel = ui_kit::action_button(ui, "Cancel", true, style).clicked();
            });
        });
        // Enter on Cancel, reached by Tab, has already clicked it.
        if !cancel && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
            create |= dialog.can_create();
            // Without a name yet: Enter took the keyboard from its box.
            if let Some(name) = name {
                name.request_focus();
            }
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
