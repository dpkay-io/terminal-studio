use super::pointer::hand_on_hover;
use super::tooltip::with_hover_text;
use crate::theme;

/// Drawn on the chosen swatch of a colour row.
pub const SWATCH_CHOSEN_GLYPH: &str = "\u{2713}";

/// A colour to pick: the chosen one has a bold ring and a ✓ in a colour
/// readable on it, so the chosen colour shows whichever swatch it is.
pub struct Swatch<'a> {
    colour: [u8; 3],
    chosen: bool,
    mark: Option<&'a str>,
    tooltip: Option<&'a str>,
}

impl<'a> Swatch<'a> {
    pub fn new(colour: [u8; 3]) -> Self {
        Self {
            colour,
            chosen: false,
            mark: None,
            tooltip: None,
        }
    }

    pub fn chosen(mut self, chosen: bool) -> Self {
        self.chosen = chosen;
        self
    }

    /// What it shows while not chosen, such as the "+" of a swatch that opens
    /// more colours.
    pub fn mark(mut self, mark: &'a str) -> Self {
        self.mark = Some(mark);
        self
    }

    pub fn tooltip(mut self, tooltip: &'a str) -> Self {
        self.tooltip = Some(tooltip);
        self
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "ui_kit is where the controls are built from egui"
    )]
    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let t = theme::active();
        let ring = if self.chosen {
            egui::Stroke::new(theme::STROKE_BOLD, t.text)
        } else {
            egui::Stroke::new(theme::STROKE_THIN, t.overlay0)
        };
        let swatch = egui::Button::new("")
            .fill(theme::from_rgb(self.colour))
            .stroke(ring)
            .min_size(egui::vec2(theme::BTN_W, theme::BTN_W))
            .corner_radius(theme::R_MD);
        let resp = ui.add(swatch);
        let glyph = if self.chosen {
            Some(SWATCH_CHOSEN_GLYPH)
        } else {
            self.mark
        };
        if let Some(glyph) = glyph {
            ui.painter().text(
                resp.rect.center(),
                egui::Align2::CENTER_CENTER,
                glyph,
                egui::FontId::proportional(theme::FONT_UI_LG),
                theme::text_on(self.colour),
            );
        }
        hand_on_hover(&resp);
        with_hover_text(resp, self.tooltip)
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
mod tests {
    use super::*;
    use crate::ui_kit::testing::{assert_draws_like, drawn, pressed};

    const COLOUR: [u8; 3] = [200, 80, 40];
    const HOVER: &str = "Pick any color";

    fn mark(ui: &egui::Ui, at: egui::Pos2, glyph: &str) {
        ui.painter().text(
            at,
            egui::Align2::CENTER_CENTER,
            glyph,
            egui::FontId::proportional(theme::FONT_UI_LG),
            theme::text_on(COLOUR),
        );
    }

    /// What `color_swatch` added.
    fn by_hand(ui: &mut egui::Ui, chosen: bool) -> egui::Response {
        let t = theme::active();
        let swatch = egui::Button::new("")
            .fill(theme::from_rgb(COLOUR))
            .stroke(if chosen {
                egui::Stroke::new(theme::STROKE_BOLD, t.text)
            } else {
                egui::Stroke::new(theme::STROKE_THIN, t.overlay0)
            })
            .min_size(egui::vec2(theme::BTN_W, theme::BTN_W))
            .corner_radius(theme::R_MD);
        let resp = ui.add(swatch);
        if chosen {
            mark(ui, resp.rect.center(), "\u{2713}");
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp
    }

    #[test]
    fn it_draws_as_the_function_it_replaces() {
        for chosen in [false, true] {
            assert_draws_like(
                |ui| Swatch::new(COLOUR).chosen(chosen).show(ui),
                |ui| by_hand(ui, chosen),
            );
        }
    }

    /// The custom swatch: its hover text, and its mark while not chosen.
    #[test]
    fn a_marked_swatch_draws_as_the_custom_swatch_did() {
        for chosen in [false, true] {
            assert_draws_like(
                |ui| {
                    Swatch::new(COLOUR)
                        .chosen(chosen)
                        .mark("+")
                        .tooltip(HOVER)
                        .show(ui)
                },
                |ui| {
                    let resp = by_hand(ui, chosen).on_hover_text(HOVER);
                    if !chosen {
                        mark(ui, resp.rect.center(), "+");
                    }
                    resp
                },
            );
        }
    }

    #[test]
    fn hovering_shows_the_tooltips_words() {
        let mut swatch = |ui: &mut egui::Ui| Swatch::new(COLOUR).tooltip(HOVER).show(ui);
        let centre = drawn(true, None, &mut swatch).rect.center();
        let hovered = drawn(true, Some(centre), &mut swatch);
        assert!(hovered.texts().contains(&HOVER), "{:?}", hovered.texts());
    }

    #[test]
    fn it_clicks_with_a_pointing_hand_unless_disabled() {
        let swatch = |ui: &mut egui::Ui| Swatch::new(COLOUR).show(ui);
        assert_eq!(
            pressed(true, swatch),
            (true, egui::CursorIcon::PointingHand)
        );
        assert_eq!(pressed(false, swatch), (false, egui::CursorIcon::Default));
    }

    /// The ✓ on a chosen swatch reads on any colour a workspace may have: a
    /// sweep of the RGB cube.
    #[test]
    fn the_chosen_mark_reads_on_every_swatch_colour() {
        let steps = || (0..=255u8).step_by(51);
        let cube = steps().flat_map(|r| steps().flat_map(move |g| steps().map(move |b| [r, g, b])));
        for colour in cube {
            let mark = theme::text_on(colour);
            let ratio = theme::contrast_between(mark, colour);
            assert!(ratio >= theme::CONTRAST_AA, "{colour:?}: {ratio:.2}:1");
        }
    }
}
