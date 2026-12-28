use crate::ui_kit::gallery::shown::{opened, specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{overlay, OverlayPlace};

/// What a dialog or a picker puts on its overlay: words on a panel.
fn panel(ui: &mut egui::Ui, words: &str) {
    egui::Frame::popup(ui.style()).show(ui, |ui| ui.label(words));
}

pub(super) const PAGE: Page = Page {
    name: "overlay",
    on: Surface::Dialog,
    specimens: &[
        specimen!("in the middle", Click, |ui| opened(ui, |ctx, id| {
            let close = overlay(ctx, id, OverlayPlace::Center, true, |ui, _| {
                panel(ui, "Over a dimmed window.");
            });
            close.is_some()
        })),
        specimen!("below the title bar", Click, |ui| opened(ui, |ctx, id| {
            let place = OverlayPlace::Top { width: 240.0 };
            let close = overlay(ctx, id, place, true, |ui, _| {
                panel(ui, "A list that grows while typing.");
            });
            close.is_some()
        })),
    ],
};
