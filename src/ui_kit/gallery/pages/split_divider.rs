use crate::theme;
use crate::ui_kit::gallery::shown::{placed, specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{Axis, Divider, MenuItem, PanelDivider};

/// How high and how wide the lines shown here are.
const TALL: f32 = 80.0;
const WIDE: f32 = 160.0;

pub(super) const PAGE: Page = Page {
    name: "split_divider",
    on: Surface::Panel,
    specimens: &[
        specimen!("splits", Rest, |ui| placed(
            ui,
            theme::DIVIDER_W,
            TALL,
            |ui, at, id| { Divider::new(id, Axis::X).show(ui, at) }
        )),
        specimen!("splits hovered", Hover, |ui| placed(
            ui,
            theme::DIVIDER_W,
            TALL,
            |ui, at, id| { Divider::new(id, Axis::X).show(ui, at) }
        )),
        specimen!("splits dragged", Drag, |ui| placed(
            ui,
            theme::DIVIDER_W,
            TALL,
            |ui, at, id| { Divider::new(id, Axis::X).show(ui, at) }
        )),
        specimen!("splits, menu open", RightClick, |ui| placed(
            ui,
            theme::DIVIDER_W,
            TALL,
            |ui, at, id| {
                let divider = Divider::new(id, Axis::X).show(ui, at);
                divider.response.context_menu(|ui| {
                    MenuItem::new("Switch to Top and Bottom").show(ui);
                });
                divider
            }
        )),
        specimen!("panel", Rest, |ui| placed(
            ui,
            WIDE,
            theme::DIVIDER_W,
            |ui, at, id| { PanelDivider::new(id).show(ui, at) }
        )),
        specimen!("panel hovered", Hover, |ui| placed(
            ui,
            WIDE,
            theme::DIVIDER_W,
            |ui, at, id| { PanelDivider::new(id).show(ui, at) }
        )),
    ],
};
