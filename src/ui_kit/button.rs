use super::pointer::hand_on_hover;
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
}

/// How a kind of button is drawn.
pub(super) struct Look {
    /// egui's own where `None`.
    pub(super) text: Option<egui::Color32>,
    /// egui's own where `None`.
    pub(super) fill: Option<egui::Color32>,
    /// egui's own outline where `None`.
    pub(super) stroke: Option<egui::Color32>,
    /// egui's own corners where `None`.
    pub(super) radius: Option<u8>,
    /// egui's button text size where `None`.
    pub(super) size: Option<f32>,
    /// Whether it has a fill and an outline at all.
    pub(super) framed: bool,
}

fn look(t: &theme::Theme, kind: ButtonKind) -> Look {
    // Its colour on a light tint of it, on a dialog.
    let tinted = |text: egui::Color32, tint: egui::Color32| {
        let fill = theme::with_alpha(tint, theme::ALPHA_BTN_FILL);
        Look {
            text: Some(theme::readable_on(text, t.bg_term.blend(fill))),
            fill: Some(fill),
            stroke: Some(theme::with_alpha(tint, theme::ALPHA_BTN_STROKE)),
            radius: Some(theme::R_MD),
            size: None,
            framed: true,
        }
    };
    match kind {
        ButtonKind::Primary => tinted(t.accent_strong, t.accent),
        ButtonKind::Danger => tinted(t.error, t.error),
        ButtonKind::Secondary => Look {
            text: Some(t.fg_muted),
            fill: Some(egui::Color32::TRANSPARENT),
            stroke: Some(t.border_subtle),
            radius: Some(theme::R_MD),
            size: None,
            framed: true,
        },
    }
}

fn toolbar_look(t: &theme::Theme, tone: Tone, zoom: f32) -> Look {
    let fill = tone.fill(t);
    Look {
        text: Some(theme::text_on(theme::rgb(fill))),
        fill: Some(fill),
        stroke: None,
        radius: Some(theme::R_SM),
        size: Some(theme::FONT_UI_SM * zoom),
        framed: true,
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "ui_kit is where the controls are built from egui"
)]
pub(super) fn draw(ui: &mut egui::Ui, label: &str, look: Look, enabled: bool) -> egui::Response {
    let mut text = egui::RichText::new(label);
    if let Some(colour) = look.text {
        text = text.color(colour);
    }
    if let Some(size) = look.size {
        text = text.size(size);
    }
    let mut button = egui::Button::new(text);
    if !look.framed {
        button = button.frame(false);
    }
    if let Some(radius) = look.radius {
        button = button.corner_radius(radius);
    }
    if let Some(fill) = look.fill {
        button = button.fill(fill);
    }
    if let Some(stroke) = look.stroke {
        button = button.stroke(egui::Stroke::new(theme::STROKE_THIN, stroke));
    }
    let resp = ui.add_enabled(enabled, button);
    hand_on_hover(&resp);
    resp
}

/// `colour` as the text of a plain button, which egui fills itself: readable
/// at rest and under the pointer.
pub fn on_plain_button(ui: &egui::Ui, colour: egui::Color32) -> egui::Color32 {
    plain_button_text(theme::active(), ui.visuals(), colour)
}

fn plain_button_text(
    t: &theme::Theme,
    visuals: &egui::Visuals,
    colour: egui::Color32,
) -> egui::Color32 {
    // The fill under the pointer is the nearer one to the text: what reads on
    // it reads at rest too.
    let fill = visuals.widgets.hovered.weak_bg_fill;
    theme::blended_until_readable(theme::rgb(colour), theme::rgb(t.text), theme::rgb(fill))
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

    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let look = look(theme::active(), self.kind);
        draw(ui, self.label, look, self.enabled)
    }
}

/// The small filled button in the toolbar over a document. It can't be
/// disabled by itself: the one site that needs that (git's panel) fills it
/// differently, which comes with its move here.
pub struct ToolbarButton<'a> {
    label: &'a str,
    tone: Tone,
    zoom: f32,
}

impl<'a> ToolbarButton<'a> {
    /// `zoom` is the document's, which its text follows (1.0 for none).
    pub fn new(label: &'a str, tone: Tone, zoom: f32) -> Self {
        Self { label, tone, zoom }
    }

    /// One of the ways to show the document, the one in use filled with the
    /// accent.
    pub fn mode(label: &'a str, in_use: bool) -> Self {
        let tone = if in_use { Tone::Accent } else { Tone::Neutral };
        Self::new(label, tone, 1.0)
    }

    /// Draws it; whether it was clicked.
    pub fn clicked(self, ui: &mut egui::Ui) -> bool {
        self.show(ui).clicked()
    }

    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let look = toolbar_look(theme::active(), self.tone, self.zoom);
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

    const LABEL: &str = "Save";
    const ACTIONS: [ButtonKind; 3] = [
        ButtonKind::Primary,
        ButtonKind::Secondary,
        ButtonKind::Danger,
    ];
    const TONES: [Tone; 4] = [Tone::Accent, Tone::Neutral, Tone::Success, Tone::Error];

    /// Under the pointer "Delete" in Workspace Settings read at 3.8:1 in the
    /// worst theme: its colour was picked for the fill at rest.
    #[test]
    fn a_plain_buttons_text_reads_at_rest_and_under_the_pointer() {
        let mut faint = Vec::new();
        for t in theme::all_themes() {
            let visuals = if t.is_light {
                egui::Visuals::light()
            } else {
                egui::Visuals::dark()
            };
            let widgets = &visuals.widgets;
            for colour in [t.error, t.accent_strong, t.fg_muted] {
                let text = plain_button_text(t, &visuals, colour);
                for look in [&widgets.inactive, &widgets.hovered] {
                    let contrast = theme::contrast_between(text, theme::rgb(look.weak_bg_fill));
                    if contrast < theme::CONTRAST_AA {
                        faint.push(format!("{:?} {colour:?} {contrast:.2}", t.id));
                    }
                }
            }
        }
        assert!(faint.is_empty(), "{}", faint.join("\n"));
    }

    /// "Delete" misses by 0.02 in Catppuccin Mocha: it is to look as it did.
    #[test]
    fn a_plain_buttons_text_changes_no_more_than_it_has_to() {
        const NO_MORE_THAN: f32 = theme::CONTRAST_AA + 0.4;
        for t in theme::all_themes().iter().filter(|t| !t.is_light) {
            let visuals = egui::Visuals::dark();
            let fill = theme::rgb(visuals.widgets.hovered.weak_bg_fill);
            for colour in [t.error, t.accent_strong, t.fg_muted] {
                let text = plain_button_text(t, &visuals, colour);
                let contrast = theme::contrast_between(text, fill);
                assert!(
                    text == colour || contrast <= NO_MORE_THAN,
                    "{:?} {colour:?} {contrast:.2}",
                    t.id
                );
            }
        }
    }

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
                |ui| ToolbarButton::new(LABEL, tone, zoom).show(ui),
                |ui| {
                    let t = theme::active();
                    let fill = match tone {
                        Tone::Accent => t.accent,
                        Tone::Neutral => t.surface1,
                        Tone::Success => t.success,
                        Tone::Error => t.error,
                    };
                    toolbar_by_hand(ui, fill, theme::FONT_UI_SM * zoom)
                },
            );
        }
    }

    #[test]
    fn each_tone_is_its_theme_colour() {
        for t in theme::all_themes() {
            assert_eq!(
                TONES.map(|tone| tone.fill(t)),
                [t.accent, t.surface1, t.success, t.error],
                "{:?}",
                t.id
            );
        }
    }

    #[test]
    fn the_mode_in_use_is_filled_with_the_accent() {
        let tone = |in_use| ToolbarButton::mode(LABEL, in_use).tone;
        assert!(matches!(tone(true), Tone::Accent));
        assert!(matches!(tone(false), Tone::Neutral));
    }

    #[test]
    fn it_clicks_with_a_pointing_hand_unless_disabled() {
        let hand = (true, egui::CursorIcon::PointingHand);
        let none = (false, egui::CursorIcon::Default);
        for kind in ACTIONS {
            let button = |enabled| {
                move |ui: &mut egui::Ui| Button::new(LABEL).kind(kind).enabled(enabled).show(ui)
            };
            assert_eq!(pressed(true, button(true)), hand, "{kind:?}");
            assert_eq!(pressed(true, button(false)), none, "{kind:?}");
            assert_eq!(pressed(false, button(true)), none, "{kind:?}");
        }
        let toolbar = |ui: &mut egui::Ui| ToolbarButton::new(LABEL, Tone::Neutral, 1.0).show(ui);
        assert_eq!(pressed(true, toolbar), hand);
        assert_eq!(pressed(false, toolbar), none);
    }

    /// Its text reads (AA) on what it is drawn on: its fill over a dialog.
    #[test]
    fn the_text_reads_in_every_theme() {
        let mut unreadable = Vec::new();
        for t in theme::all_themes() {
            let dialog = ACTIONS.map(|kind| look(t, kind));
            let toolbar = TONES.map(|tone| toolbar_look(t, tone, 1.0));
            for (at, look) in dialog.into_iter().chain(toolbar).enumerate() {
                let on = theme::rgb(t.bg_term.blend(look.fill.expect("filled")));
                let ratio = theme::contrast_between(look.text.expect("coloured"), on);
                if ratio < theme::CONTRAST_AA {
                    unreadable.push(format!("{:?} look {at} {ratio:.2}:1", t.id));
                }
            }
        }
        assert_eq!(unreadable, Vec::<String>::new());
    }
}
