//! egui's own button with only its words or its outline coloured: one with no
//! frame, and the outlined one that asks to delete.

use super::button::{draw, on_plain_button, Look};
use crate::theme;

/// Words that take a click, with no frame.
pub struct BareButton<'a> {
    label: &'a str,
    colour: Option<egui::Color32>,
    size: Option<f32>,
}

impl<'a> BareButton<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            colour: None,
            size: None,
        }
    }

    /// egui's text colour unless set.
    pub fn colour(mut self, colour: egui::Color32) -> Self {
        self.colour = Some(colour);
        self
    }

    /// In the small size, for a row of a list.
    pub fn small(mut self) -> Self {
        self.size = Some(theme::FONT_UI_SM);
        self
    }

    /// Draws it; whether it was clicked.
    pub fn clicked(self, ui: &mut egui::Ui) -> bool {
        self.show(ui).clicked()
    }

    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let look = Look {
            text: self.colour,
            fill: None,
            stroke: None,
            radius: None,
            size: self.size,
            framed: false,
        };
        draw(ui, self.label, look, true)
    }
}

/// A plain button outlined in the error colour: it only leads to the question
/// whether to delete, so it is not the filled `Button::danger`.
pub struct DangerOutlineButton<'a> {
    label: &'a str,
}

impl<'a> DangerOutlineButton<'a> {
    pub fn new(label: &'a str) -> Self {
        Self { label }
    }

    /// Draws it; whether it was clicked.
    pub fn clicked(self, ui: &mut egui::Ui) -> bool {
        self.show(ui).clicked()
    }

    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let error = theme::active().error;
        let look = Look {
            text: Some(on_plain_button(ui, error)),
            fill: None,
            stroke: Some(error),
            radius: None,
            size: None,
            framed: true,
        };
        draw(ui, self.label, look, true)
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
mod tests {
    use super::*;
    use crate::ui_kit::testing::{assert_draws_like, pressed};

    const CROSS: &str = "\u{d7}";
    const DELETE: &str = "Delete";

    #[test]
    fn a_bare_button_draws_as_the_egui_it_replaced() {
        for small in [false, true] {
            assert_draws_like(
                |ui| {
                    let mut button = BareButton::new(CROSS).colour(theme::active().overlay1);
                    if small {
                        button = button.small();
                    }
                    let response = button.show(ui);
                    ui.label("after");
                    response
                },
                |ui| {
                    let mut words = egui::RichText::new(CROSS).color(theme::active().overlay1);
                    if small {
                        words = words.size(11.0);
                    }
                    let response = ui.add(egui::Button::new(words).frame(false));
                    ui.label("after");
                    response
                },
            );
        }
    }

    #[test]
    fn a_danger_outline_button_draws_as_the_egui_it_replaced() {
        assert_draws_like(
            |ui| DangerOutlineButton::new(DELETE).show(ui),
            |ui| {
                let error = theme::active().error;
                let words = egui::RichText::new(DELETE).color(on_plain_button(ui, error));
                let button = egui::Button::new(words).stroke(egui::Stroke::new(1.0_f32, error));
                ui.add(button)
            },
        );
    }

    #[test]
    fn both_click_with_the_hand_unless_disabled() {
        let hand = (true, egui::CursorIcon::PointingHand);
        let none = (false, egui::CursorIcon::Default);
        let bare = |ui: &mut egui::Ui| BareButton::new(CROSS).show(ui);
        let outline = |ui: &mut egui::Ui| DangerOutlineButton::new(DELETE).show(ui);
        assert_eq!(pressed(true, bare), hand);
        assert_eq!(pressed(false, bare), none);
        assert_eq!(pressed(true, outline), hand);
        assert_eq!(pressed(false, outline), none);
    }
}
