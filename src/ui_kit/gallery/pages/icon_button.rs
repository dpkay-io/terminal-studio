use crate::theme;
use crate::ui_kit::gallery::shown::{placed, specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{danger_icon_color, IconButton, IconButtonStyle, IconSize};

pub(super) const PAGE: Page = Page {
    name: "icon_button",
    on: Surface::Panel,
    specimens: &[
        specimen!("at rest", Rest, |ui| placed(
            ui,
            theme::BTN_W,
            theme::BTN_W,
            |ui, at, id| { IconButton::new("⊞").show_at(ui, id, at) }
        )),
        specimen!("hovered, with a tooltip", Hover, |ui| placed(
            ui,
            theme::BTN_W,
            theme::BTN_W,
            |ui, at, id| {
                IconButton::new("⊞")
                    .tooltip("Split to the right")
                    .show_at(ui, id, at)
            }
        )),
        specimen!("focused", Focus, |ui| placed(
            ui,
            theme::BTN_W,
            theme::BTN_W,
            |ui, at, id| { IconButton::new("⊞").show_at(ui, id, at) }
        )),
        specimen!("danger", Rest, |ui| placed(
            ui,
            theme::BTN_W,
            theme::BTN_W,
            |ui, at, id| {
                IconButton::new("✖")
                    .style(IconButtonStyle::Danger)
                    .colour(danger_icon_color())
                    .show_at(ui, id, at)
            }
        )),
        specimen!("danger hovered", Hover, |ui| placed(
            ui,
            theme::BTN_W,
            theme::BTN_W,
            |ui, at, id| {
                IconButton::new("✖")
                    .style(IconButtonStyle::Danger)
                    .colour(danger_icon_color())
                    .show_at(ui, id, at)
            }
        )),
        specimen!("close size", Rest, |ui| placed(
            ui,
            theme::BTN_W,
            theme::BTN_W,
            |ui, at, id| {
                IconButton::new("✕")
                    .size(IconSize::Close)
                    .show_at(ui, id, at)
            }
        )),
        specimen!("find size", Rest, |ui| placed(
            ui,
            theme::BTN_W,
            theme::BTN_W,
            |ui, at, id| {
                IconButton::new("↑")
                    .size(IconSize::Find)
                    .show_at(ui, id, at)
            }
        )),
        specimen!("window size", Rest, |ui| placed(
            ui,
            theme::BTN_W,
            theme::BTN_W,
            |ui, at, id| {
                IconButton::new("□")
                    .size(IconSize::Window)
                    .show_at(ui, id, at)
            }
        )),
        specimen!("add size", Rest, |ui| placed(
            ui,
            theme::BTN_W,
            theme::BTN_W,
            |ui, at, id| { IconButton::new("+").size(IconSize::Add).show_at(ui, id, at) }
        )),
    ],
};
