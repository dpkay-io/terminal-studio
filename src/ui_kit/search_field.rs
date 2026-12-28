//! The search box over a list in a side panel: a painted box with a
//! magnifier before a frameless text box.

use super::TextEditFontHint as _;
use crate::theme;

const MAGNIFIER: &str = "\u{1f50d}";

pub struct SearchFieldResponse {
    /// The text box's.
    pub response: egui::Response,
    /// Escape was pressed in it: the search is to be ended.
    pub escaped: bool,
}

#[must_use]
pub struct SearchField<'a> {
    id: egui::Id,
    query: &'a mut String,
    hint: &'a str,
    take_keyboard: bool,
}

impl<'a> SearchField<'a> {
    pub fn new(id: egui::Id, query: &'a mut String) -> Self {
        Self {
            id,
            query,
            hint: "",
            take_keyboard: false,
        }
    }

    pub fn hint(mut self, hint: &'a str) -> Self {
        self.hint = hint;
        self
    }

    /// Gives it the keyboard this frame.
    pub fn take_keyboard(mut self, take: bool) -> Self {
        self.take_keyboard = take;
        self
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "ui_kit is where the controls are built from egui"
    )]
    pub fn show(self, ui: &mut egui::Ui) -> SearchFieldResponse {
        let t = theme::active();
        let size = egui::vec2(ui.available_width(), theme::SEARCH_BAR_H);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());

        let border = if ui.memory(|m| m.has_focus(self.id)) {
            t.border_focus
        } else {
            t.border_subtle
        };
        ui.painter().rect_filled(rect, theme::R_SM, t.bg_input);
        ui.painter().rect_stroke(
            rect,
            theme::R_SM,
            egui::Stroke::new(theme::STROKE_THIN, border),
            egui::StrokeKind::Middle,
        );

        let inner = rect.shrink2(egui::vec2(theme::SP_3, theme::SP_0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = theme::SP_2;
                ui.label(
                    egui::RichText::new(MAGNIFIER)
                        .size(theme::FONT_UI_SM)
                        .color(t.fg_muted),
                );
                let text = egui::TextEdit::singleline(self.query)
                    .desired_width(ui.available_width())
                    .font_with_hint(egui::FontId::proportional(theme::FONT_UI_SM), self.hint)
                    .frame(theme::frameless_text_edit())
                    .id(self.id);
                let response = ui.add(text);
                let escaped =
                    response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape));
                if self.take_keyboard {
                    response.request_focus();
                }
                SearchFieldResponse { response, escaped }
            })
            .inner
        })
        .inner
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

    const HINT: &str = "Search files\u{2026}";

    fn id() -> egui::Id {
        egui::Id::unique("search_under_test")
    }

    /// The box as the function it replaced drew it, written out.
    fn reference(ui: &mut egui::Ui, query: &mut String, take_keyboard: bool) -> egui::Response {
        let t = theme::active();
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 22.0), egui::Sense::hover());
        let border = if ui.memory(|m| m.has_focus(id())) {
            t.border_focus
        } else {
            t.border_subtle
        };
        ui.painter().rect_filled(rect, 3, t.bg_input);
        ui.painter().rect_stroke(
            rect,
            3,
            egui::Stroke::new(1.0_f32, border),
            egui::StrokeKind::Middle,
        );
        let inner = rect.shrink2(egui::vec2(6.0, 0.0));
        let mut response = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    egui::RichText::new("\u{1f50d}")
                        .size(11.0)
                        .color(t.fg_muted),
                );
                let text = egui::TextEdit::singleline(query)
                    .desired_width(ui.available_width())
                    .font(egui::FontId::proportional(11.0))
                    .hint_text(egui::RichText::new(HINT).font(egui::FontId::proportional(11.0)))
                    .frame(egui::Frame::default().inner_margin(egui::Margin::symmetric(4, 2)))
                    .id(id());
                let added = ui.add(text);
                if take_keyboard {
                    added.request_focus();
                }
                response = Some(added);
            });
        });
        response.expect("the reference added its box")
    }

    #[test]
    fn draws_as_the_function_it_replaced() {
        for (words, take_keyboard) in [("", false), ("abc", false), ("", true), ("abc", true)] {
            let (mut ours, mut theirs) = (words.to_owned(), words.to_owned());
            assert_draws_like(
                |ui| {
                    let field = SearchField::new(id(), &mut ours)
                        .hint(HINT)
                        .take_keyboard(take_keyboard);
                    let response = field.show(ui).response;
                    ui.label("after");
                    response
                },
                |ui| {
                    let response = reference(ui, &mut theirs, take_keyboard);
                    ui.label("after");
                    response
                },
            );
        }
    }

    /// Frames of one box, each with its events; whether it said it was
    /// escaped and what was typed.
    fn typed(frames: Vec<Vec<egui::Event>>) -> (Vec<bool>, String) {
        let ctx = app_context();
        let mut query = String::new();
        let mut escaped = Vec::new();
        for (frame, events) in frames.into_iter().enumerate() {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            run_ui(&ctx, input, |ui| {
                let field = SearchField::new(id(), &mut query).take_keyboard(frame == 0);
                escaped.push(field.show(ui).escaped);
            });
        }
        (escaped, query)
    }

    #[test]
    fn asked_for_it_takes_the_keyboard_and_escape_ends_the_search() {
        let (escaped, query) = typed(vec![
            vec![],
            vec![egui::Event::Text("ab".into())],
            vec![key_pressed(egui::Key::Escape)],
            vec![egui::Event::Text("c".into())],
        ]);
        assert_eq!(escaped, [false, false, true, false]);
        assert_eq!(query, "ab", "the keyboard went with Escape");
    }

    #[test]
    fn takes_a_click_unless_disabled() {
        let mut query = String::new();
        let mut draw = |ui: &mut egui::Ui| SearchField::new(id(), &mut query).show(ui).response;
        assert_eq!(pressed(true, &mut draw), (true, egui::CursorIcon::Text),);
        assert_eq!(pressed(false, draw), (false, egui::CursorIcon::Default));
    }

    /// The painted box around the text box is no stop of its own: Tab goes
    /// from what is before it straight into the text box.
    #[test]
    fn it_is_one_stop_of_the_tab_key() {
        let ctx = app_context();
        let mut query = String::new();
        let before = egui::Id::unique("before");
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            run_ui(&ctx, input, |ui| {
                let spot = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(10.0, 10.0));
                ui.interact(spot, before, egui::Sense::CLICK);
                SearchField::new(id(), &mut query).show(ui);
            });
        };
        frame(Vec::new());
        ctx.memory_mut(|m| m.request_focus(before));
        frame(Vec::new());
        frame(vec![key_pressed(egui::Key::Tab)]);
        frame(Vec::new());
        assert_eq!(ctx.memory(|m| m.focused()), Some(id()));
    }

    #[test]
    fn its_words_read_in_every_theme() {
        let mut unreadable = Vec::new();
        for t in theme::all_themes() {
            let ratio = theme::contrast_between(t.fg_muted, theme::rgb(t.bg_input));
            if ratio < theme::CONTRAST_AA {
                unreadable.push(format!("{:?} magnifier {ratio:.2}", t.id));
            }
        }
        assert_eq!(unreadable, Vec::<String>::new());
    }
}
