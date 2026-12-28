use crate::theme;
use crate::ui_kit::gallery::shown::{room, specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{danger_icon_color, IconButton, IconButtonStyle, IconSize};

/// Draws `button` in a square of its own.
fn square(ui: &mut egui::Ui, button: IconButton<'_>) -> egui::Response {
    let place = room(ui, theme::BTN_W, theme::BTN_W);
    button.show_at(ui, place.id.with("button"), place.rect)
}

pub(super) const PAGE: Page = Page {
    name: "icon_button",
    on: Surface::Panel,
    specimens: &[
        specimen!("at rest", Rest, |ui| square(ui, IconButton::new("⊞"))),
        specimen!("hovered, with a tooltip", Hover, |ui| {
            square(ui, IconButton::new("⊞").tooltip("Split to the right"))
        }),
        specimen!("danger", Rest, |ui| square(
            ui,
            IconButton::new("✖")
                .style(IconButtonStyle::Danger)
                .colour(danger_icon_color())
        )),
        specimen!("danger hovered", Hover, |ui| square(
            ui,
            IconButton::new("✖")
                .style(IconButtonStyle::Danger)
                .colour(danger_icon_color())
        )),
        specimen!("close size", Rest, |ui| {
            square(ui, IconButton::new("✕").size(IconSize::Close))
        }),
        specimen!("find size", Rest, |ui| {
            square(ui, IconButton::new("↑").size(IconSize::Find))
        }),
        specimen!("window size", Rest, |ui| {
            square(ui, IconButton::new("□").size(IconSize::Window))
        }),
        specimen!("add size", Rest, |ui| {
            square(ui, IconButton::new("+").size(IconSize::Add))
        }),
    ],
};
