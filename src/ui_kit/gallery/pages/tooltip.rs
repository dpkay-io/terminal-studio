use crate::ui_kit::gallery::shown::{specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{full_hover_text, tooltip_at_pointer};

const WHOLE: &str = "A name too long to be shown where it stands, on one line";

pub(super) const PAGE: Page = Page {
    name: "tooltip",
    on: Surface::Panel,
    specimens: &[
        specimen!("whole text", Hover, |ui| full_hover_text(
            ui.label("Hover me"),
            WHOLE
        )),
        specimen!("CJK and emoji, two lines", Hover, |ui| full_hover_text(
            ui.label("Hover me"),
            "名前 📎\n/work"
        )),
        specimen!("at the pointer", Hover, |ui| {
            let spot = ui.label("★");
            if spot.hovered() {
                tooltip_at_pointer(ui, spot.id, |ui| {
                    ui.label("Pinned name");
                });
            }
            spot
        }),
    ],
};
