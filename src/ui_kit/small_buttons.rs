//! The small buttons that stand beside text: one in a line of a dialog, and
//! a pill over a corner of a pane.

use super::button::{draw, Look};
use crate::theme;

/// egui's own button with tight corners and small words.
pub struct TightButton<'a> {
    label: &'a str,
}

impl<'a> TightButton<'a> {
    pub fn new(label: &'a str) -> Self {
        Self { label }
    }

    /// Draws it; whether it was clicked.
    pub fn clicked(self, ui: &mut egui::Ui) -> bool {
        self.show(ui).clicked()
    }

    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let look = Look {
            text: None,
            fill: None,
            stroke: None,
            radius: Some(theme::R_SM),
            size: Some(theme::FONT_UI_SM),
            framed: true,
        };
        draw(ui, self.label, look, true)
    }
}

/// An outlined pill as wide as its words, drawn where the caller puts it.
pub struct PillButton<'a> {
    label: &'a str,
}

impl<'a> PillButton<'a> {
    pub const HEIGHT: f32 = theme::HEADER_H - 2.0 * theme::SP_1;

    pub fn new(label: &'a str) -> Self {
        Self { label }
    }

    /// What it takes, for the caller to place it.
    pub fn size(&self, ui: &egui::Ui) -> egui::Vec2 {
        // Only its width is read, so any colour does.
        let words = super::unwrapped_sized(
            ui,
            self.label.to_owned(),
            theme::FONT_UI_SM,
            theme::active().text,
        );
        let words_w = words.size().x;
        egui::vec2(words_w + 2.0 * theme::SP_3, Self::HEIGHT)
    }

    /// Draws it in `rect`.
    pub fn show_at(self, ui: &mut egui::Ui, rect: egui::Rect) -> egui::Response {
        let t = theme::active();
        let look = Look {
            text: Some(pill_text(t)),
            fill: Some(t.surface1),
            stroke: Some(t.border_subtle),
            radius: Some(theme::R_MD),
            size: Some(theme::FONT_UI_SM),
            framed: true,
        };
        ui.put(rect, |ui: &mut egui::Ui| draw(ui, self.label, look, true))
    }
}

/// A pill's words, readable on its fill.
fn pill_text(t: &theme::Theme) -> egui::Color32 {
    theme::readable_on(t.text, t.surface1)
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
mod tests {
    use super::*;
    use crate::ui_kit::testing::{assert_draws_like, pressed};

    const LABEL: &str = "Open \"api\" instead";
    const ZOOM: &str = "125%";

    #[test]
    fn a_tight_button_draws_as_the_egui_it_replaced() {
        assert_draws_like(
            |ui| {
                let response = TightButton::new(LABEL).show(ui);
                ui.label("after");
                response
            },
            |ui| {
                let words = egui::RichText::new(LABEL).size(11.0);
                let response = ui.add(egui::Button::new(words).corner_radius(3));
                ui.label("after");
                response
            },
        );
    }

    fn pill(ui: &mut egui::Ui) -> egui::Response {
        let size = PillButton::new(ZOOM).size(ui);
        let rect = egui::Rect::from_min_size(egui::pos2(50.0, 60.0), size);
        PillButton::new(ZOOM).show_at(ui, rect)
    }

    #[test]
    fn a_pill_draws_as_the_egui_it_replaced() {
        assert_draws_like(pill, |ui| {
            let t = theme::active();
            let font = egui::FontId::proportional(11.0);
            let words_w = ui
                .fonts_mut(|f| f.layout_no_wrap(ZOOM.to_owned(), font, t.text))
                .size()
                .x;
            let size = egui::vec2(words_w + 2.0 * 6.0, 22.0);
            let rect = egui::Rect::from_min_size(egui::pos2(50.0, 60.0), size);
            let words = egui::RichText::new(ZOOM).size(11.0).color(t.text);
            ui.put(
                rect,
                egui::Button::new(words)
                    .fill(t.surface1)
                    .stroke(egui::Stroke::new(theme::STROKE_THIN, t.border_subtle))
                    .corner_radius(theme::R_MD),
            )
        });
    }

    #[test]
    fn both_click_with_the_hand_unless_disabled() {
        let hand = (true, egui::CursorIcon::PointingHand);
        let none = (false, egui::CursorIcon::Default);
        let tight = |ui: &mut egui::Ui| TightButton::new(LABEL).show(ui);
        assert_eq!(pressed(true, tight), hand);
        assert_eq!(pressed(false, tight), none);
        assert_eq!(pressed(true, pill), hand);
        assert_eq!(pressed(false, pill), none);
    }

    /// 4.39:1 in Catppuccin Latte with the theme's text as it is.
    #[test]
    fn a_pills_words_read_in_every_theme() {
        for t in theme::all_themes() {
            let ratio = theme::contrast_between(pill_text(t), theme::rgb(t.surface1));
            assert!(ratio >= theme::CONTRAST_AA, "{:?} {ratio:.2}", t.id);
        }
    }
}
