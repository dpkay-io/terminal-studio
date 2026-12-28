use crate::theme;
use crate::ui_kit::gallery::shown::{specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{HeaderButton, IconToggle};

pub(super) const PAGE: Page = Page {
    name: "header_buttons",
    on: Surface::Panel,
    specimens: &[
        specimen!("at rest", Rest, |ui| HeaderButton::new("⚙").show(ui)),
        specimen!("hovered", Hover, |ui| HeaderButton::new("⚙").show(ui)),
        specimen!("pressed", Press, |ui| HeaderButton::new("⚙").show(ui)),
        specimen!("focused", Focus, |ui| HeaderButton::new("⚙").show(ui)),
        specimen!("coloured", Rest, |ui| HeaderButton::new("⚙")
            .colour(theme::active().accent)
            .show(ui)),
        specimen!("toggle off", Rest, |ui| IconToggle::new("👁", false)
            .show(ui)),
        specimen!("toggle on", Rest, |ui| IconToggle::new("👁", true).show(ui)),
        specimen!("toggle hovered", Hover, |ui| IconToggle::new("👁", false)
            .show(ui)),
        specimen!("toggle focused", Focus, |ui| IconToggle::new("👁", true)
            .show(ui)),
    ],
};
