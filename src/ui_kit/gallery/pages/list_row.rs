use crate::ui_kit::gallery::shown::{narrow, specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::ListRow;

const LONG: &str = "a_very_long_file_name_that_does_not_fit_in_its_row.rs";

pub(super) const PAGE: Page = Page {
    name: "list_row",
    on: Surface::Dialog,
    specimens: &[
        specimen!("at rest", Rest, |ui| ListRow::new(
            ui.scope_id().with("row")
        )
        .title("main.rs")
        .kind("rs")
        .subtitle("/work/terminal-studio/src")
        .keys("\u{2318}P")
        .show(ui)),
        specimen!("hovered", Hover, |ui| ListRow::new(
            ui.scope_id().with("row")
        )
        .title("main.rs")
        .kind("rs")
        .subtitle("/work/terminal-studio/src")
        .keys("\u{2318}P")
        .show(ui)),
        specimen!("focused", Focus, |ui| ListRow::new(
            ui.scope_id().with("row")
        )
        .title("main.rs")
        .kind("rs")
        .subtitle("/work/terminal-studio/src")
        .keys("\u{2318}P")
        .show(ui)),
        specimen!("chosen", Rest, |ui| ListRow::new(ui.scope_id().with("row"))
            .title("main.rs")
            .kind("rs")
            .subtitle("/work/terminal-studio/src")
            .keys("\u{2318}P")
            .selected(true)
            .show(ui)),
        specimen!("title only", Rest, |ui| ListRow::new(
            ui.scope_id().with("row")
        )
        .title("Split to the right")
        .show(ui)),
        specimen!("cut text, hovered", Hover, |ui| ListRow::new(
            ui.scope_id().with("row")
        )
        .title(LONG)
        .subtitle("/work/terminal-studio/src/app/ui/left_panel")
        .width(220.0)
        .show(ui)),
        specimen!("narrow", Rest, |ui| ListRow::new(ui.scope_id().with("row"))
            .title("main.rs")
            .kind("rs")
            .subtitle("/work/terminal-studio/src")
            .keys("\u{2318}P")
            .show(narrow(ui))),
        specimen!("no text", Rest, |ui| ListRow::new(
            ui.scope_id().with("row")
        )
        .show(ui)),
        specimen!("CJK and emoji", Rest, |ui| ListRow::new(
            ui.scope_id().with("row")
        )
        .title("読んでください 📘.md")
        .kind("md")
        .subtitle("文書")
        .show(ui)),
    ],
};
