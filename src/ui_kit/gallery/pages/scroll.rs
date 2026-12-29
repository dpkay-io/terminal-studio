use crate::ui_kit::gallery::shown::{specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{scroll_area, ScrollKind};

const ROW: &str = "a line that is wider than the area it is scrolled in, to the side";
/// The room of the areas shown here.
const HIGH: f32 = 70.0;
const WIDE: f32 = 200.0;

/// More lines than an area has room for.
fn lines(ui: &mut egui::Ui) {
    for n in 1..=12 {
        ui.add(egui::Label::new(format!("{n}: {ROW}")).extend());
    }
}

pub(super) const PAGE: Page = Page {
    name: "scroll",
    on: Surface::Panel,
    specimens: &[
        specimen!("panel", Hover, |ui| {
            scroll_area(ui, "lines", ScrollKind::Panel)
                .max_height(HIGH)
                .max_width(WIDE)
                .show(ui, lines)
        }),
        specimen!("page", Hover, |ui| {
            scroll_area(ui, "lines", ScrollKind::Page)
                .max_height(HIGH)
                .max_width(WIDE)
                .show(ui, lines)
        }),
        specimen!("document", Hover, |ui| {
            scroll_area(ui, "lines", ScrollKind::Document)
                .max_height(HIGH)
                .max_width(WIDE)
                .show(ui, lines)
        }),
    ],
};
