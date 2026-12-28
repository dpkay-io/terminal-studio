use crate::ui_kit::gallery::shown::{specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{drop_down, radio, MenuItem};

pub(super) const PAGE: Page = Page {
    name: "choices",
    on: Surface::Dialog,
    specimens: &[
        specimen!("radio", Rest, |ui| radio(ui, false, "Block")),
        specimen!("radio chosen", Rest, |ui| radio(ui, true, "Block")),
        specimen!("radio hovered", Hover, |ui| radio(ui, false, "Block")),
        specimen!("radio focused", Focus, |ui| radio(ui, false, "Block")),
        specimen!("drop-down", Rest, |ui| drop_down(
            ui,
            "sort",
            "Name",
            |ui| {
                MenuItem::new("Name").checked(true).show(ui);
                MenuItem::new("Time").checked(false).show(ui);
            }
        )),
        specimen!("drop-down focused", Focus, |ui| drop_down(
            ui,
            "sort",
            "Name",
            |ui| {
                MenuItem::new("Name").checked(true).show(ui);
            }
        )),
        specimen!("drop-down open", Click, |ui| drop_down(
            ui,
            "sort",
            "Name",
            |ui| {
                MenuItem::new("Name").checked(true).show(ui);
                MenuItem::new("Time").checked(false).show(ui);
            }
        )),
        specimen!("CJK and emoji", Rest, |ui| radio(ui, true, "ブロック 🚀")),
    ],
};
