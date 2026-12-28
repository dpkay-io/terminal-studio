use crate::theme;
use crate::ui_kit::gallery::shown::{room, specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{Axis, Divider, DividerResponse, MenuItem, PanelDivider};

/// The line between two splits side by side, with a caller's menu.
fn split(ui: &mut egui::Ui) -> DividerResponse {
    let place = room(ui, theme::DIVIDER_W, 80.0);
    let divider = Divider::new(place.id.with("line"), Axis::X).show(ui, place.rect);
    divider.response.context_menu(|ui| {
        MenuItem::new("Switch to Top and Bottom").show(ui);
    });
    divider
}

/// The line between two parts of a side panel.
fn panel(ui: &mut egui::Ui) -> egui::Response {
    let place = room(ui, 160.0, theme::DIVIDER_W);
    PanelDivider::new(place.id.with("line")).show(ui, place.rect)
}

pub(super) const PAGE: Page = Page {
    name: "split_divider",
    on: Surface::Panel,
    specimens: &[
        specimen!("splits", Rest, |ui| split(ui)),
        specimen!("splits hovered", Hover, |ui| split(ui)),
        specimen!("splits dragged", Drag, |ui| split(ui)),
        specimen!("splits, menu open", RightClick, |ui| split(ui)),
        specimen!("panel", Rest, |ui| panel(ui)),
        specimen!("panel hovered", Hover, |ui| panel(ui)),
    ],
};
