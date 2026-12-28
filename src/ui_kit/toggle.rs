use super::pointer::hand_on_hover;
use crate::theme;

/// How a chip is drawn: the chosen one filled with the accent, the others
/// outlined, each with text that reads on its fill.
struct ChipLook {
    fill: egui::Color32,
    text: egui::Color32,
    stroke: egui::Stroke,
}

fn chip_look(t: &theme::Theme, selected: bool) -> ChipLook {
    let fill = if selected { t.accent } else { t.surface1 };
    ChipLook {
        fill,
        text: theme::text_on(theme::rgb(fill)),
        stroke: if selected {
            egui::Stroke::NONE
        } else {
            egui::Stroke::new(theme::STROKE_THIN, t.border_subtle)
        },
    }
}

/// One of a row of choices.
pub struct Chip<'a> {
    label: &'a str,
    selected: bool,
}

impl<'a> Chip<'a> {
    pub fn new(label: &'a str, selected: bool) -> Self {
        Self { label, selected }
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "ui_kit is where the controls are built from egui"
    )]
    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let look = chip_look(theme::active(), self.selected);
        let text = egui::RichText::new(self.label)
            .size(theme::FONT_UI_MD)
            .color(look.text);
        let chip = egui::Button::new(text)
            .fill(look.fill)
            .stroke(look.stroke)
            .corner_radius(theme::R_MD)
            .min_size(egui::vec2(0.0, theme::BTN_H_ACTION));
        let resp = ui.add(chip);
        hand_on_hover(&resp);
        resp
    }
}

/// A setting that is on or off: egui's checkbox with its words.
pub struct Toggle<'a> {
    on: &'a mut bool,
    label: egui::WidgetText,
}

impl<'a> Toggle<'a> {
    pub fn new(on: &'a mut bool, label: impl Into<egui::WidgetText>) -> Self {
        Self {
            on,
            label: label.into(),
        }
    }

    /// Draws it; whether a click turned it.
    pub fn changed(self, ui: &mut egui::Ui) -> bool {
        self.show(ui).changed()
    }

    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let resp = ui.checkbox(self.on, self.label);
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
    use crate::egui_test_frames::{click_at, run_ui};
    use crate::ui_kit::testing::{assert_draws_like, pressed};

    const LABEL: &str = "zsh";

    /// What `toggle_chip` added.
    fn chip_by_hand(ui: &mut egui::Ui, selected: bool) -> egui::Response {
        let t = theme::active();
        let fill = if selected { t.accent } else { t.surface1 };
        let btn = egui::Button::new(
            egui::RichText::new(LABEL)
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

    #[test]
    fn a_chip_draws_as_the_function_it_replaces() {
        for selected in [false, true] {
            assert_draws_like(
                |ui| Chip::new(LABEL, selected).show(ui),
                |ui| chip_by_hand(ui, selected),
            );
        }
    }

    #[test]
    fn a_chip_clicks_with_a_pointing_hand_unless_disabled() {
        let chip = |ui: &mut egui::Ui| Chip::new(LABEL, false).show(ui);
        assert_eq!(pressed(true, chip), (true, egui::CursorIcon::PointingHand));
        assert_eq!(pressed(false, chip), (false, egui::CursorIcon::Default));
    }

    #[test]
    fn a_chips_text_reads_in_every_theme() {
        for t in theme::all_themes() {
            for selected in [false, true] {
                let look = chip_look(t, selected);
                let ratio = theme::contrast_between(look.text, theme::rgb(look.fill));
                assert!(
                    ratio >= theme::CONTRAST_AA,
                    "{:?} {selected}: {ratio:.2}",
                    t.id
                );
            }
        }
    }

    #[test]
    fn a_toggle_draws_as_eguis_checkbox() {
        for on in [false, true] {
            let (mut mine, mut theirs) = (on, on);
            assert_draws_like(
                |ui| Toggle::new(&mut mine, LABEL).show(ui),
                |ui| {
                    ui.checkbox(&mut theirs, LABEL)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                },
            );
        }
    }

    #[test]
    fn changed_says_when_a_click_turned_it() {
        let ctx = egui::Context::default();
        let mut on = false;
        let mut frame = |input| {
            let (mut changed, mut rect) = (false, egui::Rect::NOTHING);
            run_ui(&ctx, input, |ui| {
                rect = ui.max_rect();
                changed = Toggle::new(&mut on, LABEL).changed(ui);
            });
            (changed, rect.min)
        };
        let (changed, corner) = frame(egui::RawInput::default());
        assert!(!changed);
        assert!(frame(click_at(corner + egui::vec2(5.0, 5.0))).0);
        assert!(on);
    }

    #[test]
    fn a_click_turns_a_toggle_with_a_pointing_hand_unless_disabled() {
        let (hand, arrow) = (egui::CursorIcon::PointingHand, egui::CursorIcon::Default);
        for (enabled, pointer) in [(true, hand), (false, arrow)] {
            let mut on = false;
            let (clicked, cursor) = pressed(enabled, |ui| Toggle::new(&mut on, LABEL).show(ui));
            assert_eq!((clicked, on), (enabled, enabled));
            assert_eq!(cursor, pointer);
        }
    }
}
