use crate::theme;

/// A theme colour a button is filled with.
#[derive(Clone, Copy, Debug)]
pub enum Tone {
    Accent,
    Neutral,
    Success,
    Error,
}

impl Tone {
    fn fill(self, t: &theme::Theme) -> egui::Color32 {
        match self {
            Tone::Accent => t.accent,
            Tone::Neutral => t.surface1,
            Tone::Success => t.success,
            Tone::Error => t.error,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ButtonKind {
    /// A dialog's answer that goes ahead.
    Primary,
    /// A dialog's answer that leaves things as they are. What `Button::new`
    /// makes.
    Secondary,
    /// A dialog's answer that loses or removes something.
    Danger,
    /// The small filled button in the toolbar over a document, whose text is
    /// zoomed with the document (1.0 for none).
    Toolbar { tone: Tone, zoom: f32 },
}

/// How a kind of button is drawn.
struct Look {
    text: egui::Color32,
    fill: egui::Color32,
    /// egui's own outline where `None`.
    stroke: Option<egui::Color32>,
    radius: u8,
    /// egui's button text size where `None`.
    size: Option<f32>,
}

fn look(t: &theme::Theme, kind: ButtonKind) -> Look {
    // Its colour on a light tint of it, on a dialog.
    let tinted = |text: egui::Color32, tint: egui::Color32| {
        let fill = theme::with_alpha(tint, theme::ALPHA_BTN_FILL);
        Look {
            text: theme::readable_on(text, t.bg_term.blend(fill)),
            fill,
            stroke: Some(theme::with_alpha(tint, theme::ALPHA_BTN_STROKE)),
            radius: theme::R_MD,
            size: None,
        }
    };
    match kind {
        ButtonKind::Primary => tinted(t.accent_strong, t.accent),
        ButtonKind::Danger => tinted(t.error, t.error),
        ButtonKind::Secondary => Look {
            text: t.fg_muted,
            fill: egui::Color32::TRANSPARENT,
            stroke: Some(t.border_subtle),
            radius: theme::R_MD,
            size: None,
        },
        ButtonKind::Toolbar { tone, zoom } => {
            let fill = tone.fill(t);
            Look {
                text: theme::text_on(theme::rgb(fill)),
                fill,
                stroke: None,
                radius: theme::R_SM,
                size: Some(theme::FONT_UI_SM * zoom),
            }
        }
    }
}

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

/// A button with words on it.
pub struct Button<'a> {
    label: &'a str,
    kind: ButtonKind,
    enabled: bool,
}

impl<'a> Button<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            kind: ButtonKind::Secondary,
            enabled: true,
        }
    }

    pub fn primary(label: &'a str) -> Self {
        Self::new(label).kind(ButtonKind::Primary)
    }

    pub fn danger(label: &'a str) -> Self {
        Self::new(label).kind(ButtonKind::Danger)
    }

    pub fn toolbar(label: &'a str, tone: Tone, zoom: f32) -> Self {
        Self::new(label).kind(ButtonKind::Toolbar { tone, zoom })
    }

    /// One of a toolbar's ways to show the document, the one in use filled
    /// with the accent.
    pub fn mode(label: &'a str, in_use: bool) -> Self {
        let tone = if in_use { Tone::Accent } else { Tone::Neutral };
        Self::toolbar(label, tone, 1.0)
    }

    pub fn kind(mut self, kind: ButtonKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Draws it; whether it was clicked.
    pub fn clicked(self, ui: &mut egui::Ui) -> bool {
        self.show(ui).clicked()
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "ui_kit is where the controls are built from egui"
    )]
    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let look = look(theme::active(), self.kind);
        let mut text = egui::RichText::new(self.label).color(look.text);
        if let Some(size) = look.size {
            text = text.size(size);
        }
        let mut button = egui::Button::new(text)
            .fill(look.fill)
            .corner_radius(look.radius);
        if let Some(stroke) = look.stroke {
            button = button.stroke(egui::Stroke::new(theme::STROKE_THIN, stroke));
        }
        let resp = ui.add_enabled(self.enabled, button);
        if resp.hovered() && self.enabled {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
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

    const LABEL: &str = "Save";
    const ACTIONS: [ButtonKind; 3] = [
        ButtonKind::Primary,
        ButtonKind::Secondary,
        ButtonKind::Danger,
    ];
    const TONES: [Tone; 4] = [Tone::Accent, Tone::Neutral, Tone::Success, Tone::Error];

    /// What `action_button` added.
    fn action_by_hand(ui: &mut egui::Ui, kind: ButtonKind, enabled: bool) -> egui::Response {
        let t = theme::active();
        let tinted = |text: egui::Color32, tint: egui::Color32| {
            let fill = theme::with_alpha(tint, theme::ALPHA_BTN_FILL);
            let text = theme::readable_on(text, t.bg_term.blend(fill));
            egui::Button::new(egui::RichText::new(LABEL).color(text))
                .fill(fill)
                .stroke(egui::Stroke::new(
                    theme::STROKE_THIN,
                    theme::with_alpha(tint, theme::ALPHA_BTN_STROKE),
                ))
                .corner_radius(theme::R_MD)
        };
        let button = match kind {
            ButtonKind::Primary => tinted(t.accent_strong, t.accent),
            ButtonKind::Danger => tinted(t.error, t.error),
            _ => egui::Button::new(egui::RichText::new(LABEL).color(t.fg_muted))
                .fill(egui::Color32::TRANSPARENT)
                .stroke(egui::Stroke::new(theme::STROKE_THIN, t.border_subtle))
                .corner_radius(theme::R_MD),
        };
        let resp = ui.add_enabled(enabled, button);
        if resp.hovered() && enabled {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp
    }

    /// What `choice_button` added.
    fn toolbar_by_hand(ui: &mut egui::Ui, fill: egui::Color32, size: f32) -> egui::Response {
        let text = theme::text_on(theme::rgb(fill));
        let label = egui::RichText::new(LABEL).size(size).color(text);
        let button = egui::Button::new(label)
            .fill(fill)
            .corner_radius(theme::R_SM);
        ui.add(button)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    #[test]
    fn a_dialog_button_draws_as_the_function_it_replaces() {
        for kind in ACTIONS {
            for enabled in [true, false] {
                assert_draws_like(
                    |ui| Button::new(LABEL).kind(kind).enabled(enabled).show(ui),
                    |ui| action_by_hand(ui, kind, enabled),
                );
            }
        }
    }

    #[test]
    fn a_toolbar_button_draws_as_the_function_it_replaces() {
        let zoom = 1.5;
        for tone in TONES {
            assert_draws_like(
                |ui| {
                    let kind = ButtonKind::Toolbar { tone, zoom };
                    Button::new(LABEL).kind(kind).show(ui)
                },
                |ui| toolbar_by_hand(ui, tone.fill(theme::active()), theme::FONT_UI_SM * zoom),
            );
        }
    }

    #[test]
    fn the_mode_in_use_is_filled_with_the_accent() {
        let tone = |in_use| match Button::mode(LABEL, in_use).kind {
            ButtonKind::Toolbar { tone, .. } => Some(tone),
            _ => None,
        };
        assert!(matches!(tone(true), Some(Tone::Accent)));
        assert!(matches!(tone(false), Some(Tone::Neutral)));
    }

    #[test]
    fn it_clicks_with_a_pointing_hand_unless_disabled() {
        let toolbar = ButtonKind::Toolbar {
            tone: Tone::Neutral,
            zoom: 1.0,
        };
        for kind in ACTIONS.into_iter().chain([toolbar]) {
            let button = |enabled| {
                move |ui: &mut egui::Ui| Button::new(LABEL).kind(kind).enabled(enabled).show(ui)
            };
            let hand = egui::CursorIcon::PointingHand;
            let none = (false, egui::CursorIcon::Default);
            assert_eq!(pressed(true, button(true)), (true, hand), "{kind:?}");
            assert_eq!(pressed(true, button(false)), none, "{kind:?}");
            assert_eq!(pressed(false, button(true)), none, "{kind:?}");
        }
    }

    /// Its text reads (AA) on what it is drawn on: its fill over a dialog.
    #[test]
    fn the_text_reads_in_every_theme() {
        let toolbar = TONES.map(|tone| ButtonKind::Toolbar { tone, zoom: 1.0 });
        let mut unreadable = Vec::new();
        for t in theme::all_themes() {
            for kind in ACTIONS.into_iter().chain(toolbar) {
                let look = look(t, kind);
                let on = theme::rgb(t.bg_term.blend(look.fill));
                let ratio = theme::contrast_between(look.text, on);
                if ratio < theme::CONTRAST_AA {
                    unreadable.push(format!("{:?} {kind:?} {ratio:.2}:1", t.id));
                }
            }
        }
        assert_eq!(unreadable, Vec::<String>::new());
    }
}
