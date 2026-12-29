use crate::ui_kit::gallery::shown::{specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::Swatch;

const COLOUR: [u8; 3] = [137, 180, 250];

pub(super) const PAGE: Page = Page {
    name: "swatch",
    on: Surface::Dialog,
    specimens: &[
        specimen!("at rest", Rest, |ui| Swatch::new(COLOUR).show(ui)),
        specimen!("focused", Focus, |ui| Swatch::new(COLOUR).show(ui)),
        specimen!("chosen", Rest, |ui| Swatch::new(COLOUR)
            .chosen(true)
            .show(ui)),
        specimen!("chosen, light colour", Rest, |ui| Swatch::new([
            250, 240, 200
        ])
        .chosen(true)
        .show(ui)),
        specimen!("with a mark", Rest, |ui| Swatch::new([60, 60, 80])
            .mark("+")
            .show(ui)),
        specimen!("hovered, with a tooltip", Hover, |ui| Swatch::new(COLOUR)
            .tooltip("Blue")
            .show(ui)),
    ],
};
