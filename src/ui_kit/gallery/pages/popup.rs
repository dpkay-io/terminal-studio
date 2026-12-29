use crate::ui_kit::gallery::shown::{specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{popup_below, Button, MenuItem};

const LIST_MIN_W: f32 = 120.0;

/// What these lists hold.
fn entries(ui: &mut egui::Ui) {
    // The caller says how wide: an entry wraps in a narrower list.
    ui.set_min_width(LIST_MIN_W);
    MenuItem::new("Name").show(ui);
    MenuItem::new("Time").show(ui);
}

pub(super) const PAGE: Page = Page {
    name: "popup",
    on: Surface::Dialog,
    specimens: &[
        specimen!("shut", Rest, |ui| {
            let anchor = Button::new("Sort by").show(ui);
            popup_below(
                &anchor,
                anchor.id.with("list"),
                anchor.clicked().then_some(egui::SetOpenCommand::Toggle),
                egui::PopupCloseBehavior::CloseOnClick,
                entries,
            );
            anchor
        }),
        specimen!("open", Click, |ui| {
            let anchor = Button::new("Sort by").show(ui);
            popup_below(
                &anchor,
                anchor.id.with("list"),
                anchor.clicked().then_some(egui::SetOpenCommand::Toggle),
                egui::PopupCloseBehavior::CloseOnClick,
                entries,
            );
            anchor
        }),
        specimen!("open, wide anchor", Click, |ui| {
            let anchor = Button::new("Sort the sessions of this window by").show(ui);
            popup_below(
                &anchor,
                anchor.id.with("list"),
                anchor.clicked().then_some(egui::SetOpenCommand::Toggle),
                egui::PopupCloseBehavior::CloseOnClick,
                entries,
            );
            anchor
        }),
    ],
};
