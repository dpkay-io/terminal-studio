use crate::theme;
use crate::ui_kit::gallery::shown::{narrow, specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{collapse_arrow, IconButton, SectionHeader};

pub(super) const PAGE: Page = Page {
    name: "section_header",
    on: Surface::Panel,
    specimens: &[
        specimen!("caption", Rest, |ui| SectionHeader::caption("Appearance")
            .show(ui, |_| {})),
        specimen!("list, with an action", Rest, |ui| {
            SectionHeader::new("Changes").show(ui, |ui| {
                let (rect, plus) =
                    ui.allocate_exact_size(egui::Vec2::splat(theme::BTN_W), egui::Sense::hover());
                IconButton::new("+").show_at(ui, plus.id.with("add"), rect);
            })
        }),
        specimen!("list, coloured", Rest, |ui| SectionHeader::new("Staged")
            .colour(theme::active().git_added)
            .show(ui, |_| {})),
        specimen!("panel", Rest, |ui| SectionHeader::panel("Workspaces")
            .collapsed(false, "Collapse".into())
            .show(ui, |_| {})),
        specimen!("panel collapsed, arrow hovered", Hover, |ui| {
            SectionHeader::panel("Workspaces")
                .collapsed(true, "Expand".into())
                .show(ui, |_| {})
        }),
        specimen!("arrow focused", Focus, |ui| {
            SectionHeader::panel("Workspaces")
                .collapsed(false, "Collapse".into())
                .show(ui, |_| {})
        }),
        specimen!("the arrow alone", Rest, |ui| collapse_arrow(
            ui,
            false,
            "Collapse".into()
        )),
        specimen!("narrow", Rest, |ui| {
            SectionHeader::new("Changes not yet staged")
                .cut()
                .show(narrow(ui), |_| {})
        }),
        specimen!("narrow, hovered", Hover, |ui| {
            SectionHeader::new("Changes not yet staged")
                .cut()
                .show(narrow(ui), |_| {})
        }),
        specimen!("narrow, with an action", Rest, |ui| {
            SectionHeader::panel("Changes not yet staged")
                .cut()
                .collapsed(false, "Collapse".into())
                .show(narrow(ui), |_| {})
        }),
        specimen!("CJK and emoji", Rest, |ui| SectionHeader::panel(
            "作業場所 📁"
        )
        .show(ui, |_| {})),
    ],
};
