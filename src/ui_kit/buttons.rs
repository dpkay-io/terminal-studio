use crate::theme;

// ── Toggle chip ────────────────────────────────────────────────────────────

#[expect(
    clippy::disallowed_methods,
    reason = "ui_kit is where the controls are built from egui"
)]
pub fn toggle_chip(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let t = theme::active();
    let fill = if selected { t.accent } else { t.surface1 };
    let btn = egui::Button::new(
        egui::RichText::new(label)
            .size(theme::FONT_UI_MD)
            .color(theme::text_on(theme::rgb(fill))),
    )
    .fill(fill)
    .stroke(if selected {
        egui::Stroke::NONE
    } else {
        egui::Stroke::new(theme::STROKE_THIN, t.border_subtle)
    })
    .corner_radius(theme::R_MD)
    .min_size(egui::vec2(0.0, theme::BTN_H_ACTION));
    let resp = ui.add(btn);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

// ── Color swatch ───────────────────────────────────────────────────────────

/// Drawn on the chosen swatch of a colour row.
pub const SWATCH_CHOSEN_GLYPH: &str = "\u{2713}";

/// A colour swatch; the `selected` one has a bold ring and a ✓ in a colour
/// readable on it, so the chosen colour shows whichever swatch it is.
#[expect(
    clippy::disallowed_methods,
    reason = "ui_kit is where the controls are built from egui"
)]
pub fn color_swatch(ui: &mut egui::Ui, color: [u8; 3], selected: bool) -> egui::Response {
    let t = theme::active();
    let swatch = egui::Button::new("")
        .fill(theme::from_rgb(color))
        .stroke(if selected {
            egui::Stroke::new(theme::STROKE_BOLD, t.text)
        } else {
            egui::Stroke::new(theme::STROKE_THIN, t.overlay0)
        })
        .min_size(egui::vec2(theme::BTN_W, theme::BTN_W))
        .corner_radius(theme::R_MD);
    let resp = ui.add(swatch);
    if selected {
        ui.painter().text(
            resp.rect.center(),
            egui::Align2::CENTER_CENTER,
            SWATCH_CHOSEN_GLYPH,
            egui::FontId::proportional(theme::FONT_UI_LG),
            theme::text_on(color),
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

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
