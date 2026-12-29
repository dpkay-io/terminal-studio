use crate::ui_kit::gallery::shown::{specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::SmallAccentButton;

pub(super) const PAGE: Page = Page {
    name: "accent_button",
    on: Surface::Panel,
    specimens: &[
        specimen!("small", Rest, |ui| SmallAccentButton::new("+").show(ui)),
        specimen!("small hovered", Hover, |ui| SmallAccentButton::new("+")
            .show(ui)),
        specimen!("small focused", Focus, |ui| SmallAccentButton::new("+")
            .show(ui)),
    ],
};
