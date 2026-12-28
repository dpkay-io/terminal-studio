use crate::theme;

/// `colour` as the text of a plain button, which egui fills itself.
pub fn on_plain_button(ui: &egui::Ui, colour: egui::Color32) -> egui::Color32 {
    theme::readable_on(colour, ui.visuals().widgets.inactive.weak_bg_fill)
}

/// The text of a tab or toggle egui fills while hovered, `hover_t` of the
/// way there: quiet at rest.
pub fn hovered_tab_text(ui: &egui::Ui, hover_t: f32) -> egui::Color32 {
    let t = theme::active();
    let fill = ui.visuals().widgets.hovered.weak_bg_fill;
    theme::lerp_color(
        t.fg_muted,
        theme::readable_on(t.fg_secondary, fill),
        hover_t,
    )
}

// ── Action button styles ───────────────────────────────────────────────────

pub enum ActionButtonStyle {
    Primary,
    Danger,
    Cancel,
}

#[expect(
    clippy::disallowed_methods,
    reason = "ui_kit is where the controls are built from egui"
)]
pub fn action_button(
    ui: &mut egui::Ui,
    label: &str,
    enabled: bool,
    style: ActionButtonStyle,
) -> egui::Response {
    let t = theme::active();
    // Its colour on a light tint of it, on a dialog.
    let tinted = |text: egui::Color32, tint: egui::Color32| {
        let fill = theme::with_alpha(tint, theme::ALPHA_BTN_FILL);
        let text = theme::readable_on(text, t.bg_term.blend(fill));
        egui::Button::new(egui::RichText::new(label).color(text))
            .fill(fill)
            .stroke(egui::Stroke::new(
                theme::STROKE_THIN,
                theme::with_alpha(tint, theme::ALPHA_BTN_STROKE),
            ))
            .corner_radius(theme::R_MD)
    };
    let btn = match style {
        ActionButtonStyle::Primary => tinted(t.accent_strong, t.accent),
        ActionButtonStyle::Danger => tinted(t.error, t.error),
        ActionButtonStyle::Cancel => {
            egui::Button::new(egui::RichText::new(label).color(t.fg_muted))
                .fill(egui::Color32::TRANSPARENT)
                .stroke(egui::Stroke::new(theme::STROKE_THIN, t.border_subtle))
                .corner_radius(theme::R_MD)
        }
    };
    let resp = ui.add_enabled(enabled, btn);
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// A filled button whose text reads on `fill`.
#[expect(
    clippy::disallowed_methods,
    reason = "ui_kit is where the controls are built from egui"
)]
pub fn choice_button(ui: &mut egui::Ui, label: &str, fill: egui::Color32, size: f32) -> bool {
    let text = theme::text_on(theme::rgb(fill));
    let label = egui::RichText::new(label).size(size).color(text);
    let button = egui::Button::new(label)
        .fill(fill)
        .corner_radius(theme::R_SM);
    ui.add(button)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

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
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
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
