//! The icon buttons of a header row: a frameless square, and a square that
//! stays lit while what it turns on shows.

use super::pointer::hand_on_hover;
use crate::theme;

/// A frameless square icon button one header row high.
pub struct HeaderButton<'a> {
    icon: &'a str,
    colour: Option<egui::Color32>,
}

impl<'a> HeaderButton<'a> {
    pub fn new(icon: &'a str) -> Self {
        Self { icon, colour: None }
    }

    /// egui's text colour unless set.
    pub fn colour(mut self, colour: egui::Color32) -> Self {
        self.colour = Some(colour);
        self
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "ui_kit is where the controls are built from egui"
    )]
    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let mut icon = egui::RichText::new(self.icon).size(theme::FONT_UI_MD);
        if let Some(colour) = self.colour {
            icon = icon.color(colour);
        }
        let resp = ui.add(
            egui::Button::new(icon)
                .min_size(egui::Vec2::splat(theme::HEADER_H))
                .frame(false),
        );
        hand_on_hover(&resp);
        resp
    }
}

/// A header's toggle: filled while on (the text colour on the selection fill,
/// which an accent icon would barely show on).
pub struct IconToggle<'a> {
    icon: &'a str,
    on: bool,
}

impl<'a> IconToggle<'a> {
    /// Exactly this wide, so that a header can leave room for it.
    pub const WIDTH: f32 = theme::ICON_LG + 2.0 * theme::ICON_PAD;
    const HEIGHT: f32 = theme::HEADER_H - 2.0 * theme::SP_1;
    /// Emoji are drawn smaller than symbols, so a larger size matches them.
    const ICON_SIZE: f32 = theme::FONT_STATUS;

    pub fn new(icon: &'a str, on: bool) -> Self {
        Self { icon, on }
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "ui_kit is where the controls are built from egui"
    )]
    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let t = theme::active();
        let colour = if self.on { t.text } else { t.fg_muted };
        let icon = egui::RichText::new(self.icon)
            .size(Self::ICON_SIZE)
            .color(colour);
        // Button padding would make it wider than said; the square itself
        // pads the glyph.
        let resp = ui
            .scope(|ui| {
                ui.spacing_mut().button_padding = egui::Vec2::ZERO;
                ui.add_sized(
                    egui::vec2(Self::WIDTH, Self::HEIGHT),
                    egui::Button::selectable(self.on, icon),
                )
            })
            .inner;
        hand_on_hover(&resp);
        resp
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

    const GEAR: &str = "\u{2699}";
    const EYE: &str = "\u{1f441}";

    fn then_another(ui: &mut egui::Ui, button: egui::Response) -> egui::Response {
        ui.label("after");
        button
    }

    #[test]
    fn a_header_button_draws_as_the_egui_it_replaced() {
        for coloured in [false, true] {
            assert_draws_like(
                |ui| {
                    let mut button = HeaderButton::new(GEAR);
                    if coloured {
                        button = button.colour(theme::active().accent);
                    }
                    let response = button.show(ui);
                    then_another(ui, response)
                },
                |ui| {
                    let mut icon = egui::RichText::new(GEAR).size(13.0);
                    if coloured {
                        icon = icon.color(theme::active().accent);
                    }
                    let button = egui::Button::new(icon)
                        .min_size(egui::vec2(26.0, 26.0))
                        .frame(false);
                    let response = ui.add(button);
                    then_another(ui, response)
                },
            );
        }
    }

    #[test]
    fn a_toggle_draws_as_the_egui_it_replaced() {
        for on in [false, true] {
            assert_draws_like(
                |ui| {
                    let response = IconToggle::new(EYE, on).show(ui);
                    then_another(ui, response)
                },
                |ui| {
                    let t = theme::active();
                    let colour = if on { t.text } else { t.fg_muted };
                    let response = ui
                        .scope(|ui| {
                            ui.spacing_mut().button_padding = egui::Vec2::ZERO;
                            let icon = egui::RichText::new(EYE).size(16.0).color(colour);
                            ui.add_sized(
                                egui::vec2(IconToggle::WIDTH, 22.0),
                                egui::Button::selectable(on, icon),
                            )
                        })
                        .inner;
                    then_another(ui, response)
                },
            );
        }
    }

    #[test]
    fn both_click_with_the_hand_unless_disabled() {
        let hand = (true, egui::CursorIcon::PointingHand);
        let none = (false, egui::CursorIcon::Default);
        let button = |ui: &mut egui::Ui| HeaderButton::new(GEAR).show(ui);
        let toggle = |ui: &mut egui::Ui| IconToggle::new(EYE, false).show(ui);
        assert_eq!(pressed(true, button), hand);
        assert_eq!(pressed(false, button), none);
        assert_eq!(pressed(true, toggle), hand);
        assert_eq!(pressed(false, toggle), none);
    }
}
