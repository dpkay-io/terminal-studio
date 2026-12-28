use crate::ui_kit::gallery::shown::{narrow, specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{Chip, Toggle};

pub(super) const PAGE: Page = Page {
    name: "toggle",
    on: Surface::Dialog,
    specimens: &[
        specimen!("chip", Rest, |ui| Chip::new("Block", false).show(ui)),
        specimen!("chip chosen", Rest, |ui| Chip::new("Block", true).show(ui)),
        specimen!("chip hovered", Hover, |ui| Chip::new("Block", false)
            .show(ui)),
        specimen!("chip pressed", Press, |ui| Chip::new("Block", false)
            .show(ui)),
        specimen!("chip focused", Focus, |ui| Chip::new("Block", false)
            .show(ui)),
        specimen!("chip, CJK and emoji", Rest, |ui| Chip::new("下線 ▁", true)
            .show(ui)),
        specimen!("off", Rest, on = false, |ui| Toggle::new(
            on,
            "Show the tab bar"
        )
        .show(ui)),
        specimen!("on", Rest, on = true, |ui| Toggle::new(
            on,
            "Show the tab bar"
        )
        .show(ui)),
        specimen!("hovered", Hover, on = false, |ui| Toggle::new(
            on, "Tab bar"
        )
        .show(ui)),
        specimen!("focused", Focus, on = false, |ui| Toggle::new(
            on, "Tab bar"
        )
        .show(ui)),
        specimen!("narrow", Rest, on = true, |ui| {
            Toggle::new(on, "Save the output of terminals when quitting").show(narrow(ui))
        }),
    ],
};
