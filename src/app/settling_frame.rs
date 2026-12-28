//! Another frame after a window got another size or the keyboard moved.
//! egui highlights what is under the pointer, and draws the widget with the
//! keyboard, by what it knew as the frame began: such a change shows wrong
//! until the next frame, which might come only once the mouse moves.

#[derive(Clone, Copy, PartialEq)]
struct DrawnWith {
    size: egui::Vec2,
    keyboard: Option<egui::Id>,
}

/// To be called at the end of each window's frame.
pub(super) fn draw_again_after_change(ctx: &egui::Context) {
    let now = DrawnWith {
        size: ctx.content_rect().size(),
        keyboard: ctx.memory(|m| m.focused()),
    };
    let slot = egui::Id::unique("drawn_with").with(ctx.viewport_id());
    let before = ctx.data_mut(|data| {
        let before = data.get_temp(slot);
        data.insert_temp(slot, now);
        before
    });
    if before != Some(now) {
        ctx.request_repaint();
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

    /// Whether another frame is wanted at once after one of this size.
    fn wants_another(ctx: &egui::Context, width: f32, focus: Option<egui::Id>) -> bool {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 300.0),
            )),
            ..Default::default()
        };
        let output = run_ui(ctx, input, |ui| {
            let button = ui.button("a button");
            if focus.is_some() {
                button.request_focus();
            }
            draw_again_after_change(ui.ctx());
        });
        output.viewport_output[&egui::ViewportId::ROOT]
            .repaint_delay
            .is_zero()
    }

    #[test]
    fn a_new_size_and_a_moved_keyboard_are_drawn_again() {
        let ctx = egui::Context::default();
        let at_rest = |width, focus| {
            for _ in 0..5 {
                wants_another(&ctx, width, focus);
            }
            assert!(!wants_another(&ctx, width, focus), "at rest");
        };
        at_rest(400.0, None);
        assert!(wants_another(&ctx, 500.0, None));
        at_rest(500.0, None);
        let some = Some(egui::Id::NULL);
        assert!(wants_another(&ctx, 500.0, some));
        at_rest(500.0, some);
    }
}
