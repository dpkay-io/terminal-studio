//! The search box over a dialog's list: egui's own framed text box, as wide
//! as the dialog.

use super::TextEditFontHint as _;
use crate::theme;

#[must_use]
pub struct FramedSearch<'a> {
    id: egui::Id,
    query: &'a mut String,
    hint: &'a str,
}

impl<'a> FramedSearch<'a> {
    pub fn new(id: egui::Id, query: &'a mut String) -> Self {
        Self {
            id,
            query,
            hint: "",
        }
    }

    pub fn hint(mut self, hint: &'a str) -> Self {
        self.hint = hint;
        self
    }

    /// Draws it. Whether it takes the keyboard is the caller's to say: its
    /// dialog may not be the one on top.
    #[expect(
        clippy::disallowed_methods,
        reason = "ui_kit is where the controls are built from egui"
    )]
    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        ui.add(
            egui::TextEdit::singleline(self.query)
                .id(self.id)
                .desired_width(f32::INFINITY)
                .font_with_hint(egui::FontId::proportional(theme::FONT_UI_MD), self.hint)
                .text_color(theme::active().text),
        )
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
mod tests {
    use super::*;
    use crate::egui_test_frames::{key_pressed, run_ui};
    use crate::ui_kit::testing::{app_context, assert_draws_like, pressed};

    const HINT: &str = "Search closed sessions...";

    fn id() -> egui::Id {
        egui::Id::unique("framed_search_under_test")
    }

    #[test]
    fn draws_as_the_text_box_it_replaced() {
        for words in ["", "abc"] {
            let (mut ours, mut theirs) = (words.to_owned(), words.to_owned());
            assert_draws_like(
                |ui| {
                    let response = FramedSearch::new(id(), &mut ours).hint(HINT).show(ui);
                    ui.label("after");
                    response
                },
                |ui| {
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut theirs)
                            .id(id())
                            .desired_width(f32::INFINITY)
                            .font(egui::FontId::proportional(13.0))
                            .hint_text(
                                egui::RichText::new(HINT).font(egui::FontId::proportional(13.0)),
                            )
                            .text_color(theme::active().text),
                    );
                    ui.label("after");
                    response
                },
            );
        }
    }

    #[test]
    fn takes_typing_under_the_given_id() {
        let ctx = app_context();
        let mut query = String::new();
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            run_ui(&ctx, input, |ui| {
                FramedSearch::new(id(), &mut query).show(ui);
            });
        };
        frame(Vec::new());
        ctx.memory_mut(|m| m.request_focus(id()));
        frame(Vec::new());
        frame(vec![egui::Event::Text("ab".into())]);
        frame(vec![key_pressed(egui::Key::Backspace)]);
        assert_eq!(query, "a");
    }

    #[test]
    fn takes_a_click_unless_disabled() {
        let mut query = String::new();
        let mut draw = |ui: &mut egui::Ui| FramedSearch::new(id(), &mut query).show(ui);
        assert_eq!(pressed(true, &mut draw), (true, egui::CursorIcon::Text));
        assert_eq!(pressed(false, draw), (false, egui::CursorIcon::Default));
    }
}
