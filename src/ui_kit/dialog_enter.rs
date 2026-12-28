//! The Enter key as a dialog's answer.

/// Whether Enter was pressed for the dialog `id`, which uses the key up.
/// Not in the frame that opens it: that Enter was pressed before the dialog
/// was there, for what had the keyboard then. Nor with another overlay on top
/// of it, nor for a button reached by Tab: that one is pressed. Call it once
/// in every frame the dialog is drawn.
pub fn enter_answers(ctx: &egui::Context, id: egui::Id) -> bool {
    let opened_now = super::just_shown(ctx, id.with("enter"));
    !opened_now
        && super::is_top_overlay(ctx, id)
        && !button_has_keyboard(ctx)
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
}

/// The box for a name in a dialog that Enter answers. Enter is left to the
/// dialog: the box keeps the keyboard when the name can't be taken.
#[expect(
    clippy::disallowed_methods,
    reason = "ui_kit is where the controls are built from egui"
)]
pub fn name_box(text: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text)
        .desired_width(f32::INFINITY)
        .return_key(None)
}

/// Whether something other than a text box has the keyboard. A box that Enter
/// just took it from counts as none.
fn button_has_keyboard(ctx: &egui::Context) -> bool {
    let focused = ctx.memory(|m| m.focused());
    focused.is_some_and(|id| egui::text_edit::TextEditState::load(ctx, id).is_none())
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
mod tests {
    use super::*;
    use crate::egui_test_frames::{key_pressed, run_pass};
    use crate::ui_kit::{overlay, OverlayPlace};

    /// A frame with the dialogs `open` in it, each with a Cancel button that
    /// has the keyboard if `on_cancel`; the one Enter answered.
    fn frame(
        ctx: &egui::Context,
        open: &[&'static str],
        enter: bool,
        on_cancel: bool,
    ) -> Option<&'static str> {
        let events = enter.then(|| key_pressed(egui::Key::Enter));
        let input = egui::RawInput {
            events: events.into_iter().collect(),
            ..Default::default()
        };
        let mut answered = None;
        run_pass(ctx, input, |ctx| {
            for name in open {
                let id = egui::Id::unique(name);
                overlay(ctx, id, OverlayPlace::Center, false, |ui, _| {
                    let cancel = ui.button("Cancel");
                    if on_cancel {
                        cancel.request_focus();
                    }
                    if enter_answers(ui.ctx(), id) {
                        answered = Some(*name);
                    }
                });
            }
        });
        answered
    }

    #[test]
    fn an_enter_from_before_the_dialog_is_no_answer() {
        let ctx = egui::Context::default();
        assert_eq!(frame(&ctx, &["quit"], true, false), None);
        assert_eq!(frame(&ctx, &["quit"], false, false), None);
        assert_eq!(frame(&ctx, &["quit"], true, false), Some("quit"));
    }

    /// The bug: Enter on a name that is taken took the keyboard from its
    /// box, and what was typed next went nowhere.
    #[test]
    fn enter_leaves_the_keyboard_in_the_name_box() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("save");
        let mut name = String::from("taken");
        let mut draw = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut answered = false;
            run_pass(&ctx, input, |ctx| {
                overlay(ctx, id, OverlayPlace::Center, false, |ui, _| {
                    let field = ui.add(name_box(&mut name));
                    if crate::ui_kit::just_shown(ui.ctx(), field.id) {
                        field.request_focus();
                    }
                    answered = enter_answers(ui.ctx(), id);
                });
            });
            answered
        };
        draw(Vec::new());
        draw(Vec::new());
        assert!(draw(vec![key_pressed(egui::Key::Enter)]), "Enter answers");
        draw(vec![egui::Event::Text("2".into())]);
        assert!(name.contains('2'), "typed into the box: {name:?}");
    }

    #[test]
    fn only_the_dialog_on_top_is_answered() {
        let ctx = egui::Context::default();
        frame(&ctx, &["palette"], false, false);
        frame(&ctx, &["quit", "palette"], false, false);
        assert_eq!(frame(&ctx, &["quit", "palette"], true, false), Some("quit"));
    }

    /// The bug: Tab to Cancel, then Enter, quit the app.
    #[test]
    fn enter_on_a_button_presses_that_one() {
        let ctx = egui::Context::default();
        frame(&ctx, &["quit"], false, true);
        frame(&ctx, &["quit"], false, true);
        assert_eq!(frame(&ctx, &["quit"], true, true), None);
    }
}
