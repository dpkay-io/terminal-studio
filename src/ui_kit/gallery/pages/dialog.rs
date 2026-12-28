use crate::ui_kit::gallery::shown::{opened, specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{dialog_footer, Button, Dialog, DialogWidth};

/// The words and answers of the dialogs shown here.
fn body(ui: &mut egui::Ui) {
    ui.label("Words in the dialog.");
    dialog_footer(ui, |ui| {
        Button::primary("Save").show(ui);
        Button::danger("Discard changes").show(ui);
        Button::new("Cancel").show(ui);
    });
}

pub(super) const PAGE: Page = Page {
    name: "dialog",
    on: Surface::Dialog,
    specimens: &[
        specimen!("open", Click, |ui| opened(ui, |ctx, id| {
            Dialog::new(id, "Save changes?").show(ctx, body).dismissed
        })),
        specimen!("with a close button", Click, |ui| opened(ui, |ctx, id| {
            let shown = Dialog::new(id, "Settings").closable().show(ctx, body);
            shown.dismissed || shown.close_clicked
        })),
        specimen!("narrow, the answers wrap", Click, |ui| opened(
            ui,
            |ctx, id| {
                let narrow = Dialog::new(id, "Save changes?").width(DialogWidth::Exactly(180.0));
                narrow.show(ctx, body).dismissed
            }
        )),
        specimen!("long CJK and emoji title", Click, |ui| opened(
            ui,
            |ctx, id| {
                let title = "設定を保存しますか 💾 before the window closes and it is lost";
                let exact = Dialog::new(id, title).width(DialogWidth::Exactly(260.0));
                exact.show(ctx, body).dismissed
            }
        )),
    ],
};
