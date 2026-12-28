/// A text box's font together with its placeholder in that same font.
/// egui 0.32+ draws `hint_text` in the body font whatever `TextEdit::font`
/// says (0.28 used the box's font), so a box that names a font and shows a
/// placeholder sets both here.
pub trait TextEditFontHint {
    fn font_with_hint(self, font: impl Into<egui::FontSelection>, hint: impl Into<String>) -> Self;
}

impl TextEditFontHint for egui::TextEdit<'_> {
    fn font_with_hint(self, font: impl Into<egui::FontSelection>, hint: impl Into<String>) -> Self {
        let font = font.into();
        let hint = egui::RichText::new(hint);
        let hint = match &font {
            egui::FontSelection::FontId(id) => hint.font(id.clone()),
            egui::FontSelection::Style(style) => hint.text_style(style.clone()),
            egui::FontSelection::Default => hint,
        };
        self.font(font).hint_text(hint)
    }
}

/// The name box of a dialog that Enter answers, and only that so far: one
/// line, as wide as there is, with `return_key(None)`, which leaves Enter to
/// the dialog, so the box keeps the keyboard when the name can't be taken. A
/// box of several lines added here has to give Enter back its new line.
pub struct TextField<'a> {
    text: &'a mut String,
    hint: Option<&'a str>,
}

impl<'a> TextField<'a> {
    pub fn new(text: &'a mut String) -> Self {
        Self { text, hint: None }
    }

    /// What the empty box says.
    pub fn hint(mut self, hint: &'a str) -> Self {
        self.hint = Some(hint);
        self
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "ui_kit is where the controls are built from egui"
    )]
    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let mut field = egui::TextEdit::singleline(self.text)
            .desired_width(f32::INFINITY)
            .return_key(None);
        if let Some(hint) = self.hint {
            field = field.hint_text(hint);
        }
        ui.add(field)
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;
    use crate::ui_kit::testing::{assert_draws_like, pressed};

    /// Font sizes of every text shape a frame painted.
    fn painted_font_sizes(output: &egui::FullOutput) -> Vec<f32> {
        output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => text.galley.job.sections.first(),
                _ => None,
            })
            .map(|section| section.format.font_id.size)
            .collect()
    }

    #[test]
    fn a_placeholder_is_drawn_in_its_text_box_font() {
        const BOX_FONT: f32 = 21.0;
        let ctx = egui::Context::default();
        let mut text = String::new();
        let output = run_ui(&ctx, egui::RawInput::default(), |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut text)
                    .font_with_hint(egui::FontId::monospace(BOX_FONT), "Search"),
            );
        });
        let sizes = painted_font_sizes(&output);
        assert!(!sizes.is_empty(), "the placeholder was painted");
        assert!(sizes.iter().all(|s| *s == BOX_FONT), "{sizes:?}");
    }

    #[test]
    fn a_placeholder_follows_a_text_style_font() {
        let ctx = egui::Context::default();
        let mono = egui::TextStyle::Monospace.resolve(&ctx.global_style()).size;
        let mut text = String::new();
        let output = run_ui(&ctx, egui::RawInput::default(), |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut text)
                    .font_with_hint(egui::TextStyle::Monospace, "Notes"),
            );
        });
        let sizes = painted_font_sizes(&output);
        assert!(!sizes.is_empty(), "the placeholder was painted");
        assert!(sizes.iter().all(|s| *s == mono), "{sizes:?}");
    }

    /// What `name_box` added.
    fn by_hand(ui: &mut egui::Ui, text: &mut String, hint: Option<&str>) -> egui::Response {
        let mut field = egui::TextEdit::singleline(text)
            .desired_width(f32::INFINITY)
            .return_key(None);
        if let Some(hint) = hint {
            field = field.hint_text(hint);
        }
        ui.add(field)
    }

    #[test]
    fn it_draws_as_the_name_box_it_replaces() {
        for (written, hint) in [("", None), ("", Some("Name")), ("web", Some("Name"))] {
            let (mut mine, mut theirs) = (written.to_owned(), written.to_owned());
            assert_draws_like(
                |ui| {
                    let field = TextField::new(&mut mine);
                    match hint {
                        Some(hint) => field.hint(hint).show(ui),
                        None => field.show(ui),
                    }
                },
                |ui| by_hand(ui, &mut theirs, hint),
            );
        }
    }

    #[test]
    fn it_takes_a_click_with_the_text_pointer_unless_disabled() {
        let mut name = String::new();
        let mut field = |ui: &mut egui::Ui| TextField::new(&mut name).show(ui);
        assert_eq!(pressed(true, &mut field), (true, egui::CursorIcon::Text));
        assert_eq!(
            pressed(false, &mut field),
            (false, egui::CursorIcon::Default)
        );
    }
}
