//! An entry of a menu or of a drop-down's list. The menu itself is egui's
//! (`Response::context_menu`, `Ui::menu_button`) or `popup_below()`.

use crate::theme;

const TALL_H: f32 = 22.0;

/// The red of an entry that loses or removes something.
#[derive(Clone, Copy, Debug)]
pub enum Danger {
    /// The error red: files or their changes go.
    Strong,
    /// A red nearer the text's: sessions end.
    Soft,
}

impl Danger {
    fn colour(self, t: &theme::Theme) -> egui::Color32 {
        match self {
            Danger::Strong => t.error,
            Danger::Soft => t.danger_fg,
        }
    }
}

#[must_use]
pub struct MenuItem<'a> {
    label: &'a str,
    checked: Option<bool>,
    danger: Option<Danger>,
    enabled: bool,
    tall: bool,
    small: bool,
}

impl<'a> MenuItem<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            checked: None,
            danger: None,
            enabled: true,
            tall: false,
            small: false,
        }
    }

    /// An entry of a choice, filled while it is the chosen one.
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    pub fn danger(mut self, danger: Danger) -> Self {
        self.danger = Some(danger);
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// The height of the terminal menu's entries.
    pub fn tall(mut self) -> Self {
        self.tall = true;
        self
    }

    /// In the small text of the Markdown files' menu.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    fn text(&self) -> egui::WidgetText {
        if self.danger.is_none() && !self.small {
            return self.label.into();
        }
        let mut text = egui::RichText::new(self.label);
        if self.small {
            text = text.size(theme::FONT_UI_SM);
        }
        if let Some(danger) = self.danger {
            text = text.color(danger.colour(theme::active()));
        }
        text.into()
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "ui_kit is where the controls are built from egui"
    )]
    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let text = self.text();
        let mut entry = match self.checked {
            Some(checked) => egui::Button::selectable(checked, text),
            None => egui::Button::new(text),
        };
        if self.tall {
            entry = entry.min_size(egui::vec2(0.0, TALL_H));
        }
        ui.add_enabled(self.enabled, entry)
    }

    pub fn clicked(self, ui: &mut egui::Ui) -> bool {
        self.show(ui).clicked()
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

    const LABEL: &str = "Revert changes";

    /// The entry, then a second one: where it lands shows the room the first
    /// left.
    fn then_another(ui: &mut egui::Ui, entry: egui::Response) -> egui::Response {
        ui.label("after");
        entry
    }

    type Case = (
        fn() -> MenuItem<'static>,
        fn(&mut egui::Ui) -> egui::Response,
    );

    /// Each look beside the egui the views wrote for it.
    const CASES: [Case; 8] = [
        (|| MenuItem::new(LABEL), |ui| ui.button(LABEL)),
        (
            || MenuItem::new(LABEL).danger(Danger::Strong),
            |ui| {
                let red = theme::active().error;
                ui.button(egui::RichText::new(LABEL).color(red))
            },
        ),
        (
            || MenuItem::new(LABEL).danger(Danger::Soft),
            |ui| {
                let red = theme::active().danger_fg;
                ui.add(egui::Button::new(egui::RichText::new(LABEL).color(red)))
            },
        ),
        (
            || MenuItem::new(LABEL).tall(),
            |ui| ui.add(egui::Button::new(LABEL).min_size(egui::vec2(0.0, 22.0))),
        ),
        (
            || MenuItem::new(LABEL).checked(false),
            |ui| ui.selectable_label(false, LABEL),
        ),
        (
            || MenuItem::new(LABEL).checked(true),
            |ui| ui.selectable_label(true, LABEL),
        ),
        (
            || MenuItem::new(LABEL).small().checked(true),
            |ui| ui.selectable_label(true, egui::RichText::new(LABEL).size(11.0)),
        ),
        (
            || {
                MenuItem::new(LABEL)
                    .small()
                    .checked(false)
                    .danger(Danger::Strong)
            },
            |ui| {
                let red = theme::active().error;
                ui.selectable_label(false, egui::RichText::new(LABEL).size(11.0).color(red))
            },
        ),
    ];

    #[test]
    fn each_look_draws_as_the_egui_it_replaced() {
        for (entry, reference) in CASES {
            assert_draws_like(
                |ui| {
                    let response = entry().show(ui);
                    then_another(ui, response)
                },
                |ui| {
                    let response = reference(ui);
                    then_another(ui, response)
                },
            );
        }
    }

    /// An entry that can't be picked now is drawn as egui's disabled one.
    #[test]
    fn a_disabled_entry_is_egui_s_and_answers_nothing() {
        assert_draws_like(
            |ui| MenuItem::new(LABEL).tall().enabled(false).show(ui),
            |ui| {
                let entry = egui::Button::new(LABEL).min_size(egui::vec2(0.0, 22.0));
                ui.add_enabled(false, entry)
            },
        );
        let (clicked, pointer) = pressed(true, |ui| MenuItem::new(LABEL).enabled(false).show(ui));
        assert!(!clicked);
        assert_eq!(pointer, egui::CursorIcon::Default);
    }

    #[test]
    fn a_click_reaches_it_with_the_hand() {
        let (clicked, pointer) = pressed(true, |ui| MenuItem::new(LABEL).show(ui));
        assert!(clicked);
        assert_eq!(pointer, egui::CursorIcon::PointingHand);
    }

    /// On a menu's fill. The soft red is a blend: named where it falls short.
    #[test]
    fn a_red_entry_reads_in_every_theme() {
        let mut unreadable = Vec::new();
        for t in theme::all_themes() {
            for danger in [Danger::Strong, Danger::Soft] {
                let ratio = theme::contrast_between(danger.colour(t), theme::rgb(t.bg_term));
                if ratio < theme::CONTRAST_AA {
                    unreadable.push(format!("{:?} {danger:?} {ratio:.2}", t.id));
                }
            }
        }
        assert_eq!(unreadable, Vec::<String>::new());
    }
}
