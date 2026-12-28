use crate::ui_kit::gallery::shown::{specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{scroll_area, ScrollKind};

const ROW: &str = "a line that is wider than the area it is scrolled in, to the side";

/// An area of `kind` with more lines than it has room for.
fn lines(ui: &mut egui::Ui, kind: ScrollKind) -> egui::scroll_area::ScrollAreaOutput<()> {
    scroll_area(ui, "lines", kind)
        .max_height(70.0)
        .max_width(200.0)
        .show(ui, |ui| {
            for n in 1..=12 {
                ui.add(egui::Label::new(format!("{n}: {ROW}")).extend());
            }
        })
}

pub(super) const PAGE: Page = Page {
    name: "scroll",
    on: Surface::Panel,
    specimens: &[
        specimen!("panel", Hover, |ui| lines(ui, ScrollKind::Panel)),
        specimen!("page", Hover, |ui| lines(ui, ScrollKind::Page)),
        specimen!("document", Hover, |ui| lines(ui, ScrollKind::Document)),
    ],
};
