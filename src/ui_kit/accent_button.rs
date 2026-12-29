//! egui's own button with a small word in the accent colour: an extra beside a
//! line of text.

use super::button::{draw, on_plain_button, Look};
use crate::theme;

pub struct SmallAccentButton<'a> {
    label: &'a str,
}

impl<'a> SmallAccentButton<'a> {
    pub fn new(label: &'a str) -> Self {
        Self { label }
    }

    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let look = Look {
            text: Some(on_plain_button(ui, theme::active().accent_strong)),
            fill: None,
            stroke: None,
            radius: Some(theme::R_MD),
            size: Some(theme::FONT_UI_SM),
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

    const PLUS: &str = "+";

    #[test]
    fn draws_as_the_egui_it_replaced() {
        assert_draws_like(
            |ui| SmallAccentButton::new(PLUS).show(ui),
            |ui| {
                let colour = on_plain_button(ui, theme::active().accent_strong);
                let words = egui::RichText::new(PLUS).size(11.0).color(colour);
                ui.add(egui::Button::new(words).corner_radius(6))
            },
        );
    }

    #[test]
    fn clicks_with_the_hand_unless_disabled() {
        let button = |ui: &mut egui::Ui| SmallAccentButton::new(PLUS).show(ui);
        assert_eq!(
            pressed(true, button),
            (true, egui::CursorIcon::PointingHand)
        );
        assert_eq!(pressed(false, button), (false, egui::CursorIcon::Default));
    }

    #[test]
    fn its_words_read_on_the_button_in_every_theme() {
        for t in theme::all_themes() {
            let text = theme::readable_on(t.accent_strong, t.surface1);
            let ratio = theme::contrast_between(text, theme::rgb(t.surface1));
            assert!(ratio >= theme::CONTRAST_AA, "{:?}: {ratio:.2}", t.id);
        }
    }
}
