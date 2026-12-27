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

/// Whether something other than a text box has the keyboard. A box that Enter
/// just took it from counts as none.
fn button_has_keyboard(ctx: &egui::Context) -> bool {
    let focused = ctx.memory(|m| m.focused());
    focused.is_some_and(|id| egui::text_edit::TextEditState::load(ctx, id).is_none())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_pass;

    #[test]
    fn an_enter_from_before_the_dialog_is_no_answer() {
        let ctx = egui::Context::default();
        let frame = |pressed: bool| {
            let enter = egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            };
            let input = egui::RawInput {
                events: pressed.then_some(enter).into_iter().collect(),
                ..Default::default()
            };
            let mut answered = false;
            run_pass(&ctx, input, |ctx| {
                answered = enter_answers(ctx, egui::Id::unique("dialog"));
            });
            answered
        };
        assert!(!frame(true));
        assert!(!frame(false));
        assert!(frame(true));
    }
}
