use crate::ui_kit::gallery::shown::{specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{code, elided, elided_at_start, heading, label, muted, secondary};

const PATH: &str = "/Users/someone/work/terminal-studio/src/ui_kit/gallery";

pub(super) const PAGE: Page = Page {
    name: "text",
    on: Surface::Panel,
    specimens: &[
        specimen!("heading", Rest, |ui| heading("Sessions")),
        specimen!("label", Rest, |ui| label("Shell")),
        specimen!("secondary", Rest, |ui| secondary("Working folder")),
        specimen!("muted", Rest, |ui| muted("Press Enter to open")),
        specimen!("code", Rest, |ui| code("cargo build --release")),
        specimen!("CJK and emoji", Rest, |ui| label("漢字かな 한글 🚀 ✓")),
        specimen!("cut at the end", Rest, |ui| elided(
            ui,
            PATH,
            egui::TextStyle::Body.resolve(ui.style()),
            ui.visuals().text_color(),
            160.0
        )),
        specimen!("cut at the start", Rest, |ui| elided_at_start(
            ui,
            PATH,
            egui::TextStyle::Body.resolve(ui.style()),
            ui.visuals().text_color(),
            160.0
        )),
    ],
};
