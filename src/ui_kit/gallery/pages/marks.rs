use crate::theme;
use crate::ui_kit::gallery::shown::{room, specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{active_bar, gradient_separator};

pub(super) const PAGE: Page = Page {
    name: "marks",
    on: Surface::Panel,
    specimens: &[
        specimen!("the bar of an open card", Rest, |ui| {
            let card = room(ui, 160.0, 40.0);
            let corners = egui::CornerRadius::same(theme::R_MD);
            active_bar(ui.painter(), card.rect, corners);
            card
        }),
        specimen!("separator", Rest, |ui| {
            let line = room(ui, 160.0, 1.0);
            gradient_separator(ui.painter(), line.rect);
            line
        }),
    ],
};
