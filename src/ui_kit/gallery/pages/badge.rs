use crate::ui_kit::gallery::shown::{specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::Badge;

pub(super) const PAGE: Page = Page {
    name: "badge",
    on: Surface::Dialog,
    specimens: &[
        specimen!("at rest", Rest, |ui| Badge::new("\u{2318}\u{21E7}P")
            .show(ui)),
        specimen!("CJK and emoji", Rest, |ui| Badge::new("漢字 🚀").show(ui)),
        specimen!("no text", Rest, |ui| Badge::new("").show(ui)),
    ],
};
