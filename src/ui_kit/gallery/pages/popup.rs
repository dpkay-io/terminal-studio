use crate::ui_kit::gallery::shown::{specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{popup_below, Button, MenuItem};

const LIST_MIN_W: f32 = 120.0;

/// A button with the list under it, which a click opens and shuts.
fn sort_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let anchor = Button::new(label).show(ui);
    popup_below(
        &anchor,
        anchor.id.with("list"),
        anchor.clicked().then_some(egui::SetOpenCommand::Toggle),
        egui::PopupCloseBehavior::CloseOnClick,
        |ui| {
            // The caller says how wide: an entry wraps in a narrower list.
            ui.set_min_width(LIST_MIN_W);
            MenuItem::new("Name").show(ui);
            MenuItem::new("Time").show(ui);
        },
    );
    anchor
}

pub(super) const PAGE: Page = Page {
    name: "popup",
    on: Surface::Dialog,
    specimens: &[
        specimen!("shut", Rest, |ui| sort_button(ui, "Sort by")),
        specimen!("open", Click, |ui| sort_button(ui, "Sort by")),
        specimen!("open, wide anchor", Click, |ui| {
            sort_button(ui, "Sort the sessions of this window by")
        }),
    ],
};
