use crate::ui_kit::gallery::shown::{narrow, specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{Button, Tone, ToolbarButton};

const LONG: &str = "Close every session and remove the workspace";

pub(super) const PAGE: Page = Page {
    name: "button",
    on: Surface::Dialog,
    specimens: &[
        specimen!("secondary", Rest, |ui| Button::new("Cancel").show(ui)),
        specimen!("primary", Rest, |ui| Button::primary("Save").show(ui)),
        specimen!("danger", Rest, |ui| Button::danger("Delete").show(ui)),
        specimen!("hovered", Hover, |ui| Button::primary("Save").show(ui)),
        specimen!("focused", Focus, |ui| Button::new("Cancel").show(ui)),
        specimen!("disabled", Rest, |ui| Button::primary("Save")
            .enabled(false)
            .show(ui)),
        specimen!("long text, narrow", Rest, |ui| Button::new(LONG)
            .show(narrow(ui))),
        specimen!("no text", Rest, |ui| Button::new("").show(ui)),
        specimen!("CJK and emoji", Rest, |ui| Button::new("保存 💾").show(ui)),
        specimen!("toolbar accent", Rest, |ui| {
            ToolbarButton::new("Accept", Tone::Accent, 1.0).show(ui)
        }),
        specimen!("toolbar hovered", Hover, |ui| {
            ToolbarButton::new("Accept", Tone::Accent, 1.0).show(ui)
        }),
        specimen!("toolbar pressed", Press, |ui| {
            ToolbarButton::new("Accept", Tone::Accent, 1.0).show(ui)
        }),
        specimen!("toolbar focused", Focus, |ui| {
            ToolbarButton::new("Accept", Tone::Accent, 1.0).show(ui)
        }),
        specimen!("toolbar neutral", Rest, |ui| {
            ToolbarButton::new("Next", Tone::Neutral, 1.0).show(ui)
        }),
        specimen!("toolbar success", Rest, |ui| {
            ToolbarButton::new("Stage", Tone::Success, 1.0).show(ui)
        }),
        specimen!("toolbar error", Rest, |ui| {
            ToolbarButton::new("Revert", Tone::Error, 1.0).show(ui)
        }),
        specimen!("toolbar zoomed", Rest, |ui| {
            ToolbarButton::new("Accept", Tone::Accent, 1.5).show(ui)
        }),
        specimen!("toolbar mode in use", Rest, |ui| {
            ToolbarButton::mode("Inline", true).show(ui)
        }),
    ],
};
