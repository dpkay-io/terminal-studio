use crate::theme;
use crate::ui_kit::gallery::shown::{specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{BareButton, DangerOutlineButton};

pub(super) const PAGE: Page = Page {
    name: "plain_buttons",
    on: Surface::Dialog,
    specimens: &[
        specimen!("bare", Rest, |ui| BareButton::new("Show in Finder")
            .show(ui)),
        specimen!("bare hovered", Hover, |ui| BareButton::new(
            "Show in Finder"
        )
        .show(ui)),
        specimen!("bare focused", Focus, |ui| BareButton::new(
            "Show in Finder"
        )
        .show(ui)),
        specimen!("bare, small and coloured", Rest, |ui| BareButton::new("×")
            .colour(theme::active().subtext0)
            .small()
            .show(ui)),
        specimen!("danger outline", Rest, |ui| DangerOutlineButton::new(
            "Delete"
        )
        .show(ui)),
        specimen!("danger outline hovered", Hover, |ui| {
            DangerOutlineButton::new("Delete").show(ui)
        }),
        specimen!("danger outline focused", Focus, |ui| {
            DangerOutlineButton::new("Delete").show(ui)
        }),
    ],
};
