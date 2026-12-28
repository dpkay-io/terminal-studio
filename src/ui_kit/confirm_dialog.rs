//! A dialog that asks whether to go ahead with something that loses or
//! removes: a red answer that does it, and one that doesn't.

use super::button::Button;
use super::dialog::{dialog_footer, Dialog, DialogWidth};
use crate::theme;

const CANCEL: &str = "Cancel";
const FOR_GOOD: &str = "This cannot be undone.";

/// What going ahead costs, which decides whether Enter may answer.
pub enum Consequence {
    /// The question says it, and `note` warns of anything else that goes.
    /// Enter goes ahead.
    Loses { note: Option<String> },
    /// Nothing brings it back, said under the question. Only a button goes
    /// ahead: a stray Enter must not.
    ForGood,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Confirm,
    /// The other button, Escape or a click outside.
    Cancel,
}

#[must_use]
pub struct ConfirmDialog<'a> {
    id: egui::Id,
    title: &'a str,
    message: String,
    confirm: &'a str,
    cancel: &'a str,
    consequence: Consequence,
    width: Option<DialogWidth>,
    max_height: f32,
}

impl<'a> ConfirmDialog<'a> {
    pub fn new(
        id: egui::Id,
        title: &'a str,
        message: String,
        confirm: &'a str,
        consequence: Consequence,
        max_height: f32,
    ) -> Self {
        Self {
            id,
            title,
            message,
            confirm,
            cancel: CANCEL,
            consequence,
            width: None,
            max_height,
        }
    }

    /// What the button that changes nothing says.
    pub fn cancel(mut self, cancel: &'a str) -> Self {
        self.cancel = cancel;
        self
    }

    /// Without one, as wide as a dialog.
    pub fn width(mut self, width: DialogWidth) -> Self {
        self.width = Some(width);
        self
    }

    /// The answer given this frame. Call it once in every frame the question
    /// is open.
    pub fn show(self, ctx: &egui::Context) -> Option<Choice> {
        let mut frame = Dialog::new(self.id, self.title).max_height(self.max_height);
        if let Some(width) = self.width {
            frame = frame.width(width);
        }
        let (mut confirm, mut cancel) = (false, false);
        let enter_confirms = matches!(self.consequence, Consequence::Loses { .. });
        let shown = frame.show(ctx, |ui| {
            match self.consequence {
                Consequence::Loses { note } => {
                    ui.label(self.message);
                    if let Some(note) = note {
                        ui.label(egui::RichText::new(note).color(theme::active().warning));
                    }
                }
                Consequence::ForGood => {
                    ui.label(egui::RichText::new(self.message).size(theme::FONT_UI_MD));
                    ui.add_space(theme::SP_1);
                    ui.label(
                        egui::RichText::new(FOR_GOOD)
                            .size(theme::FONT_UI_SM)
                            .color(theme::active().error),
                    );
                }
            }
            dialog_footer(ui, |ui| {
                confirm = Button::danger(self.confirm).clicked(ui);
                cancel = Button::new(self.cancel).clicked(ui);
            });
        });
        if enter_confirms && super::enter_answers(ctx, self.id) {
            confirm = true;
        }
        if confirm {
            Some(Choice::Confirm)
        } else if cancel || shown.dismissed {
            Some(Choice::Cancel)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::{click_at, key_pressed, run_ui};
    use crate::ui_kit::testing::app_context;
    use crate::ui_kit::{overlay, OverlayPlace};

    const FRAMES_TO_SETTLE: usize = 60;

    fn id() -> egui::Id {
        egui::Id::unique("confirm_under_test")
    }

    fn screen() -> egui::Rect {
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 400.0))
    }

    /// The window over `frames`, each with its events: what was drawn last
    /// and every answer `draw` gave.
    fn run(
        frames: Vec<Vec<egui::Event>>,
        mut draw: impl FnMut(&egui::Context) -> Option<Choice>,
    ) -> (egui::FullOutput, Vec<Choice>) {
        let ctx = app_context();
        let mut answers = Vec::new();
        let mut last = None;
        for events in frames {
            let input = egui::RawInput {
                events,
                screen_rect: Some(screen()),
                ..Default::default()
            };
            last = Some(run_ui(&ctx, input, |ui| answers.extend(draw(ui.ctx()))));
        }
        (last.expect("at least one frame"), answers)
    }

    fn settled() -> Vec<Vec<egui::Event>> {
        vec![Vec::new(); FRAMES_TO_SETTLE]
    }

    /// Where `text` is painted while the question `draw` asks rests.
    fn at(draw: impl FnMut(&egui::Context) -> Option<Choice>, text: &str) -> egui::Pos2 {
        run(settled(), draw)
            .0
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{text} is painted"))
    }

    fn loses(ctx: &egui::Context) -> Option<Choice> {
        let note = Some("2 files have unsaved changes.".to_owned());
        ConfirmDialog::new(
            id(),
            "Close All",
            "This will close 3 sessions.".to_owned(),
            "Close them",
            Consequence::Loses { note },
            120.0,
        )
        .show(ctx)
    }

    fn for_good(ctx: &egui::Context) -> Option<Choice> {
        ConfirmDialog::new(
            id(),
            "Revert",
            "Discard all changes?".to_owned(),
            "Yes",
            Consequence::ForGood,
            140.0,
        )
        .cancel("No")
        .width(DialogWidth::AtLeast(380.0))
        .show(ctx)
    }

    /// The two questions as `dialogs.rs` drew them, written out.
    fn reference(ctx: &egui::Context, for_good: bool) -> Option<Choice> {
        let t = theme::active();
        let room = crate::ui_kit::overlay_room(ctx) - egui::Vec2::splat(32.0);
        let (width, height): (f32, f32) = if for_good {
            (380.0, 140.0)
        } else {
            (340.0, 120.0)
        };
        overlay(ctx, id(), OverlayPlace::Center, true, |ui, _| {
            egui::Frame::NONE
                .fill(t.bg_term)
                .corner_radius(egui::CornerRadius::same(8))
                .stroke(egui::Stroke::new(1.0_f32, t.surface2))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 2],
                    blur: 12,
                    spread: 4,
                    color: t.shadow_md,
                })
                .inner_margin(egui::Margin::same(16))
                .show(ui, |ui| {
                    ui.set_max_width(room.x);
                    ui.set_min_width(width.min(room.x));
                    ui.set_max_height(height.min(room.y));
                    let title = if for_good { "Revert" } else { "Close All" };
                    ui.label(egui::RichText::new(title).strong().size(14.0).color(t.text));
                    ui.add_space(8.0);
                    if for_good {
                        ui.label(egui::RichText::new("Discard all changes?").size(13.0));
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new("This cannot be undone.")
                                .size(11.0)
                                .color(t.error),
                        );
                    } else {
                        ui.label("This will close 3 sessions.");
                        ui.label(
                            egui::RichText::new("2 files have unsaved changes.").color(t.warning),
                        );
                    }
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        let (yes, no) = if for_good {
                            ("Yes", "No")
                        } else {
                            ("Close them", "Cancel")
                        };
                        Button::danger(yes).clicked(ui);
                        Button::new(no).clicked(ui);
                    });
                });
        });
        None
    }

    #[test]
    fn each_question_draws_as_it_did() {
        type Question = fn(&egui::Context) -> Option<Choice>;
        for (question, is_for_good) in [(loses as Question, false), (for_good, true)] {
            let got = run(settled(), question).0.shapes;
            let expected = run(settled(), |ctx| reference(ctx, is_for_good)).0.shapes;
            assert!(!expected.is_empty());
            assert_eq!(got, expected, "for good: {is_for_good}");
        }
    }

    fn after(
        question: fn(&egui::Context) -> Option<Choice>,
        events: Vec<egui::Event>,
    ) -> Vec<Choice> {
        let mut frames = settled();
        frames.push(events);
        run(frames, question).1
    }

    fn click(question: fn(&egui::Context) -> Option<Choice>, text: &str) -> Vec<Choice> {
        let pos = at(question, text);
        let mut frames = settled();
        frames.push(vec![egui::Event::PointerMoved(pos)]);
        frames.push(click_at(pos).events);
        run(frames, question).1
    }

    #[test]
    fn each_button_and_each_way_out_answers() {
        assert_eq!(click(loses, "Close them"), [Choice::Confirm]);
        assert_eq!(click(loses, "Cancel"), [Choice::Cancel]);
        assert_eq!(click(for_good, "Yes"), [Choice::Confirm]);
        assert_eq!(click(for_good, "No"), [Choice::Cancel]);
        let escape = vec![key_pressed(egui::Key::Escape)];
        assert_eq!(after(for_good, escape), [Choice::Cancel]);
        let outside = click_at(egui::pos2(2.0, 2.0)).events;
        assert_eq!(after(loses, outside), [Choice::Cancel]);
        assert_eq!(after(loses, Vec::new()), []);
    }

    #[test]
    fn enter_goes_ahead_only_where_it_may() {
        let enter = vec![key_pressed(egui::Key::Enter)];
        assert_eq!(after(loses, enter.clone()), [Choice::Confirm]);
        assert_eq!(after(for_good, enter), []);
    }

    /// The Enter that opened the question is no answer to it.
    #[test]
    fn enter_in_the_opening_frame_is_no_answer() {
        let frames = vec![vec![key_pressed(egui::Key::Enter)], Vec::new()];
        assert_eq!(run(frames, loses).1, []);
    }
}
