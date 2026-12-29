use crate::ui_kit::gallery::shown::{in_menu, specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{Danger, MenuItem};

pub(super) const PAGE: Page = Page {
    name: "menu",
    on: Surface::Dialog,
    specimens: &[
        specimen!("at rest", Rest, |ui| in_menu(ui, |ui| MenuItem::new(
            "Rename"
        )
        .show(ui))),
        specimen!("hovered", Hover, |ui| in_menu(ui, |ui| MenuItem::new(
            "Rename"
        )
        .show(ui))),
        specimen!("focused", Focus, |ui| in_menu(ui, |ui| MenuItem::new(
            "Rename"
        )
        .show(ui))),
        specimen!("checked", Rest, |ui| in_menu(ui, |ui| MenuItem::new(
            "Name"
        )
        .checked(true)
        .show(ui))),
        specimen!("not checked", Rest, |ui| in_menu(ui, |ui| MenuItem::new(
            "Time"
        )
        .checked(false)
        .show(ui))),
        specimen!("strong danger", Rest, |ui| in_menu(ui, |ui| MenuItem::new(
            "Revert changes"
        )
        .danger(Danger::Strong)
        .show(ui))),
        specimen!("soft danger", Rest, |ui| in_menu(ui, |ui| MenuItem::new(
            "Close all"
        )
        .danger(Danger::Soft)
        .show(ui))),
        specimen!("disabled", Rest, |ui| in_menu(ui, |ui| MenuItem::new(
            "Paste"
        )
        .enabled(false)
        .show(ui))),
        specimen!("tall", Rest, |ui| in_menu(ui, |ui| MenuItem::new("Copy")
            .tall()
            .show(ui))),
        specimen!("small", Rest, |ui| in_menu(ui, |ui| MenuItem::new(
            "Close All"
        )
        .small()
        .show(ui))),
        specimen!("CJK and emoji", Rest, |ui| in_menu(ui, |ui| MenuItem::new(
            "名前を変更 ✏"
        )
        .show(ui))),
        specimen!("context menu", RightClick, |ui| {
            let spot = ui.label("Right-click");
            spot.context_menu(|ui| {
                MenuItem::new("Rename").show(ui);
                MenuItem::new("Close").danger(Danger::Soft).show(ui);
            });
            spot
        }),
    ],
};
