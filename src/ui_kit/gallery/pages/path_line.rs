use std::path::Path;

use crate::ui_kit::gallery::shown::{specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::path_line;

const PATH: &str = "/Users/someone/work/terminal-studio/src/ui_kit/gallery";

pub(super) const PAGE: Page = Page {
    name: "path_line",
    on: Surface::Dialog,
    specimens: &[
        specimen!("whole", Rest, |ui| path_line(ui, Path::new(PATH), 320.0)),
        specimen!("cut", Rest, |ui| path_line(ui, Path::new(PATH), 90.0)),
        specimen!("hovered", Hover, |ui| path_line(ui, Path::new(PATH), 90.0)),
        specimen!("CJK and emoji", Rest, |ui| path_line(
            ui,
            Path::new("/work/漢字かな/🚀"),
            320.0
        )),
    ],
};
