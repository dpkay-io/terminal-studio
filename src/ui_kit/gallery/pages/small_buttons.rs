use crate::ui_kit::gallery::shown::{narrow, placed, specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{PillButton, TightButton};

const LONG: &str = "Open \"a workspace with a long name\" instead";

pub(super) const PAGE: Page = Page {
    name: "small_buttons",
    on: Surface::Dialog,
    specimens: &[
        specimen!("tight", Rest, |ui| TightButton::new("Open instead")
            .show(ui)),
        specimen!("tight hovered", Hover, |ui| TightButton::new(
            "Open instead"
        )
        .show(ui)),
        specimen!("tight focused", Focus, |ui| TightButton::new(
            "Open instead"
        )
        .show(ui)),
        specimen!("tight, narrow", Rest, |ui| TightButton::new(LONG)
            .show(narrow(ui))),
        specimen!("pill", Rest, |ui| placed(
            ui,
            60.0,
            PillButton::HEIGHT,
            |ui, at, _| PillButton::new("125%").show_at(ui, at)
        )),
        specimen!("pill hovered", Hover, |ui| placed(
            ui,
            60.0,
            PillButton::HEIGHT,
            |ui, at, _| PillButton::new("125%").show_at(ui, at)
        )),
        specimen!("pill pressed", Press, |ui| placed(
            ui,
            60.0,
            PillButton::HEIGHT,
            |ui, at, _| PillButton::new("125%").show_at(ui, at)
        )),
    ],
};
